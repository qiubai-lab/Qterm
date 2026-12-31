use super::{deck::Card, *};
use crate::{
    design::{Type, Typography, radius, size, space},
    theme::{CYBER_RED, Theme},
    ui::{HoverTipExt, icon},
    workspace::drag::Item,
};

const TAB_TONE_SPRING: SpringConfig = SpringConfig::new(420.0, 38.0, 1.0);
const TITLE_INSET: f32 = size::CONTROL_XS + space::SM;
const SIDEBAR_TITLE_START: f32 = 10.;
const SIDEBAR_TITLE_END: f32 = size::CONTROL_XS + space::MD;
const CLOSE_MIN_WIDTH: f32 = 90.;

// Reserve the close slot before the button appears. Narrow cards gradually
// give that space back to the title, independent of hover or selection.
fn title_end_inset(width: f32) -> f32 {
    (TITLE_INSET + width - CLOSE_MIN_WIDTH).clamp(space::SM, TITLE_INSET)
}

fn tab_icon_color(t: Theme, glyph: &str, custom: Option<u32>, unread: bool, current: bool) -> u32 {
    match (custom, unread, glyph, current) {
        (Some(color), ..) => color,
        (_, true, ..) => t.danger,
        (_, _, "server", _) => t.signature,
        (_, _, _, true) => t.tab_indicator_color(),
        _ => t.dim,
    }
}

struct Tab {
    key: TabKey,
    title: String,
    origin: String,
    status: &'static str,
    detail: String,
    leaf_count: usize,
    glyph: &'static str,
    icon_color: Option<u32>,
    locked: bool,
    closable: bool,
    unread: bool,
}

impl Workbench {
    fn tab_list(&self) -> Vec<Tab> {
        self.origins()
            .into_iter()
            .flat_map(|env| {
                let (glyph, status) =
                    origin_status(env.remote.as_ref().map(|r| r.access), env.locked);
                let origin_key = env.title();
                let icon_color = self.server_icon_color(&origin_key);
                let origin = self.env_display_name(env);
                let side = self.tab_ui.is_sidebar();
                env.doc.workspaces.iter().map(move |w| {
                    let nodes = model::all(&w.layout);
                    Tab {
                        key: TabKey {
                            env: env.id,
                            id: w.id.clone(),
                        },
                        title: w.name.clone(),
                        origin: origin.clone(),
                        status,
                        detail: if side && !env.locked {
                            sidebar::summary(&nodes)
                        } else {
                            String::new()
                        },
                        leaf_count: if side && !env.locked {
                            sidebar::leaf_count(&nodes)
                        } else {
                            0
                        },
                        glyph,
                        icon_color,
                        locked: env.locked,
                        closable: !env.locked && env.doc.workspaces.len() > 1,
                        unread: nodes
                            .iter()
                            .any(|node| env.panes.get(model::key(node)).is_some_and(|p| p.unread)),
                    }
                })
            })
            .collect()
    }

    pub(super) fn sync_tabs(&mut self, keys: Vec<TabKey>, extent: f32) -> (bool, bool) {
        let active = keys
            .iter()
            .position(|k| k.env == self.env.id && k.id == self.env.doc.active_workspace_id)
            .unwrap_or(0);
        let ui = &mut self.tab_ui;
        let changed = ui.active.as_ref() != Some(&keys[active]);
        let resized = ui.extent != extent || ui.keys != keys;
        if resized || self.env.locked || ui.drag.as_ref().is_some_and(|d| d.from != active) {
            ui.cancel_drag();
        }
        ui.active_index = active;
        if changed {
            ui.active = Some(keys[active].clone());
            if ui.hover.as_ref() != Some(&keys[active]) {
                ui.hover = None;
            }
        }
        if ui.rename.as_ref().is_some_and(|edit| {
            self.env.locked || edit.key.env != self.env.id || !keys.contains(&edit.key)
        }) {
            ui.cancel_edit();
            self.marked.abandon();
        }
        ui.extent = extent;
        ui.keys = keys;
        (changed, resized)
    }

