//! Confirmation checkboxes, inline source vault password bar, and structured change preview
//! for the Configuration Merge Wizard.
use super::{
    merge::{MergeOptionKey, MergeStep, MergeWizard},
    merge_view::summary_pill,
};
use crate::{
    theme::mono,
    ui::{ButtonTone, action_button, icon},
    workbench::Workbench,
};
use gpui::{prelude::*, *};

impl Workbench {
    pub(super) fn merge_confirm_step(
        &self,
        w: &MergeWizard,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        let Some(scan) = &w.scan else {
            return div().flex_1().bg(rgb(t.raised));
        };

        let header_row = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(11.5))
                    .line_height(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(t.text_strong))
                    .child("选择合并项"),
            )
            .child(if w.preview.is_some() {
                div()
                    .id("merge-open-details")
                    .role(Role::Button)
                    .aria_label("查看变更")
                    .cursor_pointer()
                    .h(px(24.))
                    .px(px(9.))
                    .rounded(px(5.))
                    .bg(rgb(t.accent_bg))
                    .border_1()
                    .border_color(rgb(t.group_heading_border()))
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(t.accent))
                    .child(icon("eye", 11., t.accent))
                    .child("查看变更")
                    .on_click(cx.listener(|v, _, _, cx| {
                        if let Some(w) = v.dialogs.last_mut().and_then(|d| d.merge_wizard.as_mut())
                        {
                            w.show_details = true;
                        }
                        cx.notify();
                    }))
                    .into_any_element()
            } else {
                div()
                    .text_size(px(10.))
                    .text_color(rgb(t.dim))
                    .child(if w.busy {
                        "正在检查变更…"
                    } else {
                        "重复内容自动跳过"
                    })
                    .into_any_element()
            });

        let items = [
            (
                MergeOptionKey::Connections,
                "server",
                "连接与分组",
                "保留分组与跳板机关系",
                &scan.connections,
                w.options.connections,
                scan.connections.error.is_some() || scan.connections.count == 0,
            ),
            (
                MergeOptionKey::Network,
                "network",
                "网络规则",
                "随连接导入，保持停止",
                &scan.network,
                w.options.network,
                !w.options.connections || scan.network.error.is_some() || scan.network.count == 0,
            ),
            (
                MergeOptionKey::Credentials,
                "key",
                "凭证",
                if w.options.credentials && w.credentials_verified {
                    "已验证 · 使用当前凭证库加密"
                } else {
                    "默认不合并，选择后验证来源主密码"
                },
                &scan.credentials,
                w.options.credentials,
                scan.credentials.error.is_some() || scan.credentials.count == 0,
            ),
        ];

        let mut list = div().flex().flex_col().gap(px(7.));
        for (i, (key, glyph, title, hint, status, checked, disabled)) in
            items.into_iter().enumerate()
        {
            let subtitle = status.error.as_deref().unwrap_or(hint).to_owned();
            let row = div()
                .id(("merge-option", i))
                .role(Role::Button)
                .aria_label(title)
                .aria_selected(checked)
                .rounded(px(8.))
                .px(px(12.))
                .py(px(9.))
                .bg(rgb(if checked {
                    t.selection_surface
                } else {
                    t.surface
                }))
                .border_1()
                .border_color(rgb(if checked {
                    t.selection_border()
                } else {
                    t.subtle
                }))
                .flex()
                .items_center()
                .gap(px(10.))
                .when(!disabled && !w.busy, |d| {
                    d.cursor_pointer()
                        .hover(move |s| {
                            s.bg(rgb(if checked {
                                t.selection_surface
                            } else {
                                t.hover
                            }))
                        })
                        .on_click(cx.listener(move |v, _, _, cx| {
                            let refresh = v
                                .dialogs
                                .last_mut()
                                .and_then(|d| d.merge_wizard.as_mut())
                                .is_some_and(|w| w.toggle_option(key));
                            if refresh {
                                v.merge_refresh_preview(cx);
                            } else {
                                cx.notify();
                            }
                        }))
                })
                .when(disabled, |d| d.opacity(0.55))
                .child(
                    div()
                        .size(px(28.))
                        .rounded(px(6.))
                        .bg(rgb(if checked { t.accent_bg } else { t.raised }))
                        .border_1()
                        .border_color(rgb(if checked {
                            t.group_heading_border()
                        } else {
                            t.subtle
                        }))
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(icon(glyph, 13.5, if checked { t.accent } else { t.icon })),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(1.5))
                        .child(
                            div()
                                .text_size(px(11.5))
                                .line_height(px(15.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(t.text_strong))
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(10.))
                                .line_height(px(13.5))
                                .text_color(rgb(if status.error.is_some() {
                                    t.danger
                                } else {
                                    t.muted
                                }))
                                .truncate()
                                .child(subtitle),
                        ),
                )
                .child(
                    div()
                        .px(px(7.))
                        .py(px(2.))
                        .rounded_full()
                        .bg(rgb(t.raised))
                        .font_family(mono())
                        .text_size(px(10.))
                        .text_color(rgb(t.muted))
                        .child(format!("{} 项", status.count)),
                )
                .child(
                    div()
                        .size(px(16.))
                        .rounded(px(4.))
                        .bg(rgb(if checked {
                            t.primary_action
                        } else {
                            t.control_bg()
                        }))
                        .border_1()
                        .border_color(rgb(if checked { t.primary_action } else { t.border }))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(checked, |d| {
                            d.child(icon("check", 10.5, t.primary_action_contrast))
                        }),
                );
            list = list.child(row);
        }

        let mut body = div()
            .flex_1()
            .min_h_0()
            .p(px(16.))
            .bg(rgb(t.raised))
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(header_row)
            .child(list);

        if w.needs_password() {
            let field = &w.password_field;
            let range = field.range();
            let mut input_content = div()
                .flex()
                .items_center()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap();
            if w.password_active {
                let entity = cx.weak_entity();
                input_content = input_content
                    .child(field.visible(0..range.start))
                    .when(!range.is_empty(), |d| {
                        d.child(
                            div()
                                .bg(rgb(t.selection))
                                .child(field.visible(range.clone())),
                        )
                    })
                    .child(
                        canvas(
                            move |bounds, _, cx| {
                                let _ = entity.update(cx, |view, _| view.caret = Some(bounds));
                            },
                            move |bounds, _, window, _| {
                                window.paint_quad(fill(bounds, rgb(t.accent)))
                            },
                        )
                        .w(px(1.))
                        .h(px(13.))
                        .flex_shrink_0(),
                    )
                    .child(field.visible(range.end..field.text.len()));
            } else if field.value().is_empty() {
                input_content = input_content.child(
                    div()
                        .text_color(rgb(t.dim))
                        .child("输入来源主密码以解密凭证…"),
                );
            } else {
                input_content = input_content.child(field.visible(0..field.text.len()));
            }

            body = body.child(
                div()
                    .rounded(px(8.))
                    .bg(rgb(t.surface))
                    .border_1()
                    .border_color(rgb(t.group_heading_border()))
                    .px(px(12.))
                    .py(px(9.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .id("merge-password-input")
                            .role(Role::PasswordInput)
                            .aria_label("来源主密码")
                            .when(w.password_active, |d| d.aria_active_descendant())
                            .when(a11y, |d| d.aria_placeholder("输入来源主密码"))
                            .flex_1()
                            .min_w_0()
                            .h(px(28.))
                            .px(px(9.))
                            .rounded(px(6.))
                            .bg(rgb(t.control_bg()))
                            .border_1()
                            .border_color(rgb(if w.password_active { t.focus } else { t.border }))
                            .flex()
                            .items_center()
                            .cursor_text()
                            .text_size(px(11.))
                            .text_color(rgb(t.text_strong))
                            .child(input_content)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|v, _, _, cx| {
                                    if let Some(w) =
                                        v.dialogs.last_mut().and_then(|d| d.merge_wizard.as_mut())
                                    {
                                        w.password_active = true;
                                    }
                                    v.marked.abandon();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        action_button(
                            "merge-verify-pwd",
                            "unlock",
                            "验证密码",
                            ButtonTone::Primary,
                            t,
                            false,
                        )
                        .h(px(28.))
                        .on_click(cx.listener(|v, _, _, cx| v.merge_verify_password(cx))),
                    ),
            );
        }
        body
    }

    pub(super) fn merge_details_view(&self, w: &MergeWizard, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let done = w.step == MergeStep::Done;
        let (added, reused, invalid) = w.summary_counts();
        let details = w.sorted_details();

        let top = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .id("merge-details-back")
                            .role(Role::Button)
                            .aria_label("返回")
                            .cursor_pointer()
                            .h(px(24.))
                            .px(px(8.))
                            .rounded(px(5.))
                            .bg(rgb(t.surface))
                            .border_1()
                            .border_color(rgb(t.border))
                            .hover(move |s| s.bg(rgb(t.hover)))
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_size(px(10.5))
                            .text_color(rgb(t.text))
                            .child(icon("back", 11., t.icon))
                            .child("返回")
                            .on_click(cx.listener(|v, _, _, cx| {
                                if let Some(w) =
                                    v.dialogs.last_mut().and_then(|d| d.merge_wizard.as_mut())
                                {
                                    w.show_details = false;
                                }
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.text_strong))
                            .child(if done { "合并明细" } else { "变更预览" }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .child(summary_pill("新增", added, t.accent, t))
                    .child(summary_pill("复用", reused, t.muted, t))
                    .child(summary_pill(
                        "跳过",
                        invalid,
                        if invalid > 0 { t.warning } else { t.dim },
                        t,
                    )),
            );

        let mut list = div()
            .id("merge-details-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&w.detail_scroll)
            .rounded(px(8.))
            .bg(rgb(t.surface))
            .border_1()
            .border_color(rgb(t.subtle))
            .flex()
            .flex_col();

        if details.is_empty() {
            list = list.child(
                div()
                    .p(px(20.))
                    .text_size(px(11.))
                    .text_color(rgb(t.muted))
                    .child("所选配置已存在或为空，无需合并。"),
            );
        }
        for (i, d) in details.into_iter().enumerate() {
            let category = match d.category {
                "connections" => "连接",
                "groups" => "分组",
                "network" => "规则",
                "credentials" => "凭证",
                other => other,
            };
            let (outcome, outcome_color, outcome_bg) = match d.outcome {
                "added" => ("新增", t.accent, t.accent_bg),
                "skipped" => ("复用", t.muted, t.raised),
                "renamed" => ("重命名", t.warning, t.raised),
                "invalid" => ("失效跳过", t.danger, t.danger_bg),
                other => (other, t.muted, t.raised),
            };
            let name = if d.target_name != d.name {
                format!("{} → {}", d.name, d.target_name)
            } else {
                d.name.clone()
            };
            let note = if !d.note.is_empty() {
                d.note.clone()
            } else if d.outcome == "skipped" {
                "与当前配置一致，保留已有配置".to_owned()
            } else if done {
                "已合并到当前配置目录".to_owned()
            } else {
                "合并到当前配置目录".to_owned()
            };
            list = list.child(
                div()
                    .when(i > 0, |r| r.border_t_1().border_color(rgb(t.subtle)))
                    .px(px(11.))
                    .py(px(7.))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .child(
                        div()
                            .w(px(36.))
                            .h(px(18.))
                            .rounded(px(4.))
                            .bg(rgb(t.raised))
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_shrink_0()
                            .text_size(px(9.5))
                            .text_color(rgb(t.muted))
                            .child(category),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .line_height(px(14.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(t.text_strong))
                                    .truncate()
                                    .child(name),
                            )
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .line_height(px(13.))
                                    .text_color(rgb(t.dim))
                                    .truncate()
                                    .child(note),
                            ),
                    )
                    .child(
                        div()
                            .px(px(7.))
                            .py(px(2.))
                            .rounded_full()
                            .bg(rgb(outcome_bg))
                            .flex_shrink_0()
                            .text_size(px(9.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(outcome_color))
                            .child(outcome),
                    ),
            );
        }

        div()
            .flex_1()
            .min_h_0()
            .p(px(14.))
            .bg(rgb(t.raised))
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(top)
            .child(list)
    }
}
