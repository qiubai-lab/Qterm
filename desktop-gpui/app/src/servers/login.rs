//! Password admission, optional device enrollment and returning-device login.
use super::admission::{ServerLoginDialog, login_client};
use crate::{
    design::{Type, Typography, radius, size, space},
    dialogs::{Dialog, Submission},
    settings::controls::spring_switch,
    workbench::Workbench,
};
use gpui::{prelude::*, *};
use qterm_client::{Access, Client, DeviceKey, Error};
use std::sync::Arc;
use zeroize::Zeroizing;

enum Attempt {
    Password(Zeroizing<String>),
    Takeover,
    Device(DeviceKey),
}

impl ServerLoginDialog {
    pub(crate) fn next_focus(&self, selected: usize, backwards: bool) -> usize {
        let first = usize::from(self.address_locked);
        let count = 3 - first;
        first + (selected.saturating_sub(first) + if backwards { count - 1 } else { 1 }) % count
    }
}

impl Workbench {
    pub(super) fn trust_device_row(
        &self,
        login: &ServerLoginDialog,
        focused: bool,
        http: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let t = self.theme();
        let on = login.remember.get();
        let hint = if http {
            "重连只需主密码。HTTP 明文传输，仅限可信网络。"
        } else {
            "重连只需主密码。此设备仅保存专用密钥。"
        };
        div()
            .id("server-login-remember")
            .role(Role::Switch)
            .aria_label("信任此设备 24 小时")
            .aria_description(hint)
            .aria_toggled(on.into())
            .when(focused, |row| row.aria_active_descendant())
            .flex()
            .items_center()
            .flex_shrink_0()
            .h(px(size::DIALOG_HEADER))
            .gap(px(space::MD))
            .px(px(space::LG))
            .border_1()
            .border_color(rgb(if focused { t.focus } else { t.subtle }))
            .rounded(px(radius::MD))
            .bg(rgb(t.control_bg()))
            .cursor_pointer()
            .hover(move |style| style.bg(rgb(t.hover)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(space::XXS))
                    .child(
                        div()
                            .typo(Type::BODY_STRONG)
                            .text_color(rgb(t.text_strong))
                            .child("信任此设备 24 小时"),
                    )
                    .child(
                        div()
                            .typo(Type::CAPTION)
                            .text_color(rgb(if http { t.warning } else { t.muted }))
                            .child(hint),
                    ),
            )
            .child(spring_switch("server-trust-switch", on, false, t))
            .on_click(cx.listener(|v, _, _, cx| {
                if let Some(d) = v.dialogs.last_mut()
                    && let Some(login) = &d.server_login_dialog
                {
                    login.remember.set(!login.remember.get());
                    d.selected = d.fields.len();
                    v.marked.abandon();
                    cx.notify();
                }
            }))
    }

    pub(super) fn forget_device(&mut self, origin: String, cx: &mut Context<Self>) {
        let store = self.device_store.clone();
        self.io(cx, move |_| store.forget(&origin), |_, (), _| {});
    }

    pub(crate) fn forget_current_device(&mut self, cx: &mut Context<Self>) {
        if let Some(client) = self.remote_client().filter(|c| c.device_trusted()) {
            client.device_key_removed();
            self.forget_device(client.origin(), cx);
        }
    }

    pub(crate) fn connect_saved_server(&mut self, origin: String, cx: &mut Context<Self>) {
        self.connect_server_workspace(origin, None, cx);
    }

    pub(crate) fn connect_server_workspace(
        &mut self,
        origin: String,
        workspace: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.server_login_seq = self.server_login_seq.wrapping_add(1);
        let seq = self.server_login_seq;
        if !self.device_unlocked() {
            self.login_form(origin, workspace, cx);
            return;
        }
        let store = self.device_store.clone();
        let address = origin.clone();
        self.io(
            cx,
            move |_| {
                let key = store.lookup(&address);
                Ok(match key {
                    Ok(Some(key)) => {
                        Some((login_client(&address).map_err(|e| e.to_string())?, key))
                    }
                    _ => None,
                })
            },
            move |v, credential, cx| {
                if seq != v.server_login_seq || !v.dialogs.is_empty() {
                    return;
                }
                if let Some((client, key)) = credential
                    && v.device_unlocked()
                {
                    v.admit_server(client, Attempt::Device(key), None, None, workspace, cx);
                } else {
                    v.login_form(origin, workspace, cx);
                }
            },
        );
    }

    pub(super) fn initialize_server(
        &mut self,
        address: String,
        password: Zeroizing<String>,
        remember: bool,
        submission: Submission,
        workspace: Option<String>,
        cx: &mut Context<Self>,
    ) {
        // Initializing the OS trust store can block the UI thread.
        self.io_result(
            cx,
            move |_| {
                let client = login_client(&address).map_err(|e| e.to_string())?;
                let key = remember
                    .then(DeviceKey::generate)
                    .transpose()
                    .map_err(|e| e.to_string())?;
                Ok((client, key))
            },
            move |v, result, cx| match result {
                Ok((client, key)) if submission.is_current(v) => {
                    v.admit_server(
                        client,
                        Attempt::Password(password),
                        key,
                        Some(submission),
                        workspace,
                        cx,
                    );
                }
                Ok(_) => submission.close(v, cx),
                Err(error) => submission.fail(v, error, cx),
            },
        );
    }

