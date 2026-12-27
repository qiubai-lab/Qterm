//! Activate the platform adapter using scripts/test-gpui-accessibility.ps1.
//! Inspect the current tree in memory. Do not log tree data or secrets.
use super::{
    Workbench,
    password::{press, release},
    tui, type_text,
};
use anyhow::{Context, Result, ensure};
use gpui::{AnyWindowHandle, AsyncApp, WeakEntity};
use qterm_core::domain::auth::SecretText;
use std::time::Duration;
use zeroize::Zeroizing;

type View = WeakEntity<Workbench>;

async fn tree(
    handle: AnyWindowHandle,
    cx: &mut AsyncApp,
    label: &str,
    accept: impl Fn(&str) -> bool,
) -> Result<()> {
    for _ in 0..200 {
        cx.background_executor()
            .timer(Duration::from_millis(75))
            .await;
        let found = handle.update(cx, |_, w, _| {
            w.is_a11y_active() && w.debug_a11y_tree_json().is_some_and(|tree| accept(&tree))
        })?;
        if found {
            eprintln!("Accessibility passed: {label}");
            return Ok(());
        }
    }
    anyhow::bail!("Accessibility timeout at {label}")
}

pub(super) async fn exercise(
    handle: AnyWindowHandle,
    view: &View,
    cx: &mut AsyncApp,
) -> Result<()> {
    tui::until(view, cx, "accessible shell", |_| true).await?;
    type_text(
        handle,
        cx,
        if cfg!(windows) {
            "set QTERM_A11Y=reader\recho %QTERM_A11Y%-visible\r"
        } else {
            "printf 'reader-%s\\n' visible\r"
        },
    );
    let visible = |data: &str| data.contains("\"Terminal\"") && data.contains("reader-visible");
    tree(handle, cx, "visible terminal", visible).await?;

    let password = Zeroizing::new(uuid::Uuid::new_v4().to_string());
    let secret = SecretText::new(password.to_string());
    let host = view.update(cx, |v, _| v.host.clone())?;
    let ready = cx
        .background_executor()
        .spawn(async move {
            let Ok(key) = host.credentials.prepare_initial_recovery() else {
                return false;
            };
            host.credentials
                .initialize(secret, key, Default::default())
                .is_ok()
        })
        .await;
    ensure!(ready, "temporary vault failed");
    view.update(cx, |v, cx| v.lock(cx))?;
    tree(handle, cx, "locked terminal absent", |json| {
        json.contains("解锁") && !json.contains("\"Terminal\"") && !json.contains("reader-visible")
    })
    .await?;
    view.update(cx, |v, cx| v.unlock(cx))?;
    type_text(handle, cx, &password);
    ensure!(
        view.update(cx, |v, _| v
            .dialogs
            .last()
            .and_then(|d| d.fields.first())
            .is_some_and(
                |field| field.secret && field.value() == password.as_str()
            ))?,
        "test password was not entered"
    );
    let protected = |json: &str| {
        json.contains("\"PasswordInput\"")
            && json.contains("按住显示主密码")
            && !json.contains("reader-visible")
            && !json.contains(password.as_str())
    };
    tree(handle, cx, "password field masked", protected).await?;
    let layout = view.update(cx, |v, _| {
        v.dialogs.last().unwrap().fields[0].layout.clone()
    })?;
    let position = layout
        .reveal_bounds()
        .context("missing password eye")?
        .center();
    handle.update(cx, |_, w, cx| w.dispatch_event(press(position), cx))?;
    tree(
        handle,
        cx,
        "visible password omitted from the tree",
        |json| !layout.is_masked() && protected(json),
    )
    .await?;
    handle.update(cx, |_, w, cx| w.dispatch_event(release(position), cx))?;
    type_text(handle, cx, "\r");
    tree(handle, cx, "unlocked terminal restored", visible).await?;
    Ok(())
}
