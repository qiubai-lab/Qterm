//! Measure the real footer before, during and after a deferred submission.
use super::{
    AppTheme, Workbench,
    password::{press, release},
    tui, type_text,
};
use anyhow::{Context, Result, ensure};
use gpui::{AnyWindowHandle, AsyncApp, ScrollHandle, WeakEntity, px, size};
use std::time::Duration;

async fn settle(cx: &mut AsyncApp) {
    cx.background_executor()
        .timer(Duration::from_millis(350))
        .await;
}

pub(super) async fn exercise(
    handle: AnyWindowHandle,
    view: &WeakEntity<Workbench>,
    cx: &mut AsyncApp,
) -> Result<()> {
    tui::until(view, cx, "auth progress", |_| true).await?;
    handle.update(cx, |_, w, _| w.resize(size(px(580.), px(500.))))?;
    for theme in [AppTheme::Cyberpunk, AppTheme::Dark, AppTheme::Light] {
        for login in [false, true] {
            let row = ScrollHandle::new();
            view.update(cx, |v, cx| {
                v.app_settings.appearance.theme = theme;
                v.env.locked = login;
                if login {
                    v.connect_saved_server("https://example.invalid".into(), cx);
                } else {
                    v.setup_password(None, cx);
                }
                let d = v.dialogs.last_mut().unwrap();
                d.button_bounds = Some(row.clone());
                for field in d.fields.iter_mut().filter(|f| f.secret) {
                    field.insert("Example-2026");
                }
            })?;
            settle(cx).await;
            let bounds = || (row.bounds_for_item(0), row.bounds_for_item(1));
            let idle = bounds();
            let submit = idle.1.context("missing submit button")?;
            ensure!(idle.0.is_some() && submit.size.height == px(30.));

            // Hold the completion without opening the OS picker or contacting a server.
            let submission = view.update(cx, |v, cx| -> Result<_> {
                let d = v.dialogs.last_mut().unwrap();
                let (submission, _, _) = d.start_submission(1).context("missing submit action")?;
                ensure!(d.pending_status(1) == Some(if login { "登录中" } else { "初始化中" }));
                ensure!(d.current_field().is_none() && d.start_submission(1).is_none());
                cx.notify();
                Ok(submission)
            })??;
            settle(cx).await;
            ensure!(
                bounds() == idle,
                "buttons moved while pending: {idle:?} -> {:?}",
                bounds()
            );
            eprintln!("GPUI {theme:?} login={login} stable {:?}", submit.size);
            type_text(handle, cx, "x\r");
            handle.update(cx, |_, w, cx| {
                w.dispatch_event(press(submit.center()), cx);
                w.dispatch_event(release(submit.center()), cx);
            })?;
            view.update(cx, |v, cx| -> Result<()> {
                ensure!(
                    submission.is_current(v),
                    "duplicate input dismissed the form"
                );
                submission.fail(v, "操作失败，请重试", cx);
                let d = v.dialogs.last_mut().unwrap();
                ensure!(!d.is_submitting() && d.error.is_some());
                ensure!(d.current_field().is_some_and(|f| f.value().is_empty()));
                Ok(())
            })??;
            settle(cx).await;
            ensure!(bounds() == idle, "buttons moved on error");
            if !login {
                // Retry through Enter. An empty password must be rejected in
                // place without starting the picker or replacing the dialog.
                type_text(handle, cx, "\r");
                ensure!(view.update(cx, |v, _| {
                    v.dialogs.last().is_some_and(|d| {
                        !d.is_submitting() && d.error.as_deref() == Some("主密码至少需要 12 个字符")
                    })
                })?);
            }
            view.update(cx, |v, cx| v.close_top_dialog(cx))?;
        }
    }

    // An invalid origin fails on the worker before any network request.
    // The original editable form must return, even on repeated Enter.
    let layer = view.update(cx, |v, cx| {
        v.connect_saved_server(String::new(), cx);
        let form = v.dialogs.last_mut().unwrap();
        form.fields[0].insert("invalid");
        form.layer_id
    })?;
    type_text(handle, cx, "\r\r");
    for _ in 0..50 {
        cx.background_executor()
            .timer(Duration::from_millis(50))
            .await;
        if view.update(cx, |v, _| {
            v.dialogs.last().is_some_and(|d| {
                d.layer_id == layer
                    && !d.is_submitting()
                    && d.error.is_some()
                    && d.fields[0].value() == "invalid"
            })
        })? {
            return Ok(());
        }
    }
    anyhow::bail!("failed server initialization did not release the login form")
}
