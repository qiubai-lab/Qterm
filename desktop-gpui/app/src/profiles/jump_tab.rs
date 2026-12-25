//! Tauri-faithful Jump-host route tab: JumpRouteFlow preview, per-hop trigger rows,
//! trash remove button, and dashed "+ 添加跃点" button.
use super::manager::ConnectionEditor;
use crate::{
    theme::{Theme, mono},
    ui::icon,
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_core::domain::profile::MAX_JUMP_PROFILES;

impl Workbench {
    pub(super) fn connection_jump_tab(&self, ed: &ConnectionEditor, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let target_name = {
            let n = ed.fields[0].value().trim();
            if n.is_empty() { "当前服务器" } else { n }
        };
        let target_endpoint = {
            let host = ed.fields[1].value().trim();
            let user = ed.fields[3].value().trim();
            let port = ed.fields[2].value().trim();
            if host.is_empty() {
                "未填写目标".to_owned()
            } else {
                format!(
                    "{}@{host}:{}",
                    if user.is_empty() { "user" } else { user },
                    if port.is_empty() { "22" } else { port }
                )
            }
        };

        let mut track = div().flex().items_center().min_w_0().child(flow_node(
            "computer",
            "本机",
            "当前设备",
            t,
        ));

        let mut hop_num = 0usize;
        for hop_id in ed.jump_rows.iter().flatten() {
            if let Some(p) = ed.directory.profiles.iter().find(|p| p.id() == hop_id) {
                hop_num += 1;
                track = track.child(flow_connector(t)).child(flow_node(
                    "server",
                    &format!("跃点 {hop_num}"),
                    p.name(),
                    t,
                ));
            }
        }
        track = track.child(flow_connector(t)).child(flow_node(
            "server",
            target_name,
            &target_endpoint,
            t,
        ));

        let flow_card = div()
            .p(px(10.))
            .rounded(px(8.))
            .bg(rgb(t.panel_bg()))
            .border_1()
            .border_color(rgb(t.border))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .line_height(px(14.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.text_strong))
                                    .child("连接路径预览"),
                            )
                            .child(
                                div()
                                    .text_size(px(9.))
                                    .line_height(px(12.))
                                    .text_color(rgb(t.dim))
                                    .truncate()
                                    .child("跃点按从本机到目标服务器的顺序执行，并使用各自保存的认证方式。"),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(9.))
                            .line_height(px(12.))
                            .text_color(rgb(t.dim))
                            .child(format!("最多 {MAX_JUMP_PROFILES} 个跃点")),
                    ),
            )
            .child(track);

        let mut rows = div().flex().flex_col().gap(px(8.));
        let row_count = ed.jump_rows.len();
        for (index, slot) in ed.jump_rows.iter().enumerate() {
            let profile = slot
                .as_ref()
                .and_then(|id| ed.directory.profiles.iter().find(|p| p.id() == id));
            let title = profile.map_or("直接连接", |p| p.name()).to_owned();
            let sub = profile.map_or_else(
                || "不经过其他 SSH 节点".to_owned(),
                |p| format!("{}@{}:{}", p.username(), p.host(), p.port()),
            );
            let has_remove = slot.is_some() || row_count > 1;
            rows = rows.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.muted))
                            .child(format!("跃点 {}", index + 1)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .child(
                                div()
                                    .id(("jump-row-trigger", index))
                                    .role(Role::Button)
                                    .aria_label(format!("选择跃点 {}", index + 1))
                                    .flex_1()
                                    .min_w_0()
                                    .min_h(px(38.))
                                    .px(px(9.))
                                    .py(px(5.))
                                    .rounded(px(6.))
                                    .cursor_pointer()
                                    .bg(rgb(t.surface))
                                    .border_1()
                                    .border_color(rgb(t.border))
                                    .hover(move |s| s.bg(rgb(t.hover)))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(9.))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(1.5))
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .line_height(px(14.))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(t.text))
                                                    .truncate()
                                                    .child(title),
                                            )
                                            .child(
                                                div()
                                                    .font_family(mono())
                                                    .text_size(px(9.))
                                                    .line_height(px(12.))
                                                    .text_color(rgb(t.dim))
                                                    .truncate()
                                                    .child(sub),
                                            ),
                                    )
                                    .child(icon("computer", 14., t.accent))
                                    .on_click(cx.listener(move |v, e: &ClickEvent, _, cx| {
                                        v.last_pointer =
                                            point(e.position().x, e.position().y + px(6.));
                                        v.pick_inline_jump(index, cx)
                                    })),
                            )
                            .when(has_remove, |bar| {
                                bar.child(
                                    div()
                                        .id(("jump-row-remove", index))
                                        .role(Role::Button)
                                        .aria_label(format!("删除跃点 {}", index + 1))
                                        .size(px(38.))
                                        .rounded(px(6.))
                                        .cursor_pointer()
                                        .bg(rgb(t.danger_bg))
                                        .border_1()
                                        .border_color(rgb(t.danger))
                                        .hover(move |s| s.bg(rgb(t.danger)))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .flex_shrink_0()
                                        .child(icon("trash", 13., t.danger))
                                        .on_click(cx.listener(move |v, _, _, cx| {
                                            if let Some(editor) = v
                                                .dialogs
                                                .last_mut()
                                                .and_then(|d| d.connection_editor.as_mut())
                                            {
                                                editor.remove_jump_row(index);
                                            }
                                            cx.notify();
                                        })),
                                )
                            }),
                    ),
            );
        }

        let can_add = ed.jump_rows.len() < MAX_JUMP_PROFILES
            && ed.jump_rows.last().is_some_and(Option::is_some);
        let add_button = div()
            .id("jump-row-add")
            .role(Role::Button)
            .aria_label("添加跃点")
            .h(px(31.))
            .px(px(9.))
            .rounded(px(6.))
            .border_1()
            .border_dashed()
            .border_color(rgb(if can_add { t.border } else { t.subtle }))
            .flex()
            .items_center()
            .justify_center()
            .gap(px(5.))
            .text_size(px(10.))
            .text_color(rgb(if can_add { t.muted } else { t.text_disabled }))
            .when(!can_add, |d| d.opacity(0.45))
            .when(can_add, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(rgb(t.hover)).text_color(rgb(t.text_strong)))
                    .on_click(cx.listener(|v, _, _, cx| {
                        if let Some(editor) = v
                            .dialogs
                            .last_mut()
                            .and_then(|d| d.connection_editor.as_mut())
                        {
                            editor.add_jump_row();
                        }
                        cx.notify();
                    }))
            })
            .child(icon(
                "plus",
                12.,
                if can_add { t.muted } else { t.text_disabled },
            ))
            .child("添加跃点");

        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(flow_card)
            .child(rows)
            .child(add_button)
    }
}

fn flow_node(glyph: &'static str, label: &str, value: &str, t: Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(5.))
        .max_w(px(112.))
        .flex_shrink_0()
        .child(
            div()
                .size(px(25.))
                .rounded(px(6.))
                .bg(rgb(t.accent_bg))
                .border_1()
                .border_color(rgb(t.group_heading_border()))
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .child(icon(glyph, 13., t.accent)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(1.))
                .min_w_0()
                .child(
                    div()
                        .text_size(px(9.))
                        .line_height(px(10.))
                        .text_color(rgb(t.dim))
                        .truncate()
                        .child(label.to_owned()),
                )
                .child(
                    div()
                        .font_family(mono())
                        .text_size(px(9.))
                        .line_height(px(11.))
                        .text_color(rgb(t.muted))
                        .truncate()
                        .child(value.to_owned()),
                ),
        )
}

fn flow_connector(t: Theme) -> Div {
    div()
        .flex_1()
        .min_w(px(14.))
        .h(px(1.))
        .mx(px(4.))
        .bg(rgb(t.group_heading_border()))
}
