//! Exercise the recovery flow with a cancelled or unavailable native picker.
//! Test drivers use an isolated X server or the test process's Windows dialog.
use super::{Workbench, tui, type_text};
use anyhow::{Result, ensure};
use gpui::{AnyWindowHandle, AsyncApp, Keystroke, WeakEntity};
use std::time::Duration;
use zeroize::Zeroizing;

type View = WeakEntity<Workbench>;

async fn fields(view: &View, cx: &mut AsyncApp, expected: &str) -> Result<()> {
    for _ in 0..300 {
        cx.background_executor()
            .timer(Duration::from_millis(100))
            .await;
        if view.update(cx, |v, _| {
            v.dialogs.len() == 1
                && v.dialogs.last().is_some_and(|form| {
                    form.fields.len() == 2
                        && form.title.ends_with("设置主密码")
                        && form
                            .fields
                            .iter()
                            .all(|field| field.secret && field.value() == expected)
                })
        })? {
            return Ok(());
        }
    }
    anyhow::bail!("password form missing or draft lost")
}

pub(super) async fn exercise(
    handle: AnyWindowHandle,
    view: &View,
    cx: &mut AsyncApp,
    expect_error: bool,
) -> Result<()> {
    tui::until(view, cx, "picker shell", |_| true).await?;
    view.update(cx, |v, cx| v.credentials(cx))?;
    fields(view, cx, "").await?;
    let draft = Zeroizing::new(uuid::Uuid::new_v4().to_string());
    type_text(handle, cx, &draft);
    handle.update(cx, |_, w, cx| {
        w.dispatch_keystroke(Keystroke::parse("tab").unwrap(), cx)
    })?;
    type_text(handle, cx, &draft);
    fields(view, cx, &draft).await?;
    let focus = view.update(cx, |v, _| v.focus.clone())?;
    type_text(handle, cx, "\r");
    fields(view, cx, &draft).await?;
    let error = view.update(cx, |v, _| {
        v.dialogs.last().and_then(|form| form.error.clone())
    })?;
    ensure!(
        error.as_deref() == expect_error.then_some("无法打开系统文件选择器"),
        "unexpected picker outcome"
    );
    handle.update(cx, |_, w, cx| {
        w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx)
    })?;
    ensure!(
        view.update(cx, |v, _| v.dialogs.is_empty())?,
        "Escape did not close the form"
    );
    ensure!(
        handle.update(cx, |_, w, _| focus.is_focused(w))?,
        "focus lost after Escape"
    );
    // Opening setup a second time must start with an empty, uninitialized vault.
    view.update(cx, |v, cx| v.credentials(cx))?;
    fields(view, cx, "").await?;
    handle.update(cx, |_, w, cx| {
        w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx)
    })?;
    eprintln!("Picker dismissal preserves the masked draft and dismisses without creating a vault");
    Ok(())
}
