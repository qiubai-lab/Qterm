use crate::{
    dialogs::{Dialog, Field},
    workbench::Workbench,
};
use gpui::Context;
use qterm_client::Scope;
use qterm_core::{
    domain::{auth::SecretText, configuration_merge::MergeOptions, configuration_sync::*},
    infrastructure::persistence::configuration_sync::history,
};
use qterm_runtime::{
    account::{Account, profiles::Edit},
    configuration_sync::{Passwords, SyncSession},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Types,
    Verify,
    Preview,
    Done,
    History,
}

pub struct Wizard {
    pub step: Step,
    pub direction: Direction,
    pub options: MergeOptions,
    pub origin: String,
    pub session: Option<SyncSession>,
    pub error: Option<String>,
    pub history: Vec<History>,
    pub(crate) scroll: gpui::ScrollHandle,
    scope: Scope,
}
impl Drop for Wizard {
    fn drop(&mut self) {
        self.cancel();
    }
}
impl Wizard {
    pub fn cancel(&mut self) {
        self.session = None;
        self.scope.cancel();
    }
    pub fn can_next(&self) -> bool {
        match self.step {
            Step::Types => {
                self.options.connections || self.options.credentials || self.options.network
            }
            Step::Preview => self
                .session
                .as_ref()
                .is_some_and(|s| s.available() && !s.preview.rows.is_empty()),
            _ => true,
        }
    }
    pub fn change(&mut self, apply: impl FnOnce(&mut SyncSession)) {
        if let Some(s) = &mut self.session {
            apply(s);
            self.error = s.refresh().err();
        }
    }
}
fn passwords(d: &mut Dialog) {
    d.selected = 0;
    d.fields = ["本机主密码", "服务端连接密码", "服务端主密码"]
        .map(|label| Field::new(label, String::new(), true).required())
        .into();
}
impl Workbench {
    pub(super) fn load_sync_history(&mut self, cx: &mut Context<Self>) {
        let Some(server) = &self.env.remote else {
            return;
        };
        let origin = server.client.origin();
        let root = self.host.root.clone();
        let Some(layer) = self.dialogs.last().map(|d| d.layer_id) else {
            return;
        };
        let job = self
            .host
            .handle
            .spawn_blocking(move || history(&root, &origin));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(list)) = job.await {
                let _ = this.update(cx, |v, cx| {
                    if let Some(ed) = v
                        .dialogs
                        .iter_mut()
                        .find(|d| d.layer_id == layer)
                        .and_then(|d| d.settings_editor.as_mut())
                    {
                        ed.sync_history = list;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }
    pub(crate) fn open_sync(
        &mut self,
        direction: Direction,
        history_only: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(server) = &self.env.remote else {
            return;
        };
        if !server.client.sync_available() || self.env.locked {
            return;
        }
        let Ok(scope) = server.client.scope() else {
            return;
        };
        let mut dialog = Dialog::new(if history_only {
            "同步历史"
        } else {
            "配置同步"
        });
        let history = self
            .dialogs
            .last()
            .and_then(|d| d.settings_editor.as_ref())
            .map(|e| e.sync_history.clone())
            .unwrap_or_default();
        dialog.sync_wizard = Some(Box::new(Wizard {
            step: if history_only {
                Step::History
            } else {
                Step::Types
            },
            direction,
            origin: server.client.origin(),
            options: MergeOptions {
                connections: true,
                ..Default::default()
            },
            history,
            scroll: Default::default(),
            session: None,
            error: None,
            scope: scope.child_token(),
        }));
        self.show(dialog, cx);
    }
    pub(super) fn sync_edit(&mut self, cx: &mut Context<Self>, apply: impl FnOnce(&mut Wizard)) {
        if let Some(w) = self
            .dialogs
            .last_mut()
            .filter(|d| !d.persistent)
            .and_then(|d| d.sync_wizard.as_deref_mut())
        {
            apply(w);
            cx.notify();
        }
    }
    pub(super) fn sync_back(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.dialogs.last_mut().filter(|d| !d.persistent) else {
            return;
        };
        let Some(w) = d.sync_wizard.as_mut() else {
            return;
        };
        w.session = None;
        w.error = None;
        if w.step == Step::Preview {
            w.step = Step::Verify;
            passwords(d);
        } else {
            w.step = Step::Types;
            d.fields.clear();
        }
        self.marked.abandon();
        cx.notify();
    }
    pub(crate) fn sync_next(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.dialogs.last_mut().filter(|d| !d.persistent) else {
            return;
        };
        let Some(w) = d.sync_wizard.as_mut().filter(|w| w.can_next()) else {
            return;
        };
        let layer = d.layer_id;
        let Some(remote) = &self.env.remote else {
            return;
        };
        let client = remote.client.clone();
        let host = self.host.clone();
        let direction = w.direction;
        let remote_id = self.env.id;
        w.error = None;
        match w.step {
            Step::History | Step::Done => self.close_top_dialog(cx),
            Step::Types => {
                w.step = Step::Verify;
                passwords(d);
            }
            Step::Verify => {
                if let Some(i) = d.fields.iter().position(|f| f.value().is_empty()) {
                    d.selected = i;
                    w.error = Some("请完整输入三项密码".into());
                    cx.notify();
                    return;
                }
                let options = w.options;
                let secrets = Passwords {
                    local: SecretText::new(d.fields[0].take()),
                    login: SecretText::new(d.fields[1].take()),
                    remote: SecretText::new(d.fields[2].take()),
                };
                d.persistent = true;
                let scope = w.scope.clone();
                let job = self.host.handle.spawn(SyncSession::begin(
                    host, client, direction, options, scope, secrets,
                ));
                cx.spawn(async move |this, cx| {
                    let result = job.await.unwrap_or_else(|_| Err("同步验证中断".into()));
                    let _ = this.update(cx, |v, cx| {
                        let Some(d) = v.dialogs.last_mut().filter(|d| d.layer_id == layer) else {
                            return;
                        };
                        d.persistent = false;
                        let w = d.sync_wizard.as_mut().unwrap();
                        match result {
                            Ok(session) => {
                                d.fields.clear();
                                w.step = Step::Preview;
                                w.session = Some(session);
                            }
                            Err(error) => {
                                w.error = Some(error);
                                passwords(d);
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            Step::Preview => {
                let Some(session) = w.session.take() else {
                    return;
                };
                d.persistent = true;
                let job = self.host.handle.spawn(async move {
                    let history = session.commit().await?;
                    let account = if direction == Direction::Upload {
                        Account::Server(client)
                    } else {
                        Account::Native(host)
                    };
                    let directory = account.directory(Edit::Load).await;
                    Ok::<_, String>((history, directory))
                });
                cx.spawn(async move |this, cx| {
                    let result = job
                        .await
                        .unwrap_or_else(|_| Err("提交中断，请重新验证后核对同步记录".into()));
                    let _ = this.update(cx, |v, cx| {
                        if let Ok((record, directory)) = &result {
                            if let Some(env) = std::iter::once(&mut v.env)
                                .chain(&mut v.parked)
                                .find(|e| match direction {
                                    Direction::Download => e.remote.is_none(),
                                    Direction::Upload => e.id == remote_id,
                                })
                            {
                                if let Ok(dir) = directory {
                                    env.profiles = dir.profiles.clone();
                                }
                                for tool in env.tools.values_mut() {
                                    if tool.network.is_some() {
                                        tool.initialized = false;
                                    }
                                }
                            }
                            if let Some(editor) = v
                                .dialogs
                                .iter_mut()
                                .rev()
                                .find_map(|d| d.settings_editor.as_mut())
                            {
                                editor.sync_history.insert(0, record.clone());
                                editor.sync_history.truncate(30);
                            }
                        }
                        let Some(d) = v.dialogs.last_mut().filter(|d| d.layer_id == layer) else {
                            return;
                        };
                        d.persistent = false;
                        let w = d.sync_wizard.as_mut().unwrap();
                        match result {
                            Ok((record, directory)) => {
                                w.history.insert(0, record);
                                w.step = Step::Done;
                                if directory.is_err() {
                                    w.error = Some(
                                        "同步已提交，连接列表刷新失败，请重新打开连接管理".into(),
                                    );
                                }
                            }
                            Err(error) => {
                                w.step = Step::Verify;
                                w.error = Some(error);
                                passwords(d);
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
        }
        self.marked.abandon();
        cx.notify();
    }
}
