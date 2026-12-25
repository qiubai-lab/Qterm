use crate::{
    dialogs::{
        Dialog,
        manager::{Manager, ManagerItem},
    },
    ui::ButtonTone,
    workbench::Workbench,
};
use gpui::Context;
use qterm_client::Error;
use qterm_core::{
    application::credential_lifecycle::{LockReason, Reschedule},
    domain::settings::{
        AppTheme, AppearanceSettings, AppearanceSettingsPatch, SecuritySettings, TerminalSettings,
        UpdateSettings,
    },
    ports::settings_repository::{
        AppearanceSettingsRepository, SettingsRepository, TerminalSettingsRepository,
        UpdateSettingsRepository,
    },
};
use qterm_runtime::{Desktop, notifications::Change as NotificationChange};
use serde_json::{Value, json};

#[derive(Default, Clone, Copy)]
pub struct Preferences {
    pub appearance: AppearanceSettings,
    pub security: SecuritySettings,
    pub terminal: TerminalSettings,
    pub updates: UpdateSettings,
}
impl Preferences {
    pub fn local(host: &Desktop, warning: &mut Option<String>) -> Self {
        let a = host.appearance.load();
        let s = host.security.load();
        let t = host.terminal.load();
        let u = host.updates.load();
        if (a.is_err() || s.is_err() || t.is_err() || u.is_err()) && warning.is_none() {
            *warning = Some("部分设置读取失败，已使用临时默认值".to_owned());
        }
        Self {
            appearance: a.ok().flatten().unwrap_or_default(),
            security: s.ok().flatten().unwrap_or_default(),
            terminal: t.ok().flatten().unwrap_or_default(),
            updates: u.ok().flatten().unwrap_or_default(),
        }
    }
    pub fn parse(root: &Value) -> Result<Self, Error> {
        let a = &root["appearance"];
        let s = &root["security"];
        let t = &root["terminal"];
        let theme = match a["theme"].as_str() {
            Some("light") => AppTheme::Light,
            Some("dark") => AppTheme::Dark,
            Some("cyberpunk") => AppTheme::Cyberpunk,
            _ => return Err(Error::Protocol),
        };
        let interval = |key: &str| {
            serde_json::from_value(s.get(key).ok_or(Error::Protocol)?.clone())
                .map_err(|_| Error::Protocol)
        };
        Ok(Self {
            appearance: AppearanceSettings {
                theme,
                terminal_font_size: serde_json::from_value(a["terminalFontSize"].clone())
                    .map_err(|_| Error::Protocol)?,
                file_browser_font_size: serde_json::from_value(a["fileBrowserFontSize"].clone())
                    .map_err(|_| Error::Protocol)?,
                git_font_size: serde_json::from_value(a["gitFontSize"].clone())
                    .map_err(|_| Error::Protocol)?,
            },
            security: SecuritySettings::new(
                interval("credentialAutoLockAfterSeconds")?,
                interval("terminalAutoLockAfterSeconds")?,
            )
            .map_err(|_| Error::Protocol)?,
            terminal: TerminalSettings {
                remote_shell_integration_enabled: t["remoteShellIntegrationEnabled"]
                    .as_bool()
                    .ok_or(Error::Protocol)?,
                history_free_bash_enabled: t["historyFreeBashEnabled"]
                    .as_bool()
                    .ok_or(Error::Protocol)?,
            },
            updates: UpdateSettings::default(),
        })
    }
}

#[derive(Clone, Copy)]
enum Setting {
    Appearance(AppearanceSettings),
    Security(SecuritySettings),
    Terminal(TerminalSettings),
    Updates(UpdateSettings),
}
impl Setting {
    fn request(self) -> Option<(&'static str, Value)> {
        Some(match self {
            Self::Appearance(a) => (
                "/settings/appearance",
                json!({
                    "theme":match a.theme{AppTheme::Cyberpunk=>"cyberpunk",AppTheme::Dark=>"dark",AppTheme::Light=>"light"},
                    "terminalFontSize":a.terminal_font_size,"fileBrowserFontSize":a.file_browser_font_size,"gitFontSize":a.git_font_size
                }),
            ),
            Self::Security(s) => (
                "/settings/security",
                json!({
                    "credentialAutoLockAfterSeconds":s.credential_auto_lock_after_seconds,"terminalAutoLockAfterSeconds":s.terminal_auto_lock_after_seconds
                }),
            ),
            Self::Terminal(t) => (
                "/settings/terminal",
                json!({
                    "remoteShellIntegrationEnabled":t.remote_shell_integration_enabled,"historyFreeBashEnabled":t.history_free_bash_enabled
                }),
            ),
            Self::Updates(_) => return None,
        })
    }
    fn local(self, h: &Desktop) -> Result<(), String> {
        match self {
            Self::Appearance(a) => h.appearance.save(AppearanceSettingsPatch {
                theme: a.theme,
                terminal_font_size: Some(a.terminal_font_size),
                file_browser_font_size: Some(a.file_browser_font_size),
                git_font_size: Some(a.git_font_size),
            }),
            Self::Security(s) => h.security.save(s),
            Self::Terminal(t) => h.terminal.save(t),
            Self::Updates(u) => h.updates.save(u),
        }
        .map_err(|_| "无法保存设置，请检查配置目录".to_string())
    }
}

