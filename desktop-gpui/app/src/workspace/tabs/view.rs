mod card;
mod running;

use super::*;
use crate::{ui::HoverTipExt, workspace::drag::Item};

struct Tab {
    key: TabKey,
    title: String,
    origin: String,
    status: &'static str,
    detail: String,
    leaf_count: usize,
    glyph: &'static str,
    icon_color: Option<u32>,
    disconnected: bool,
    locked: bool,
    closable: bool,
    unread: bool,
    running: bool,
}

impl Environment {
    pub(crate) fn has_running_task(
        &self,
        nodes: &[&qterm_core::domain::workspace::LayoutNode],
    ) -> bool {
        !self.locked
            && nodes.iter().any(|node| {
                self.panes
                    .get(model::key(node))
                    .is_some_and(|p| p.session.is_some() && p.task_running)
            })
    }
}

impl Workbench {
    fn tab_list(&self) -> Vec<Tab> {
        self.tab_rows()
            .into_iter()
            .map(|row| {
                let key = row.key();
                let (env, w) = match row {
                    TabRow::Live(env, w) => (env, w),
                    TabRow::Cached(group, w, access) => {
                        let (glyph, status) = match access {
                            Some(state) => origin_status(Some(state), true),
                            None => ("disconnect", "已断开"),
                        };
                        return Tab {
                            key,
                            title: w.name.clone(),
                            origin: self
                                .server_names
                                .get(&group.origin)
                                .unwrap_or(&group.origin)
                                .clone(),
                            status,
                            detail: String::new(),
                            leaf_count: 0,
                            glyph,
                            icon_color: self.server_icon_color(&group.origin),
                            disconnected: access.is_none(),
                            locked: true,
                            closable: false,
                            unread: false,
                            running: false,
                        };
                    }
                };
                let (glyph, status) =
                    origin_status(env.remote.as_ref().map(|r| r.access), env.locked);
                let origin_key = env.title();
                let icon_color = self.server_icon_color(&origin_key);
                let origin = self.env_display_name(env);
                let side = self.tab_ui.is_sidebar();
                let nodes = model::all(&w.layout);
                Tab {
                    key,
                    title: w.name.clone(),
                    origin,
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
                    disconnected: false,
                    locked: env.locked,
                    closable: !env.locked && env.doc.workspaces.len() > 1,
                    running: env.has_running_task(&nodes),
                    unread: nodes
                        .iter()
                        .any(|node| env.panes.get(model::key(node)).is_some_and(|p| p.unread)),
                }
            })
            .collect()
    }

    pub(super) fn sync_tabs(&mut self, keys: Vec<TabKey>, extent: f32) -> (bool, bool) {
        let active = self.current_tab_index(&keys).unwrap_or(0);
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
            if side && tab.unread && !tab.locked && i != active {
                strip = strip.child(running::unread_rail(
                    card.start,
                    card.extent,
                    cx.reduce_motion(),
                    t,
                ));
            }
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
}
