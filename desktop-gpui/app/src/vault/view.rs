//! Tauri-faithful Credential Manager shell (`CredentialDialog.tsx` + `credentialDialog.css`):
//! wide header, 210px sidebar with spring selection pill, stage host, and empty/locked gates.
use super::editor::{CredentialManager, CredentialView, VaultMode};
use crate::{
    dialogs::Dialog,
    ui::{ButtonTone, action_button, icon, tool},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_runtime::account::vault::{Action, Kind};
use std::time::Duration;

const SEL_SPRING: SpringConfig = SpringConfig::new(520.0, 42.0, 1.0);
const ITEM_STRIDE: f32 = 40.0;

impl Workbench {
    pub(crate) fn credential_manager_view(
        &self,
        d: &Dialog,
        mgr: &CredentialManager,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let initialized = matches!(mgr.mode, VaultMode::Unlocked | VaultMode::Locked);
        let unlocked = mgr.mode == VaultMode::Unlocked;
        let legacy = mgr.mode == VaultMode::Legacy;

        let mut header_actions = div().flex().items_center().gap(px(6.));
        if initialized {
            header_actions = header_actions.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .h(px(26.))
                    .px(px(9.))
                    .rounded_full()
                    .bg(rgb(if unlocked { t.accent_bg } else { t.panel_bg() }))
                    .border_1()
                    .border_color(rgb(if unlocked {
                        t.group_heading_border()
                    } else {
                        t.border
                    }))
                    .text_size(px(10.))
                    .text_color(rgb(if unlocked { t.accent } else { t.muted }))
                    .child(div().size(px(5.)).rounded_full().bg(rgb(if unlocked {
                        t.accent
                    } else {
                        t.dim
                    })))
                    .child(if unlocked { "已解锁" } else { "已锁定" }),
            );
        }
        if unlocked {
            header_actions = header_actions
                .child(
                    action_button(
                        "cred-change-master",
                        "edit",
                        "修改主密码",
                        ButtonTone::Default,
                        t,
                        false,
                    )
                    .h(px(26.))
                    .px(px(9.))
                    .text_size(px(10.))
                    .on_click(cx.listener(|v, _, _, cx| v.show_change_master_dialog(cx))),
                )
                .child(
                    action_button("cred-lock", "lock", "锁定", ButtonTone::Default, t, false)
                        .h(px(26.))
                        .px(px(9.))
                        .text_size(px(10.))
                        .on_click(cx.listener(|v, _, _, cx| v.vault_request(Action::Lock, cx))),
                );
        }
        if initialized && !unlocked {
            header_actions = header_actions.child(
                action_button(
                    "cred-recover",
                    "refresh",
                    "使用恢复密钥重置",
                    ButtonTone::Default,
                    t,
                    false,
                )
                .h(px(26.))
                .px(px(9.))
                .text_size(px(10.))
                .on_click(cx.listener(|v, _, _, cx| v.recover_vault(cx))),
            );
        }
        if initialized || legacy {
            header_actions = header_actions.child(
                action_button(
                    "cred-clear-vault",
                    "trash",
                    "清除凭证库",
                    ButtonTone::Danger,
                    t,
                    false,
                )
                .h(px(26.))
                .px(px(9.))
                .text_size(px(10.))
                .on_click(cx.listener(|v, _, _, cx| v.clear_vault(cx))),
            );
        }
        header_actions = header_actions.child(
            tool("dialog-dismiss", "close", "", t, false)
                .on_click(cx.listener(|v, _, w, cx| v.dismiss(w, cx))),
        );

        let header = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap_4()
            .px(px(18.))
            .py(px(13.))
            .border_b_1()
            .border_color(rgb(t.border))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(8.))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(14.))
                                    .line_height(px(19.))
                                    .text_color(rgb(t.text_strong))
                                    .child("凭证管理"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .line_height(px(15.))
                                    .text_color(rgb(t.muted))
                                    .child(self.env.title()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .line_height(px(14.))
                            .text_color(rgb(t.dim))
                            .child("集中管理可迁移的密码与私钥"),
                    ),
            )
            .child(header_actions);

        let sidebar = self.credential_sidebar(mgr, cx);
        let stage = self.credential_stage(d, mgr, a11y, cx);

        let panel = div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label("凭证管理")
            .flex()
            .flex_col()
            .w(px(790.))
            .max_w(relative(0.94))
            .h(px(590.))
            .max_h(relative(0.88))
            .overflow_hidden()
            .rounded(px(10.))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .child(header)
            .child(div().flex().flex_1().min_h_0().child(sidebar).child(stage));

        let reduced = cx.reduce_motion();
        let closing = d.closing;
        crate::ui::animate_backdrop(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(t.scrim_bg())
                .occlude()
                .child(crate::ui::animate_modal_panel(
                    panel,
                    if closing {
                        "credentials-out"
                    } else {
                        "credentials-in"
                    },
                    closing,
                    reduced,
                )),
            if closing {
                "credentials-scrim-out"
            } else {
                "credentials-scrim-in"
            },
            closing,
            reduced,
        )
        .into_any_element()
    }

    fn credential_sidebar(&self, mgr: &CredentialManager, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let unlocked = mgr.mode == VaultMode::Unlocked;
        let toolbar_btn =
            |id: &'static str, glyph: &'static str, label: &'static str, kind: Kind| {
                div()
                    .id(id)
                    .role(Role::Button)
                    .flex_1()
                    .h(px(crate::design::size::CONTROL_MD))
                    .px(px(6.))
                    .rounded(px(crate::design::radius::MD))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(4.))
                    .bg(rgb(t.raised))
                    .border_1()
                    .border_color(rgb(t.border))
                    .shadow(t.button_surface_shadow(false))
                    .text_size(px(10.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(if unlocked { t.text } else { t.text_disabled }))
                    .when(!unlocked, |d| d.opacity(0.5))
                    .when(unlocked, |d| {
                        d.cursor_pointer()
                            .hover(move |s| s.bg(rgb(t.hover)))
                            .on_click(cx.listener(move |v, _, _, cx| {
                                if let Some(m) = v
                                    .dialogs
                                    .last_mut()
                                    .and_then(|d| d.credential_manager.as_mut())
                                {
                                    m.start_create(kind.clone());
                                }
                                v.marked.abandon();
                                cx.notify();
                            }))
                    })
                    .child(icon(
                        glyph,
                        12.,
                        if unlocked { t.icon } else { t.text_disabled },
                    ))
                    .child(label)
            };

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
            .child(toolbar_btn(
                "cred-new-pass",
                "key",
                "新建密码",
                Kind::Password,
            ))
            .child(toolbar_btn(
                "cred-new-key",
                "file",
                "导入私钥",
                Kind::PrivateKey,
            ));

        let mut list_inner = div().relative().flex().flex_col().gap(px(2.));
        if let Some(sel) = mgr.selected_index() {
            list_inner = list_inner.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .h(px(38.))
                    .rounded(px(crate::design::radius::MD))
                    .overflow_hidden()
                    .bg(t.active_row_bg())
                    .border_1()
                    .border_color(rgb(t.selection_border()))
                    .with_spring(
                        "cred-sel-pill",
                        SpringAnimation::new(SEL_SPRING)
                            .to(sel as f32 * ITEM_STRIDE)
                            .with_epsilon(0.35),
                        |el, y| el.top(px(y)),
                    ),
            );
        }

        for (i, item) in mgr.items.iter().enumerate() {
            let selected = mgr.selected_index() == Some(i);
            let is_pass = matches!(item.kind, Kind::Password);
            let kind_sub = if is_pass {
                "密码".to_owned()
            } else if let Some(detail) = &item.detail {
                format!("私钥 · {detail}")
            } else {
                "私钥".to_owned()
            };
            list_inner = list_inner.child(
                div()
                    .id(("cred-item", i))
                    .role(Role::ListItem)
                    .aria_selected(selected)
                    .h(px(38.))
                    .px(px(6.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .when(!selected, |d| d.hover(move |s| s.bg(rgb(t.hover))))
                    .child(
                        div()
                            .size(px(25.))
                            .flex_shrink_0()
                            .rounded(px(6.))
                            .bg(rgb(if selected {
                                t.selection_surface
                            } else {
                                t.accent_bg
                            }))
                            .border_1()
                            .border_color(rgb(if selected {
                                t.selection_marker
                            } else {
                                t.border
                            }))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(
                                if is_pass { "key" } else { "file" },
                                13.,
                                if selected {
                                    t.selection_marker
                                } else {
                                    t.accent
                                },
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
                                    .text_size(px(10.))
                                    .line_height(px(12.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(if selected {
                                        t.selection_marker
                                    } else {
                                        t.text
                                    }))
                                    .truncate()
                                    .child(item.name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(9.))
                                    .line_height(px(10.))
                                    .text_color(rgb(t.dim))
                                    .truncate()
                                    .child(kind_sub),
                            ),
                    )
                    .on_click(cx.listener(move |v, _, _, cx| v.select_credential_item(i, cx))),
            );
        }

        let list = div()
            .id("cred-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&mgr.list_scroll)
            .px(px(7.))
            .py(px(6.))
            .when(mgr.items.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(7.))
                        .pt(px(42.))
                        .text_size(px(9.))
                        .text_color(rgb(t.dim))
                        .child(icon(if unlocked { "key" } else { "lock" }, 18., t.dim))
                        .child(if unlocked {
                            "暂无凭证"
                        } else {
                            "凭证库已锁定"
                        }),
                )
            })
            .when(!mgr.items.is_empty(), |d| d.child(list_inner));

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
            .child(list)
    }

    fn credential_stage(
        &self,
        d: &Dialog,
        mgr: &CredentialManager,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let dir = mgr.stage_dir;
        let content = match mgr.view {
            CredentialView::Detail(idx) => {
                if let Some(item) = mgr.items.get(idx) {
                    self.credential_detail_stage(d, mgr, item, a11y, cx)
                } else {
                    self.credential_empty_stage(mgr, cx)
                }
            }
            CredentialView::CreatePassword => {
                self.credential_create_password_stage(d, mgr, a11y, cx)
            }
            CredentialView::CreatePrivateKey => {
                self.credential_create_private_key_stage(d, mgr, a11y, cx)
            }
            CredentialView::Empty => self.credential_empty_stage(mgr, cx),
        };
        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(rgb(t.raised))
            .overflow_hidden()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(content)
                    .with_animation(
                        ("cred-stage", mgr.stage_seq as usize),
                        Animation::new(Duration::from_millis(crate::design::motion::BASE))
                            .with_easing(crate::design::motion::ease_out_cubic),
                        move |el, p| el.top(px(dir * 6.0 * (1.0 - p))).opacity(0.38 + 0.62 * p),
                    ),
            )
    }

    fn credential_empty_stage(&self, mgr: &CredentialManager, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let (glyph, title, desc) = match mgr.mode {
            VaultMode::Unlocked => (
                "key",
                "选择或创建凭证",
                "凭证正文由主密码加密，连接只保存引用。应用重启后需要重新解锁。",
            ),
            VaultMode::Legacy => (
                "lock",
                "检测到旧版凭证库",
                "旧版凭证数据不会迁移。清除后可重新初始化，连接、分组和 Workspace 会保留。",
            ),
            VaultMode::Locked => (
                "lock",
                "凭证库已锁定",
                "解锁后可查看和管理凭证；忘记主密码时可使用恢复密钥重置。",
            ),
            VaultMode::Uninitialized => (
                "lock",
                "尚未初始化凭证库",
                "设置主密码并保存恢复密钥后，即可安全保存密码与私钥。",
            ),
        };

        let mut box_el = div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .p(px(28.))
            .child(
                div()
                    .size(px(48.))
                    .rounded(px(14.))
                    .bg(rgb(t.accent_bg))
                    .border_1()
                    .border_color(rgb(t.group_heading_border()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(glyph, 23., t.accent)),
            )
            .child(
                div()
                    .text_size(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(t.text))
                    .child(title),
            )
            .child(
                div()
                    .max_w(px(390.))
                    .text_center()
                    .text_size(px(10.))
                    .line_height(px(16.))
                    .text_color(rgb(t.dim))
                    .child(desc),
            );

        match mgr.mode {
            VaultMode::Unlocked => {
                let mut pills = div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(5.))
                    .mt(px(3.));
                for tag in [
                    "密码与私钥统一管理",
                    "可供多个连接复用",
                    "适合随 ~/.qterm 迁移",
                ] {
                    pills = pills.child(
                        div()
                            .px(px(8.))
                            .py(px(3.))
                            .rounded_full()
                            .border_1()
                            .border_color(rgb(t.border))
                            .text_size(px(9.))
                            .text_color(rgb(t.dim))
                            .child(tag),
                    );
                }
                box_el = box_el.child(pills);
            }
            VaultMode::Legacy => {
                box_el = box_el.child(
                    action_button(
                        "cred-clear-legacy",
                        "trash",
                        "清除旧版凭证库",
                        ButtonTone::Danger,
                        t,
                        false,
                    )
                    .on_click(cx.listener(|v, _, _, cx| v.clear_vault(cx))),
                );
            }
            VaultMode::Locked => {
                box_el = box_el.child(
                    action_button(
                        "cred-unlock-cta",
                        "unlock",
                        "解锁凭证库",
                        ButtonTone::Primary,
                        t,
                        false,
                    )
                    .on_click(cx.listener(|v, _, _, cx| v.show_unlock_vault_dialog(cx))),
                );
            }
            VaultMode::Uninitialized => {
                box_el = box_el.child(
                    action_button(
                        "cred-init-cta",
                        "lock",
                        "初始化凭证库",
                        ButtonTone::Primary,
                        t,
                        false,
                    )
                    .on_click(cx.listener(|v, _, _, cx| v.setup_password(None, None, cx))),
                );
            }
        }
        box_el
    }

    pub(super) fn credential_footer(
        &self,
        d: &Dialog,
        mgr: &CredentialManager,
        actions: Div,
    ) -> Div {
        let t = self.theme();
        let (msg, is_err) = if let Some(err) = &d.error {
            (err.clone(), true)
        } else if let Some((text, err)) = &mgr.feedback {
            (text.clone(), *err)
        } else {
            (String::new(), false)
        };
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .px(px(22.))
            .py(px(13.))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(10.))
                    .text_color(rgb(if is_err { t.danger } else { t.accent }))
                    .truncate()
                    .child(msg),
            )
            .child(actions)
    }
}