    pub(crate) fn workspace_tabs(&mut self, extent: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let tabs = self.tab_list();
        let keys = tabs.iter().map(|tab| tab.key.clone()).collect();
        let (changed, resized) = self.sync_tabs(keys, extent);
        let ui = &mut self.tab_ui;
        let now = Instant::now();
        let active = ui.active_index;
        let layout = ui.layout;
        let side = ui.is_sidebar();
        let dragging = ui.drag.as_ref().is_some_and(|d| d.position.is_some());
        let preview = ui
            .rename
            .as_ref()
            .map(|edit| &edit.key)
            .or(ui.hover.as_ref().filter(|_| !dragging && !side))
            .and_then(|k| ui.keys.iter().position(|id| id == k));
        let mut deck = ui.deck(active, preview);
        let mut edge_scroll = false;
        if let Some(drag) = ui.drag.as_mut().filter(|drag| drag.position.is_some()) {
            let offset = ui.motion.scroll_offset().clamp(0., deck.max_offset);
            ui.offset = drag.scroll(&deck, offset, now);
            edge_scroll = ui.offset != offset;
            ui.motion.snap_scroll(ui.offset);
            deck.preview(drag, ui.offset);
        } else if changed || resized {
            ui.offset = deck.reveal(active, ui.offset);
        } else if let Some(i) = preview
            && (ui.editing() || ui.reveal_hover)
        {
            ui.offset = deck.reveal(i, ui.offset);
        } else {
            ui.offset = ui.offset.clamp(0., deck.max_offset);
        }
        ui.reveal_hover = false;
        let hovered_index = ui
            .hover
            .as_ref()
            .and_then(|k| ui.keys.iter().position(|id| id == k));
        let moving = ui.motion.update(
            &mut deck,
            active,
            hovered_index,
            ui.offset,
            cx.reduce_motion() || resized || cx.has_active_drag(),
            now,
        );
        let offset = ui.offset;
        let lifting = ui.motion.reordering();
        let visual_offset = ui.motion.scroll_offset();
        let (pill_x, pill_w) = ui.motion.pill_rect();
        let (side_pill_y, side_pill_h) = ui.motion.sidebar_pill_rect();
        let (hover_y, hover_op) = ui.motion.hover_pill();
        let max = deck.max_offset;
        let step = (deck.viewport - 43.).max(43.);
        let mut strip = div()
            .relative()
            .flex_shrink_0()
            .when_else(
                side,
                |d| d.w_full().h(px(deck.viewport)),
                |d| d.w(px(deck.viewport)).h_full(),
            )
            .overflow_hidden()
            .on_drag_move::<Item>(cx.listener(move |v, event: &DragMoveEvent<Item>, _, cx| {
                let bounds = event.bounds;
                let pos = event.event.position;
                if max > 0. && bounds.contains(&pos) {
                    let pos = layout.coordinate(pos);
                    let start = layout.coordinate(bounds.origin);
                    let end = layout.coordinate(bounds.bottom_right());
                    let step = if pos < start + space::XL {
                        -space::MD
                    } else if pos > end - space::XL {
                        space::MD
                    } else {
                        return;
                    };
                    let next = (v.tab_ui.offset + step).clamp(0., max);
                    if next != v.tab_ui.offset {
                        v.tab_ui.offset = next;
                        v.tab_ui.motion.snap_scroll(next);
                        if side {
                            v.reveal_sidebar_scrollbar(cx);
                        } else {
                            cx.notify();
                        }
                    }
                }
            }))
            .on_scroll(cx.listener(move |v, event: &ScrollEvent, _, cx| {
                let delta =
                    event
                        .delta
                        .pixel_delta(px(if side { size::WORKSPACE_ROW } else { 43. }));
                let distance: f32 = if delta.x.abs() > delta.y.abs() {
                    delta.x
                } else {
                    delta.y
                }
                .into();
                let next = (v.tab_ui.offset - distance).clamp(0., max);
                v.tab_ui.offset = next;
                v.tab_ui.motion.snap_scroll(next);
                cx.stop_propagation();
                if side && max > 0. {
                    v.reveal_sidebar_scrollbar(cx);
                } else {
                    cx.notify();
                }
            }));
        if moving || edge_scroll {
            strip = strip.child(
                canvas(
                    |_, window, _| window.request_animation_frame(),
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            );
        }
        if side {
            for &(top, bottom) in &deck.group_rails {
                strip = strip.child(sidebar::group_rail(
                    top - visual_offset,
                    bottom - visual_offset,
                    t,
                ));
            }
            if hover_op > 0.005 {
                strip = strip.child(sidebar::hover_layers(hover_y - visual_offset, hover_op, t));
            }
            if !lifting {
                strip = strip.child(sidebar::active_layers(
                    side_pill_y - visual_offset,
                    side_pill_h,
                    t,
                ));
            }
            for &(i, start) in &deck.headings {
                let tab = &tabs[i];
                strip = strip.child(sidebar::group(
                    &tab.origin,
                    tab.status,
                    tab.glyph,
                    tab.icon_color,
                    start - visual_offset,
                    t,
                ));
            }
        } else if !deck.stacked && !lifting {
            strip = strip.child(
                div()
                    .absolute()
                    .left(px(pill_x - visual_offset))
                    .top(px(5.))
                    .w(px(pill_w))
                    .h(px(size::TAB))
                    .rounded(px(radius::MD))
                    .border_1()
                    .border_color(rgb(t.workspace_tab_active_border))
                    .bg(rgb(t.workspace_tab_active_bg))
                    .shadow(t.tab_active_shadow()),
            );
        }
        let mut lifted = None;
        for (i, (tab, mut card)) in tabs.into_iter().zip(deck.cards).enumerate() {
            card.start -= visual_offset;
            let top = lifting && i == active;
            let node = self.tab_card(tab, card, i == active, deck.stacked || top, cx);
            if top {
                lifted = Some(node);
            } else {
                strip = strip.child(node);
            }
        }
        strip = strip.children(lifted);
        let row = div()
            .id("workspace-tabs")
            .role(Role::TabList)
            .aria_label("工作区");
        if side {
            let row = row.relative().flex_1().min_h_0().child(strip);
            return self.sidebar_scrollbar(row, deck.viewport, max, visual_offset, cx);
        }
        let mut row = row
            .children(self.guide_anchor("workspaces", true))
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(px(3.))
            .h_full()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        if deck.arrows {
            row = row.child(self.scroll_tabs(-step, offset > 0., max, cx));
        }
        row = row.child(strip);
        if deck.arrows {
            row = row.child(self.scroll_tabs(step, offset < max, max, cx));
        }
        row.child(self.add_tab_button(cx)).into_any_element()
    }

    pub(super) fn add_tab_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let full = self.parked.is_empty() && self.env.doc.workspaces.len() >= model::MAX_WORKSPACES;
        let disabled = full || (self.parked.is_empty() && self.env.locked);
        let label = if full {
            "已达到 20 个工作区上限，请先关闭一个工作区"
        } else if disabled {
            "解锁后可新建工作区"
        } else {
            "新建工作区"
        };
        div()
            .id("add-tab")
            .role(Role::Button)
            .aria_label(label)
            .hover_tip(label, t)
            .size(px(size::CONTROL_SM))
            .rounded(px(radius::MD))
            .border_1()
            .border_color(gpui::transparent_black())
            .flex()
            .items_center()
            .justify_center()
            .when(!disabled, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
                    .on_click(cx.listener(|v, _, _, cx| v.new_workspace(cx)))
            })
            .child(icon(
                "plus",
                size::ICON_SM,
                if disabled { t.text_disabled } else { t.icon },
            ))
            .into_any_element()
    }

    fn scroll_tabs(
        &self,
        step: f32,
        enabled: bool,
        max: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let (id, glyph, label) = if step < 0. {
            ("tabs-prev", "back", "显示左侧工作区")
        } else {
            ("tabs-next", "forward", "显示右侧工作区")
        };
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .hover_tip(label, t)
            .size(px(size::CONTROL_SM))
            .rounded(px(radius::MD))
            .flex()
            .items_center()
            .justify_center()
            .when(enabled, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.tab_ui.offset = (v.tab_ui.offset + step).clamp(0., max);
                        cx.notify();
                    }))
            })
            .child(icon(
                glyph,
                size::ICON_XS,
                if enabled { t.icon } else { t.text_disabled },
            ))
            .into_any_element()
    }

    fn tab_card(
        &self,
        tab: Tab,
        card: Card,
        current: bool,
        stacked: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let side = self.tab_ui.is_sidebar();
        let key = tab.key;
        let env = key.env;
        let id = format!("tab-{env}-{}", key.id);
        let editing = self.tab_ui.rename.as_ref().filter(|edit| edit.key == key);
        let hover = key.clone();
        let hovered = self.tab_ui.hover.as_ref() == Some(&key);
        let dragging = self
            .tab_ui
            .drag
            .as_ref()
            .is_some_and(|d| d.position.is_some());
        let mut node = div()
            .id(SharedString::from(id.clone()))
            .role(Role::Tab)
            .aria_label(tab.title.clone())
            .aria_selected(current)
            .aria_description(format!(
                "{} · {}{}",
                tab.origin,
                tab.status,
                if tab.unread {
                    " · 有未读终端通知"
                } else {
                    ""
                }
            ))
            .absolute()
            .block_mouse_except_scroll()
            .when_else(
                side,
                |d| {
                    d.left(px(sidebar::ROW_LEFT))
                        .right(px(sidebar::ROW_RIGHT))
                        .top(px(card.start))
                        .h(px(card.extent))
                        .rounded(px(radius::LG))
                },
                |d| {
                    d.left(px(card.start))
                        .top(px(5.))
                        .h(px(size::TAB))
                        .w(px(card.extent))
                        .rounded(px(radius::MD))
                },
            )
            .flex_shrink_0()
            .flex()
            .items_center()
            .overflow_hidden()
            .border_1()
            .border_color(gpui::transparent_black())
            .when(side && stacked && current, |d| {
                d.bg(t.sidebar_active_pill_bg())
                    .border_color(t.sidebar_active_pill_border())
                    .shadow(t.sidebar_active_row_shadow())
            })
            .when(!side && stacked, |d| {
                d.bg(rgb(if current {
                    t.workspace_tab_active_bg
                } else {
                    t.chrome
                }))
                .border_color(rgb(if current {
                    t.workspace_tab_active_border
                } else {
                    t.border
                }))
                .when(current, |d| d.shadow(t.tab_active_shadow()))
            })
            .when(!side && !current && !dragging, |d| {
                d.hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
            })
            .text_color(rgb(if current { t.text_strong } else { t.muted }))
            .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
            .on_hover(cx.listener(move |v, over: &bool, _, cx| {
                // Keep tracking the row under a captured reorder. GPUI does not
                // emit another enter when the pointer stays on the released tab.
                if *over {
                    v.tab_ui.hover = Some(hover.clone());
                    v.tab_ui.reveal_hover = !v.tab_ui.pressed();
                } else if v.tab_ui.hover.as_ref() == Some(&hover) {
                    v.tab_ui.hover = None;
                } else {
                    return;
                }
                cx.notify();
            }))
            .when(!side, |d| {
                d.child(div().absolute().left(px(8.)).child(icon(
                    tab.glyph,
                    13.,
                    tab_icon_color(t, tab.glyph, tab.icon_color, tab.unread, current),
                )))
            });
        if let Some(edit) = editing {
            return node
                .child(self.tab_editor(&edit.field, cx))
                .on_mouse_down_out(cx.listener(|v, _, _, cx| v.blur_tab_rename(cx)))
                .into_any_element();
        }
        let select = key.clone();
        let menu = key.clone();
        let can_close = !dragging
            && tab.closable
            && card.expanded
            && hovered
            && (side || card.extent >= CLOSE_MIN_WIDTH);
        let tooltip = format!("{} · {} · {}", tab.title, tab.origin, tab.status);
        let inactive_text = if side { t.text } else { t.muted };
        let strong_text = t.text_strong;
        let title_label = div()
            .min_w_0()
            .truncate()
            .when(side, |d| d.typo(Type::BODY_STRONG))
            .child(tab.title.clone())
            .with_spring(
                SharedString::from(format!("{id}-tone")),
                SpringAnimation::new(TAB_TONE_SPRING)
                    .to(current)
                    .with_epsilon(0.01),
                move |el, phase| {
                    el.text_color(crate::theme::blend_rgb(
                        inactive_text,
                        strong_text,
                        phase.interpolate_clamped(0., 1.),
                    ))
                },
            );
        // Share the free space on either side of the intrinsic text run.
        // Truncated labels have no free space and stay anchored by the icon.
        let expansion = card.expansion.clamp(0., 1.);
        let title = if side {
            div()
                .flex()
                .flex_col()
                .justify_center()
                .gap(px(space::XXS))
                .flex_1()
                .min_w_0()
                .pl(px(SIDEBAR_TITLE_START))
                .pr(px(SIDEBAR_TITLE_END))
                .child(title_label)
                .child(
                    div()
                        .truncate()
                        .typo(Type::CAPTION)
                        .font_features(tabular_figures())
                        .text_color(rgb(if current { t.muted } else { t.dim }))
                        .child(if tab.locked {
                            tab.status.to_owned()
                        } else {
                            tab.detail
                        }),
                )
        } else {
            div()
                .absolute()
                .left(px(TITLE_INSET))
                .right(px(title_end_inset(card.extent)))
                .h_full()
                .flex()
                .items_center()
                .child(div().flex_grow(expansion))
                .child(title_label)
                .child(div().flex_grow(2. - expansion))
        };
        let mut target = div()
            .id(SharedString::from(format!("{id}-select")))
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .cursor_pointer()
            .when(
                !dragging
                    && (!card.expanded
                        || (!side && card.extent < 110.)
                        || tab.title.chars().count() > 12),
                |d| d.hover_tip(tooltip, t),
            )
            .child(title)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, event: &MouseDownEvent, _, cx| {
                    v.activate_tab(&select, cx);
                    if v.env.locked && v.tab_ui.dismiss_drawer() {
                        cx.notify();
                    }
                    if v.env.id != select.env
                        || v.env.locked
                        || v.env.doc.active_workspace_id != select.id
                    {
                        return;
                    }
                    if event.click_count == 2 {
                        v.rename_tab(select.id.clone(), false, cx);
                    } else if event.click_count == 1 {
                        v.tab_ui.press(&select, event.position, card.start);
                    }
                }),
            );
        if !tab.locked {
            target = target.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                    v.switch(menu.env, cx);
                    if v.env.id == menu.env && !v.env.locked {
                        if v.env.doc.active_workspace_id != menu.id {
                            v.change(Action::Switch(menu.id.clone()), cx);
                        }
                        v.last_pointer = e.position;
                        v.tab_menu(menu.id.clone(), cx);
                    }
                    cx.stop_propagation();
                }),
            );
        }
        // The drag carries a block id. It can only come from the current
        // workspace, and a block id cannot identify the destination tab.
        if !tab.locked && !current {
            node = node.drag_over::<Item>(move |s, item, _, _| {
                if item.env == env {
                    s.bg(rgb(t.accent_bg)).border_color(rgb(t.accent))
                } else {
                    s
                }
            });
            let dest = key.clone();
            node = node.on_drop(cx.listener(move |v, item: &Item, _, cx| {
                if item.env != dest.env || v.env.id != dest.env || v.env.locked {
                    return;
                }
                v.drop_tab(item, &dest.id, cx);
                v.tab_ui.dismiss_drawer();
            }));
        }
        node = node.child(target);
        if side {
            let slot_top = (size::WORKSPACE_ROW - size::CONTROL_XS) / 2. - 1.;
            let reduced = cx.reduce_motion();
            if !tab.unread && !tab.locked && tab.leaf_count > 0 {
                let count_target = if can_close { 0.0_f32 } else { 1.0 };
                let count_el = div()
                    .absolute()
                    .right(px(space::SM))
                    .size(px(size::CONTROL_XS))
                    .flex()
                    .items_center()
                    .justify_center()
                    .typo(Type::CAPTION)
                    .font_features(tabular_figures())
                    .text_color(rgb(if current { t.muted } else { t.dim }))
                    .child(tab.leaf_count.to_string());
                if reduced {
                    if !can_close {
                        node = node.child(count_el.top(px(slot_top)));
                    }
                } else {
                    node = node.child(
                        count_el.with_spring(
                            SharedString::from(format!("{id}-count")),
                            SpringAnimation::new(crate::design::motion::SPRING_TONE)
                                .to(count_target)
                                .with_epsilon(0.01),
                            move |d, amount| {
                                let a = amount.clamp(0., 1.);
                                d.top(px(slot_top - (1. - a) * 2.)).opacity(a)
                            },
                        ),
                    );
                }
            }
            if tab.closable {
                let label = format!("关闭 {}", tab.title);
                let close_target = if can_close { 1.0_f32 } else { 0.0 };
                let close_el = div()
                    .id(SharedString::from(format!("{id}-close")))
                    .group("workspace-tab-close")
                    .absolute()
                    .right(px(space::SM))
                    .size(px(size::CONTROL_XS))
                    .rounded(px(radius::SM))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(can_close, |d| {
                        d.role(Role::Button)
                            .aria_label(label.clone())
                            // The select target underneath would start a drag and capture mouse-up.
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .hover_tip(label, t)
                            .cursor_pointer()
                            .hover(move |s| s.bg(rgb(t.danger_bg)))
                            .on_click(cx.listener(move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.switch(key.env, cx);
                                if v.env.id == key.env
                                    && !v.env.locked
                                    && v.env.doc.workspaces.len() > 1
                                {
                                    v.confirm_tab_close(Action::CloseTab(key.id.clone()), 1, cx);
                                }
                            }))
                    })
                    .child(
                        svg()
                            .path("close.svg")
                            .size(px(size::ICON_XS))
                            .flex_shrink_0()
                            .text_color(rgb(t.icon))
                            .group_hover("workspace-tab-close", move |s| {
                                s.text_color(rgb(t.danger))
                            }),
                    );
                if reduced {
                    if can_close {
                        node = node.child(close_el.top(px(slot_top)));
                    }
                } else {
                    node = node.child(
                        close_el.with_spring(
                            SharedString::from(format!("{id}-close-fade")),
                            SpringAnimation::new(crate::design::motion::SPRING_TONE)
                                .to(close_target)
                                .with_epsilon(0.01),
                            move |d, amount| {
                                let a = amount.clamp(0., 1.);
                                d.top(px(slot_top + (1. - a) * 2.)).opacity(a)
                            },
                        ),
                    );
                }
            }
        } else if can_close {
            let label = format!("关闭 {}", tab.title);
            node = node.child(
                div()
                    .id(SharedString::from(format!("{id}-close")))
                    .group("workspace-tab-close")
                    .role(Role::Button)
                    .aria_label(label.clone())
                    // The select target underneath would start a drag and capture mouse-up.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .hover_tip(label, t)
                    .absolute()
                    .right(px(space::XXS))
                    .top(px(space::XXS))
                    .size(px(size::CONTROL_XS))
                    .rounded(px(radius::SM))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .path("close.svg")
                            .size(px(size::ICON_XS))
                            .flex_shrink_0()
                            .text_color(rgb(t.icon))
                            .group_hover("workspace-tab-close", |s| s.text_color(rgb(CYBER_RED))),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.switch(key.env, cx);
                        if v.env.id == key.env && !v.env.locked && v.env.doc.workspaces.len() > 1 {
                            v.confirm_tab_close(Action::CloseTab(key.id.clone()), 1, cx);
                        }
                    })),
            );
        }
        if tab.unread
            && if side {
                !can_close
            } else {
                tab.icon_color.is_some() || (!current && !can_close)
            }
        {
            node = node.child(
                div()
                    .absolute()
                    .when_else(
                        side,
                        |d| {
                            d.right(px(space::LG))
                                .top(px((size::WORKSPACE_ROW - space::SM) / 2. - 1.))
                                .size(px(space::SM))
                        },
                        |d| d.left(px(19.)).top(px(4.)).size(px(5.)),
                    )
                    .rounded_full()
                    .bg(rgb(t.danger)),
            );
        }
        node.into_any_element()
    }

    fn tab_editor(&self, field: &Field, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let mut line = self.field_line(field, true);
        line.centered = !self.tab_ui.is_sidebar();
        line.show_caret = self.cursor_blink_visible(cx);
        line.caret_color = t.focus;
        div()
            .id("tab-rename")
            .role(Role::TextInput)
            .aria_label("重命名工作区")
            .aria_value(field.value().to_string())
            .mx(px(if self.tab_ui.is_sidebar() {
                SIDEBAR_TITLE_START
            } else {
                TITLE_INSET
            }))
            .h(px(size::CONTROL_XS))
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .justify_center()
            .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
            .border_b_1()
            .border_color(rgb(t.focus))
            .overflow_hidden()
            .cursor_text()
            .whitespace_nowrap()
            .child(line.render(cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, e, _, cx| {
                    v.press_field(e, |v| Some(&mut v.tab_ui.rename.as_mut()?.field), cx);
                    cx.stop_propagation();
                }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{CLOSE_MIN_WIDTH, TITLE_INSET, Theme, space, tab_icon_color, title_end_inset};
    use qterm_core::domain::settings::AppTheme;

    #[test]
    fn revealing_close_does_not_shrink_the_title() {
        let available = |width| width - TITLE_INSET - title_end_inset(width);
        let mut last = available(48.);
        assert_eq!(title_end_inset(48.), space::SM);
        for step in 1..=800 {
            let width = 48. + step as f32 / 10.;
            let next = available(width);
            assert!((last - 0.001..=last + 0.101).contains(&next));
            if width >= CLOSE_MIN_WIDTH {
                assert_eq!(title_end_inset(width), TITLE_INSET);
            }
            last = next;
        }
    }

    #[test]
    fn selection_preserves_server_colors_and_unread_indicators() {
        for theme in [AppTheme::Dark, AppTheme::Light, AppTheme::Cyberpunk] {
            let base = Theme::from(theme);
            for t in [base, base.contrasting(base.contrast_palette())] {
                let custom = t.server_icon(crate::theme::SERVER_ICON_PRESETS[0].1);
                for current in [false, true] {
                    let server =
                        |color, unread| tab_icon_color(t, "server", color, unread, current);
                    assert_eq!(server(None, false), t.signature);
                    assert_eq!(server(None, true), t.danger);
                    assert_eq!(server(Some(custom), false), custom);
                    assert_eq!(server(Some(custom), true), custom);
                }
                assert_eq!(
                    tab_icon_color(t, "workspace", None, false, true),
                    t.tab_indicator_color()
                );
            }
        }
    }
}
