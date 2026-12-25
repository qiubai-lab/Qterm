//! Tauri-faithful Connection Manager Basic & Authentication tab panels.
use super::manager::ConnectionEditor;
use crate::{
    ui::{ButtonTone, action_button, icon},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_core::domain::profile::AuthPreference as Auth;

impl Workbench {
    pub(super) fn connection_basic_tab(
        &self,
        ed: &ConnectionEditor,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let name_field = self.render_dialog_field(
            0,
            &ed.fields[0],
            ed.active_field == Some(0),
            a11y,
            false,
            cx,
        );
        let host_field = self.render_dialog_field(
            1,
            &ed.fields[1],
            ed.active_field == Some(1),
            a11y,
            false,
            cx,
        );
        let port_field = self.render_dialog_field(
            2,
            &ed.fields[2],
            ed.active_field == Some(2),
            a11y,
            false,
            cx,
        );
        let user_field = self.render_dialog_field(
            3,
            &ed.fields[3],
            ed.active_field == Some(3),
            a11y,
            false,
            cx,
        );

        let group_selector = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .text_size(px(10.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(t.muted))
                    .child("分组"),
            )
            .child(
                div()
                    .id("conn-group-select")
                    .role(Role::Button)
                    .h(px(crate::design::CONTROL_HEIGHT))
                    .px(px(9.))
                    .rounded(px(crate::design::CONTROL_RADIUS))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(rgb(t.control_bg()))
                    .border_1()
                    .border_color(rgb(t.border))
                    .text_size(px(11.))
                    .text_color(rgb(t.text))
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .child(ed.group_name().to_owned())
                    .child(icon("chevronDown", 12., t.muted))
                    .on_click(cx.listener(|v, e: &ClickEvent, _, cx| {
                        v.last_pointer = point(e.position().x, e.position().y + px(6.));
                        v.pick_inline_group(cx)
                    })),
            );

        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(name_field)
            .child(group_selector)
            .child(
                div()
                    .flex()
                    .gap(px(10.))
                    .child(div().flex_1().min_w_0().child(host_field))
                    .child(div().w(px(95.)).flex_shrink_0().child(port_field)),
            )
            .child(user_field)
    }

    pub(super) fn connection_auth_tab(&self, ed: &ConnectionEditor, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let unlocked = ed.vault_unlocked();

        let mode_select = div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .text_size(px(10.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(t.muted))
                    .child("认证方式"),
            )
            .child(
                div()
                    .id("conn-auth-select")
                    .role(Role::Button)
                    .aria_label("认证方式")
                    .h(px(crate::design::CONTROL_HEIGHT))
                    .px(px(9.))
                    .rounded(px(crate::design::CONTROL_RADIUS))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(rgb(t.control_bg()))
                    .border_1()
                    .border_color(rgb(t.border))
                    .text_size(px(11.))
                    .text_color(rgb(t.text))
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .child(ed.auth_select_label())
                    .child(icon("chevronDown", 12., t.muted))
                    .on_click(cx.listener(|v, e: &ClickEvent, _, cx| {
                        v.last_pointer = point(e.position().x, e.position().y + px(6.));
                        v.pick_inline_auth_mode(cx)
                    })),
            );

        let mut col = div().flex().flex_col().gap(px(11.)).child(mode_select);

        match ed.mode {
            Auth::Password | Auth::PrivateKey => {
                let kind_word = if ed.mode == Auth::Password {
                    "密码"
                } else {
                    "私钥"
                };
                col = col
                    .child(
                        div()
                            .px(px(11.))
                            .py(px(9.))
                            .rounded(px(7.))
                            .bg(rgb(t.panel_bg()))
                            .border_1()
                            .border_color(rgb(t.subtle))
                            .text_size(px(11.))
                            .line_height(px(16.))
                            .text_color(rgb(t.muted))
                            .child(format!(
                                "连接只保存凭证引用；实际{kind_word}由加密凭证库提供。应用每次启动后需要先解锁凭证库。"
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .gap(px(7.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(4.))
                                    .child(
                                        div()
                                            .text_size(px(10.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(t.muted))
                                            .child("引用凭证"),
                                    )
                                    .child(
                                        div()
                                            .id("conn-cred-select")
                                            .role(Role::Button)
                                            .aria_label("引用凭证")
                                            .h(px(crate::design::CONTROL_HEIGHT))
                                            .px(px(9.))
                                            .rounded(px(crate::design::CONTROL_RADIUS))
                                            .cursor_pointer()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap_2()
                                            .bg(rgb(t.control_bg()))
                                            .border_1()
                                            .border_color(rgb(t.border))
                                            .text_size(px(11.))
                                            .text_color(rgb(t.text))
                                            .hover(move |s| s.bg(rgb(t.hover)))
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .truncate()
                                                    .child(ed.linked_credential_label()),
                                            )
                                            .child(icon(
                                                if unlocked { "chevronDown" } else { "lock" },
                                                12.,
                                                t.icon,
                                            ))
                                            .on_click(cx.listener(|v, e: &ClickEvent, _, cx| {
                                                v.last_pointer =
                                                    point(e.position().x, e.position().y + px(6.));
                                                v.pick_inline_credential(cx)
                                            })),
                                    ),
                            )
                            .child(
                                action_button(
                                    "conn-open-vault",
                                    "key",
                                    "管理凭证",
                                    ButtonTone::Default,
                                    t,
                                    false,
                                )
                                .h(px(crate::design::CONTROL_HEIGHT))
                                .px(px(10.))
                                .on_click(cx.listener(|v, _, _, cx| v.credentials(cx))),
                            ),
                    );
                if !unlocked {
                    col = col.child(
                        div()
                            .text_size(px(10.))
                            .line_height(px(15.))
                            .text_color(rgb(t.dim))
                            .child("当前关联凭证仍可查看；更改选择前需要解锁凭证库。"),
                    );
                }
            }
            Auth::SshAgent => {
                col = col.child(
                    div()
                        .p(px(11.))
                        .rounded(px(7.))
                        .bg(rgb(t.panel_bg()))
                        .border_1()
                        .border_color(rgb(t.subtle))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(t.text_strong))
                                .child("使用系统 SSH Agent"),
                        )
                        .child(
                            div()
                                .text_size(px(10.))
                                .line_height(px(16.))
                                .text_color(rgb(t.muted))
                                .child("应用只请求 Agent 完成签名，不读取、不扫描也不保存私钥。"),
                        ),
                );
            }
            Auth::Manual => {
                col = col.child(
                    div()
                        .p(px(11.))
                        .rounded(px(7.))
                        .bg(rgb(t.panel_bg()))
                        .border_1()
                        .border_color(rgb(t.subtle))
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(
                            div()
                                .text_size(px(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(t.text_strong))
                                .child("每次连接时手动选择"),
                        )
                        .child(
                            div()
                                .text_size(px(10.))
                                .line_height(px(16.))
                                .text_color(rgb(t.muted))
                                .child("连接前选择一次性密码、凭证库凭证或 SSH Agent，本次选择不会保存。"),
                        ),
                );
            }
        }
        col
    }
}
