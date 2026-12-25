//! Configuration Merge Wizard shell, 3-step indicator, source picker, completion view, and footer.
use super::merge::{MergeStep, MergeWizard};
use crate::{
    dialogs::Dialog,
    theme::{Theme, mono},
    ui::{ButtonTone, action_button, icon, tool},
    workbench::Workbench,
};
use gpui::{prelude::*, *};

pub(super) fn summary_pill(label: &'static str, count: usize, color: u32, t: Theme) -> Div {
    div()
        .px(px(7.))
        .py(px(2.))
        .rounded_full()
        .bg(rgb(t.surface))
        .border_1()
        .border_color(rgb(t.subtle))
        .flex()
        .items_center()
        .gap(px(4.))
        .text_size(px(10.))
        .child(div().text_color(rgb(t.muted)).child(label))
        .child(
            div()
                .font_family(mono())
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(color))
                .child(count.to_string()),
        )
}

impl Workbench {
    pub(crate) fn merge_wizard_view(
        &self,
        d: &Dialog,
        w: &MergeWizard,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let header = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .h(px(46.))
            .px(px(16.))
            .border_b_1()
            .border_color(rgb(t.subtle))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.text_strong))
                            .child(d.title.clone()),
                    )
                    .when_some(d.subtitle.clone(), |col, sub| {
                        col.child(
                            div()
                                .text_size(px(10.))
                                .line_height(px(14.))
                                .text_color(rgb(t.muted))
                                .child(sub),
                        )
                    }),
            )
            .when(!w.busy, |bar| {
                bar.child(
                    tool("dialog-dismiss", "close", "", t, false)
                        .on_click(cx.listener(|view, _, window, cx| view.dismiss(window, cx))),
                )
            });

        let stepper = self.merge_steps_bar(w.step);
        let body = if w.show_details {
            self.merge_details_view(w, cx)
        } else {
            match w.step {
                MergeStep::Source => self.merge_source_step(w, cx),
                MergeStep::Confirm => self.merge_confirm_step(w, a11y, cx),
                MergeStep::Done => self.merge_done_step(w, cx),
            }
        };
        let footer = self.merge_footer(w, cx);

        let panel = div()
            .id("dialog")
            .role(Role::Dialog)
            .aria_label(d.title.clone())
            .flex()
            .flex_col()
            .w(px(580.))
            .max_w(relative(0.92))
            .h(px(452.))
            .max_h(relative(0.88))
            .overflow_hidden()
            .rounded(px(10.))
            .bg(t.floating_bg())
            .border_1()
            .border_color(t.floating_border())
            .shadow(t.floating_shadow())
            .child(header)
            .child(stepper)
            .child(body)
            .child(footer);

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
                        "merge-wizard-out"
                    } else {
                        "merge-wizard-in"
                    },
                    closing,
                    reduced,
                )),
            if closing {
                "merge-scrim-out"
            } else {
                "merge-scrim-in"
            },
            closing,
            reduced,
        )
        .into_any_element()
    }

    fn merge_steps_bar(&self, step: MergeStep) -> Div {
        let t = self.theme();
        let current = match step {
            MergeStep::Source => 0,
            MergeStep::Confirm => 1,
            MergeStep::Done => 2,
        };
        let labels = ["选择来源", "确认合并", "完成合并"];
        let mut bar = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .h(px(38.))
            .px(px(16.))
            .bg(rgb(t.panel_bg()))
            .border_b_1()
            .border_color(rgb(t.subtle));

        for (i, label) in labels.into_iter().enumerate() {
            if i > 0 {
                bar = bar.child(div().w(px(28.)).h(px(1.)).bg(rgb(if i <= current {
                    t.accent
                } else {
                    t.border
                })));
            }
            let complete = i < current;
            let active = i == current;
            bar = bar.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .size(px(18.))
                            .rounded_full()
                            .bg(rgb(if complete {
                                t.accent
                            } else if active {
                                t.accent_bg
                            } else {
                                t.surface
                            }))
                            .border_1()
                            .border_color(rgb(if complete || active {
                                t.accent
                            } else {
                                t.border
                            }))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(if complete {
                                icon("check", 10., t.primary_action_contrast).into_any_element()
                            } else {
                                div()
                                    .font_family(mono())
                                    .text_size(px(10.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(if active { t.accent } else { t.dim }))
                                    .child((i + 1).to_string())
                                    .into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .line_height(px(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(if active || complete {
                                t.text_strong
                            } else {
                                t.muted
                            }))
                            .child(label),
                    ),
            );
        }
        bar
    }

    fn merge_source_step(&self, w: &MergeWizard, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let target_card = div()
            .rounded(px(8.))
            .bg(rgb(t.surface))
            .border_1()
            .border_color(rgb(t.subtle))
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.text_strong))
                            .child("当前目标目录"),
                    )
                    .child(
                        div()
                            .px(px(7.))
                            .py(px(1.5))
                            .rounded_full()
                            .bg(rgb(t.raised))
                            .text_size(px(10.))
                            .text_color(rgb(t.muted))
                            .child("保留现有数据"),
                    ),
            )
            .child(
                div()
                    .px(px(10.))
                    .py(px(7.))
                    .rounded(px(6.))
                    .bg(rgb(t.control_bg()))
                    .border_1()
                    .border_color(rgb(t.border))
                    .font_family(mono())
                    .text_size(px(11.))
                    .text_color(rgb(t.muted))
                    .truncate()
                    .child(w.target.clone()),
            );

        let source_path = w
            .scan
            .as_ref()
            .map(|s| s.source.clone())
            .unwrap_or_default();
        let mut source_card = div()
            .rounded(px(8.))
            .bg(rgb(t.surface))
            .border_1()
            .border_color(rgb(if w.scan.is_some() {
                t.group_heading_border()
            } else {
                t.subtle
            }))
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .line_height(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.text_strong))
                                    .child("来源配置目录"),
                            )
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .line_height(px(13.))
                                    .text_color(rgb(t.dim))
                                    .child("选择包含 data 目录的 Qterm 配置根或备份目录"),
                            ),
                    )
                    .child(
                        action_button(
                            "merge-pick-source",
                            "files",
                            if w.scan.is_some() {
                                "重新选择"
                            } else {
                                "选择目录"
                            },
                            ButtonTone::Default,
                            t,
                            false,
                        )
                        .h(px(26.))
                        .when(!w.busy, |d| {
                            d.on_click(cx.listener(|v, _, _, cx| v.merge_choose_source(cx)))
                        }),
                    ),
            )
            .child(
                div()
                    .px(px(10.))
                    .py(px(7.))
                    .rounded(px(6.))
                    .bg(rgb(t.control_bg()))
                    .border_1()
                    .border_color(rgb(t.border))
                    .font_family(mono())
                    .text_size(px(11.))
                    .text_color(rgb(if source_path.is_empty() {
                        t.dim
                    } else {
                        t.text_strong
                    }))
                    .truncate()
                    .child(if source_path.is_empty() {
                        "尚未选择来源配置目录…".to_owned()
                    } else {
                        source_path
                    }),
            );

        if let Some(scan) = &w.scan {
            let chip = |label: &'static str, count: usize, has_err: bool| {
                div()
                    .px(px(8.))
                    .py(px(3.))
                    .rounded(px(5.))
                    .bg(rgb(if has_err { t.danger_bg } else { t.raised }))
                    .border_1()
                    .border_color(rgb(if has_err { t.danger } else { t.subtle }))
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .text_size(px(10.))
                    .child(div().text_color(rgb(t.muted)).child(label))
                    .child(
                        div()
                            .font_family(mono())
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(if has_err { t.danger } else { t.accent }))
                            .child(format!("{count} 项")),
                    )
            };
            source_card = source_card.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(chip(
                        "连接与分组",
                        scan.connections.count,
                        scan.connections.error.is_some(),
                    ))
                    .child(chip(
                        "网络规则",
                        scan.network.count,
                        scan.network.error.is_some(),
                    ))
                    .child(chip(
                        "凭证",
                        scan.credentials.count,
                        scan.credentials.error.is_some(),
                    )),
            );
        }

        div()
            .flex_1()
            .min_h_0()
            .p(px(16.))
            .bg(rgb(t.raised))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(target_card)
            .child(source_card)
    }

    fn merge_done_step(&self, w: &MergeWizard, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let (added, reused, invalid) = w.summary_counts();
        div()
            .flex_1()
            .min_h_0()
            .p(px(20.))
            .bg(rgb(t.raised))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .child(
                div()
                    .size(px(48.))
                    .rounded_full()
                    .bg(rgb(t.accent_bg))
                    .border_1()
                    .border_color(rgb(t.accent))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("check", 22., t.accent)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.text_strong))
                            .child("配置已合并"),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(t.muted))
                            .child("已即时生效，现有会话继续运行。"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(summary_pill("新增", added, t.accent, t))
                    .child(summary_pill("复用", reused, t.muted, t))
                    .child(summary_pill(
                        "跳过",
                        invalid,
                        if invalid > 0 { t.warning } else { t.dim },
                        t,
                    )),
            )
            .when(w.preview.is_some(), |col| {
                col.child(
                    action_button(
                        "merge-done-details",
                        "eye",
                        "查看合并明细",
                        ButtonTone::Default,
                        t,
                        false,
                    )
                    .h(px(28.))
                    .on_click(cx.listener(|v, _, _, cx| {
                        if let Some(w) = v.dialogs.last_mut().and_then(|d| d.merge_wizard.as_mut())
                        {
                            w.show_details = true;
                        }
                        cx.notify();
                    })),
                )
            })
    }

    fn merge_footer(&self, w: &MergeWizard, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let (_, _, invalid) = w.summary_counts();
        let (status_text, status_color) = if let Some(err) = &w.error {
            (err.clone(), t.danger)
        } else if w.step == MergeStep::Confirm && invalid > 0 {
            (
                format!("将跳过 {invalid} 条失效网络规则，详情见预览。"),
                t.warning,
            )
        } else if w.step == MergeStep::Confirm && w.options.connections && !w.options.credentials {
            ("未合并凭证的新增连接需重新绑定凭证。".to_owned(), t.muted)
        } else {
            (String::new(), t.muted)
        };

        let mut buttons = div().flex().items_center().gap(px(7.));
        if w.step == MergeStep::Done {
            buttons = buttons.child(
                action_button(
                    "merge-finish",
                    "check",
                    "完成",
                    ButtonTone::Primary,
                    t,
                    false,
                )
                .h(px(28.))
                .on_click(cx.listener(|v, _, window, cx| v.dismiss(window, cx))),
            );
        } else {
            buttons = buttons.child(
                action_button(
                    "merge-cancel",
                    "close",
                    "取消",
                    ButtonTone::Danger,
                    t,
                    false,
                )
                .h(px(28.))
                .when(!w.busy, |d| {
                    d.on_click(cx.listener(|v, _, window, cx| v.dismiss(window, cx)))
                }),
            );
            match w.step {
                MergeStep::Source => {
                    if w.scan.is_some() {
                        buttons = buttons.child(
                            action_button(
                                "merge-next",
                                "forward",
                                "下一步",
                                ButtonTone::Primary,
                                t,
                                false,
                            )
                            .h(px(28.))
                            .when(!w.busy, |d| {
                                d.on_click(cx.listener(|v, _, _, cx| v.merge_enter_confirm(cx)))
                            }),
                        );
                    }
                }
                MergeStep::Confirm => {
                    buttons = buttons.child(
                        action_button(
                            "merge-back",
                            "back",
                            "上一步",
                            ButtonTone::Default,
                            t,
                            false,
                        )
                        .h(px(28.))
                        .when(!w.busy, |d| {
                            d.on_click(cx.listener(|v, _, _, cx| {
                                if let Some(w) =
                                    v.dialogs.last_mut().and_then(|d| d.merge_wizard.as_mut())
                                {
                                    w.step = MergeStep::Source;
                                    w.show_details = false;
                                    w.error = None;
                                }
                                cx.notify();
                            }))
                        }),
                    );
                    let can_commit = !w.busy
                        && !w.needs_password()
                        && w.preview.as_ref().is_some_and(|p| p.changed);
                    buttons = buttons.child(
                        action_button(
                            "merge-commit",
                            "check",
                            if w.busy {
                                "合并中…"
                            } else {
                                "确认合并"
                            },
                            if can_commit {
                                ButtonTone::Primary
                            } else {
                                ButtonTone::Default
                            },
                            t,
                            false,
                        )
                        .h(px(28.))
                        .when(!can_commit, |d| d.opacity(0.5))
                        .when(can_commit, |d| {
                            d.on_click(cx.listener(|v, _, _, cx| v.merge_commit(cx)))
                        }),
                    );
                }
                MergeStep::Done => {}
            }
        }

        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .h(px(44.))
            .px(px(16.))
            .border_t_1()
            .border_color(rgb(t.subtle))
            .bg(rgb(t.panel_bg()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(11.))
                    .text_color(rgb(status_color))
                    .truncate()
                    .child(status_text),
            )
            .child(buttons)
    }
}
