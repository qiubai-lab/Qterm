//! System settings domain preferences, persistence orchestration, and dialog entrypoints.
mod appearance_view;
pub(crate) mod controls;
pub mod editor;
mod general_view;
pub mod merge;
mod merge_steps_view;
mod merge_view;
mod sections_view;
pub mod sync;
mod sync_view;
mod view;

use crate::{
    dialogs::Dialog,
    settings::editor::{SettingsEditor, SettingsTab},
    theme::FontPreset,
    workbench::Workbench,
    workspace::{stage::SwitchEffect, tabs::WorkspaceTabLayout},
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
use qterm_terminal::ActivityProtocol;
use serde_json::{Value, json};
use std::{
    fs,
    io::{self, Read},
    path::Path,
};

// Keep the original {"effect":"…"} format readable in both directions.
// Workspace tab preferences are stored together on this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct WorkspacePreferences {
    pub effect: SwitchEffect,
    pub layout: WorkspaceTabLayout,
    pub osc7501_enabled: bool,
    pub osc133_enabled: bool,
    pub osc9_4_enabled: bool,
}

impl Default for WorkspacePreferences {
    fn default() -> Self {
        Self {
            effect: SwitchEffect::default(),
            layout: WorkspaceTabLayout::default(),
            osc7501_enabled: true,
            osc133_enabled: true,
            osc9_4_enabled: true,
        }
    }
}

const WORKSPACE_FILE: &str = "workspace-switch-gpui.json";

impl WorkspacePreferences {
    pub(crate) fn activity_enabled(self, protocol: ActivityProtocol) -> bool {
        match protocol {
            ActivityProtocol::Osc7501 => self.osc7501_enabled,
            ActivityProtocol::Osc133 => self.osc133_enabled,
            ActivityProtocol::Osc9_4 => self.osc9_4_enabled,
        }
    }

    pub(crate) fn load(root: &Path) -> Self {
        fs::File::open(root.join("device").join(WORKSPACE_FILE))
            .ok()
            .and_then(|file| serde_json::from_reader(file.take(4096)).ok())
            .unwrap_or_default()
    }

    pub(crate) fn save(self, root: &Path) -> io::Result<()> {
        let dir = root.join("device");
        fs::create_dir_all(&dir)?;
        let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
        serde_json::to_writer(&mut temp, &self)?;
        temp.persist(dir.join(WORKSPACE_FILE))?;
        Ok(())
    }
}

/// Owned by the workbench, independently of which environment is active.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppPreferences {
    pub appearance: AppearanceSettings,
    pub font_preset: FontPreset,
    pub workspace: WorkspacePreferences,
    pub updates: UpdateSettings,
}

impl AppPreferences {
    pub fn load(host: &Desktop, warning: &mut Option<String>) -> Self {
        let appearance = host.appearance.load();
        let updates = host.updates.load();
        let font_preset = load_font_preset(&host.root);
        if (appearance.is_err() || updates.is_err() || font_preset.is_err()) && warning.is_none() {
            *warning = Some("部分本机设置读取失败，已使用临时默认值".to_owned());
        }
        Self {
            appearance: appearance.ok().flatten().unwrap_or_default(),
            font_preset: font_preset.unwrap_or_default(),
            workspace: WorkspacePreferences::load(&host.root),
            updates: updates.ok().flatten().unwrap_or_default(),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
struct FontPresetFile {
    preset: FontPreset,
}

fn load_font_preset(root: &std::path::Path) -> std::io::Result<FontPreset> {
    let path = root.join("device/font-preset-gpui.json");
    match std::fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice::<FontPresetFile>(&bytes)?.preset),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(FontPreset::default()),
        Err(e) => Err(e),
    }
}

fn save_font_preset(root: &std::path::Path, preset: FontPreset) -> std::io::Result<()> {
    let dir = root.join("device");
    std::fs::create_dir_all(&dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
    serde_json::to_writer(&mut temp, &FontPresetFile { preset })?;
    temp.persist(dir.join("font-preset-gpui.json"))?;
    Ok(())
}

/// Only these settings follow the local or remote session host.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnvironmentPreferences {
    pub security: SecuritySettings,
    pub terminal: TerminalSettings,
}

impl EnvironmentPreferences {
    pub fn local(host: &Desktop, warning: &mut Option<String>) -> Self {
        let security = host.security.load();
        let terminal = host.terminal.load();
        if (security.is_err() || terminal.is_err()) && warning.is_none() {
            *warning = Some("部分环境设置读取失败，已使用临时默认值".to_owned());
        }
        Self {
            security: security.ok().flatten().unwrap_or_default(),
            terminal: terminal.ok().flatten().unwrap_or_default(),
        }
    }

