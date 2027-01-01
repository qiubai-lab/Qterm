//! A single workspace tab, shared by the top bar and sidebar.
use super::{deck::Card, running, *};
use crate::theme::{CYBER_RED, Theme};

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

impl Workbench {
    pub(super) fn tab_card(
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
        let reduced = cx.reduce_motion();
        let star_seed = running::seed_for_tab(&(&key.env, &key.id));
        let activity = if tab.running {
            " · 任务运行中"
        } else {
            ""
        };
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
                "{} · {}{activity}{}",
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
            .when(!tab.locked, |d| {
                let corner_radius = if side { radius::LG } else { radius::MD };
                d.child(running::starfield(&id, star_seed, tab.running, reduced, t))
                    .child(running::unread_wash(
                        &id,
                        tab.unread,
                        corner_radius,
                        reduced,
                        t,
                    ))
            })
            .when(!side, |d| {
                let slot = div().absolute().left(px(space::MD));
                d.child(if tab.running {
                    slot.child(running::pixel_icon(size::ICON_XS, reduced, t))
                } else {
                    slot.child(icon(
                        tab.glyph,
                        13.,
                        tab_icon_color(t, tab.glyph, tab.icon_color, tab.unread, current),
                    ))
                })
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
        let tooltip = format!("{} · {} · {}{activity}", tab.title, tab.origin, tab.status);
        let inactive_text = if side { t.text } else { t.muted };
        let strong_text = t.text_strong;
        let title_label = div()
            .min_w_0()
            .truncate()
            .when(side, |d| d.typo(Type::BODY_STRONG))
            .child(if !side && tab.disconnected {
                format!("{} · 已断开", tab.title)
            } else {
                tab.title.clone()
            })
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
                .pr(px(space::SM))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(space::XS))
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .flex_1()
                                .min_w_0()
                                .when(!tab.locked, |d| {
                                    d.child(running::unread_title_icon(&id, tab.unread, reduced, t))
                                })
                                .child(title_label),
                        )
                        .when(!tab.locked, |d| {
                            d.child(running::unread_title_pill(
                                &id, tab.unread, can_close, reduced, t,
                            ))
                        }),
                )
                .child(
                    div()
                        .pr(px(SIDEBAR_TITLE_END - space::SM))
                        .min_w_0()
                        .child(if tab.locked {
                            div()
                                .flex()
                                .items_center()
                                .h(px(Type::CAPTION.line))
                                .typo(Type::CAPTION)
                                .font_features(tabular_figures())
                                .text_color(rgb(if current { t.muted } else { t.dim }))
                                .child(div().min_w_0().truncate().child(tab.status.to_owned()))
                                .into_any_element()
                        } else {
                            running::subtitle(&id, tab.running, current, reduced, tab.detail, t)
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
                    && (tab.disconnected
                        || tab.running
                        || !card.expanded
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
        if tab.disconnected {
            target = target.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                    v.last_pointer = e.position;
                    v.disconnected_tab_menu(menu.env, cx);
                    cx.stop_propagation();
                }),
            );
        } else if !tab.locked {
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
        if !side
            && tab.unread
            && (tab.running || tab.icon_color.is_some() || (!current && !can_close))
        {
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
