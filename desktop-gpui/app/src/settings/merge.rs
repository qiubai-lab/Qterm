//! 3-step Configuration Merge Wizard state machine and runtime orchestration.
use crate::{
    dialogs::{Dialog, Field},
    workbench::Workbench,
};
use gpui::{Context, ScrollHandle};
use qterm_core::domain::{
    auth::SecretText,
    configuration_merge::{MergeDetail, MergeOptions, MergeScan},
};
use qterm_runtime::configuration::{Preview, Source};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MergeStep {
    Source,
    Confirm,
    Done,
}

pub struct MergeWizard {
    pub target: String,
    pub step: MergeStep,
    pub busy: bool,
    pub show_details: bool,
    pub scan: Option<MergeScan>,
    pub source: Option<Arc<Mutex<Source>>>,
    pub options: MergeOptions,
    pub preview: Option<Preview>,
    pub password_field: Field,
    pub password_active: bool,
    pub credentials_verified: bool,
    pub verified_password: Option<String>,
    pub error: Option<String>,
    pub detail_scroll: ScrollHandle,
}

impl MergeWizard {
    pub fn new(target: String) -> Self {
        Self {
            target,
            step: MergeStep::Source,
            busy: false,
            show_details: false,
            scan: None,
            source: None,
            options: MergeOptions {
                connections: true,
                network: false,
                credentials: false,
            },
            preview: None,
            password_field: Field::new("来源配置主密码", String::new(), true),
            password_active: false,
            credentials_verified: false,
            verified_password: None,
            error: None,
            detail_scroll: Default::default(),
        }
    }

    pub fn set_scanned(&mut self, source: Source) {
        let scan = source.scan.clone();
        let has_conn = scan.connections.error.is_none() && scan.connections.count > 0;
        let has_net = has_conn && scan.network.error.is_none() && scan.network.count > 0;
        self.options = MergeOptions {
            connections: has_conn,
            network: has_net,
            credentials: false,
        };
        self.scan = Some(scan);
        self.source = Some(Arc::new(Mutex::new(source)));
        self.preview = None;
        self.credentials_verified = false;
        self.verified_password = None;
        self.password_field.take();
        self.password_active = false;
        self.error = None;
        self.busy = false;
    }

    pub fn needs_password(&self) -> bool {
        self.options.credentials
            && self
                .scan
                .as_ref()
                .is_some_and(|s| s.credentials.count > 0 && s.credentials.error.is_none())
            && !self.credentials_verified
    }

    pub fn summary_counts(&self) -> (usize, usize, usize) {
        let Some(preview) = &self.preview else {
            return (0, 0, 0);
        };
        let invalid = preview
            .details
            .iter()
            .filter(|d| d.outcome == "invalid")
            .count();
        let reused = preview
            .details
            .iter()
            .filter(|d| d.outcome == "skipped")
            .count();
        let added = preview.details.len().saturating_sub(invalid + reused);
        (added, reused, invalid)
    }

    pub fn sorted_details(&self) -> Vec<&MergeDetail> {
        let Some(preview) = &self.preview else {
            return Vec::new();
        };
        let mut list: Vec<_> = preview.details.iter().collect();
        list.sort_by_key(|d| usize::from(d.outcome != "invalid"));
        list
    }

    pub fn toggle_option(&mut self, key: MergeOptionKey) -> bool {
        let Some(scan) = &self.scan else {
            return false;
        };
        match key {
            MergeOptionKey::Connections => {
                if scan.connections.error.is_some() || scan.connections.count == 0 {
                    return false;
                }
                self.options.connections = !self.options.connections;
                if !self.options.connections {
                    self.options.network = false;
                }
            }
            MergeOptionKey::Network => {
                if !self.options.connections
                    || scan.network.error.is_some()
                    || scan.network.count == 0
                {
                    return false;
                }
                self.options.network = !self.options.network;
            }
            MergeOptionKey::Credentials => {
                if scan.credentials.error.is_some() || scan.credentials.count == 0 {
                    return false;
                }
                self.options.credentials = !self.options.credentials;
                if !self.options.credentials {
                    self.password_active = false;
                    self.error = None;
                } else if !self.credentials_verified {
                    self.password_active = true;
                    self.preview = None;
                    self.error = None;
                    return false;
                }
            }
        }
        self.error = None;
        true
    }