fn duration(text: &str) -> Result<Option<u32>, ()> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    text.trim().parse::<u32>().map(Some).map_err(|_| ())
}

fn theme_label(theme: AppTheme) -> &'static str {
    match theme {
        AppTheme::Cyberpunk => "赛博朋克",
        AppTheme::Dark => "深色",
        AppTheme::Light => "浅色",
    }
}

impl Workbench {
    pub(crate) fn save_update_preference(
        &mut self,
        auto_check_on_startup: bool,
        cx: &mut Context<Self>,
    ) {
        self.save_settings(
            Setting::Updates(UpdateSettings {
                auto_check_on_startup,
            }),
            cx,
        );
    }

    fn save_settings(&mut self, setting: Setting, cx: &mut Context<Self>) {
        if self.env.remote.is_some()
            && let Some((path, data)) = setting.request()
        {
            self.api(
                cx,
                move |client| {
                    Box::pin(async move { Preferences::parse(&client.put(path, data).await?) })
                },
                |v, next, cx| {
                    v.env.settings = next;
                    v.message("已保存服务器设置", cx);
                },
            );
            return;
        }
        let id = self.env.id;
        let host = self.host.clone();
        let job = self
            .host
            .handle
            .spawn_blocking(move || setting.local(&host));
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                if !matches!(result, Ok(Ok(()))) {
                    if v.env.id == id {
                        v.message("设置保存失败", cx)
                    }
                    return;
                }
                let Some(local) = v.environment(id) else {
                    return;
                };
                match setting {
                    Setting::Terminal(t) => local.settings.terminal = t,
                    Setting::Appearance(a) => local.settings.appearance = a,
                    Setting::Updates(u) => local.settings.updates = u,
                    Setting::Security(s) => {
                        local.settings.security = s;
                        match v.host.credentials.reschedule(s) {
                            Reschedule::Schedule(next) => v.host.schedule_lock(Some(next)),
                            Reschedule::LockNow => {
                                v.host.credentials.lock(LockReason::Timeout);
                            }
                            Reschedule::None => {}
                        }
                    }
                }
                if v.env.id == id && !v.env.locked {
                    v.message("已保存本机设置", cx)
                }
            });
        })
        .detach();
    }

    pub fn settings(&mut self, cx: &mut Context<Self>) {
        self.settings_at(0, cx);
    }

    pub(crate) fn settings_at(&mut self, initial: usize, cx: &mut Context<Self>) {
        let a = self.env.settings.appearance;
        let s = self.env.settings.security;
        let t = self.env.settings.terminal;
        let n = self.notifications.preferences;
        let fmt_opt = |v: Option<u32>| v.map(|x| x.to_string()).unwrap_or_default();
        let fmt_secs = |v: Option<u32>| {
            v.map(|x| format!("{x} 秒"))
                .unwrap_or_else(|| "已关闭".to_owned())
        };

        let mut appearance_item = ManagerItem::new("settings", "外观与字号")
            .detail_title("外观主题与字号")
            .detail_subtitle(
                "内置赛博朋克、深色、浅色三套语义主题；修改后同步刷新全部终端、文件与 Git 面板。",
            )
            .meta("当前主题", theme_label(a.theme), false)
            .meta(
                "当前字号",
                format!(
                    "终端 {}px · 文件 {}px · Git {}px",
                    a.terminal_font_size.pixels(),
                    a.file_browser_font_size.pixels(),
                    a.git_font_size.pixels()
                ),
                true,
            )
            .field(
                "终端字号  10–32 px",
                a.terminal_font_size.pixels().to_string(),
            )
            .field(
                "文件浏览器字号  10–20 px",
                a.file_browser_font_size.pixels().to_string(),
            )
            .field(
                "Git 面板字号  10–20 px",
                a.git_font_size.pixels().to_string(),
            );
        for theme in [AppTheme::Cyberpunk, AppTheme::Dark, AppTheme::Light] {
            let tone = if theme == a.theme {
                ButtonTone::Primary
            } else {
                ButtonTone::Default
            };
            appearance_item = appearance_item.action(
                if theme == a.theme {
                    "check"
                } else {
                    "settings"
                },
                format!("应用{}", theme_label(theme)),
                tone,
                move |v, f, _, cx| {
                    let px = |i: usize| f[i].value().trim().parse::<u8>().unwrap_or(0);
                    let (Ok(terminal_font_size), Ok(file_browser_font_size), Ok(git_font_size)) =
                        (px(0).try_into(), px(1).try_into(), px(2).try_into())
                    else {
                        v.settings_at(0, cx);
                        v.message("字号超出范围（终端 10–32，文件/Git 10–20）", cx);
                        return;
                    };
                    v.save_settings(
                        Setting::Appearance(AppearanceSettings {
                            theme,
                            terminal_font_size,
                            file_browser_font_size,
                            git_font_size,
                        }),
                        cx,
                    );
                },
            );
        }
        if self.display.system.is_none() {
            appearance_item = appearance_item.action(
                "eye",
                if self.display.manual {
                    "关闭高对比度"
                } else {
                    "高对比度"
                },
                ButtonTone::Default,
                |v, _, _, cx| v.toggle_contrast(cx),
            );
        }

        let security_item = ManagerItem::new("lock", "自动锁定")
            .detail_title("设备安全与自动锁定")
            .detail_subtitle("配置凭证库解锁有效期与工作区空闲自动锁定策略（60–86400 秒，留空关闭）。")
            .meta(
                "凭证库有效期",
                fmt_secs(s.credential_auto_lock_after_seconds),
                false,
            )
            .meta(
                "工作区空闲锁",
                fmt_secs(s.terminal_auto_lock_after_seconds),
                false,
            )
            .detail_notice("凭证库有效期从最近一次解锁开始计时，普通操作不续期；工作区空闲锁由键盘、点击与滚轮续期，锁定前须已初始化主密码。")
            .field(
                "凭证库解锁后自动锁定（秒）",
                fmt_opt(s.credential_auto_lock_after_seconds),
            )
            .field(
                "工作区空闲后自动锁定（秒）",
                fmt_opt(s.terminal_auto_lock_after_seconds),
            )
            .action("save", "保存安全策略", ButtonTone::Primary, |v, f, _, cx| {
                let parse = || {
                    SecuritySettings::new(duration(f[0].value())?, duration(f[1].value())?)
                        .map_err(|_| ())
                };
                let Ok(next) = parse() else {
                    v.settings_at(1, cx);
                    v.message("请输入 60–86400 的整数或留空", cx);
                    return;
                };
                if next.terminal_auto_lock_after_seconds.is_some()
                    && v.env.remote.is_none()
                    && !v.host.credentials.status().is_ok_and(|st| st.initialized)
                {
                    v.settings_at(1, cx);
                    v.message("启用工作区空闲锁前请先设置凭证库主密码", cx);
                    return;
                }
                v.save_settings(Setting::Security(next), cx);
            });

        let shell_item = ManagerItem::new("terminal", "终端与 Shell")
            .detail_title("终端协议与 Shell 集成")
            .detail_subtitle("以下开关对后续新建的本地与 SSH 会话生效。")
            .meta(
                "OSC 7 目录跟踪",
                if t.remote_shell_integration_enabled {
                    "已开启"
                } else {
                    "已关闭"
                },
                false,
            )
            .meta(
                "Bash 无历史模式",
                if t.history_free_bash_enabled {
                    "已开启"
                } else {
                    "已关闭"
                },
                false,
            )
            .action(
                "terminal",
                if t.remote_shell_integration_enabled {
                    "关闭远程 Shell 集成"
                } else {
                    "开启远程 Shell 集成"
                },
                ButtonTone::Primary,
                move |v, _, _, cx| {
                    v.save_settings(
                        Setting::Terminal(TerminalSettings {
                            remote_shell_integration_enabled: !t.remote_shell_integration_enabled,
                            ..t
                        }),
                        cx,
                    );
                },
            )
            .action(
                "history",
                if t.history_free_bash_enabled {
                    "关闭 Bash 无历史"
                } else {
                    "开启 Bash 无历史"
                },
                ButtonTone::Default,
                move |v, _, _, cx| {
                    v.save_settings(
                        Setting::Terminal(TerminalSettings {
                            history_free_bash_enabled: !t.history_free_bash_enabled,
                            ..t
                        }),
                        cx,
                    );
                },
            );

        let notify_item = ManagerItem::new("bell", "终端通知")
            .detail_title("终端通知与隐私")
            .detail_subtitle("本设备全局生效，控制 BEL、OSC 9 与 OSC 777 的未读标记及系统通知。")
            .meta("系统通知与未读", if n.enabled { "已开启" } else { "已关闭" }, false)
            .meta(
                "通知正文内容",
                if n.body {
                    "显示正文"
                } else {
                    "隐藏正文（仅提示工作区）"
                },
                false,
            )
            .detail_notice("新配置默认隐藏正文，避免在系统锁屏界面暴露终端输出内容；已有明确偏好会与旧版共享配置文件沿用。")
            .action(
                "bell",
                if n.enabled {
                    "关闭终端通知"
                } else {
                    "开启终端通知"
                },
                ButtonTone::Primary,
                move |v, _, _, cx| v.save_notifications(NotificationChange::Enabled(!n.enabled), cx),
            )
            .action(
                "eye",
                if n.body {
                    "改为隐藏正文"
                } else {
                    "改为显示正文"
                },
                ButtonTone::Default,
                move |v, _, _, cx| v.save_notifications(NotificationChange::Body(!n.body), cx),
            );

        let mut manager = Manager::new("没有可用设置项", "")
            .item(appearance_item)
            .item(security_item)
            .item(shell_item)
            .item(notify_item);

        if self.env.remote.is_none() {
            let root = self.host.root.display().to_string();
            let config_item = ManagerItem::new("files", "配置与备份")
                .detail_title("本机配置目录、备份与合并")
                .detail_subtitle(
                    "GPUI 预览版默认与旧版配置根隔离，支持独立备份及非破坏性配置合并。",
                )
                .meta("当前配置根", root, true)
                .meta("目录结构", "data/ · device/ · cache/", true)
                .action(
                    "files",
                    "管理目录与备份",
                    ButtonTone::Primary,
                    |v, _, _, cx| v.configuration(cx),
                )
                .action(
                    "externalLink",
                    "在文件管理器打开",
                    ButtonTone::Default,
                    |v, _, _, cx| cx.reveal_path(&v.host.root),
                );
            manager = manager.item(config_item);
        }

        let auto_check = self.env.settings.updates.auto_check_on_startup;
        let mut about_item = ManagerItem::new("help", "更新与关于")
            .detail_title(format!("Qterm GPUI  v{}", env!("CARGO_PKG_VERSION")))
            .detail_subtitle("原生 GPUI 桌面工作台 · 纯 Rust SSH / SFTP / 远程 API 运行时")
            .meta("运行环境", self.env.title(), false)
            .meta("工作区协议", "schemaVersion 10（与旧版双向兼容）", true)
            .meta(
                "启动检查更新",
                if auto_check { "已开启" } else { "已关闭" },
                false,
            )
            .detail_notice(
                "更新检测偏好保存在本机 device/updates.json，与旧版桌面端共享同一 schema v1 格式。",
            );
        if self.env.remote.is_none() {
            about_item = about_item.action(
                "refresh",
                if auto_check {
                    "关闭启动检查更新"
                } else {
                    "开启启动检查更新"
                },
                ButtonTone::Primary,
                move |v, _, _, cx| v.save_update_preference(!auto_check, cx),
            );
        }
        about_item = about_item.action(
            "help",
            "查看使用指南",
            ButtonTone::Default,
            |v, _, _, cx| v.about(cx),
        );
        manager = manager.item(about_item).initial_item(initial);

        self.show(
            Dialog::new("系统设置")
                .subtitle(format!("当前环境：{}", self.env.title()))
                .status_pill(
                    if self.env.remote.is_some() {
                        "远程服务"
                    } else {
                        "本机"
                    },
                    self.env.remote.is_some(),
                )
                .manager(manager),
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn server_snapshot_validates_both_timeout_and_panel_sizes() {
        let mut doc = json!({});
        for setting in [
            Setting::Security(Default::default()),
            Setting::Terminal(Default::default()),
            Setting::Appearance(Default::default()),
        ] {
            let (path, data) = setting.request().expect("remote setting payload");
            doc[path.rsplit('/').next().unwrap()] = data;
        }
        assert_eq!(
            Preferences::parse(&doc).unwrap().security,
            SecuritySettings::default()
        );
        doc["security"]["terminalAutoLockAfterSeconds"] = json!(59);
        assert!(Preferences::parse(&doc).is_err());
        doc["security"]["terminalAutoLockAfterSeconds"] = Value::Null;
        doc["appearance"]["fileBrowserFontSize"] = json!(23);
        assert!(Preferences::parse(&doc).is_err());
    }
}
