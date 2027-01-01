//! One independent workspace and one owner proof per origin. The visible
//! environment is swapped, never copied into another environment's maps.
pub(crate) mod admission;
mod book;
mod catalog;
mod disconnect;
mod editor_view;
pub mod env_menu;
pub(crate) mod log;
mod login;
pub mod manager;
mod manager_view;
mod password;
pub(crate) mod workspaces;
use crate::{
    workbench::{Environment, Workbench},
    workspace::{Results, model},
};
use gpui::Context;
use qterm_client::{Access, Client, Open, Retained};
use qterm_core::domain::{auth::AuthRequest, profile::AuthPreference};
use qterm_protocol::sessions::SessionAuthDto;
use qterm_runtime::{Desktop, Session, SessionPurpose, Target};
use qterm_terminal::Size;
use std::{collections::HashMap, sync::Arc, time::Instant};
use uuid::Uuid;

pub struct Remote {
    pub client: Arc<Client>,
    pub requested_workspace: Option<String>,
    pub access: Access,
    pub inventory: HashMap<String, Retained>,
    pub revision: u64,
    pub loading: bool,
    pub error: Option<String>,
}
impl Environment {
    pub(crate) fn sync_visible_blocks(&self, foreground: bool) {
        if let Some(server) = &self.remote {
            let visible =
                (foreground && !self.locked).then(|| model::all(&model::current(&self.doc).layout));
            server.client.visible_blocks(
                visible
                    .into_iter()
                    .flatten()
                    .map(|node| model::key(node).to_owned())
                    .chain(
                        self.panes
                            .iter()
                            .filter(|(_, p)| !self.locked && p.floating.is_some())
                            .map(|(id, _)| id.clone()),
                    ),
            );
        }
    }

    pub fn title(&self) -> String {
        self.remote
            .as_ref()
            .map_or_else(|| "本机".into(), |r| r.client.origin())
    }

    pub fn open_for(
        &mut self,
        host: &Arc<Desktop>,
        id: &str,
        target: Target,
        size: Size,
        purpose: SessionPurpose,
        palette: qterm_terminal::Palette,
    ) -> Result<Session, String> {
        let Some(remote) = &mut self.remote else {
            return host
                .connect_with_palette(target, size, purpose, palette)
                .map_err(|e| e.to_string());
        };
        let kind = match purpose {
            SessionPurpose::Terminal => "terminal",
            SessionPurpose::Files => "files",
            SessionPurpose::Git => "git",
            SessionPurpose::Network => "network",
        };
        let retained = remote.inventory.get(id).cloned();
        let open = if let Some(existing) = retained {
            let expected = match &target {
                Target::Local { .. } => existing.kind == "local",
                Target::Ssh { profile_id, .. } => {
                    existing.kind == kind && existing.profile_id.as_ref() == Some(profile_id)
                }
            };
            if !expected {
                return Err("保留会话与面板的目标不一致，请检查服务器会话".into());
            }
            Open::Attach {
                session_id: existing.session_id,
            }
        } else {
            match target {
                Target::Local { directory } => Open::Local {
                    cwd: directory.map(|d| d.to_string_lossy().to_string()),
                    osc7: self.settings.terminal.remote_shell_integration_enabled,
                },
                Target::Ssh {
                    profile_id,
                    auth,
                    directory,
                } => {
                    let profile = self
                        .profiles
                        .iter()
                        .find(|p| p.id().as_str() == profile_id)
                        .ok_or("此服务上没有该 SSH 连接")?;
                    let auth = match auth {
                        Some(AuthRequest::Password(password)) => SessionAuthDto::Password {
                            password: password.expose().to_owned(),
                        },
                        None if profile.auth_preference() == AuthPreference::SshAgent => {
                            return Err(
                                "服务器无法使用桌面 SSH Agent，请修改此连接的认证方式".into()
                            );
                        }
                        None => SessionAuthDto::StoredCredential {
                            credential_id: profile
                                .credential_id()
                                .ok_or("请在连接菜单输入 SSH 密码")?
                                .as_str()
                                .to_owned(),
                        },
                        _ => return Err("当前服务器不支持该身份认证方式".into()),
                    };
                    Open::Ssh {
                        profile_id,
                        auth,
                        cwd: directory,
                        purpose: kind,
                    }
                }
            }
        };
        let session = Session::remote_with_palette(
            &host.handle,
            remote.client.clone(),
            id.to_owned(),
            open,
            size,
            palette,
        )
        .map_err(|e| e.to_string())?;
        remote.inventory.remove(id);
        Ok(session)
    }
}

