//! Tauri-faithful Credential Manager creation stages: password and private key (dropzone + generator).
use super::editor::{CredentialManager, PrivateKeyDraft};
use crate::{
    dialogs::Dialog,
    ui::{ButtonTone, action_button, icon},
    workbench::Workbench,
};
use gpui::{prelude::*, *};

impl Workbench {
    pub(super) fn credential_create_password_stage(
        &self,
        d: &Dialog,
        mgr: &CredentialManager,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let can_save = mgr.can_save_password();
        let heading = div()
            .flex()
            .items_center()
            .gap(px(11.))
            .pb(px(15.))
            .border_b_1()
            .border_color(rgb(t.border))
            .child(
                div()
                    .size(px(37.))
                    .rounded(px(10.))
                    .bg(rgb(t.accent_bg))
                    .border_1()
                    .border_color(rgb(t.group_heading_border()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("key", 16., t.accent)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(t.text_strong))
                            .child("新建密码凭证"),
                    )
                    .child(
                        div()
                            .text_size(px(9.5))
                            .text_color(rgb(t.dim))
                            .child("密码使用主密码保护，不写入连接配置。"),
                    ),
            );

        let body = div()
            .flex_1()
            .min_h_0()
            .px(px(22.))
            .pt(px(18.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(heading)
            .child(self.render_dialog_field(
                0,
                &mgr.name_field,
                mgr.active_field == Some(0),
                a11y,
                false,
                cx,
            ))
            .child(self.render_dialog_field(
                1,
                &mgr.secret_field,
                mgr.active_field == Some(1),
                a11y,
                false,
                cx,
            ));

        let footer = self.credential_footer(
            d,
            mgr,
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    action_button(
                        "cred-create-cancel",
                        "close",
                        "取消",
                        ButtonTone::Default,
                        t,
                        false,
                    )
                    .h(px(30.))
                    .on_click(cx.listener(|v, _, _, cx| {
                        if let Some(m) = v
                            .dialogs
                            .last_mut()
                            .and_then(|d| d.credential_manager.as_mut())
                        {
                            m.cancel_create();
                        }
                        cx.notify();
                    })),
                )
                .child(
                    action_button(
                        "cred-create-save",
                        "save",
                        if mgr.busy {
                            "保存中…"
                        } else {
                            "保存凭证"
                        },
                        ButtonTone::Primary,
                        t,
                        false,
                    )
                    .h(px(30.))
                    .when(!can_save, |b| b.opacity(0.48))
                    .when(can_save, |b| {
                        b.on_click(cx.listener(|v, _, _, cx| v.save_new_password_credential(cx)))
                    }),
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

    pub(super) fn credential_create_private_key_stage(
        &self,
        d: &Dialog,
        mgr: &CredentialManager,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let can_save = mgr.can_save_private_key();
        let file_selected = matches!(mgr.private_key_draft, Some(PrivateKeyDraft::File { .. }));
        let gen_selected = matches!(
            mgr.private_key_draft,
            Some(PrivateKeyDraft::Generated { .. })
        );

        let file_title = match &mgr.private_key_draft {
            Some(PrivateKeyDraft::File { label, .. }) => label.clone(),
            _ => "拖放私钥文件到这里或点击选择".to_owned(),
        };
        let file_sub = if file_selected {
            "已选择，点击保存后写入凭证库"
        } else {
            "选择后可在保存前确认"
        };
        let gen_title = match &mgr.private_key_draft {
            Some(PrivateKeyDraft::Generated { algorithm, .. }) => {
                format!(
                    "已生成 {} 私钥",
                    PrivateKeyDraft::algorithm_label(*algorithm)
                )
            }
            _ => "生成新私钥".to_owned(),
        };
        let gen_sub = if gen_selected {
            "尚未保存，点击可重新生成"
        } else {
            "支持 Ed25519 与 ECDSA P-256/P-384/P-521"
        };

        let heading = div()
            .flex()
            .items_center()
            .gap(px(11.))
            .pb(px(15.))
            .border_b_1()
            .border_color(rgb(t.border))
            .child(
                div()
                    .size(px(37.))
                    .rounded(px(10.))
                    .bg(rgb(t.accent_bg))
                    .border_1()
                    .border_color(rgb(t.group_heading_border()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("key", 16., t.accent)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(t.text_strong))
                            .child("添加私钥凭证"),
                    )
                    .child(
                        div()
                            .text_size(px(9.5))
                            .text_color(rgb(t.dim))
                            .child("选择本地私钥文件，或在安全的 Rust 后端生成新密钥。"),
                    ),
            );

        let dropzone = div()
            .id("cred-pk-dropzone")
            .role(Role::Button)
            .flex_1()
            .min_h(px(74.))
            .px(px(14.))
            .py(px(12.))
            .rounded(px(8.))
            .bg(rgb(if file_selected {
                t.selection_surface
            } else {
                t.panel_bg()
            }))
            .border_1()
            .border_color(rgb(if file_selected {
                t.selection_marker
            } else {
                t.border
            }))
            .when(gen_selected, |d| d.opacity(0.44))
            .when(!gen_selected, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .drag_over::<ExternalPaths>(move |s, _, _, _| {
                        s.bg(rgb(t.accent_bg)).border_color(rgb(t.accent))
                    })
                    .on_drop(cx.listener(|v, paths: &ExternalPaths, _, cx| {
                        if paths.paths().len() == 1 {
                            v.stage_private_key_file(paths.paths()[0].clone(), cx);
                        } else {
                            v.set_credential_feedback("一次只能拖入一个私钥文件", true, cx);
                        }
                    }))
                    .on_click(cx.listener(|v, _, _, cx| v.pick_private_key_file(cx)))
            })
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .size(px(38.))
                    .flex_shrink_0()
                    .rounded(px(9.))
                    .bg(rgb(t.accent_bg))
                    .border_1()
                    .border_color(rgb(t.group_heading_border()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("file", 19., t.accent)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.text))
                            .truncate()
                            .child(file_title),
                    )
                    .child(
                        div()
                            .text_size(px(8.5))
                            .text_color(rgb(t.dim))
                            .truncate()
                            .child(file_sub),
                    ),
            );

        let gen_card = div()
            .id("cred-pk-generate")
            .role(Role::Button)
            .flex_1()
            .min_h(px(74.))
            .px(px(14.))
            .py(px(12.))
            .rounded(px(8.))
            .bg(rgb(if gen_selected {
                t.selection_surface
            } else {
                t.panel_bg()
            }))
            .border_1()
            .border_color(rgb(if gen_selected {
                t.selection_marker
            } else {
                t.border
            }))
            .when(file_selected, |d| d.opacity(0.44))
            .when(!file_selected, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .on_click(cx.listener(|v, _, _, cx| v.show_generate_key_dialog(cx)))
            })
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .size(px(38.))
                    .flex_shrink_0()
                    .rounded(px(9.))
                    .bg(rgb(t.accent_bg))
                    .border_1()
                    .border_color(rgb(t.group_heading_border()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("key", 19., t.accent)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.text))
                            .truncate()
                            .child(gen_title),
                    )
                    .child(
                        div()
                            .text_size(px(8.5))
                            .text_color(rgb(t.dim))
                            .truncate()
                            .child(gen_sub),
                    ),
            );

        let body = div()
            .flex_1()
            .min_h_0()
            .px(px(22.))
            .pt(px(18.))
            .pb(px(12.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(heading)
            .child(
                div()
                    .flex()
                    .gap(px(11.))
                    .child(div().flex_1().min_w_0().child(self.render_dialog_field(
                        0,
                        &mgr.name_field,
                        mgr.active_field == Some(0),
                        a11y,
                        false,
                        cx,
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(gen_selected, |d| d.opacity(0.48))
                            .child(self.render_dialog_field(
                                1,
                                &mgr.passphrase_field,
                                mgr.active_field == Some(1) && !gen_selected,
                                a11y,
                                false,
                                cx,
                            )),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(9.))
                    .child(dropzone)
                    .child(gen_card),
            );

        let footer = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .px(px(22.))
            .py(px(13.))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(9.5))
                    .text_color(rgb(if d.error.is_some() { t.danger } else { t.dim }))
                    .truncate()
                    .child(
                        d.error
                            .clone()
                            .unwrap_or_else(|| mgr.private_key_validation_hint().to_owned()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        action_button(
                            "cred-pk-cancel",
                            "close",
                            "取消",
                            ButtonTone::Default,
                            t,
                            false,
                        )
                        .h(px(30.))
                        .on_click(cx.listener(|v, _, _, cx| {
                            if let Some(m) = v
                                .dialogs
                                .last_mut()
                                .and_then(|d| d.credential_manager.as_mut())
                            {
                                m.cancel_create();
                            }
                            cx.notify();
                        })),
                    )
                    .child(
                        action_button(
                            "cred-pk-save",
                            "save",
                            if mgr.busy {
                                "保存中…"
                            } else {
                                "保存私钥"
                            },
                            ButtonTone::Primary,
                            t,
                            false,
                        )
                        .h(px(30.))
                        .when(!can_save, |b| b.opacity(0.48))
                        .when(can_save, |b| {
                            b.on_click(
                                cx.listener(|v, _, _, cx| v.save_new_private_key_credential(cx)),
                            )
                        }),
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
