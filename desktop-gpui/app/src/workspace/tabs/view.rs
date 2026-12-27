use super::{
    deck::{Card, Deck},
    *,
};
use crate::{
    design::{Type, Typography, radius, size, space},
    theme::{CYBER_RED, Theme},
    ui::{HoverTipExt, icon},
    workspace::drag::Item,
};

const TAB_TONE_SPRING: SpringConfig = SpringConfig::new(420.0, 38.0, 1.0);
const TITLE_INSET: f32 = size::CONTROL_XS + space::SM;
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
                let origin = env.title();
                let icon_color = self.server_icon_color(&origin);
                let origin = format!("{origin} · {status}");
                env.doc.workspaces.iter().map(move |w| Tab {
                    key: TabKey {
                        env: env.id,
                        id: w.id.clone(),
                    },
                    title: w.name.clone(),
                    origin: origin.clone(),
                    glyph,
                    icon_color,
                    locked: env.locked,
                    closable: !env.locked && env.doc.workspaces.len() > 1,
                    unread: model::all(&w.layout)
                        .iter()
                        .any(|node| env.panes.get(model::key(node)).is_some_and(|p| p.unread)),
                })
            })
            .collect()
    }

    pub(crate) fn workspace_tabs(&mut self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let origins = self.origins().into_iter().map(|e| e.id).collect::<Vec<_>>();
        self.tab_ui.sync_order(&origins);
        let tabs = self.tab_list();
        let keys: Vec<_> = tabs.iter().map(|tab| tab.key.clone()).collect();
        let active = keys
            .iter()
            .position(|k| k.env == self.env.id && k.id == self.env.doc.active_workspace_id)
            .unwrap_or(0);
        let ui = &mut self.tab_ui;
        let now = Instant::now();
        let changed = ui.active.as_ref() != Some(&keys[active]);
        let resized = ui.width != width || ui.keys != keys;
        if resized || self.env.locked || ui.drag.as_ref().is_some_and(|d| d.from != active) {
            ui.cancel_drag();
        }
        let dragging = ui.drag.as_ref().is_some_and(|d| d.x.is_some());
        let reduced = cx.reduce_motion();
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
        let preview = ui
            .rename
            .as_ref()
            .map(|edit| &edit.key)
            .or(ui.hover.as_ref().filter(|_| !dragging))
            .and_then(|k| keys.iter().position(|id| id == k));
        ui.width = width;
        ui.keys = keys;
        let mut deck = Deck::new(width, tabs.len(), active, preview);
        let mut edge_scroll = false;
        if let Some(drag) = ui.drag.as_mut().filter(|drag| drag.x.is_some()) {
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
        let moving = ui.motion.update(
            &mut deck,
            active,
            ui.offset,
            reduced || resized || cx.has_active_drag(),
            now,
        );
        let offset = ui.offset;
        let lifting = ui.motion.reordering();
        let visual_offset = ui.motion.scroll_offset();
        let (pill_x, pill_w) = ui.motion.pill_rect();
        let max = deck.max_offset;
        let step = (deck.viewport - 43.).max(43.);
        let mut strip = div()
            .relative()
            .flex_shrink_0()
            .w(px(deck.viewport))
            .h_full()
            .overflow_hidden()
            .on_drag_move::<Item>(cx.listener(move |v, event: &DragMoveEvent<Item>, _, cx| {
                let bounds = event.bounds;
                let pos = event.event.position;
                if max > 0. && bounds.contains(&pos) {
                    let dx = if pos.x < bounds.left() + px(18.) {
                        -8.
                    } else if pos.x > bounds.right() - px(18.) {
                        8.
                    } else {
                        return;
                    };
                    let next = (v.tab_ui.offset + dx).clamp(0., max);
                    if next != v.tab_ui.offset {
                        v.tab_ui.offset = next;
                        v.tab_ui.motion.snap_scroll(next);
                        cx.notify();
                    }
                }
            }))
            .on_scroll(cx.listener(move |v, event: &ScrollEvent, _, cx| {
                let delta = event.delta.pixel_delta(px(43.));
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
                cx.notify();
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
        if !deck.stacked && !lifting {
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
            card.x -= visual_offset;
            let top = lifting && i == active;
            let node = self.tab_card(tab, card, i == active, deck.stacked || top, cx);
            if top {
                lifted = Some(node);
            } else {
                strip = strip.child(node);
            }
        }
        strip = strip.children(lifted);
        let mut row = div()
            .id("workspace-tabs")
            .role(Role::TabList)
            .aria_label("工作区")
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
        let full = self.parked.is_empty() && self.env.doc.workspaces.len() >= 10;
        let disabled = full || (self.parked.is_empty() && self.env.locked);
        let label = if full {
            "已达到 10 个工作区上限，请先关闭一个工作区"
        } else if disabled {
            "解锁后可新建工作区"
        } else {
            "新建工作区"
        };
        row.child(
            div()
                .id("add-tab")
                .role(Role::Button)
                .aria_label(label)
                .hover_tip(label, t)
                .size(px(size::CONTROL_SM))
                .rounded(px(radius::MD))
                .flex()
                .items_center()
                .justify_center()
                .when(!disabled, |d| {
                    d.cursor_pointer()
                        .hover(move |s| s.bg(rgb(t.hover)))
                        .on_click(cx.listener(|v, _, _, cx| v.new_workspace(cx)))
                })
                .child(icon(
                    "plus",
                    size::ICON_SM,
                    if disabled { t.text_disabled } else { t.icon },
                )),
        )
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
            .hover_tip(format!("{label} · 右键切换工作区"), t)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|v, _, _, cx| v.workspace_picker(cx)),
            )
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
        let key = tab.key;
        let env = key.env;
        let id = format!("tab-{env}-{}", key.id);
        let editing = self.tab_ui.rename.as_ref().filter(|edit| edit.key == key);
        let hover = key.clone();
        let hovered = self.tab_ui.hover.as_ref() == Some(&key);
        let dragging = self.tab_ui.drag.as_ref().is_some_and(|d| d.x.is_some());
        let mut node = div()
            .id(SharedString::from(id.clone()))
            .role(Role::Tab)
            .aria_label(tab.title.clone())
            .aria_selected(current)
            .aria_description(format!(
                "{}{}",
                tab.origin,
                if tab.unread {
                    " · 有未读终端通知"
                } else {
                    ""
                }
            ))
            .absolute()
            .block_mouse_except_scroll()
            .left(px(card.x))
            .top(px(5.))
            .h(px(size::TAB))
            .w(px(card.width))
            .rounded(px(radius::MD))
            .flex()
            .items_center()
            .overflow_hidden()
            .border_1()
            .border_color(gpui::transparent_black())
            .when(stacked, |d| {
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
            .when(!current && !dragging, |d| {
                d.hover(move |s| s.bg(rgb(t.hover)).border_color(rgb(t.border)))
            })
            .text_color(rgb(if current { t.text_strong } else { t.muted }))
            .typo(Type::BODY_SM.weight(FontWeight::MEDIUM))
            .on_hover(cx.listener(move |v, over: &bool, _, cx| {
                if v.tab_ui.pressed() {
                    return;
                }
                if *over {
                    v.tab_ui.hover = Some(hover.clone());
                    v.tab_ui.reveal_hover = true;
                } else if v.tab_ui.hover.as_ref() == Some(&hover) {
                    v.tab_ui.hover = None;
                } else {
                    return;
                }
                cx.notify();
            }))
            .child(div().absolute().left(px(8.)).child(icon(
                tab.glyph,
                13.,
                tab_icon_color(t, tab.glyph, tab.icon_color, tab.unread, current),
            )));
        if let Some(edit) = editing {
            return node
                .child(self.tab_editor(&edit.field, cx))
                .on_mouse_down_out(cx.listener(|v, _, _, cx| v.blur_tab_rename(cx)))
                .into_any_element();
        }
        let select = key.clone();
        let menu = key.clone();
        let drop_key = key.clone();
        let can_close =
            !dragging && tab.closable && card.expanded && hovered && card.width >= CLOSE_MIN_WIDTH;
        let tooltip = format!("{} · {}", tab.title, tab.origin);
        let muted_text = Hsla::from(rgb(t.muted));
        let strong_text = Hsla::from(rgb(t.text_strong));
        let title_label = div()
            .min_w_0()
            .truncate()
            .child(tab.title.clone())
            .with_spring(
                SharedString::from(format!("{id}-tone")),
                SpringAnimation::new(TAB_TONE_SPRING)
                    .to(current)
                    .with_epsilon(0.01),
                move |el, phase| el.text_color(phase.interpolate_clamped(muted_text, strong_text)),
            );
        // Share the free space on either side of the intrinsic text run.
        // Truncated labels have no free space and stay anchored by the icon.
        let expansion = card.expansion.clamp(0., 1.);
        let title = div()
            .absolute()
            .left(px(TITLE_INSET))
            .right(px(title_end_inset(card.width)))
            .h_full()
            .flex()
            .items_center()
            .child(div().flex_grow(expansion))
            .child(title_label)
            .child(div().flex_grow(2. - expansion));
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
                    && (!card.expanded || card.width < 110. || tab.title.chars().count() > 12),
                |d| d.hover_tip(tooltip, t),
            )
            .child(title)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, event: &MouseDownEvent, _, cx| {
                    v.activate_tab(&select, cx);
                    if v.env.id != select.env
                        || v.env.locked
                        || v.env.doc.active_workspace_id != select.id
                    {
                        return;
                    }
                    if event.click_count == 2 {
                        v.rename_tab(select.id.clone(), false, cx);
                    } else if event.click_count == 1 {
                        v.tab_ui.press(&select, event.position.x.into(), card.x);
                    }
                }),
            );
        if !tab.locked {
            target = target.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                    v.switch(menu.env, cx);
                    if v.env.id == menu.env && !v.env.locked {
                        v.last_pointer = e.position;
                        v.tab_menu(menu.id.clone(), cx);
                    }
                    cx.stop_propagation();
                }),
            );
            node = node.drag_over::<Item>(move |s, item, _, _| {
                if item.env == env && item.id != drop_key.id {
                    s.bg(rgb(t.accent_bg)).border_color(rgb(t.accent))
                } else {
                    s
                }
            });
            let dest = key.clone();
            node = node.on_drop(cx.listener(move |v, item: &Item, _, cx| {
                if item.env != dest.env || item.id == dest.id {
                    return;
                }
                if v.env.id != dest.env || v.env.locked {
                    return;
                }
                v.drop_tab(item, &dest.id, cx);
            }));
        }
        node = node.child(target);
        if can_close {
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
        if tab.unread && (tab.icon_color.is_some() || (!current && !can_close)) {
            node = node.child(
                div()
                    .absolute()
                    .left(px(19.))
                    .top(px(4.))
                    .size(px(5.))
                    .rounded_full()
                    .bg(rgb(t.danger)),
            );
        }
        node.into_any_element()
    }

    fn tab_editor(&self, field: &Field, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let mut line = self.field_line(field, true);
        line.centered = true;
        line.show_caret = self.cursor_blink_visible(cx);
        line.caret_color = t.focus;
        div()
            .id("tab-rename")
            .role(Role::TextInput)
            .aria_label("重命名工作区")
            .aria_value(field.value().to_string())
            .mx(px(TITLE_INSET))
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
