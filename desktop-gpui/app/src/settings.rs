use crate::{dialogs::Dialog, workbench::Workbench};
use gpui::Context;
use qterm_client::Error;
use qterm_core::{
    application::credential_lifecycle::{LockReason, Reschedule},
    domain::settings::{
        AppTheme, AppearanceSettings, AppearanceSettingsPatch, SecuritySettings, TerminalSettings,
    },
    ports::settings_repository::{
        AppearanceSettingsRepository, SettingsRepository, TerminalSettingsRepository,
    },
};
use qterm_runtime::Desktop;
use serde_json::{Value, json};

#[derive(Default, Clone, Copy)]
pub struct Preferences {
    pub appearance: AppearanceSettings,
    pub security: SecuritySettings,
    pub terminal: TerminalSettings,
}
impl Preferences {
    pub fn local(host: &Desktop, warning: &mut Option<String>) -> Self {
        let a = host.appearance.load();
        let s = host.security.load();
        let t = host.terminal.load();
        if (a.is_err() || s.is_err() || t.is_err()) && warning.is_none() {
            *warning = Some("部分设置读取失败，已使用临时默认值".to_owned());
        }
        Self {
            appearance: a.ok().flatten().unwrap_or_default(),
            security: s.ok().flatten().unwrap_or_default(),
            terminal: t.ok().flatten().unwrap_or_default(),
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
        })
    }
}
#[derive(Clone, Copy)]
enum Setting {
    Appearance(AppearanceSettings),
    Security(SecuritySettings),
    Terminal(TerminalSettings),
}
impl Setting {
    fn request(self) -> (&'static str, Value) {
        match self {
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
        }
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

impl Workbench {
    fn save_settings(&mut self, setting: Setting, cx: &mut Context<Self>) {
        if self.env.remote.is_some() {
            let (path, data) = setting.request();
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
        let mut menu = Dialog::new("设置")
            .description(self.env.title())
            .action("settings", "外观与字号", |v, _, _, cx| {
                v.appearance_settings(cx)
            })
            .action("lock", "自动锁定", |v, _, _, cx| {
                v.security_settings(cx)
            })
            .action("terminal", "终端与 Shell", |v, _, _, cx| {
                v.shell_settings(cx)
            });
        if self.env.remote.is_none() {
            menu = menu.action("files", "配置目录、备份与合并", |v, _, _, cx| {
                v.configuration(cx)
            });
        }
        menu = menu.action("bell", "终端通知", |v, _, _, cx| {
            v.notification_settings(cx)
        });
        if self.display.system.is_none() {
            let label = if self.display.manual {
                "关闭高对比度（本窗口）"
            } else {
                "开启高对比度（本窗口）"
            };
            menu = menu.action("settings", label, |v, _, _, cx| v.toggle_contrast(cx));
        }
        self.show(
            menu.action("terminal", "使用指南与版本", |v, _, _, cx| {
                v.guide(cx)
            }),
            cx,
        );
    }
    fn appearance_settings(&mut self, cx: &mut Context<Self>) {
        let a = self.env.settings.appearance;
        let mut form = Dialog::new("外观与字号")
            .field("终端  10–32 px", a.terminal_font_size.pixels().to_string())
            .field(
                "文件  10–20 px",
                a.file_browser_font_size.pixels().to_string(),
            )
            .field("Git  10–20 px", a.git_font_size.pixels().to_string());
        for (theme, label) in [
            (AppTheme::Cyberpunk, "赛博朋克"),
            (AppTheme::Dark, "深色"),
            (AppTheme::Light, "浅色"),
        ] {
            form = form.action(
                if theme == a.theme {
                    "check"
                } else {
                    "settings"
                },
                format!("应用{label}主题与字号"),
                move |v, f, _, cx| {
                    let px = |i: usize| f[i].value().trim().parse::<u8>().unwrap_or(0);
                    let (Ok(terminal_font_size), Ok(file_browser_font_size), Ok(git_font_size)) =
                        (px(0).try_into(), px(1).try_into(), px(2).try_into())
                    else {
                        v.appearance_settings(cx);
                        v.message("字号超出范围", cx);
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
                    )
                },
            );
        }
        self.show(form, cx)
    }
    fn security_settings(&mut self, cx: &mut Context<Self>) {
        let s = self.env.settings.security;
        let fmt = |v: Option<u32>| v.map(|n| n.to_string()).unwrap_or_default();
        self.show(
            Dialog::new("自动锁定")
                .description("60–86400 秒，留空可关闭。工作区锁定需要先设置主密码。")
                .field(
                    "凭证库解锁后（秒）",
                    fmt(s.credential_auto_lock_after_seconds),
                )
                .field(
                    "工作区空闲后（秒）",
                    fmt(s.terminal_auto_lock_after_seconds),
                )
                .action("save", "保存", |v, f, _, cx| {
                    let parse = || {
                        SecuritySettings::new(duration(f[0].value())?, duration(f[1].value())?)
                            .map_err(|_| ())
                    };
                    let Ok(s) = parse() else {
                        v.security_settings(cx);
                        v.message("请输入 60–86400 的整数或留空", cx);
                        return;
                    };
                    if s.terminal_auto_lock_after_seconds.is_some()
                        && v.env.remote.is_none()
                        && !v.host.credentials.status().is_ok_and(|s| s.initialized)
                    {
                        v.message("请先设置凭证库主密码", cx);
                        return;
                    }
                    v.save_settings(Setting::Security(s), cx)
                }),
            cx,
        )
    }
    fn shell_settings(&mut self, cx: &mut Context<Self>) {
        let t = self.env.settings.terminal;
        let toggle = |v: bool| if v { "关闭" } else { "开启" };
        self.show(
            Dialog::new("终端与 Shell")
                .description("对后续新建的会话生效。")
                .action(
                    "terminal",
                    format!(
                        "{}远程 Shell 集成与目录跟踪",
                        toggle(t.remote_shell_integration_enabled)
                    ),
                    move |v, _, _, cx| {
                        v.save_settings(
                            Setting::Terminal(TerminalSettings {
                                remote_shell_integration_enabled: !t
                                    .remote_shell_integration_enabled,
                                ..t
                            }),
                            cx,
                        )
                    },
                )
                .action(
                    "history",
                    format!("{} Bash 无历史模式", toggle(t.history_free_bash_enabled)),
                    move |v, _, _, cx| {
                        v.save_settings(
                            Setting::Terminal(TerminalSettings {
                                history_free_bash_enabled: !t.history_free_bash_enabled,
                                ..t
                            }),
                            cx,
                        )
                    },
                ),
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
            let (path, data) = setting.request();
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