    pub(crate) fn admission(
        &mut self,
        client: Arc<Client>,
        password: Option<Zeroizing<String>>,
        cx: &mut Context<Self>,
    ) {
        self.admit_server(
            client,
            password.map_or(Attempt::Takeover, Attempt::Password),
            None,
            None,
            None,
            cx,
        );
    }

    fn admit_server(
        &mut self,
        client: Arc<Client>,
        attempt: Attempt,
        enrollment: Option<DeviceKey>,
        submission: Option<Submission>,
        workspace: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if std::iter::once(&self.env).chain(&self.parked).any(|e| {
            e.remote.as_ref().is_some_and(|r| {
                r.client.origin() == client.origin()
                    && !matches!(
                        r.access,
                        Access::Expired | Access::Replaced | Access::Closed
                    )
            })
        }) {
            let error = "此服务已连接，请从服务环境切换";
            if let Some(submission) = submission {
                submission.fail(self, error, cx);
            } else {
                self.message(error, cx);
            }
            return;
        }
        let connecting = client.clone();
        let epoch = self.access_epoch;
        let seq = self.server_login_seq;
        let returning = matches!(attempt, Attempt::Device(_));
        let takeover = matches!(attempt, Attempt::Takeover);
        let store = self.device_store.clone();
        let task = self.host.handle.spawn(async move {
            let result = match attempt {
                Attempt::Password(password) => {
                    connecting
                        .login_with_enrollment(password, enrollment.as_ref())
                        .await
                }
                Attempt::Takeover => connecting.takeover().await,
                Attempt::Device(key) => connecting.login_with_device(&key).await,
            };
            // Commit enrollment before the UI can disconnect or revoke it.
            let mut warning = None;
            if matches!(result, Ok(Access::Ready | Access::Locked))
                && let Some(key) = enrollment
            {
                if connecting.device_trusted() {
                    let origin = connecting.origin();
                    if !matches!(
                        tokio::task::spawn_blocking(move || store.remember(&origin, &key)).await,
                        Ok(Ok(()))
                    ) {
                        connecting.device_key_removed();
                        warning = Some("无法写入系统凭据存储，下次连接需重新输入登录密码");
                    }
                } else {
                    warning = Some("本次未启用设备信任，请确认服务端已升级并设置主密码");
                }
                return (result, None, warning);
            }
            (result, enrollment, warning)
        });
        if submission.is_none() {
            self.message("正在验证服务器与登录权限…", cx);
        }
        cx.spawn(async move |view, cx| {
            let (outcome, enrollment, warning) =
                task.await.unwrap_or((Err(Error::Disconnected), None, None));
            let _ = view.update(cx, |v, cx| {
                if epoch != v.access_epoch
                    || (returning && (seq != v.server_login_seq || !v.device_unlocked()))
                    || submission.is_some_and(|s| !s.is_current(v))
                {
                    if let Some(submission) = submission {
                        submission.close(v, cx);
                    }
                    client.disconnect();
                    return;
                }
                if let Some(submission) = submission {
                    match &outcome {
                        Err(error) if !takeover => {
                            return submission.fail(v, error.to_string(), cx);
                        }
                        Ok(Access::Ready | Access::Locked) => submission.close(v, cx),
                        _ => submission.close(v, cx),
                    }
                }
                match outcome {
                    Ok(Access::Occupied) => {
                        let origin = client.origin();
                        let enrollment = std::cell::Cell::new(enrollment);
                        v.show(
                            Dialog::new("已有客户端在线")
                                .subtitle(origin.clone())
                                .description(format!(
                                    "接管 {origin} 会立即撤销另一客户端的访问权，保留服务器会话。"
                                ))
                                .footer()
                                .action("close", "取消", |_, _, _, _| {})
                                .submit_action(
                                    "connect",
                                    "确认接管",
                                    "接管中",
                                    move |v, _, submission, cx| {
                                        v.admit_server(
                                            client.clone(),
                                            Attempt::Takeover,
                                            enrollment.take(),
                                            Some(submission),
                                            workspace.clone(),
                                            cx,
                                        )
                                    },
                                ),
                            cx,
                        )
                    }
                    Ok(Access::Ready | Access::Locked) => {
                        v.use_client(client, workspace, cx);
                        if let Some(warning) = warning {
                            v.message(warning, cx);
                        }
                    }
                    Ok(_) => v.message("服务器登录状态已变化，请重试", cx),
                    Err(error) => {
                        let origin = client.origin();
                        // A throttled login also returns 401 (invalidLogin).
                        // Only discard the key when the grant or endpoint is gone.
                        let expired = returning
                            && matches!(
                                &error,
                                Error::Server { status, code, .. }
                                    if *status == 404 || (*status == 401 && code == "unauthorized")
                            );
                        if expired {
                            v.forget_device(origin.clone(), cx);
                        }
                        v.login_form(origin, workspace, cx);
                        if !expired {
                            v.message(error.to_string(), cx);
                        }
                    }
                }
            });
        })
        .detach();
    }
}