    pub fn current_field_mut(&mut self) -> Option<&mut Field> {
        (self.step == MergeStep::Confirm && self.needs_password() && self.password_active)
            .then_some(&mut self.password_field)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MergeOptionKey {
    Connections,
    Network,
    Credentials,
}

impl Workbench {
    pub(crate) fn open_merge_wizard(&mut self, cx: &mut Context<Self>) {
        if self.env.remote.is_some() {
            return;
        }
        let target = self.host.root.display().to_string();
        self.show(
            Dialog::new("合并配置")
                .subtitle("导入其他 Qterm 配置，保留当前数据")
                .merge_wizard(MergeWizard::new(target)),
            cx,
        );
    }

    pub(crate) fn merge_choose_source(&mut self, cx: &mut Context<Self>) {
        self.pick_paths(true, false, cx, |v, mut paths, cx| {
            let Some(dir) = paths.drain(..).next() else {
                return;
            };
            v.merge_scan_directory(dir, cx);
        });
    }

    fn merge_scan_directory(&mut self, directory: PathBuf, cx: &mut Context<Self>) {
        if let Some(w) = self
            .dialogs
            .last_mut()
            .and_then(|d| d.merge_wizard.as_mut())
        {
            w.busy = true;
            w.error = None;
        }
        cx.notify();
        let host = self.host.clone();
        let job = self
            .host
            .handle
            .spawn_blocking(move || host.scan(&directory));
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                let Some(w) = v.dialogs.last_mut().and_then(|d| d.merge_wizard.as_mut()) else {
                    return;
                };
                w.busy = false;
                match result {
                    Ok(Ok(source)) => w.set_scanned(source),
                    Ok(Err(err)) => w.error = Some(err),
                    Err(_) => w.error = Some("扫描来源配置目录失败".into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn merge_enter_confirm(&mut self, cx: &mut Context<Self>) {
        let can_advance = self
            .dialogs
            .last_mut()
            .and_then(|d| d.merge_wizard.as_mut())
            .is_some_and(|w| {
                if w.scan.is_none() || w.busy {
                    return false;
                }
                w.step = MergeStep::Confirm;
                w.show_details = false;
                w.error = None;
                true
            });
        if can_advance {
            self.merge_refresh_preview(cx);
        }
    }

    pub(crate) fn merge_verify_password(&mut self, cx: &mut Context<Self>) {
        let Some(w) = self
            .dialogs
            .last_mut()
            .and_then(|d| d.merge_wizard.as_mut())
        else {
            return;
        };
        let pwd = w.password_field.value().to_owned();
        if pwd.is_empty() {
            w.error = Some("请输入来源配置主密码".into());
            cx.notify();
            return;
        }
        w.verified_password = Some(pwd);
        w.error = None;
        self.merge_refresh_preview(cx);
    }

    pub(crate) fn merge_refresh_preview(&mut self, cx: &mut Context<Self>) {
        let Some(w) = self
            .dialogs
            .last_mut()
            .and_then(|d| d.merge_wizard.as_mut())
        else {
            return;
        };
        let Some(source) = w.source.clone() else {
            return;
        };
        let options = w.options;
        if !options.connections && !options.network && !options.credentials {
            w.preview = None;
            w.error = None;
            cx.notify();
            return;
        }
        let password = if options.credentials {
            let Some(pwd) = w.verified_password.clone() else {
                w.preview = None;
                w.password_active = true;
                cx.notify();
                return;
            };
            Some(SecretText::new(pwd))
        } else {
            None
        };
        w.busy = true;
        w.error = None;
        cx.notify();

        let host = self.host.clone();
        let job = self.host.handle.spawn_blocking(move || {
            let mut guard = source
                .lock()
                .map_err(|_| "合并会话状态异常，请重新选择目录".to_string())?;
            guard.preview_plan(&host, options, password)
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                let Some(w) = v.dialogs.last_mut().and_then(|d| d.merge_wizard.as_mut()) else {
                    return;
                };
                w.busy = false;
                match result {
                    Ok(Ok(preview)) => {
                        if options.credentials {
                            w.credentials_verified = true;
                            w.password_active = false;
                            w.password_field.take();
                        }
                        w.preview = Some(preview);
                        w.error = None;
                    }
                    Ok(Err(err)) => {
                        if options.credentials && !w.credentials_verified {
                            w.verified_password = None;
                            w.password_active = true;
                        }
                        w.preview = None;
                        w.error = Some(err);
                    }
                    Err(_) => {
                        w.preview = None;
                        w.error = Some("生成合并预览失败".into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn merge_commit(&mut self, cx: &mut Context<Self>) {
        let Some(w) = self
            .dialogs
            .last_mut()
            .and_then(|d| d.merge_wizard.as_mut())
        else {
            return;
        };
        if w.busy {
            return;
        }
        let (Some(source), Some(token)) = (
            w.source.clone(),
            w.preview
                .as_ref()
                .filter(|p| p.changed)
                .map(|p| p.token.clone()),
        ) else {
            return;
        };
        w.busy = true;
        w.error = None;
        cx.notify();

        let host = self.host.clone();
        let job = self.host.handle.spawn_blocking(move || {
            let mut guard = source.lock().map_err(|_| "合并会话状态异常".to_string())?;
            guard.commit_plan(&host, &token)?;
            host.profiles.list().map_err(|e| e.to_string())
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |v, cx| {
                match result {
                    Ok(Ok(profiles)) => {
                        v.env.profiles = profiles;
                        for tool in v.env.tools.values_mut() {
                            if tool.network.is_some() {
                                tool.initialized = false;
                            }
                        }
                        if let Some(w) = v.dialogs.last_mut().and_then(|d| d.merge_wizard.as_mut())
                        {
                            w.busy = false;
                            w.step = MergeStep::Done;
                            w.show_details = false;
                            w.verified_password = None;
                            w.error = None;
                        }
                    }
                    Ok(Err(err)) => {
                        if let Some(w) = v.dialogs.last_mut().and_then(|d| d.merge_wizard.as_mut())
                        {
                            w.busy = false;
                            w.error = Some(err);
                        }
                    }
                    Err(_) => {
                        if let Some(w) = v.dialogs.last_mut().and_then(|d| d.merge_wizard.as_mut())
                        {
                            w.busy = false;
                            w.error = Some("写入合并配置失败".into());
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{MergeOptionKey, MergeWizard};
    use qterm_core::domain::configuration_merge::{MergeCategoryStatus, MergeScan};

    #[test]
    fn toggling_connections_off_automatically_disables_network_rules() {
        let mut wizard = MergeWizard::new("/tmp/target".into());
        wizard.scan = Some(MergeScan {
            source: "/tmp/source".into(),
            connections: MergeCategoryStatus {
                count: 10,
                error: None,
            },
            network: MergeCategoryStatus {
                count: 4,
                error: None,
            },
            credentials: MergeCategoryStatus {
                count: 2,
                error: None,
            },
        });
        wizard.options.connections = true;
        wizard.options.network = true;

        assert!(wizard.toggle_option(MergeOptionKey::Connections));
        assert!(!wizard.options.connections);
        assert!(!wizard.options.network);
        assert!(!wizard.toggle_option(MergeOptionKey::Network));
    }
}
