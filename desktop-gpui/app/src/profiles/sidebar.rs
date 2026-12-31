//! Connection Manager sidebar (236px): fixed two-button toolbar,
//! architectural collapsible groups with smooth accordion animation,
//! gliding active/hover capsules, global overlay scrollbar, drag-and-drop & context menus.
use super::manager::{ConnectionEditor, ProfileDrag, UNGROUPED_KEY, auth_short_label};
use crate::{
    design::{Type, Typography, motion, opacity, radius, size, space},
    theme::{mono, tabular_figures},
    ui::{HoverTipExt, ScrollMetrics, icon, overlay_scrollbar},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use std::time::Duration;

const GROUP_EXPAND_SPRING: SpringConfig = SpringConfig::new(520.0, 42.0, 1.0);
const CONN_HOVER_GLIDE_SPRING: SpringConfig = SpringConfig::new(720.0, 50.0, 1.0);
const CONN_HOVER_FADE_SPRING: SpringConfig = SpringConfig::new(1100.0, 66.0, 1.0);
const RAIL_INSET: f32 = 12.;

impl Workbench {
    pub(super) fn reveal_conn_scroll(&mut self, is_sidebar: bool, cx: &mut Context<Self>) {
        let Some((instance, seq)) = self
            .dialogs
            .last_mut()
            .and_then(|d| d.connection_editor.as_mut())
            .map(|ed| {
                let seq = if is_sidebar {
                    ed.sidebar_scroll_reveal.trigger()
                } else {
                    ed.detail_scroll_reveal.trigger()
                };
                (ed.instance, seq)
            })
        else {
            return;
        };
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(900))
                .await;
            let _ = this.update(cx, |v, cx| {
                if let Some(ed) = v
                    .dialogs
                    .last_mut()
                    .and_then(|d| d.connection_editor.as_mut())
                    .filter(|ed| ed.instance == instance)
                {
                    let reveal = if is_sidebar {
                        &mut ed.sidebar_scroll_reveal
                    } else {
                        &mut ed.detail_scroll_reveal
                    };
                    if reveal.seq == seq && reveal.visible {
                        reveal.visible = false;
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub(super) fn connection_sidebar(&self, ed: &ConnectionEditor, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let reduced = cx.reduce_motion();
        let toolbar = div()
            .flex()
            .flex_shrink_0()
            .gap(px(space::SM))
            .px(px(space::MD + 2.))
            .py(px(space::MD + 2.))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .id("conn-new-profile")
                    .role(Role::Button)
                    .flex_1()
                    .h(px(size::CONTROL_MD))
                    .px(px(space::SM))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(space::XS))
                    .bg(rgb(t.surface))
                    .border_1()
                    .border_color(rgb(t.subtle))
                    .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
                    .text_color(rgb(t.text))
                    .hover(move |s| {
                        s.bg(t.sidebar_hover_pill_bg())
                            .border_color(t.sidebar_hover_pill_border())
                    })
                    .child(icon("plus", 11., t.muted))
                    .child("新建连接")
                    .on_click(cx.listener(|v, _, _, cx| v.new_inline_profile(None, cx))),
            )
            .child(
                div()
                    .id("conn-new-group")
                    .role(Role::Button)
                    .flex_1()
                    .h(px(size::CONTROL_MD))
                    .px(px(space::SM))
                    .rounded(px(radius::MD))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(space::XS))
                    .bg(rgb(t.surface))
                    .border_1()
                    .border_color(rgb(t.subtle))
                    .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
                    .text_color(rgb(t.text))
                    .hover(move |s| {
                        s.bg(t.sidebar_hover_pill_bg())
                            .border_color(t.sidebar_hover_pill_border())
                    })
                    .child(icon("plus", 11., t.muted))
                    .child("新建分组")
                    .on_click(cx.listener(|v, _, _, cx| v.group_form(None, cx))),
            );

        let show_filter = ed.active_field == Some(4) || !ed.filter.value().is_empty();
        let list = div()
            .id("conn-sidebar-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&ed.sidebar_scroll)
            .on_scroll(cx.listener(|v, _, _, cx| v.reveal_conn_scroll(true, cx)))
            .flex()
            .flex_col()
            .px(px(space::MD))
            .pt(px(space::SM))
            .pb(px(space::LG));

        let mut sections: Vec<(String, String, Option<usize>)> =
            vec![(UNGROUPED_KEY.to_owned(), "未分组".to_owned(), None)];
        for (gi, g) in ed.directory.groups.iter().enumerate() {
            sections.push((g.id.clone(), g.name.clone(), Some(gi)));
        }

        let query = ed.filter.value().trim().to_lowercase();
        let mut found = false;
        let mut groups = Vec::new();
        let mut top = 0.;
        let mut selected_top = None;
        let mut hovered_top = None;

        for (si, (group_key, group_name, group_idx)) in sections.into_iter().enumerate() {
            let members: Vec<_> = ed
                .directory
                .profiles
                .iter()
                .filter(|p| query.is_empty() || crate::picker::index_key(p).contains(&query))
                .filter(|p| match group_idx {
                    None => p.group_id().is_none(),
                    Some(_) => p.group_id().is_some_and(|id| id.as_str() == group_key),
                })
                .collect();
            if !query.is_empty() && members.is_empty() {
                continue;
            }
            found |= !members.is_empty();
            let collapsed = query.is_empty() && ed.collapsed.contains(&group_key);
            let contains_selected = members
                .iter()
                .any(|p| ed.editing_id.as_deref() == Some(p.id().as_str()));
            let toggle_key = group_key.clone();
            let group_id = group_idx.map(|_| group_key.clone());
            let drop_target_group = group_id.clone();
            let count = members.len();
            let group_for_menu = group_idx.map(|gi| ed.directory.groups[gi].clone());
            let add_hint = format!("在「{group_name}」中新建连接");
            let add = div()
                .id(("conn-grp-add", si))
                .group("conn-grp-add")
                .role(Role::Button)
                .aria_label(add_hint.clone())
                .hover_tip(add_hint, t)
                .size(px(size::CONTROL_XS))
                .rounded(px(radius::SM))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .active(|s| s.opacity(opacity::PRESSED))
                .child(
                    svg()
                        .path("plus.svg")
                        .size(px(size::ICON_SM))
                        .text_color(rgb(t.dim))
                        .group_hover("conn-grp-add", move |s| s.text_color(rgb(t.text_strong))),
                )
                .on_click(cx.listener(move |v, _, _, cx| {
                    cx.stop_propagation();
                    v.new_inline_profile(group_id.clone(), cx);
                }));

            let heading_ink = if !collapsed || contains_selected {
                t.text_strong
            } else {
                t.muted
            };
            let heading = div()
                .id(("conn-grp", si))
                .h(px(size::CONNECTION_GROUP))
                .flex_shrink_0()
                .pl(px(space::SM))
                .pr(px(space::XXS))
                .rounded(px(radius::MD))
                .cursor_pointer()
                .flex()
                .items_center()
                .gap(px(space::SM))
                .border_1()
                .border_color(transparent_black())
                .hover(move |s| s.bg(t.sidebar_hover_pill_bg()))
                .drag_over::<ProfileDrag>(move |s, _, _, _| {
                    s.bg(t.segmented_thumb_bg())
                        .border_color(t.segmented_thumb_border())
                })
                .on_drop(cx.listener(move |v, drag: &ProfileDrag, _, cx| {
                    v.move_inline_profile_to_group(drag.id.clone(), drop_target_group.clone(), cx);
                }))
                .child(icon(
                    if collapsed { "forward" } else { "chevronDown" },
                    11.,
                    if collapsed { t.dim } else { t.muted },
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
                        .text_color(rgb(heading_ink))
                        .child(group_name),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .px(px(space::XS))
                        .font_family(mono())
                        .font_features(tabular_figures())
                        .typo(Type::MICRO)
                        .text_color(rgb(t.dim))
                        .child(count.to_string()),
                )
                .child(add)
                .on_click(cx.listener(move |v, _, _, cx| {
                    if let Some(editor) = v
                        .dialogs
                        .last_mut()
                        .and_then(|d| d.connection_editor.as_mut())
                    {
                        editor.toggle_group(&toggle_key);
                        cx.notify();
                    }
                }))
                .when_some(group_for_menu, |row, g| {
                    row.on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                            v.last_pointer = e.position;
                            v.show_group_context_menu(g.clone(), cx);
                            cx.stop_propagation();
                        }),
                    )
                });

            top += size::CONNECTION_GROUP;

            let full_height = if members.is_empty() {
                space::XXS + size::CONNECTION_EMPTY
            } else {
                members.len() as f32 * (size::CONNECTION_ROW + space::XXS)
            };

            let mut body_items = div()
                .relative()
                .flex()
                .flex_col()
                .pl(px(RAIL_INSET))
                .pt(px(space::XXS))
                .gap(px(space::XXS))
                .child(
                    div()
                        .absolute()
                        .left(px(5.))
                        .top(px(space::XXS))
                        .bottom(px(space::XS))
                        .w(px(1.))
                        .bg(t.sidebar_rail_line()),
                );

            if members.is_empty() {
                if !collapsed {
                    top += full_height;
                }
                body_items = body_items.child(
                    div()
                        .h(px(size::CONNECTION_EMPTY))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .px(px(space::MD))
                        .typo(Type::MICRO)
                        .text_color(rgb(t.text_disabled))
                        .child("暂无连接"),
                );
            } else {
                for p in members {
                    let pid = p.id().as_str().to_owned();
                    let selected = ed.editing_id.as_deref() == Some(pid.as_str());
                    let is_hover_anchor = ed.hover_anchor_id.as_deref() == Some(pid.as_str());
                    if !collapsed {
                        top += space::XXS;
                        if selected {
                            selected_top = Some(top);
                        }
                        if is_hover_anchor {
                            hovered_top = Some(top);
                        }
                        top += size::CONNECTION_ROW;
                    }
                    let endpoint = format!("{}@{}:{}", p.username(), p.host(), p.port());
                    let auth_tag = auth_short_label(p.auth_preference());
                    let drag_payload = ProfileDrag {
                        id: pid.clone(),
                        name: p.name().to_owned(),
                        endpoint: endpoint.clone(),
                        theme: t,
                    };
                    let load_id = pid.clone();
                    let hover_id = pid.clone();
                    let ctx_profile = p.clone();
                    body_items = body_items.child(
                        div()
                            .id(SharedString::from(format!("conn-item-{pid}")))
                            .role(Role::Tab)
                            .aria_selected(selected)
                            .relative()
                            .overflow_hidden()
                            .h(px(size::CONNECTION_ROW))
                            .flex_shrink_0()
                            .pl(px(space::MD + 2.))
                            .pr(px(space::MD))
                            .rounded(px(radius::MD))
                            .flex()
                            .items_center()
                            .gap(px(space::SM))
                            .border_1()
                            .border_color(transparent_black())
                            .when(!collapsed, |row| {
                                row.cursor_pointer()
                                    .on_drag(drag_payload, |item, _, _, cx| {
                                        cx.new(|_| item.clone())
                                    })
                                    .on_hover(cx.listener(move |v, entering: &bool, _, cx| {
                                        if let Some(editor) = v
                                            .dialogs
                                            .last_mut()
                                            .and_then(|d| d.connection_editor.as_mut())
                                            && editor.set_hovered(&hover_id, *entering)
                                        {
                                            cx.notify();
                                        }
                                    }))
                                    .on_mouse_down(
                                        MouseButton::Right,
                                        cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                                            v.last_pointer = e.position;
                                            v.show_profile_context_menu(ctx_profile.clone(), cx);
                                            cx.stop_propagation();
                                        }),
                                    )
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        if let Some(d) = v.dialogs.last_mut()
                                            && let Some(editor) = d.connection_editor.as_mut()
                                            && let Some(profile) = editor
                                                .directory
                                                .profiles
                                                .iter()
                                                .find(|it| it.id().as_str() == load_id)
                                                .cloned()
                                        {
                                            editor.load_profile(&profile);
                                            d.error = None;
                                        }
                                        v.marked.abandon();
                                        cx.notify();
                                    }))
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(1.))
                                    .child(
                                        div()
                                            .typo(Type::CAPTION.weight(FontWeight::MEDIUM))
                                            .text_color(rgb(if selected {
                                                t.text_strong
                                            } else {
                                                t.text
                                            }))
                                            .truncate()
                                            .child(p.name().to_owned()),
                                    )
                                    .child(
                                        div()
                                            .font_family(mono())
                                            .font_features(tabular_figures())
                                            .typo(Type::MICRO)
                                            .text_color(rgb(if selected { t.muted } else { t.dim }))
                                            .truncate()
                                            .child(endpoint),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .typo(Type::MICRO)
                                    .text_color(rgb(t.dim))
                                    .child(auth_tag),
                            ),
                    );
                }
            }

            let accordion = if reduced {
                if collapsed {
                    div().h_0().overflow_hidden().into_any_element()
                } else {
                    body_items.into_any_element()
                }
            } else {
                div()
                    .overflow_hidden()
                    .child(body_items)
                    .with_spring(
                        SharedString::from(format!("conn-grp-body-{group_key}")),
                        SpringAnimation::new(GROUP_EXPAND_SPRING)
                            .to(if collapsed { 0.0_f32 } else { 1.0_f32 })
                            .with_epsilon(0.005),
                        move |el, p| {
                            let p = p.clamp(0., 1.);
                            el.h(px(full_height * p)).opacity(p)
                        },
                    )
                    .into_any_element()
            };

            let section = div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .child(heading)
                .child(accordion);
            groups.push(section);
            top += size::CONNECTION_GROUP_GAP;
        }

        let hover_visible = ed.hovered_id.is_some()
            && ed.hovered_id.as_deref() != ed.editing_id.as_deref()
            && hovered_top.is_some();

        let hover_pill = hovered_top.map(|target| {
            let plate = div()
                .size_full()
                .rounded(px(radius::MD))
                .bg(t.sidebar_hover_pill_bg())
                .border_1()
                .border_color(t.sidebar_hover_pill_border());
            if reduced {
                div()
                    .absolute()
                    .left(px(RAIL_INSET))
                    .right_0()
                    .top(px(target))
                    .h(px(size::CONNECTION_ROW))
                    .opacity(if hover_visible { 1. } else { 0. })
                    .child(plate)
                    .into_any_element()
            } else {
                let inner = plate.with_spring(
                    "conn-hover-fade",
                    SpringAnimation::new(CONN_HOVER_FADE_SPRING)
                        .to(hover_visible)
                        .with_epsilon(0.01),
                    |el, op| el.opacity(op.interpolate_clamped(0., 1.)),
                );
                div()
                    .absolute()
                    .left(px(RAIL_INSET))
                    .right_0()
                    .h(px(size::CONNECTION_ROW))
                    .child(inner)
                    .with_spring(
                        SharedString::from(format!("conn-hover-glide-{}", ed.hover_entry_epoch)),
                        SpringAnimation::new(CONN_HOVER_GLIDE_SPRING)
                            .to(target)
                            .with_epsilon(0.25),
                        |el, y| el.top(px(y)),
                    )
                    .into_any_element()
            }
        });

        let active_pill = selected_top.map(|target| {
            let pill = div()
                .absolute()
                .left(px(RAIL_INSET))
                .right_0()
                .h(px(size::CONNECTION_ROW))
                .rounded(px(radius::MD))
                .bg(t.sidebar_active_pill_bg())
                .border_1()
                .border_color(t.sidebar_active_pill_border())
                .shadow(t.sidebar_active_row_shadow())
                .child(
                    div()
                        .absolute()
                        .left(px(2.))
                        .top(px(8.))
                        .bottom(px(8.))
                        .w(px(2.))
                        .rounded_full()
                        .bg(rgb(t.selection_marker)),
                );
            if reduced {
                pill.top(px(target)).into_any_element()
            } else {
                pill.with_spring(
                    "conn-selection",
                    SpringAnimation::new(motion::SPRING_CONTROL)
                        .to(target)
                        .with_epsilon(0.35),
                    |row, y| row.top(px(y)),
                )
                .into_any_element()
            }
        });

        let rows = div()
            .relative()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(size::CONNECTION_GROUP_GAP))
            .children(hover_pill)
            .children(active_pill)
            .children(groups);

        let list_wrap = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .child(list.child(rows).when(!found && !query.is_empty(), |d| {
                d.child(
                    div()
                        .p(px(space::MD))
                        .typo(Type::CAPTION)
                        .text_color(rgb(t.dim))
                        .child("没有匹配的连接"),
                )
            }))
            .child(overlay_scrollbar(
                "conn-sidebar-scrollbar",
                ScrollMetrics::Handle(ed.sidebar_scroll.clone()),
                ed.sidebar_scroll_reveal,
                t,
            ));

        div()
            .w(px(236.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .min_h_0()
            .bg(rgb(t.panel_bg()))
            .border_r_1()
            .border_color(rgb(t.subtle))
            .child(toolbar)
            .when(show_filter, |col| {
                col.child(
                    div()
                        .px(px(space::MD))
                        .pt(px(space::SM))
                        .flex_shrink_0()
                        .child(self.render_dialog_field(
                            4,
                            &ed.filter,
                            ed.active_field == Some(4),
                            true,
                            false,
                            cx,
                        )),
                )
            })
            .child(list_wrap)
    }
}