impl Workbench {
    pub fn environment(&mut self, id: Uuid) -> Option<&mut Environment> {
        if self.env.id == id {
            Some(&mut self.env)
        } else {
            self.parked.iter_mut().find(|e| e.id == id)
        }
    }
    pub fn switch(&mut self, id: Uuid, cx: &mut Context<Self>) {
        if self.env.id == id {
            return;
        }
        let Some(position) = self.parked.iter().position(|e| e.id == id) else {
            return;
        };
        self.lock_background(cx);
        self.report_focus(false);
        self.env.last_input = self.last_input;
        for t in self.env.tools.values_mut() {
            t.git.pause()
        }
        self.env.sync_visible_blocks(false);
        std::mem::swap(&mut self.env, &mut self.parked[position]);
        self.env.sync_visible_blocks(true);
        self.last_input = Instant::now();
        self.access_epoch = self.access_epoch.wrapping_add(1);
        self.marked.abandon();
        self.pasting = None;
        self.cancel_pointer();
        self.clear_overlays(cx);
        self.tab_ui.cancel_edit();
        self.notice = self.env.queue.as_ref().and_then(|q| q.error.clone());
        for pane in self.env.panes.values_mut() {
            pane.damaged = true;
            pane.debounce = None
        }
        self.clear_unread();
        self.report_focus(true);
        cx.notify();
    }

    pub fn track_save(env_id: Uuid, writer: Uuid, events: Results, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            while let Ok((version, result)) = events.recv().await {
                if this
                    .update(cx, |view, cx| {
                        let active = view.env.id == env_id;
                        if let Some(queue) = view
                            .environment(env_id)
                            .and_then(|env| env.queue.as_mut())
                            .filter(|q| q.id == writer)
                        {
                            queue.complete(version, result);
                            if active && let Some(error) = &queue.error {
                                view.notice = Some(format!("工作区未保存 · {error}"))
                            }
                            view.remember_remote_tabs(env_id, cx);
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn remote_client(&self) -> Option<Arc<Client>> {
        self.env.remote.as_ref().map(|r| r.client.clone())
    }

    fn use_client(
        &mut self,
        client: Arc<Client>,
        requested_workspace: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let id = Uuid::new_v4();
        let origin = client.origin();
        self.remote_tabs.bind(&origin, id);
        let host = self.host.clone();
        self.host.handle.spawn_blocking(move || {
            let _ = host.change_server(qterm_runtime::servers::Change::Used(origin));
        });
        let mut events = client.observe();
        let access = *events.borrow_and_update();
        self.parked.push(Environment {
            id,
            doc: model::initial(),
            settings: Default::default(),
            panes: HashMap::new(),
            tools: HashMap::new(),
            queue: None,
            profiles: Vec::new(),
            locked: true,
            last_input: Instant::now(),
            remote: Some(Remote {
                client,
                requested_workspace,
                access,
                inventory: HashMap::new(),
                revision: 0,
                loading: false,
                error: None,
            }),
        });
        let closing_login: Vec<_> = self
            .closing_dialogs
            .drain(..)
            .filter(|d| d.server_login_dialog.is_some())
            .collect();
        let scrim = (!closing_login.is_empty()).then(|| self.scrim.clone());
        self.switch(id, cx);
        self.access_change(id, access, cx);
        if let Some(scrim) = scrim {
            self.closing_dialogs.extend(closing_login);
            self.scrim = scrim;
        }
        cx.spawn(async move |view, cx| {
            while events.changed().await.is_ok() {
                let state = *events.borrow_and_update();
                if view
                    .update(cx, |v, cx| v.access_change(id, state, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn access_change(&mut self, id: Uuid, next: Access, cx: &mut Context<Self>) {
        let active = self.env.id == id;
        let Some(env) = self.environment(id) else {
            return;
        };
        let Some(server) = env.remote.as_mut() else {
            return;
        };
        server.access = next;
        server.loading = false;
        server.revision = server.revision.wrapping_add(1);
        env.locked = true;
        // Dropping viewers pauses data. Never DELETE on access loss.
        env.panes.clear();
        server.inventory.clear();
        env.pause_tools();
        if active {
            self.marked.abandon();
            let preserve_exit = next == Access::Ready && !self.closing_dialogs.is_empty();
            let closing = if preserve_exit {
                std::mem::take(&mut self.closing_dialogs)
            } else {
                Vec::new()
            };
            let scrim = preserve_exit.then(|| self.scrim.clone());
            self.clear_overlays(cx);
            if let Some(scrim) = scrim {
                self.closing_dialogs = closing;
                self.scrim = scrim;
            }
            self.lock_password.take();
            self.lock_error = None;
            self.notice = None;
            self.pasting = None;
            self.cancel_pointer();
            self.access_epoch = self.access_epoch.wrapping_add(1);
        }
        if next == Access::Ready {
            self.load_server(id, false, cx);
        }
        cx.notify();
    }

    pub fn server_status(&self) -> String {
        let Some(remote) = &self.env.remote else {
            return "工作区已锁定".into();
        };
        if let Some(msg) = &remote.error {
            return msg.clone();
        }
        match remote.access {
            Access::Ready | Access::Checking => "正在读取服务端工作区",
            Access::Locked => "服务端工作区已锁定",
            Access::Offline => "连接中断，正在恢复",
            Access::Replaced => "访问权已由另一客户端接管",
            _ => "已断开，请重新登录",
        }
        .into()
    }
}
