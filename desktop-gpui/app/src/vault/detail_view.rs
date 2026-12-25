//! Tauri-faithful Credential Manager detail stage: inline rename, metadata grid,
//! password reveal/copy, and OpenSSH public key display.
use super::editor::CredentialManager;
use crate::{
    dialogs::Dialog,
    theme::mono,
    ui::{ButtonTone, action_button, icon, tool},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_runtime::account::vault::{Item, Kind};

impl Workbench {
    pub(super) fn credential_detail_stage(
        &self,
        d: &Dialog,
        mgr: &CredentialManager,
        item: &Item,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let is_pass = matches!(item.kind, Kind::Password);
        let refs = super::references(&self.env.profiles, &item.id);
        let refs_text = if refs.is_empty() {
            "暂无引用".to_owned()
        } else {
            format!("{} 个连接（{}）", refs.len(), refs.join("、"))
        };

        let title_row = if let Some(rename_field) = &mgr.rename_field {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(div().flex_1().min_w_0().child(self.render_dialog_field(
                    0,
                    rename_field,
                    true,
                    a11y,
                    false,
                    cx,
                )))
                .child(
                    action_button(
                        "cred-rename-save",
                        "check",
                        "保存",
                        ButtonTone::Primary,
                        t,
                        false,
                    )
                    .h(px(28.))
                    .on_click(cx.listener(|v, _, _, cx| v.commit_credential_rename(cx))),
                )
                .child(
                    tool("cred-rename-cancel", "close", "", t, false).on_click(cx.listener(
                        |v, _, _, cx| {
                            if let Some(m) = v
                                .dialogs
                                .last_mut()
                                .and_then(|d| d.credential_manager.as_mut())
                            {
                                m.cancel_rename();
                            }
                            cx.notify();
                        },
                    )),
                )
        } else {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(25.))
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(t.text_strong))
                        .truncate()
                        .child(item.name.clone()),
                )
                .child(
                    tool("cred-rename-btn", "edit", "", t, false).on_click(cx.listener(
                        |v, _, _, cx| {
                            if let Some(m) = v
                                .dialogs
                                .last_mut()
                                .and_then(|d| d.credential_manager.as_mut())
                            {
                                m.begin_rename();
                            }
                            cx.notify();
                        },
                    )),
                )
        };

        let heading = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(11.))
            .pb(px(15.))
            .border_b_1()
            .border_color(rgb(t.border))
            .child(
                div()
                    .size(px(37.))
                    .flex_shrink_0()
                    .rounded(px(10.))
                    .bg(rgb(t.accent_bg))
                    .border_1()
                    .border_color(rgb(t.group_heading_border()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(if is_pass { "key" } else { "file" }, 16., t.accent)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(title_row)
                    .child(
                        div()
                            .text_size(px(9.5))
                            .text_color(rgb(t.dim))
                            .child("此凭证可由多个连接安全引用。"),
                    ),
            );

        let meta_card = |label: &'static str, value: String| {
            div()
                .flex_1()
                .min_w_0()
                .p(px(10.))
                .rounded(px(7.))
                .bg(rgb(t.panel_bg()))
                .border_1()
                .border_color(rgb(t.border))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(div().text_size(px(8.5)).text_color(rgb(t.dim)).child(label))
                .child(
                    div()
                        .text_size(px(10.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(t.text))
                        .truncate()
                        .child(value),
                )
        };

        let mut meta_grid = div().flex().flex_col().gap(px(8.)).py(px(14.)).child(
            div()
                .flex()
                .gap(px(8.))
                .child(meta_card(
                    "类型",
                    if is_pass {
                        "密码凭证".to_owned()
                    } else {
                        "私钥凭证".to_owned()
                    },
                ))
                .child(meta_card("存储状态", "已加密".to_owned())),
        );
        if let Some(detail) = &item.detail {
            meta_grid = meta_grid.child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(meta_card("密钥算法", detail.clone()))
                    .child(meta_card("引用连接", refs_text)),
            );
        } else {
            meta_grid = meta_grid.child(meta_card("引用连接", refs_text));
        }

        let mut body = div()
            .id("cred-detail-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&mgr.detail_scroll)
            .flex()
            .flex_col()
            .px(px(22.))
            .pt(px(18.))
            .pb(px(10.))
            .child(heading)
            .child(meta_grid);

        if is_pass {
            let revealed = mgr
                .revealed_password
                .as_ref()
                .filter(|(id, _)| id == &item.id)
                .map(|(_, v)| v.as_str());
            let busy_reveal = mgr.revealing_id.as_deref() == Some(item.id.as_str());
            let reveal_id = item.id.clone();
            let copy_id = item.id.clone();
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .pb(px(10.))
                    .child(
                        div()
                            .text_size(px(9.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.muted))
                            .child("凭证密码"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .h(px(34.))
                                    .px(px(10.))
                                    .rounded(px(6.))
                                    .bg(rgb(t.control_bg()))
                                    .border_1()
                                    .border_color(rgb(t.border))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .font_family(mono())
                                            .text_size(px(11.))
                                            .text_color(rgb(t.text))
                                            .child(if let Some(val) = revealed {
                                                val.to_owned()
                                            } else if busy_reveal {
                                                "正在解密…".to_owned()
                                            } else {
                                                "••••••••••••".to_owned()
                                            }),
                                    )
                                    .child(
                                        tool(
                                            "cred-toggle-reveal",
                                            if revealed.is_some() { "eyeOff" } else { "eye" },
                                            "",
                                            t,
                                            false,
                                        )
                                        .on_click(
                                            cx.listener(move |v, _, _, cx| {
                                                v.toggle_credential_password_reveal(
                                                    reveal_id.clone(),
                                                    cx,
                                                )
                                            }),
                                        ),
                                    ),
                            )
                            .child(
                                action_button(
                                    "cred-copy-pass",
                                    "copy",
                                    "复制",
                                    ButtonTone::Default,
                                    t,
                                    false,
                                )
                                .h(px(34.))
                                .on_click(cx.listener(
                                    move |v, _, _, cx| {
                                        v.copy_credential_secret(
                                            copy_id.clone(),
                                            Kind::Password,
                                            cx,
                                        )
                                    },
                                )),
                            ),
                    ),
            );
        }

        body = body.child(
            div()
                .flex()
                .items_start()
                .gap(px(9.))
                .p(px(11.))
                .rounded(px(7.))
                .bg(rgb(t.panel_bg()))
                .border_1()
                .border_color(rgb(t.group_heading_border()))
                .child(icon("computer", 15., t.accent))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(9.5))
                        .line_height(px(15.))
                        .text_color(rgb(t.muted))
                        .child("删除凭证会解除连接引用，但不会删除连接本身。"),
                ),
        );

        if !is_pass {
            let pk_text = mgr
                .public_key
                .as_ref()
                .filter(|(id, _)| id == &item.id)
                .map(|(_, v)| v.as_str());
            let pk_loading = mgr.public_key_loading.as_deref() == Some(item.id.as_str());
            let refresh_id = item.id.clone();
            let copy_pk = pk_text.map(str::to_owned);
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .mt(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.))
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .gap(px(6.))
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_size(px(10.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(t.text))
                                            .child("OpenSSH 公钥"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(8.5))
                                            .text_color(rgb(t.dim))
                                            .truncate()
                                            .child("可直接添加到服务器 authorized_keys"),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(3.))
                                    .child(
                                        tool("cred-pk-refresh", "refresh", "", t, false).on_click(
                                            cx.listener(move |v, _, _, cx| {
                                                v.load_credential_public_key(refresh_id.clone(), cx)
                                            }),
                                        ),
                                    )
                                    .child(tool("cred-pk-copy", "copy", "", t, false).when_some(
                                        copy_pk,
                                        |btn, val| {
                                            btn.on_click(cx.listener(move |v, _, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    val.clone(),
                                                ));
                                                v.set_credential_feedback("公钥已复制", false, cx);
                                            }))
                                        },
                                    )),
                            ),
                    )
                    .child(
                        div()
                            .p(px(10.))
                            .min_h(px(84.))
                            .rounded(px(6.))
                            .bg(rgb(t.canvas))
                            .border_1()
                            .border_color(rgb(t.border))
                            .font_family(mono())
                            .text_size(px(9.5))
                            .line_height(px(15.))
                            .text_color(rgb(if pk_text.is_some() { t.text } else { t.dim }))
                            .child(if let Some(val) = pk_text {
                                val.to_owned()
                            } else if pk_loading {
                                "正在生成公钥…".to_owned()
                            } else {
                                "暂时无法生成公钥，请点击刷新按钮重试。".to_owned()
                            }),
                    ),
            );
        }

        let del_id = item.id.clone();
        let del_name = item.name.clone();
        let footer = self.credential_footer(
            d,
            mgr,
            div().child(
                action_button(
                    "cred-delete-btn",
                    "trash",
                    "删除凭证",
                    ButtonTone::Danger,
                    t,
                    false,
                )
                .h(px(30.))
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.show_delete_credential_dialog(del_id.clone(), del_name.clone(), cx)
                })),
            ),
        );

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(body)
            .child(footer)
    }
}