    pub fn parse(root: &Value) -> Result<Self, Error> {
        let s = &root["security"];
        let t = &root["terminal"];
        let interval = |key: &str| {
            serde_json::from_value(s.get(key).ok_or(Error::Protocol)?.clone())
                .map_err(|_| Error::Protocol)
        };
        Ok(Self {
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
pub(crate) enum Setting {
    Appearance(AppTheme, WorkspacePreferences),
    Activity(ActivityProtocol, bool),
    Typography(AppearanceSettings, FontPreset),
    Security(SecuritySettings),
    Terminal(TerminalSettings),
    Updates(UpdateSettings),
}

impl Setting {
    fn request(self) -> Option<(&'static str, Value)> {
        Some(match self {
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
            Self::Appearance(..) | Self::Activity(..) | Self::Typography(..) | Self::Updates(_) => {
                return None;
            }
        })
    }

    // Update the in-memory copy only after each corresponding file was committed.
    fn save_local(self, host: &Desktop, app: &mut AppPreferences) -> Result<(), &'static str> {
        const FAILED: &str = "设置保存失败，请检查本机配置目录";
        match self {
            Self::Appearance(theme, draft) => {
                // The appearance draft may predate an Advanced page save.
                let workspace = WorkspacePreferences {
                    effect: draft.effect,
                    layout: draft.layout,
                    ..app.workspace
                };
                if theme != app.appearance.theme {
                    host.appearance
                        .save(AppearanceSettingsPatch {
                            theme,
                            ..Default::default()
                        })
                        .map_err(|_| FAILED)?;
                    app.appearance.theme = theme;
                }
                if workspace != app.workspace {
                    workspace
                        .save(&host.root)
                        .map_err(|_| "无法保存工作区外观，请检查本机配置目录")?;
                    app.workspace = workspace;
                }
            }
            Self::Activity(protocol, enabled) => {
                let mut workspace = app.workspace;
                match protocol {
                    ActivityProtocol::Osc7501 => workspace.osc7501_enabled = enabled,
                    ActivityProtocol::Osc133 => workspace.osc133_enabled = enabled,
                    ActivityProtocol::Osc9_4 => workspace.osc9_4_enabled = enabled,
                }
                workspace.save(&host.root).map_err(|_| FAILED)?;
                app.workspace = workspace;
            }
            Self::Typography(mut sizes, preset) => {
                // A theme save may have completed while this edit was queued.
                sizes.theme = app.appearance.theme;
                if sizes != app.appearance {
                    host.appearance
                        .save(AppearanceSettingsPatch {
                            theme: sizes.theme,
                            terminal_font_size: Some(sizes.terminal_font_size),
                            file_browser_font_size: Some(sizes.file_browser_font_size),
                            git_font_size: Some(sizes.git_font_size),
                        })
                        .map_err(|_| FAILED)?;
                    app.appearance = sizes;
                }
                if preset != app.font_preset {
                    save_font_preset(&host.root, preset)
                        .map_err(|_| "无法保存字体预设，请检查本机配置目录")?;
                    app.font_preset = preset;
                }
            }
            Self::Security(s) => host.security.save(s).map_err(|_| FAILED)?,
            Self::Terminal(t) => host.terminal.save(t).map_err(|_| FAILED)?,
            Self::Updates(u) => {
                host.updates.save(u).map_err(|_| FAILED)?;
                app.updates = u;
            }
        }
        Ok(())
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
                    Box::pin(async move {
                        EnvironmentPreferences::parse(&client.put(path, data).await?)
                    })
                },
                move |v, next, cx| {
                    v.env.settings = next;
                    v.sync_settings_editor("已保存服务器设置", Some(setting), cx);
                },
            );
            return;
        }
        // Both pages patch appearance.json. Serialize local saves across environment switches.
        self.settings_queue.push_back((self.env.id, setting));
        if self.settings_queue.len() == 1 {
            self.save_next_local_setting(cx);
        }
    }

    fn save_next_local_setting(&mut self, cx: &mut Context<Self>) {
        let Some(&(id, setting)) = self.settings_queue.front() else {
            return;
        };
        let host = self.host.clone();
        let mut app = self.app_settings;
        let job = self.host.handle.spawn_blocking(move || {
            let result = setting.save_local(&host, &mut app);
            (app, result)
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                v.settings_queue.pop_front();
                let (app, outcome) = result.unwrap_or((v.app_settings, Err("本机设置保存失败")));
                if v.app_settings != app {
                    if let Setting::Activity(protocol, enabled) = setting {
                        for env in std::iter::once(&v.env).chain(&v.parked) {
                            for pane in env.panes.values() {
                                if let Some(session) = &pane.session {
                                    session.set_activity_enabled(protocol, enabled);
                                }
                            }
                        }
                    }
                    v.app_settings = app;
                    crate::theme::set_font_preset(app.font_preset);
                    cx.notify();
                }
                if outcome.is_ok()
                    && let Some(local) = v.environment(id)
                {
                    match setting {
                        Setting::Terminal(t) => local.settings.terminal = t,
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
                        _ => {}
                    }
                }
                if v.env.id == id && !v.env.locked {
                    match outcome {
                        Ok(()) => v.sync_settings_editor("已保存本机设置", Some(setting), cx),
                        Err(message) => v.sync_settings_editor(message, None, cx),
                    }
                }
                v.save_next_local_setting(cx);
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
            self.app_settings,
            self.env.settings.security,
            local,
            local && self.host.location_managed(),
            active_root,
            default_root,
            tab,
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
        self.read_sync_history(cx, |dialog, records| {
            if let Some(editor) = &mut dialog.settings_editor
                && editor.last_sync.is_none()
                && let Ok(records) = records
            {
                editor.last_sync = records.first().map(|h| h.time);
            }
        });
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
        let setting = Setting::Appearance(ed.theme, ed.workspace);
        ed.clear_feedback();
        self.save_settings(setting, cx);
    }

    pub(crate) fn apply_settings_typography(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialogs.last_mut() else {
            return;
        };
        let Some(ed) = dialog.settings_editor.as_mut() else {
            return;
        };
        let saved = self.app_settings.appearance;
        match ed.parse_typography(saved.theme) {
            Ok(next) => {
                ed.clear_feedback();
                let setting = Setting::Typography(next, ed.font_preset);
                self.save_settings(setting, cx);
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
mod tests;
