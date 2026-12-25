use crate::{dialogs::Dialog, workbench::Workbench};
use gpui::Context;
use qterm_core::{
    application::{credential_lifecycle::LockReason, error::ApplicationError},
    domain::{auth::SecretText, credential::CredentialError},
};
use qterm_runtime::Desktop;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn credential_error(e: CredentialError) -> String {
    ApplicationError::from(e).to_string()
}

impl Workbench {
    pub fn io<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        task: impl FnOnce(Arc<Desktop>) -> Result<T, String> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let host = self.host.clone();
        let job = self.host.handle.spawn_blocking(move || task(host));
        let env = self.env.id;
        let epoch = self.access_epoch;
        cx.spawn(async move |view, cx| {
            let result = job.await.unwrap_or_else(|_| Err("后台任务失败".into()));
            let _ = view.update(cx, |v, cx| {
                if env != v.env.id || epoch != v.access_epoch {
                    return;
                }
                match result {
                    Ok(value) => done(v, value, cx),
                    Err(error) => v.message(error, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn lock(&mut self, cx: &mut Context<Self>) {
        self.pasting = None;
        if let Some(c) = self.remote_client() {
            self.server_lock(c, cx);
            return;
        }
        if !self.host.credentials.status().is_ok_and(|s| s.initialized) {
            self.message("锁定工作区前请先在凭证中设置主密码", cx);
            return;
        }
        self.access_epoch = self.access_epoch.wrapping_add(1);
        self.report_focus(false);
        self.host.credentials.lock(LockReason::Manual);
        self.dialogs.clear();
        self.lock_password.take();
        self.lock_error = None;
        self.popover = None;
        self.tab_ui.cancel_edit();
        self.marked.abandon();
        self.cancel_pointer();
        self.notice = None;
        self.env.locked = true;
        cx.notify();
    }
    pub fn lock_background(&mut self) {
        for env in &mut self.parked {
            if env.locked
                || !env
                    .settings
                    .security
                    .terminal_auto_lock_after_seconds
                    .is_some_and(|n| env.last_input.elapsed().as_secs() >= u64::from(n))
            {
                continue;
            }
            env.last_input = Instant::now();
            if let Some(server) = &env.remote {
                env.locked = true;
                let client = server.client.clone();
                self.host.handle.spawn(async move {
                    let _ = client.lock().await;
                });
            } else if self.host.credentials.status().is_ok_and(|s| s.initialized) {
                self.host.credentials.lock(LockReason::Timeout);
                env.locked = true;
            }
        }
    }
    pub fn start_idle(cx: &mut Context<Self>) {
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                if view
                    .update(cx, |v, cx| {
                        v.lock_background();
                        if !v.env.locked
                            && let Some(secs) =
                                v.env.settings.security.terminal_auto_lock_after_seconds
                            && v.last_input.elapsed().as_secs() >= u64::from(secs)
                        {
                            v.last_input = Instant::now();
                            v.lock(cx);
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
    pub fn lock_screen_accepts_password(&self) -> bool {
        self.env.locked
            && self.dialogs.is_empty()
            && self.popover.is_none()
            && self
                .env
                .remote
                .as_ref()
                .is_none_or(|r| r.access == qterm_client::Access::Locked)
    }

    pub fn submit_lock_unlock(&mut self, cx: &mut Context<Self>) {
        if !self.lock_screen_accepts_password() {
            self.unlock(cx);
            return;
        }
        let raw = self.lock_password.take();
        if raw.is_empty() {
            self.lock_error = Some("请输入主密码".into());
            cx.notify();
            return;
        }
        self.lock_error = None;
        cx.notify();
        if let Some(client) = self.remote_client() {
            let password = zeroize::Zeroizing::new(raw);
            let job = self
                .host
                .handle
                .spawn(async move { client.unlock(password).await });
            let id = self.env.id;
            cx.spawn(async move |view, cx| {
                let result = job.await.unwrap_or(Err(qterm_client::Error::Disconnected));
                let _ = view.update(cx, |v, cx| {
                    if v.env.id != id {
                        return;
                    }
                    if let Err(error) = result {
                        v.lock_error = Some(error.to_string());
                        cx.notify();
                    }
                });
            })
            .detach();
            return;
        }
        let password = SecretText::new(raw);
        let settings = self.env.settings.security;
        let id = self.env.id;
        let host = self.host.clone();
        let job = self.host.handle.spawn(async move {
            let schedule = host
                .credentials
                .unlock(password, settings)
                .map_err(credential_error)?;
            host.schedule_lock(schedule);
            Ok::<(), String>(())
        });
        cx.spawn(async move |view, cx| {
            let result = job.await.unwrap_or_else(|_| Err("解锁任务中断".into()));
            let _ = view.update(cx, |v, cx| {
                if v.env.id != id {
                    return;
                }
                match result {
                    Ok(()) => {
                        v.env.locked = false;
                        v.lock_error = None;
                        v.last_input = Instant::now();
                        v.clear_unread();
                        v.report_focus(true);
                    }
                    Err(error) => {
                        v.lock_error = Some(error);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn unlock(&mut self, cx: &mut Context<Self>) {
        if let Some(c) = self.remote_client() {
            self.server_unlock(c, cx);
            return;
        }
        let unlock_screen = self.env.locked;
        self.show(
            Dialog::new(if unlock_screen {
                "解锁工作区"
            } else {
                "解锁凭证库"
            })
            .subtitle("输入主密码以同时恢复终端工作区和凭证库访问。")
            .secret("主密码")
            .footer()
            .primary_action("unlock", "解锁", move |v, f, _, cx| {
                let password = SecretText::new(f[0].take());
                let settings = v.env.settings.security;
                v.io(
                    cx,
                    move |host| {
                        let schedule = host
                            .credentials
                            .unlock(password, settings)
                            .map_err(credential_error)?;
                        host.schedule_lock(schedule);
                        Ok(())
                    },
                    move |v, (), cx| {
                        if unlock_screen {
                            v.env.locked = false;
                            v.last_input = Instant::now();
                            v.clear_unread();
                            v.report_focus(true);
                        } else {
                            v.credentials(cx)
                        }
                    },
                );
            }),
            cx,
        );
    }
}
