//! Security, Advanced (including Terminal Notifications), and About sections of System Settings.
use super::{
    Setting,
    controls::spring_switch,
    editor::{CREDENTIAL_PRESETS, SettingsEditor, TERMINAL_LOCK_PRESETS, format_lock_badge},
};
use crate::{
    design::{Type, Typography, radius, size},
    theme::mono,
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_core::domain::settings::TerminalSettings;
use qterm_runtime::notifications::Change as NotificationChange;
use qterm_terminal::ActivityProtocol;

impl Workbench {
    pub(super) fn settings_security_stage(
        &self,
        ed: &SettingsEditor,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let row = |field_index: usize,
                   switch_id: &'static str,
                   title: &'static str,
                   subtitle: &'static str,
                   default_secs: &'static str,
                   presets: &[(&'static str, &'static str)],
                   cx: &mut Context<Self>| {
            let field = &ed.fields[field_index];
            let active = ed.active_field == Some(field_index);
            let value = field.value().trim().to_owned();
            let enabled = !value.is_empty();
            let badge_text = format_lock_badge(&value);

            let mut chips = div().flex().flex_wrap().gap(px(4.));
            for (ci, &(label, preset_val)) in presets.iter().enumerate() {
                let selected = enabled && value == preset_val;
                chips = chips.child(
                    div()
                        .id(("sec-preset", field_index * 16 + ci))
                        .role(Role::Button)
                        .aria_label(format!("{title} · {label}"))
                        .aria_selected(selected)
                        .h(px(22.))
                        .px(px(8.))
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .text_size(px(10.))
                        .line_height(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .bg(rgb(if selected { t.accent_bg } else { t.raised }))
                        .border_1()
                        .border_color(rgb(if selected {
                            t.group_heading_border()
                        } else {
                            t.subtle
                        }))
                        .text_color(rgb(if selected {
                            t.accent
                        } else if enabled {
                            t.muted
                        } else {
                            t.text_disabled
                        }))
                        .when(enabled, |d| {
                            d.cursor_pointer()
                                .hover(move |s| {
                                    s.bg(rgb(if selected { t.accent_bg } else { t.hover }))
                                        .text_color(rgb(if selected {
                                            t.accent
                                        } else {
                                            t.text_strong
                                        }))
                                })
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    if let Some(ed) = v
                                        .dialogs
                                        .last_mut()
                                        .and_then(|d| d.settings_editor.as_mut())
                                    {
                                        ed.active_field = Some(field_index);
                                        ed.set_field_value(field_index, preset_val);
                                        ed.clear_feedback();
                                    }
                                    v.marked.abandon();
                                    cx.notify();
                                }))
                        })
                        .child(label),
                );
            }

            div()
                .rounded(px(8.))
                .bg(rgb(t.surface))
                .border_1()
                .border_color(rgb(t.subtle))
                .p(px(11.))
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
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .child(
                                            div()
                                                .text_size(px(12.))
                                                .line_height(px(15.))
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(t.text_strong))
                                                .child(title),
                                        )
                                        .child(
                                            div()
                                                .px(px(6.))
                                                .py(px(0.5))
                                                .rounded_full()
                                                .bg(rgb(if enabled {
                                                    t.accent_bg
                                                } else {
                                                    t.raised
                                                }))
                                                .font_family(mono())
                                                .text_size(px(10.))
                                                .line_height(px(13.))
                                                .text_color(rgb(if enabled {
                                                    t.accent
                                                } else {
                                                    t.dim
                                                }))
                                                .child(badge_text),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.))
                                        .line_height(px(14.))
                                        .text_color(rgb(t.muted))
                                        .child(subtitle),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(7.))
                                .flex_shrink_0()
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .when(!enabled, |d| d.opacity(0.45))
                                        .child(
                                            div()
                                                .h(px(24.))
                                                .rounded(px(5.))
                                                .bg(rgb(t.control_bg()))
                                                .border_1()
                                                .border_color(rgb(if active && enabled {
                                                    t.focus
                                                } else {
                                                    t.border
                                                }))
                                                .flex()
                                                .items_center()
                                                .child(self.compact_numeric_input(
                                                    field_index,
                                                    field,
                                                    active && enabled,
                                                    58.,
                                                    a11y,
                                                    cx,
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(10.))
                                                .text_color(rgb(t.dim))
                                                .child("秒"),
                                        ),
                                )
                                .child(
                                    div()
                                        .id(switch_id)
                                        .role(Role::Button)
                                        .aria_label(format!("启用{title}"))
                                        .aria_toggled(enabled.into())
                                        .cursor_pointer()
                                        .child(spring_switch(
                                            SharedString::from(format!("{switch_id}-sw")),
                                            enabled,
                                            false,
                                            t,
                                        ))
                                        .on_click(cx.listener(move |v, _, _, cx| {
                                            if let Some(ed) = v
                                                .dialogs
                                                .last_mut()
                                                .and_then(|d| d.settings_editor.as_mut())
                                            {
                                                ed.toggle_security_lock(field_index, default_secs);
                                            }
                                            v.marked.abandon();
                                            cx.notify();
                                        })),
                                ),
                        ),
                )
                .child(chips)
        };

        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(row(
                3,
                "sec-cred-toggle",
                "凭证库有效期",
                "从最近一次成功解锁或修改主密码开始计时，普通操作不会延长有效期。",
                "3600",
                &CREDENTIAL_PRESETS,
                cx,
            ))
            .child(row(
                4,
                "sec-term-toggle",
                "无操作后锁定终端",
                "键盘、指针或滚轮无操作达到设定时长后，锁定终端和凭证；后台会话继续运行。",
                "900",
                &TERMINAL_LOCK_PRESETS,
                cx,
            ))
            .into_any_element()
    }

    pub(super) fn settings_advanced_stage(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let term = self.env.settings.terminal;
        let n = self.notifications.preferences;
        div()
            .rounded(px(8.))
            .bg(rgb(t.surface))
            .border_1()
            .border_color(rgb(t.subtle))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(self.toggle_setting_row(
                "settings-osc7",
                "OSC 7 终端目录跟踪",
                None,
                "同步终端目录并显示目录状态；新建或重连时按此配置安装目录 Hook。",
                term.remote_shell_integration_enabled,
                false,
                cx.listener(|v, _, _, cx| v.toggle_osc7_setting(cx)),
            ))
            .child(
                div()
                    .border_t_1()
                    .border_color(rgb(t.subtle))
                    .child(self.toggle_setting_row(
                        "settings-history-free",
                        "禁用 Bash 历史记录",
                        Some("实验功能"),
                        "仅对新建和重连的终端生效，不记录新命令且不清除已有历史。",
                        term.history_free_bash_enabled,
                        false,
                        cx.listener(move |v, _, _, cx| {
                            v.save_settings(
                                Setting::Terminal(TerminalSettings {
                                    history_free_bash_enabled: !term.history_free_bash_enabled,
                                    ..term
                                }),
                                cx,
                            );
                        }),
                    )),
            )
            .children(ActivityProtocol::ALL.map(|protocol| {
                let (id, label, description) = match protocol {
                    ActivityProtocol::Osc7501 => (
                        "settings-osc7501",
                        "OSC 7501 任务状态",
                        "根据程序上报的任务状态，在工作区标签上显示运行标记。",
                    ),
                    ActivityProtocol::Osc133 => (
                        "settings-osc133",
                        "OSC 133 命令状态",
                        "当 Shell 报告命令开始执行时，在工作区标签上显示运行标记。",
                    ),
                    ActivityProtocol::Osc9_4 => (
                        "settings-osc9-4",
                        "OSC 9;4 应用进度",
                        "根据应用上报的进度，在工作区标签上显示运行标记，不显示百分比。",
                    ),
                };
                let enabled = self.app_settings.workspace.activity_enabled(protocol);
                div()
                    .border_t_1()
                    .border_color(rgb(t.subtle))
                    .child(self.toggle_setting_row(
                        id,
                        label,
                        None,
                        description,
                        enabled,
                        false,
                        cx.listener(move |v, _, _, cx| {
                            v.save_settings(Setting::Activity(protocol, !enabled), cx);
                        }),
                    ))
            }))
            .child(
                div()
                    .border_t_1()
                    .border_color(rgb(t.subtle))
                    .child(self.toggle_setting_row(
                        "settings-notify-enabled",
                        "终端通知",
                        Some("实验功能"),
                        "接收 BEL / OSC 9 / OSC 777 提醒，切到其他工作区或应用后发送系统通知。",
                        n.enabled,
                        false,
                        cx.listener(move |v, _, _, cx| {
                            v.save_notifications(NotificationChange::Enabled(!n.enabled), cx);
                        }),
                    )),
            )
            .child(
                div()
                    .border_t_1()
                    .border_color(rgb(t.subtle))
                    .child(self.toggle_setting_row(
                        "settings-notify-body",
                        "显示通知正文",
                        None,
                        "关闭时仅显示来源与通用提醒，避免在系统锁屏上暴露终端输出。",
                        n.body,
                        !n.enabled,
                        cx.listener(move |v, _, _, cx| {
                            if n.enabled {
                                v.save_notifications(NotificationChange::Body(!n.body), cx);
                            }
                        }),
                    )),
            )
            .into_any_element()
    }

    pub(super) fn settings_about_stage(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let auto_check = self.app_settings.updates.auto_check_on_startup;
        let hero = div()
            .rounded(px(9.))
            .bg(t.block_header_background(false))
            .border_1()
            .border_color(rgb(t.border))
            .p(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .size(px(size::ICON_LG * 2.))
                    .rounded(px(radius::LG))
                    .bg(rgb(t.control_bg()))
                    .border_1()
                    .border_color(rgb(t.border))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .font_family(mono())
                    .typo(Type::DISPLAY)
                    .text_color(rgb(t.text_strong))
                    .child(">")
                    .child(div().text_color(rgb(t.accent)).child("_")),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .line_height(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.text_strong))
                                    .child(crate::APP_TITLE),
                            )
                            .child(
                                div()
                                    .px(px(6.))
                                    .py(px(1.))
                                    .rounded_full()
                                    .bg(rgb(t.accent_bg))
                                    .font_family(mono())
                                    .text_size(px(10.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.accent))
                                    .child(format!("v{}", env!("CARGO_PKG_VERSION"))),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .line_height(px(14.))
                            .text_color(rgb(t.muted))
                            .child("原生 GPUI 桌面工作台 · 纯 Rust SSH / SFTP / 远程 API 运行时"),
                    ),
            );

        let mut info_card = div()
            .rounded(px(8.))
            .bg(rgb(t.surface))
            .border_1()
            .border_color(rgb(t.subtle))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(34.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(t.muted))
                            .child("运行环境"),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(t.text))
                            .child(self.env.title()),
                    ),
            )
            .child(
                div()
                    .border_t_1()
                    .border_color(rgb(t.subtle))
                    .h(px(34.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(t.muted))
                            .child("工作区协议"),
                    )
                    .child(
                        div()
                            .font_family(mono())
                            .text_size(px(11.))
                            .text_color(rgb(t.text))
                            .child("schemaVersion 10 · 双向兼容"),
                    ),
            );

        if self.env.remote.is_none() {
            info_card = info_card.child(div().border_t_1().border_color(rgb(t.subtle)).child(
                self.toggle_setting_row(
                    "settings-auto-update",
                    "启动时自动检查更新",
                    None,
                    "偏好保存在当前配置目录的 device/updates.json",
                    auto_check,
                    false,
                    cx.listener(move |v, _, _, cx| v.save_update_preference(!auto_check, cx)),
                ),
            ));
        }

        div()
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(hero)
            .child(info_card)
            .into_any_element()
    }
}
