//! Inline Connection Manager shell: floating frame, header, collapsible sidebar, and footer.
use super::manager::{ConnectionEditor, EditorTab};
use crate::{
    dialogs::Dialog,
    ui::{ButtonTone, action_button, icon, tool},
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_protocol::sessions::ForgetHostKeyDto;
use qterm_runtime::account::profiles::Edit;

impl Workbench {
    pub(crate) fn connection_editor_view(
        &self,
        d: &Dialog,
        ed: &ConnectionEditor,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let unlocked = ed.vault_unlocked();

        let mut header_actions = div().flex().items_center().gap(px(6.)).child(
            div()
                .id("conn-vault-status")
                .role(Role::Button)
                .aria_label(if unlocked {
                    "凭证库已解锁"
                } else {
                    "凭证库已锁定"
                })
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(26.))
                .px(px(9.))
                .rounded_full()
                .cursor_pointer()
                .bg(rgb(if unlocked { t.accent_bg } else { t.panel_bg() }))
                .border_1()
                .border_color(rgb(if unlocked {
                    t.group_heading_border()
                } else {
                    t.border
                }))
                .text_size(px(9.5))
                .text_color(rgb(if unlocked { t.accent } else { t.muted }))
                .hover(move |s| s.bg(rgb(t.hover)))
                .child(div().size(px(5.)).rounded_full().bg(rgb(if unlocked {
                    t.accent
                } else {
                    t.dim
                })))
                .child(if unlocked {
                    "凭证库已解锁"
                } else {
                    "凭证库已锁定"
                })
                .on_click(cx.listener(|v, _, _, cx| v.credentials(cx))),
        );
        if self.env.remote.is_none() {
            header_actions = header_actions.child(
                div()
                    .id("conn-header-import")
                    .role(Role::Button)
                    .aria_label("导入 SSH Config")
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .h(px(26.))
                    .px(px(9.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .bg(rgb(t.panel_bg()))
                    .border_1()
                    .border_color(rgb(t.border))
                    .text_size(px(9.5))
                    .text_color(rgb(t.text))
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .child(icon("upload", 12., t.icon))
                    .child("导入")
                    .on_click(cx.listener(|v, _, _, cx| v.choose_ssh_config(cx))),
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
                    .gap(px(3.))
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(8.))
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(px(15.))
                                    .text_color(rgb(t.text_strong))
                                    .child("连接管理"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(t.muted))
                                    .child(self.env.title()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(rgb(t.dim))
                            .child("管理 SSH 连接配置"),
                    ),
            )
            .child(header_actions);

        let sidebar = self.connection_sidebar(ed, cx);
        let editor_pane = self.connection_detail(d, ed, a11y, cx);

        let panel = div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label("连接管理")
            .flex()
            .flex_col()
            .w(px(790.))
            .max_w(relative(0.94))
            .h(px(548.))
            .max_h(relative(0.88))
            .overflow_hidden()
            .rounded(px(13.))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(sidebar)
                    .child(editor_pane),
            );

        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x020304b8))
            .occlude()
            .child(panel.with_animation(
                "connections-in",
                Animation::new(std::time::Duration::from_millis(130)),
                |d, p| d.opacity(0.65 + 0.35 * p),
            ))
            .when(ed.saving, |d| d.child(div().absolute().inset_0().occlude()))
            .into_any_element()
    }

    fn connection_detail(
        &self,
        d: &Dialog,
        ed: &ConnectionEditor,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let mut tabs = div()
            .flex()
            .flex_shrink_0()
            .mx(px(17.))
            .mt(px(11.))
            .p(px(3.))
            .gap(px(3.))
            .rounded(px(9.))
            .bg(rgb(t.panel_bg()))
            .border_1()
            .border_color(rgb(t.border));
        for (tab, label, experimental) in [
            (EditorTab::Basic, "连接信息", false),
            (EditorTab::Auth, "认证方式", false),
            (EditorTab::Jump, "跳板连接", true),
        ] {
            let active = ed.tab == tab;
            tabs = tabs.child(
                div()
                    .id(("conn-tab", tab as usize))
                    .role(Role::Tab)
                    .aria_selected(active)
                    .flex_1()
                    .h(px(30.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .bg(rgb(if active {
                        t.selection_surface
                    } else {
                        t.panel_bg()
                    }))
                    .border_1()
                    .border_color(rgb(if active {
                        t.selection_border()
                    } else {
                        t.panel_bg()
                    }))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if active { t.text_strong } else { t.dim }))
                    .hover(move |s| s.text_color(rgb(t.text)))
                    .child(div().size(px(4.)).rounded_full().bg(rgb(if active {
                        t.selection_marker
                    } else {
                        t.dim
                    })))
                    .child(label)
                    .when(experimental, |row| {
                        row.child(
                            div()
                                .px(px(5.))
                                .py(px(1.))
                                .rounded_full()
                                .bg(rgb(t.warning_bg))
                                .border_1()
                                .border_color(rgb(t.warning))
                                .text_size(px(7.5))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(t.warning))
                                .child("实验"),
                        )
                    })
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if let Some(editor) = v
                            .dialogs
                            .last_mut()
                            .and_then(|d| d.connection_editor.as_mut())
                        {
                            editor.tab = tab;
                            editor.active_field = (tab == EditorTab::Basic).then_some(0);
                        }
                        v.marked.abandon();
                        cx.notify();
                    })),
            );
        }

        let body = match ed.tab {
            EditorTab::Basic => self.connection_basic_tab(ed, a11y, cx),
            EditorTab::Auth => self.connection_auth_tab(ed, cx),
            EditorTab::Jump => self.connection_jump_tab(ed, cx),
        };

        let scroll = div()
            .id("conn-editor-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&ed.detail_scroll)
            .px(px(17.))
            .py(px(14.))
            .child(body);

        let mut left_actions = div().flex().items_center().gap_2();
        if let Some(id) = ed.editing_id.clone() {
            let name = ed.fields[0].value().to_owned();
            let host = ed.fields[1].value().to_owned();
            let port: u32 = ed.fields[2].value().parse().unwrap_or(22);
            left_actions = left_actions
                .child(
                    action_button("conn-delete", "trash", "删除", ButtonTone::Danger, t, false)
                        .h(px(28.))
                        .px(px(10.))
                        .on_click(cx.listener(move |v, _, _, cx| {
                            let id = id.clone();
                            v.show(
                                Dialog::new(format!("删除连接「{name}」？"))
                                    .description("此连接的网络转发规则也会一并删除，已保存的凭证将保留。该操作不可撤销。")
                                    .footer()
                                    .danger_action("close", "取消", |_, _, _, _| {})
                                    .danger_filled_action("trash", "确认删除", move |v, _, _, cx| {
                                        v.dialogs.pop();
                                        v.edit_directory(Edit::Remove(id), cx);
                                    }),
                                cx,
                            );
                        })),
                )
                .child(
                    action_button(
                        "conn-forget-key",
                        "key",
                        "移除密钥",
                        ButtonTone::Default,
                        t,
                        false,
                    )
                    .h(px(28.))
                    .px(px(9.))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        let host = host.clone();
                        v.show(
                            Dialog::new("移除主机信任")
                                .subtitle(format!("{host}:{port}"))
                                .description("移除后下次连接将重新核对主机指纹。")
                                .field("当前保存的指纹（SHA256）", "")
                                .footer()
                                .danger_action("close", "取消", |_, _, _, _| {})
                                .danger_filled_action("trash", "移除指纹", move |v, f, _, cx| {
                                    let dto = ForgetHostKeyDto {
                                        host,
                                        port,
                                        trusted_fingerprint: f[0].take(),
                                    };
                                    v.dialogs.pop();
                                    v.edit_directory(Edit::Forget(dto), cx);
                                }),
                            cx,
                        );
                    })),
                );
        }

        let status_text = d.error.as_ref().or(self.notice.as_ref()).cloned();
        let status_is_error = d.error.is_some();
        let footer = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap_3()
            .px(px(17.))
            .py(px(11.))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .bg(rgb(t.raised))
            .child(left_actions)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h(px(22.))
                    .flex()
                    .items_center()
                    .text_size(px(9.5))
                    .text_color(rgb(if status_is_error { t.danger } else { t.accent }))
                    .truncate()
                    .child(status_text.unwrap_or_default()),
            )
            .child(
                action_button(
                    "conn-save",
                    "save",
                    if ed.saving {
                        "保存中…"
                    } else if ed.editing_id.is_some() {
                        "保存更改"
                    } else {
                        "创建连接"
                    },
                    ButtonTone::Primary,
                    t,
                    false,
                )
                .h(px(30.))
                .px_3()
                .on_click(cx.listener(|v, _, _, cx| v.save_inline_profile(cx))),
            );

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(rgb(t.raised))
            .child(tabs)
            .child(scroll)
            .child(footer)
    }
}
