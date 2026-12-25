//! Security, Advanced, Notifications, General, and About sections of System Settings.
use super::{
    Setting,
    editor::{CREDENTIAL_PRESETS, SettingsEditor, TERMINAL_LOCK_PRESETS, format_lock_badge},
};
use crate::{theme::mono, ui::icon, workbench::Workbench};
use gpui::{prelude::*, *};
use qterm_core::domain::settings::TerminalSettings;
use qterm_runtime::notifications::Change as NotificationChange;

impl Workbench {
    pub(super) fn settings_security_stage(
        &self,
        ed: &SettingsEditor,
        a11y: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme();
        let card = |field_index: usize,
                    title: &'static str,
                    presets: &[(&'static str, &'static str)],
                    cx: &mut Context<Self>| {
            let field = &ed.fields[field_index];
            let active = ed.active_field == Some(field_index);
            let value = field.value().trim().to_owned();
            let badge_text = format_lock_badge(&value);
            let enabled = !value.is_empty();
            let mut chips = div().flex().flex_wrap().gap(px(4.));
            for (ci, &(label, preset_val)) in presets.iter().enumerate() {
                let selected = value == preset_val;
                chips = chips.child(
                    div()
                        .id(("sec-preset", field_index * 16 + ci))
                        .role(Role::Button)
                        .aria_label(format!("{title} · {label}"))
                        .aria_selected(selected)
                        .h(px(23.))
                        .px(px(8.))
                        .rounded(px(5.))
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .text_size(px(10.5))
                        .font_weight(if selected {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .bg(rgb(if selected { t.accent_bg } else { t.raised }))
                        .border_1()
                        .border_color(rgb(if selected {
                            t.group_heading_border()
                        } else {
                            t.subtle
                        }))
                        .text_color(rgb(if selected { t.accent } else { t.muted }))
                        .hover(move |s| {
                            s.bg(rgb(if selected { t.accent_bg } else { t.hover }))
                                .text_color(rgb(if selected { t.accent } else { t.text_strong }))
                        })
                        .child(label)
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
                        })),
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
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(7.))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(t.text_strong))
                                        .child(title),
                                )
                                .child(
                                    div()
                                        .px(px(6.))
                                        .py(px(1.))
                                        .rounded_full()
                                        .bg(rgb(if enabled { t.accent_bg } else { t.raised }))
                                        .text_size(px(9.5))
                                        .font_family(mono())
                                        .text_color(rgb(if enabled { t.accent } else { t.dim }))
                                        .child(badge_text),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .child(
                                    div()
                                        .h(px(25.))
                                        .rounded(px(5.))
                                        .bg(rgb(t.control_bg()))
                                        .border_1()
                                        .border_color(rgb(if active { t.focus } else { t.border }))
                                        .flex()
                                        .items_center()
                                        .child(self.compact_numeric_input(
                                            field_index,
                                            field,
                                            active,
                                            68.,
                                            a11y,
                                            cx,
                                        )),
                                )
                                .child(div().text_size(px(10.)).text_color(rgb(t.dim)).child("秒")),
                        ),
                )
                .child(chips)
        };

        div()
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(card(3, "凭证库自动锁定", &CREDENTIAL_PRESETS, cx))
            .child(card(4, "工作区空闲自动锁定", &TERMINAL_LOCK_PRESETS, cx))
            .child(
                div()
                    .px(px(11.))
                    .py(px(8.))
                    .rounded(px(7.))
                    .bg(rgb(t.canvas))
                    .border_1()
                    .border_color(rgb(t.subtle))
                    .text_size(px(10.))
                    .line_height(px(15.5))
                    .text_color(rgb(t.muted))
                    .child("凭证库有效期从解锁起算，普通操作不续期；工作区空闲锁由键盘、点击与滚轮续期，启用前须先设置主密码。"),
            )
            .into_any_element()
    }

    pub(super) fn settings_advanced_stage(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let term = self.env.settings.terminal;
        div()
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(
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
                        "自动同步本地与远程当前工作目录，不修改远程 Shell 配置文件",
                        term.remote_shell_integration_enabled,
                        false,
                        cx.listener(|v, _, _, cx| v.toggle_osc7_setting(cx)),
                    ))
                    .child(div().border_t_1().border_color(rgb(t.subtle)).child(
                        self.toggle_setting_row(
                            "settings-history-free",
                            "禁用 Bash 历史记录",
                            Some("实验"),
                            "仅作用于新会话命令，不清除已有历史，也不影响服务器审计日志",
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
                        ),
                    )),
            )
            .child(
                div()
                    .px(px(11.))
                    .py(px(8.))
                    .rounded(px(7.))
                    .bg(rgb(t.canvas))
                    .border_1()
                    .border_color(rgb(t.subtle))
                    .text_size(px(10.))
                    .line_height(px(15.5))
                    .text_color(rgb(t.muted))
                    .child("修改后自动保存，对之后新建或重连的本地与 SSH 终端会话生效。"),
            )
            .into_any_element()
    }

    pub(super) fn settings_notifications_stage(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let n = self.notifications.preferences;
        div()
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(
                div()
                    .rounded(px(8.))
                    .bg(rgb(t.surface))
                    .border_1()
                    .border_color(rgb(t.subtle))
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(self.toggle_setting_row(
                        "settings-notify-enabled",
                        "系统通知与未读标记",
                        None,
                        "后台标签收到 BEL、OSC 9 或 OSC 777 时展示红点与系统提醒",
                        n.enabled,
                        false,
                        cx.listener(move |v, _, _, cx| {
                            v.save_notifications(NotificationChange::Enabled(!n.enabled), cx);
                        }),
                    ))
                    .child(div().border_t_1().border_color(rgb(t.subtle)).child(
                        self.toggle_setting_row(
                            "settings-notify-body",
                            "在通知中显示正文内容",
                            None,
                            "默认隐藏正文，避免在锁屏界面暴露终端输出内容",
                            n.body,
                            !n.enabled,
                            cx.listener(move |v, _, _, cx| {
                                v.save_notifications(NotificationChange::Body(!n.body), cx);
                            }),
                        ),
                    )),
            )
            .child(
                div()
                    .px(px(11.))
                    .py(px(8.))
                    .rounded(px(7.))
                    .bg(rgb(t.canvas))
                    .border_1()
                    .border_color(rgb(t.subtle))
                    .text_size(px(10.))
                    .line_height(px(15.5))
                    .text_color(rgb(t.muted))
                    .child("通知设置保存在本设备，与旧版桌面端共享同一偏好文件。"),
            )
            .into_any_element()
    }

    pub(super) fn settings_general_stage(&self, _cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let rows = [
            ("配置根目录", self.host.root.display().to_string()),
            (
                "共享数据",
                self.host.root.join("data").display().to_string(),
            ),
            (
                "设备设置",
                self.host.root.join("device").display().to_string(),
            ),
            (
                "临时缓存",
                self.host.root.join("cache").display().to_string(),
            ),
        ];
        let mut card = div()
            .rounded(px(8.))
            .bg(rgb(t.surface))
            .border_1()
            .border_color(rgb(t.subtle))
            .overflow_hidden()
            .flex()
            .flex_col();
        for (i, (label, path)) in rows.into_iter().enumerate() {
            card = card.child(
                div()
                    .when(i > 0, |d| d.border_t_1().border_color(rgb(t.subtle)))
                    .h(px(34.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .w(px(76.))
                            .flex_shrink_0()
                            .text_size(px(10.5))
                            .text_color(rgb(t.muted))
                            .child(label),
                    )
                    .child(
                        div()
                            .id(("settings-path", i))
                            .tooltip(crate::ui::tip(path.clone(), t))
                            .flex_1()
                            .min_w_0()
                            .font_family(mono())
                            .text_size(px(10.5))
                            .text_color(rgb(t.text))
                            .truncate()
                            .child(path),
                    ),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(card)
            .child(
                div()
                    .px(px(11.))
                    .py(px(8.))
                    .rounded(px(7.))
                    .bg(rgb(t.canvas))
                    .border_1()
                    .border_color(rgb(t.subtle))
                    .text_size(px(10.))
                    .line_height(px(15.5))
                    .text_color(rgb(t.muted))
                    .child("切换配置目录将在重启后生效，原有文件会完整保留。可先创建独立备份再按需合并连接与凭证。"),
            )
            .into_any_element()
    }

    pub(super) fn settings_about_stage(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme();
        let auto_check = self.env.settings.updates.auto_check_on_startup;
        let hero = div()
            .rounded(px(9.))
            .bg(t.block_header_background(false))
            .border_1()
            .border_color(rgb(t.border))
            .p(px(13.))
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .size(px(38.))
                    .rounded(px(9.))
                    .bg(rgb(t.accent_bg))
                    .border_1()
                    .border_color(rgb(t.group_heading_border()))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_shrink_0()
                    .child(icon("terminal", 19., t.signature)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.text_strong))
                                    .child("Qterm GPUI"),
                            )
                            .child(
                                div()
                                    .px(px(6.))
                                    .py(px(1.))
                                    .rounded_full()
                                    .bg(rgb(t.accent_bg))
                                    .font_family(mono())
                                    .text_size(px(9.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.accent))
                                    .child(format!("v{}", env!("CARGO_PKG_VERSION"))),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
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
                            .text_size(px(10.5))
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
                            .text_size(px(10.5))
                            .text_color(rgb(t.muted))
                            .child("工作区协议"),
                    )
                    .child(
                        div()
                            .font_family(mono())
                            .text_size(px(10.5))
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
                    "偏好保存在本机 device/updates.json（与旧版桌面端共享）",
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
