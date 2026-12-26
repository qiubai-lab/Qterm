//! Connection Manager sidebar (210px): fixed two-button toolbar,
//! collapsible group headings, drag-and-drop & context menus.
use super::manager::{ConnectionEditor, ProfileDrag, UNGROUPED_KEY, auth_short_label};
use crate::{
    design::{motion, opacity, radius, size, space},
    theme::{mono, tabular_figures},
    ui::{HoverTipExt, icon},
    workbench::Workbench,
};
use gpui::{prelude::*, *};

impl Workbench {
    pub(super) fn connection_sidebar(&self, ed: &ConnectionEditor, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let toolbar = div()
            .flex()
            .flex_shrink_0()
            .gap(px(4.))
            .px(px(7.))
            .pt(px(9.))
            .pb(px(7.))
            .bg(t.block_header_background(false))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .id("conn-new-profile")
                    .role(Role::Button)
                    .flex_1()
                    .h(px(27.))
                    .px(px(6.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(4.))
                    .bg(rgb(t.raised))
                    .border_1()
                    .border_color(rgb(t.border))
                    .text_size(px(10.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(t.text))
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .child(icon("plus", 11., t.icon))
                    .child("新建连接")
                    .on_click(cx.listener(|v, _, _, cx| v.new_inline_profile(None, cx))),
            )
            .child(
                div()
                    .id("conn-new-group")
                    .role(Role::Button)
                    .flex_1()
                    .h(px(27.))
                    .px(px(6.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(4.))
                    .bg(rgb(t.raised))
                    .border_1()
                    .border_color(rgb(t.border))
                    .text_size(px(10.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(t.text))
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .child(icon("plus", 11., t.icon))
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
            .flex()
            .flex_col()
            .px(px(7.))
            .pt(px(6.))
            .pb(px(9.));

        let mut sections: Vec<(String, String, Option<usize>)> =
            vec![(UNGROUPED_KEY.to_owned(), "未分组".to_owned(), None)];
        for (gi, g) in ed.directory.groups.iter().enumerate() {
            sections.push((g.id.clone(), g.name.clone(), Some(gi)));
        }

        let query = ed.filter.value().trim().to_lowercase();
        let mut found = false;
        // Keep the indicator in scroll-content coordinates. A profile's directory
        // index doesn't account for headings, collapsed groups or search results.
        let mut groups = Vec::new();
        let mut top = 0.;
        let mut selected_top = None;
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
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .active(|s| s.opacity(opacity::PRESSED))
                .child(
                    svg()
                        .path("plus.svg")
                        .size(px(size::ICON_MD))
                        .text_color(rgb(t.accent))
                        .group_hover("conn-grp-add", move |s| s.text_color(rgb(t.text_strong))),
                )
                .on_click(cx.listener(move |v, _, _, cx| {
                    cx.stop_propagation();
                    v.new_inline_profile(group_id.clone(), cx);
                }));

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
                .bg(rgb(t.group_heading_bg()))
                .border_1()
                .border_color(rgb(t.group_heading_border()))
                .hover(move |s| s.bg(rgb(t.group_heading_hover_bg())))
                .drag_over::<ProfileDrag>(move |s, _, _, _| {
                    s.bg(rgb(t.accent_bg)).border_color(rgb(t.accent))
                })
                .on_drop(cx.listener(move |v, drag: &ProfileDrag, _, cx| {
                    v.move_inline_profile_to_group(drag.id.clone(), drop_target_group.clone(), cx);
                }))
                .child(icon(
                    if collapsed { "forward" } else { "chevronDown" },
                    11.,
                    t.accent,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(10.))
                        .line_height(px(13.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(t.accent))
                        .child(group_name),
                )
                .child(
                    div()
                        .min_w(px(18.))
                        .h(px(15.))
                        .flex_shrink_0()
                        .px(px(4.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgb(t.accent_bg))
                        .border_1()
                        .border_color(rgb(t.group_heading_border()))
                        .text_size(px(9.))
                        .font_features(tabular_figures())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(t.accent))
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

            let mut section = div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .gap(px(space::XXS))
                .child(heading);
            top += size::CONNECTION_GROUP;
            if !collapsed {
                if members.is_empty() {
                    top += space::XXS + size::CONNECTION_EMPTY;
                    section = section.child(
                        div()
                            .h(px(size::CONNECTION_EMPTY))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .px(px(16.))
                            .text_size(px(9.))
                            .text_color(rgb(t.text_disabled))
                            .child("暂无连接"),
                    );
                } else {
                    for p in members {
                        let pid = p.id().as_str().to_owned();
                        let selected = ed.editing_id.as_deref() == Some(pid.as_str());
                        top += space::XXS;
                        if selected {
                            selected_top = Some(top);
                        }
                        top += size::CONNECTION_ROW;
                        let endpoint = format!("{}@{}:{}", p.username(), p.host(), p.port());
                        let auth_tag = auth_short_label(p.auth_preference());
                        let drag_payload = ProfileDrag {
                            id: pid.clone(),
                            name: p.name().to_owned(),
                            endpoint: endpoint.clone(),
                            theme: t,
                        };
                        let load_id = pid.clone();
                        let ctx_profile = p.clone();
                        section = section.child(
                            div()
                                .id(SharedString::from(format!("conn-item-{pid}")))
                                .role(Role::Tab)
                                .aria_selected(selected)
                                .hover_tip(format!("{} · {}", p.name(), endpoint), t)
                                .relative()
                                .overflow_hidden()
                                .h(px(size::CONNECTION_ROW))
                                .flex_shrink_0()
                                .pl(px(9.))
                                .pr(px(7.))
                                .py(px(3.))
                                .rounded(px(radius::MD))
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .border_1()
                                .border_color(transparent_black())
                                .when(!selected, |d| d.hover(move |s| s.bg(rgb(t.hover))))
                                .on_drag(drag_payload, |item, _, _, cx| cx.new(|_| item.clone()))
                                .child(icon(
                                    "computer",
                                    13.,
                                    if selected { t.selection_marker } else { t.icon },
                                ))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .child(
                                            div()
                                                .text_size(px(10.))
                                                .line_height(px(12.))
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(rgb(if selected {
                                                    t.selection_marker
                                                } else {
                                                    t.muted
                                                }))
                                                .truncate()
                                                .child(p.name().to_owned()),
                                        )
                                        .child(
                                            div()
                                                .mt(px(1.))
                                                .flex()
                                                .items_center()
                                                .min_w_0()
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .font_family(mono())
                                                        .text_size(px(9.))
                                                        .line_height(px(10.))
                                                        .text_color(rgb(t.muted))
                                                        .truncate()
                                                        .child(endpoint),
                                                )
                                                .child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .ml(px(6.))
                                                        .pl(px(6.))
                                                        .border_l_1()
                                                        .border_color(rgb(t.border))
                                                        .text_size(px(9.))
                                                        .line_height(px(9.))
                                                        .text_color(rgb(t.dim))
                                                        .child(auth_tag),
                                                ),
                                        ),
                                )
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
                                })),
                        );
                    }
                }
            }
            groups.push(section);
            top += size::CONNECTION_GROUP_GAP;
        }
        let rows = div()
            .relative()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(size::CONNECTION_GROUP_GAP))
            .when_some(selected_top, |rows, target| {
                rows.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .h(px(size::CONNECTION_ROW))
                        .rounded(px(radius::MD))
                        .bg(t.active_row_bg())
                        .border_1()
                        .border_color(rgb(t.selection_border()))
                        .with_spring(
                            "conn-selection",
                            SpringAnimation::new(motion::SPRING_CONTROL)
                                .to(target)
                                .with_epsilon(0.35),
                            |row, y| row.top(px(y)),
                        ),
                )
            })
            .children(groups);

        div()
            .w(px(210.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .min_h_0()
            .bg(rgb(t.panel_bg()))
            .border_r_1()
            .border_color(rgb(t.border))
            .child(toolbar)
            .when(show_filter, |col| {
                col.child(div().px(px(7.)).pt(px(6.)).flex_shrink_0().child(
                    self.render_dialog_field(
                        4,
                        &ed.filter,
                        ed.active_field == Some(4),
                        true,
                        false,
                        cx,
                    ),
                ))
            })
            .child(list.child(rows).when(!found && !query.is_empty(), |d| {
                d.child(
                    div()
                        .p_2()
                        .text_size(px(10.))
                        .text_color(rgb(t.dim))
                        .child("没有匹配的连接"),
                )
            }))
    }
}
