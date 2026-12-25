//! Opt-in TUI checks. Unix uses tmux and vim.tiny without swap or viminfo.
//! Windows uses Microsoft Edit and a private file.
use super::{Workbench, type_text};
use anyhow::Result;
use gpui::{AnyWindowHandle, AsyncApp, Keystroke, WeakEntity, px, size};
use qterm_runtime::Phase;
use qterm_terminal::{Frame, Size};
use std::time::Duration;

mod windows;

type View = WeakEntity<Workbench>;

pub(super) async fn until(
    view: &View,
    cx: &mut AsyncApp,
    label: &str,
    check: impl Fn(&Frame) -> bool,
) -> Result<Size> {
    for _ in 0..300 {
        cx.background_executor()
            .timer(Duration::from_millis(60))
            .await;
        let matched = view.update(cx, |v, _| {
            let pane = v.env.pane()?;
            let frame = pane.frame.as_ref()?;
            (pane.session.as_ref()?.status().phase == Phase::Ready
                && pane.grid?.size() == frame.size
                && check(frame))
            .then_some(frame.size)
        })?;
        if let Some(size) = matched {
            eprintln!("TUI {label} {}x{}", size.columns, size.rows);
            return Ok(size);
        }
    }
    anyhow::bail!("TUI timeout at {label}")
}

fn contains(frame: &Frame, text: &str) -> bool {
    (0..frame.size.rows).any(|y| frame.text(y).contains(text))
}

pub(super) async fn exercise(
    handle: AnyWindowHandle,
    view: &View,
    cx: &mut AsyncApp,
) -> Result<()> {
    if cfg!(windows) {
        return windows::exercise(handle, view, cx).await;
    }
    until(view, cx, "shell", |f| !f.modes.alternate).await?;
    let id = uuid::Uuid::new_v4();
    type_text(
        handle,
        cx,
        &format!(
            "printf 'main-%s\\n' before; tmux -L qterm-{id} -f /dev/null new-session 'vim.tiny -N -n -u NONE -i NONE'; printf 'main-%s\\n' after\r"
        ),
    );
    let original = until(view, cx, "tmux + vim", |f| {
        f.modes.alternate && contains(f, "~")
    })
    .await?;
    type_text(handle, cx, "inative-editor");
    until(view, cx, "insert", |f| {
        f.modes.alternate && f.text(0).starts_with("native-editor")
    })
    .await?;
    handle.update(cx, |_, window, _| window.resize(size(px(824.), px(540.))))?;
    until(view, cx, "reflow", |f| {
        f.size != original && f.modes.alternate && f.text(0).starts_with("native-editor")
    })
    .await?;
    handle.update(cx, |_, window, cx| {
        window.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx)
    })?;
    cx.background_executor()
        .timer(Duration::from_millis(600))
        .await;
    type_text(handle, cx, ":q!\r");
    until(view, cx, "back to main", |f| {
        !f.modes.alternate
            && contains(f, "main-before")
            && contains(f, "main-after")
            && !contains(f, "native-editor")
    })
    .await?;
    type_text(handle, cx, "printf 'continuation-%s\\n' ok\r");
    until(view, cx, "input restored", |f| {
        contains(f, "continuation-ok")
    })
    .await?;
    Ok(())
}
