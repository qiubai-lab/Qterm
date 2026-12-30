use crate::{
    dialogs::{Dialog, Submission},
    workbench::Workbench,
};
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
        self.io_result(cx, task, move |v, result, cx| match result {
            Ok(value) => done(v, value, cx),
            Err(error) => v.message(error, cx),
        });
    }

    pub(crate) fn io_result<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        task: impl FnOnce(Arc<Desktop>) -> Result<T, String> + Send + 'static,
        done: impl FnOnce(&mut Self, Result<T, String>, &mut Context<Self>) + 'static,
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
                done(v, result, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub fn lock(&mut self, cx: &mut Context<Self>) {
        if let Some(owner) = self.owner {
            let env = self.env.id;
            cx.defer(move |cx| {
                let _ = owner.update(cx, |v, w, cx| {
                    w.activate_window();
                    v.switch(env, cx);
                    if v.env.id == env && !v.env.locked {
                        v.lock(cx);
                    }
                });
            });
            return;
        }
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
        self.clear_overlays(cx);
        self.lock_password.take();
        self.lock_error = None;
        self.tab_ui.cancel_edit();
        self.marked.abandon();
        self.cancel_pointer();
        self.notice = None;
        self.env.locked = true;
        cx.notify();
    }
    pub fn lock_background(&mut self, cx: &mut Context<Self>) {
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
                cx.notify();
                let client = server.client.clone();
                self.host.handle.spawn(async move {
                    let _ = client.lock().await;
                });
            } else if self.host.credentials.status().is_ok_and(|s| s.initialized) {
                self.host.credentials.lock(LockReason::Timeout);
                env.locked = true;
                cx.notify();
            }
        }
    }
    pub fn start_idle(cx: &mut Context<Self>) {
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                if view
                    .update(cx, |v, cx| {
                        v.lock_background(cx);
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
            && !self.unlock_pending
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
            return;
        }
        let raw = self.lock_password.take();
        if raw.is_empty() {
            self.lock_error = Some("请输入主密码".into());
            cx.notify();
            return;
        }
        self.lock_error = None;
        self.unlock_pending = true;
        self.marked.abandon();
        self.cancel_pointer();
        self.submit_unlock(raw, None, cx);
        cx.notify();
    }

    pub(crate) fn submit_unlock(
        &mut self,
        raw: String,
        submission: Option<Submission>,
        cx: &mut Context<Self>,
    ) {
        let epoch = self.access_epoch;
        let job = if let Some(client) = self.remote_client() {
            let password = zeroize::Zeroizing::new(raw);
            self.host
                .handle
                .spawn(async move { client.unlock(password).await.map_err(|e| e.to_string()) })
        } else {
            let password = SecretText::new(raw);
            let settings = self.env.settings.security;
            let host = self.host.clone();
            self.host.handle.spawn_blocking(move || {
                let schedule = host
                    .credentials
                    .unlock(password, settings)
                    .map_err(credential_error)?;
                host.schedule_lock(schedule);
                Ok(())
            })
        };
        cx.spawn(async move |view, cx| {
            let result = job.await.unwrap_or_else(|_| Err("解锁任务中断".into()));
            let _ = view.update(cx, |v, cx| {
                if epoch != v.access_epoch {
                    return;
                }
                // Remote success is committed by access_change, which also clears
                // the lock screen and any outstanding submission.
                if result.is_ok() && v.env.remote.is_some() {
                    return;
                }
                if let Some(submission) = submission {
                    if let Err(error) = result {
                        return submission.fail(v, error, cx);
                    }
                    submission.close(v, cx);
                } else {
                    v.unlock_pending = false;
                    if let Err(error) = result {
                        v.lock_error = Some(error);
                        cx.notify();
                        return;
                    }
                }
                if v.env.locked {
                    v.env.locked = false;
                    v.last_input = Instant::now();
                    v.clear_unread();
                    v.report_focus(true);
                } else {
                    v.credentials(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn unlock(&mut self, cx: &mut Context<Self>) {
        if self.unlock_pending || self.dialogs.last().is_some_and(Dialog::is_submitting) {
            return;
        }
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
            .submit_action("unlock", "解锁", "解锁中", |v, f, submission, cx| {
                v.submit_unlock(f[0].take(), Some(submission), cx);
            }),
            cx,
        );
    }
}
