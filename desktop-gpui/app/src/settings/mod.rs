//! System settings domain preferences, persistence orchestration, and dialog entrypoints.
mod appearance_view;
pub(crate) mod controls;
pub mod editor;
mod general_view;
pub mod merge;
mod merge_steps_view;
mod merge_view;
mod sections_view;
mod view;

use crate::{
    dialogs::Dialog,
    settings::editor::{SettingsEditor, SettingsTab},
    theme::FontPreset,
    workbench::Workbench,
    workspace::stage::SwitchEffect,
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
use qterm_runtime::Desktop;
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
pub(crate) enum Setting {
    Appearance(AppTheme, SwitchEffect),
    Typography(AppearanceSettings, FontPreset),
    Security(SecuritySettings),
    Terminal(TerminalSettings),
    Updates(UpdateSettings),
}

impl Setting {
    fn request(self) -> Option<(&'static str, Value)> {
        let theme_name = |theme| match theme {
            AppTheme::Cyberpunk => "cyberpunk",
            AppTheme::Dark => "dark",
            AppTheme::Light => "light",
        };
        Some(match self {
            Self::Appearance(theme, _) => {
                ("/settings/appearance", json!({"theme": theme_name(theme)}))
            }
            Self::Typography(a, _) => (
                "/settings/appearance",
                json!({
                    "theme": theme_name(a.theme),
                    "terminalFontSize": a.terminal_font_size,
                    "fileBrowserFontSize": a.file_browser_font_size,
                    "gitFontSize": a.git_font_size
                }),
            ),
            Self::Security(s) => (
                "/settings/security",
                json!({
                    "credentialAutoLockAfterSeconds": s.credential_auto_lock_after_seconds,
                    "terminalAutoLockAfterSeconds": s.terminal_auto_lock_after_seconds
                }),
            ),
            Self::Terminal(t) => (
                "/settings/terminal",
                json!({
                    "remoteShellIntegrationEnabled": t.remote_shell_integration_enabled,
                    "historyFreeBashEnabled": t.history_free_bash_enabled
                }),
            ),
            Self::Updates(_) => return None,
        })
    }

    fn local(self, h: &Desktop) -> Result<(), String> {
        match self {
            Self::Appearance(theme, _) => h.appearance.save(AppearanceSettingsPatch {
                theme,
                ..Default::default()
            }),
            Self::Typography(a, _) => h.appearance.save(AppearanceSettingsPatch {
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

    pub(crate) fn save_settings(&mut self, setting: Setting, cx: &mut Context<Self>) {
        if self.env.remote.is_some()
            && let Some((path, data)) = setting.request()
        {
            self.api(
                cx,
                move |client| {
                    Box::pin(async move { Preferences::parse(&client.put(path, data).await?) })
                },
                move |v, next, cx| {
                    v.env.settings = next;
                    v.sync_settings_editor("已保存服务器设置", Some(setting), cx);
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
                        v.sync_settings_editor("设置保存失败，请检查配置目录", None, cx);
                    }
                    return;
                }
                let Some(local) = v.environment(id) else {
                    return;
                };
                match setting {
                    Setting::Terminal(t) => local.settings.terminal = t,
                    Setting::Appearance(theme, _) => local.settings.appearance.theme = theme,
                    Setting::Typography(a, _) => local.settings.appearance = a,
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
                    v.sync_settings_editor("已保存本机设置", Some(setting), cx);
                }
            });
        })
        .detach();
    }

    fn sync_settings_editor(
        &mut self,
        message: &str,
        saved: Option<Setting>,
        cx: &mut Context<Self>,
    ) {
        let (message, saved) = if let Some(Setting::Appearance(_, effect)) = saved
            && effect != self.stage_motion.effect
        {
            if effect.save(&self.host.root).is_ok() {
                self.stage_motion.effect = effect;
                ("已保存外观设置", saved)
            } else {
                ("无法保存切换动画，请检查本机配置目录", None)
            }
        } else {
            (message, saved)
        };
        if let Some(Setting::Typography(_, preset)) = saved {
            crate::theme::set_font_preset(preset);
            crate::theme::save_font_preset(&self.host.root, preset);
        }
        if let Some(dialog) = self.dialogs.last_mut()
            && let Some(editor) = dialog.settings_editor.as_mut()
        {
            if let Some(setting) = saved {
                editor.sync_saved(setting);
            }
            editor.set_feedback(message, saved.is_none());
            dialog.error = None;
            cx.notify();
            return;
        }
        self.message(message, cx);
    }

    pub fn settings(&mut self, cx: &mut Context<Self>) {
        self.settings_at(0, cx);
    }

    pub(crate) fn settings_at(&mut self, initial: usize, cx: &mut Context<Self>) {
        let local = self.env.remote.is_none();
        let tab = SettingsTab::from_index(initial, local);
        let active_root = if local {
            self.host.root.display().to_string()
        } else {
            "/data".to_owned()
        };
        let default_root = local
            .then(|| {
                crate::PROFILE
                    .default_root()
                    .ok()
                    .map(|p| p.display().to_string())
            })
            .flatten();
        let editor = SettingsEditor::new(
            self.env.settings,
            local,
            local && self.host.location_managed(),
            active_root,
            default_root,
            tab,
            self.stage_motion.effect,
        );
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
                .settings_editor(editor),
            cx,
        );
        if local {
            let host = self.host.clone();
            let job = self
                .host
                .handle
                .spawn_blocking(move || host.next_directory());
            cx.spawn(async move |this, cx| {
                if let Ok(Ok(next)) = job.await {
                    let _ = this.update(cx, |v, cx| {
                        if let Some(ed) = v
                            .dialogs
                            .last_mut()
                            .and_then(|d| d.settings_editor.as_mut())
                            && ed.local
                        {
                            ed.set_pending_root(next.display().to_string());
                            cx.notify();
                        }
                    });
                }
            })
            .detach();
        }
    }

    pub(crate) fn pick_settings_config_root(&mut self, cx: &mut Context<Self>) {
        if self.env.remote.is_some() || !self.host.location_managed() {
            return;
        }
        self.pick_paths(true, false, cx, |v, mut paths, cx| {
            let Some(path) = paths.drain(..).next() else {
                return;
            };
            if let Some(ed) = v
                .dialogs
                .last_mut()
                .and_then(|d| d.settings_editor.as_mut())
            {
                ed.set_field_value(5, &path.display().to_string());
                ed.clear_feedback();
            }
            cx.notify();
        });
    }

    pub(crate) fn apply_settings_general(&mut self, cx: &mut Context<Self>) {
        if self.env.remote.is_some() {
            return;
        }
        let Some(ed) = self
            .dialogs
            .last_mut()
            .and_then(|d| d.settings_editor.as_mut())
        else {
            return;
        };
        if !ed.location_managed {
            ed.set_feedback("当前目录由 --config-dir 指定，无法修改", true);
            cx.notify();
            return;
        }
        let raw = ed.fields[5].value().trim().to_owned();
        if raw.is_empty() {
            ed.set_feedback("配置目录路径不能为空", true);
            cx.notify();
            return;
        }
        let path = std::path::PathBuf::from(&raw);
        if !path.is_absolute() {
            ed.set_feedback("请输入绝对路径", true);
            cx.notify();
            return;
        }
        ed.clear_feedback();
        let host = self.host.clone();
        let job = self
            .host
            .handle
            .spawn_blocking(move || host.change_location(&path));
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                let Some(ed) = v
                    .dialogs
                    .last_mut()
                    .and_then(|d| d.settings_editor.as_mut())
                else {
                    return;
                };
                match result {
                    Ok(Ok(saved)) => {
                        let saved_display = saved.display().to_string();
                        ed.set_field_value(5, &saved_display);
                        ed.set_pending_root(saved_display.clone());
                        let msg = if saved_display == ed.active_root {
                            "已恢复当前配置目录"
                        } else {
                            "已保存配置目录，重启后生效"
                        };
                        ed.set_feedback(msg, false);
                    }
                    Ok(Err(err)) => ed.set_feedback(err, true),
                    Err(_) => ed.set_feedback("保存配置目录失败", true),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn apply_settings_appearance(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialogs.last_mut() else {
            return;
        };
        let Some(ed) = dialog.settings_editor.as_mut() else {
            return;
        };
        let setting = Setting::Appearance(ed.theme, ed.switch_effect);
        ed.clear_feedback();
        if ed.theme == self.env.settings.appearance.theme {
            // A device-only edit must not send an appearance patch to the server.
            self.sync_settings_editor("已保存外观设置", Some(setting), cx);
        } else {
            self.save_settings(setting, cx);
        }
    }

    pub(crate) fn apply_settings_typography(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialogs.last_mut() else {
            return;
        };
        let Some(ed) = dialog.settings_editor.as_mut() else {
            return;
        };
        let saved = self.env.settings.appearance;
        match ed.parse_typography(saved.theme) {
            Ok(next) => {
                ed.clear_feedback();
                let setting = Setting::Typography(next, ed.font_preset);
                if next == saved {
                    // The font preset is device-local, even in a remote workspace.
                    self.sync_settings_editor("已保存字体设置", Some(setting), cx);
                } else {
                    self.save_settings(setting, cx);
                }
            }
            Err((field_index, message)) => {
                ed.select_font_tab(field_index);
                ed.active_field = Some(field_index);
                ed.set_feedback(message, true);
                cx.notify();
            }
        }
    }

    pub(crate) fn apply_settings_security(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialogs.last_mut() else {
            return;
        };
        let Some(ed) = dialog.settings_editor.as_mut() else {
            return;
        };
        let next = match ed.parse_security() {
            Ok(next) => next,
            Err((field_index, message)) => {
                ed.active_field = Some(field_index);
                ed.set_feedback(message, true);
                cx.notify();
                return;
            }
        };
        if next.terminal_auto_lock_after_seconds.is_some()
            && self.env.remote.is_none()
            && !self
                .host
                .credentials
                .status()
                .is_ok_and(|st| st.initialized)
        {
            if let Some(ed) = self
                .dialogs
                .last_mut()
                .and_then(|d| d.settings_editor.as_mut())
            {
                ed.set_feedback("启用工作区空闲锁前请先设置凭证库主密码", true);
            }
            cx.notify();
            return;
        }
        if let Some(ed) = self
            .dialogs
            .last_mut()
            .and_then(|d| d.settings_editor.as_mut())
        {
            ed.clear_feedback();
        }
        self.save_settings(Setting::Security(next), cx);
    }

    pub(crate) fn toggle_osc7_setting(&mut self, cx: &mut Context<Self>) {
        let t = self.env.settings.terminal;
        let next = Setting::Terminal(TerminalSettings {
            remote_shell_integration_enabled: !t.remote_shell_integration_enabled,
            ..t
        });
        if t.remote_shell_integration_enabled {
            self.save_settings(next, cx);
        } else {
            let extra = if t.history_free_bash_enabled {
                "• Bash 启动失败会阻断连接；历史设置冲突会在终端显示警告"
            } else {
                "• 瞬态探测失败会自动重试一次，仍失败则继续普通终端连接"
            };
            self.show(
                Dialog::new("开启 OSC 7 终端目录跟踪")
                    .subtitle("本地与远程终端")
                    .description("Qterm 将跟踪 OSC 7 目录，在新建或重连时安装目录 Hook。")
                    .detail_card(format!(
                        "• 不会修改远程 .bashrc、Profile 或其他文件\n• 只缓存目标标识与 Shell 类型，不保存命令输出或凭据\n{extra}"
                    ))
                    .footer()
                    .danger_action("close", "取消", |_, _, _, _| {})
                    .primary_action("check", "确认开启", move |v, _, _, cx| {
                        v.save_settings(next, cx)
                    }),
                cx,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_theme_patch_omits_sizes_and_font_preset_stays_local() {
        let (path, theme) = Setting::Appearance(AppTheme::Light, SwitchEffect::Float)
            .request()
            .unwrap();
        assert_eq!(path, "/settings/appearance");
        assert_eq!(theme, json!({"theme": "light"}));
        let (path, fonts) = Setting::Typography(Default::default(), FontPreset::Studio)
            .request()
            .unwrap();
        assert_eq!(path, "/settings/appearance");
        assert_eq!(
            fonts,
            json!({
                "theme": "cyberpunk", "terminalFontSize": 13, "fileBrowserFontSize": 11, "gitFontSize": 11
            })
        );
    }

    #[test]
    fn server_snapshot_validates_both_timeout_and_panel_sizes() {
        let mut doc = json!({});
        for setting in [
            Setting::Security(Default::default()),
            Setting::Terminal(Default::default()),
            Setting::Typography(Default::default(), FontPreset::Modern),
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
