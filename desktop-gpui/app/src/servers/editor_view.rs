//! Tauri-faithful ServerManager right-hand form pane: connection config, runtime info,
//! transport security note, and footer action bar.
use super::manager::ServerManager;
use crate::{
    dialogs::{Dialog, Field},
    ui::{ButtonTone, action_button, icon},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use std::time::Duration;

impl Workbench {
    pub(super) fn server_manager_editor(
        &self,
        d: &Dialog,
        mgr: &ServerManager,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let selected = mgr.selected_entry();
        let connected = selected.is_some_and(|e| self.server_origin_connected(&e.origin));
        let is_active = selected.is_some_and(|e| self.server_origin_is_active(&e.origin));
        let insecure = mgr.is_insecure_http();

        let heading =
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .mb(px(14.))
                .child(
                    div()
                        .size(px(34.))
                        .flex_shrink_0()
                        .rounded(px(8.))
                        .bg(rgb(t.accent_bg))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(
                            if selected.is_some() { "server" } else { "plus" },
                            17.,
                            t.accent,
                        )),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(t.text_strong))
                                .truncate()
                                .child(
                                    selected
                                        .map_or_else(|| "新服务器".to_owned(), |e| e.name.clone()),
                                ),
                        )
                        .child(div().text_size(px(10.)).text_color(rgb(t.muted)).child(
                            if connected {
                                "正在使用此运行环境"
                            } else {
                                "配置地址，连接后登录"
                            },
                        )),
                )
                .when(connected, |row| {
                    row.child(
                        div()
                            .px(px(7.))
                            .py(px(2.))
                            .rounded_full()
                            .bg(rgb(t.accent_bg))
                            .border_1()
                            .border_color(rgb(t.group_heading_border()))
                            .text_size(px(9.))
                            .text_color(rgb(t.accent))
                            .child("已连接"),
                    )
                });

        let inline_input =
            |idx: usize, field: &Field, placeholder: &'static str, disabled: bool| {
                let active = !disabled && mgr.active_field == idx;
                let range = field.range();
                let mut content = div()
                    .flex()
                    .items_center()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap();
                if active {
                    let entity = cx.weak_entity();
                    content = content
                        .child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .flex()
                                .justify_end()
                                .child(field.visible(0..range.start)),
                        )
                        .when(!range.is_empty(), |d| {
                            d.child(
                                div()
                                    .bg(rgb(t.selection))
                                    .child(field.visible(range.clone())),
                            )
                        })
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_color(rgb(t.accent))
                                .child(self.marked.to_string()),
                        )
                        .child(
                            canvas(
                                move |bounds, _, cx| {
                                    let _ = entity.update(cx, |v, _| v.caret = Some(bounds));
                                },
                                move |bounds, _, w, _| w.paint_quad(fill(bounds, rgb(t.accent))),
                            )
                            .w(px(1.))
                            .h(px(14.))
                            .flex_shrink_0(),
                        )
                        .child(field.visible(range.end..field.text.len()));
                } else if field.value().is_empty() {
                    content = content.child(div().text_color(rgb(t.dim)).child(placeholder));
                } else {
                    content = content.child(field.visible(0..field.text.len()));
                }

                div()
                    .id(("srv-field", idx))
                    .role(Role::TextInput)
                    .aria_label(field.label.clone())
                    .when(a11y, |d| d.aria_value(field.value().to_owned()))
                    .flex_1()
                    .min_w_0()
                    .h(px(crate::design::size::CONTROL_MD))
                    .px(px(crate::design::space::MD))
                    .rounded(px(crate::design::radius::MD))
                    .bg(rgb(t.control_bg()))
                    .border_1()
                    .border_color(rgb(if active { t.focus } else { t.border }))
                    .when(active && !disabled, |d| d.shadow(t.input_focus_shadow()))
                    .flex()
                    .items_center()
                    .text_size(px(11.))
                    .text_color(rgb(if disabled { t.text_disabled } else { t.text }))
                    .when(disabled, |d| d.opacity(0.6))
                    .when(!disabled, |d| {
                        d.cursor_text().on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |v, _, _, cx| {
                                if let Some(m) =
                                    v.dialogs.last_mut().and_then(|d| d.server_manager.as_mut())
                                {
                                    m.active_field = idx;
                                }
                                v.marked.abandon();
                                cx.notify();
                            }),
                        )
                    })
                    .child(content)
            };

        let config_card = div()
            .rounded(px(7.))
            .bg(rgb(t.panel_bg()))
            .border_1()
            .border_color(rgb(t.border))
            .flex()
            .flex_col()
            .child(
                div()
                    .min_h(px(54.))
                    .px(px(11.))
                    .py(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .w(px(92.))
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(3.))
                                    .text_size(px(10.))
                                    .text_color(rgb(t.text))
                                    .child(div().text_color(rgb(t.danger)).child("∗"))
                                    .child("服务器地址"),
                            )
                            .child(
                                div()
                                    .text_size(px(9.))
                                    .text_color(rgb(t.dim))
                                    .child("HTTP / HTTPS"),
                            ),
                    )
                    .child(inline_input(
                        0,
                        &mgr.endpoint_field,
                        "https://qterm.example.com",
                        connected,
                    )),
            )
            .child(
                div()
                    .min_h(px(54.))
                    .px(px(11.))
                    .py(px(8.))
                    .border_t_1()
                    .border_color(rgb(t.border))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .w(px(92.))
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(rgb(t.text))
                                    .child("显示名称"),
                            )
                            .child(
                                div()
                                    .text_size(px(9.))
                                    .text_color(rgb(t.dim))
                                    .child("可选，便于识别"),
                            ),
                    )
                    .child(inline_input(1, &mgr.name_field, "例如：开发服务器", false)),
            );

        let info_card = div()
            .rounded(px(7.))
            .bg(rgb(t.panel_bg()))
            .border_1()
            .border_color(rgb(t.border))
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(11.))
                    .py(px(9.))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .child(icon("key", 14., t.muted))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(rgb(t.text))
                                    .child("连接后验证身份"),
                            )
                            .child(
                                div()
                                    .text_size(px(9.))
                                    .text_color(rgb(t.dim))
                                    .child("登录密码不会保存在服务器列表中"),
                            ),
                    ),
            )
            .child(
                div()
                    .px(px(11.))
                    .py(px(9.))
                    .border_t_1()
                    .border_color(rgb(t.border))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .child(icon("terminal", 14., t.muted))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(rgb(t.text))
                                    .child("任务在服务器执行"),
                            )
                            .child(
                                div()
                                    .text_size(px(9.))
                                    .text_color(rgb(t.dim))
                                    .child("终端、文件与网络转发使用远程环境"),
                            ),
                    ),
            );

        let transport_note = div()
            .flex()
            .items_center()
            .gap(px(5.))
            .text_size(px(9.))
            .text_color(rgb(if insecure { t.warning } else { t.muted }))
            .child(icon(
                if insecure { "alertCircle" } else { "lock" },
                12.,
                if insecure { t.warning } else { t.muted },
            ))
            .child(if insecure {
                "HTTP 未加密，仅用于可信网络"
            } else {
                "建议使用 HTTPS 加密连接"
            });

        let dir = mgr.stage_dir;
        let fields_stage = div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(12.))
            .px(px(16.))
            .pt(px(14.))
            .pb(px(10.))
            .child(heading)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(t.muted))
                            .child("连接配置"),
                    )
                    .child(config_card),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(t.muted))
                            .child("访问与运行"),
                    )
                    .child(info_card),
            )
            .child(transport_note)
            .with_animation(
                ("srv-stage", mgr.stage_seq as usize),
                Animation::new(Duration::from_millis(crate::design::motion::BASE))
                    .with_easing(crate::design::motion::ease_out_cubic),
                move |el, p| el.top(px(dir * 5.0 * (1.0 - p))).opacity(0.4 + 0.6 * p),
            );

        let (status_msg, status_err) = if let Some(err) = &d.error {
            (err.clone(), true)
        } else if let Some((text, err)) = &mgr.status {
            (text.clone(), *err)
        } else {
            (String::new(), false)
        };

        let mut footer_row = div().flex().items_center().gap(px(7.));
        if selected.is_some() {
            let del_disabled = mgr.busy || connected;
            footer_row = footer_row.child(
                action_button("srv-delete", "trash", "删除", ButtonTone::Danger, t, false)
                    .h(px(28.))
                    .px(px(10.))
                    .text_size(px(10.))
                    .when(del_disabled, |b| b.opacity(0.45))
                    .when(!del_disabled, |b| {
                        b.on_click(cx.listener(|v, _, _, cx| v.confirm_delete_server_entry(cx)))
                    }),
            );
        }
        footer_row = footer_row
            .child(div().flex_1())
            .child(
                action_button("srv-save", "save", "保存", ButtonTone::Default, t, false)
                    .h(px(28.))
                    .px(px(12.))
                    .text_size(px(10.))
                    .on_click(cx.listener(|v, _, _, cx| v.submit_server_manager(false, cx))),
            )
            .child(
                action_button(
                    "srv-connect",
                    "network",
                    if connected { "切换" } else { "连接" },
                    ButtonTone::Primary,
                    t,
                    false,
                )
                .h(px(28.))
                .px(px(13.))
                .text_size(px(10.))
                .when(is_active, |b| b.opacity(0.45))
                .when(!is_active, |b| {
                    b.on_click(cx.listener(|v, _, _, cx| v.submit_server_manager(true, cx)))
                }),
            );

        let footer = div()
            .flex()
            .flex_shrink_0()
            .flex_col()
            .gap(px(4.))
            .px(px(14.))
            .pt(px(6.))
            .pb(px(12.))
            .border_t_1()
            .border_color(rgb(t.border))
            .child(
                div()
                    .h(px(18.))
                    .flex()
                    .items_center()
                    .text_size(px(10.))
                    .text_color(rgb(if status_err { t.danger } else { t.accent }))
                    .truncate()
                    .child(status_msg),
            )
            .child(footer_row);

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(rgb(t.raised))
            .child(
                div()
                    .id("srv-editor-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&mgr.detail_scroll)
                    .child(fields_stage),
            )
            .child(footer)
    }
}
