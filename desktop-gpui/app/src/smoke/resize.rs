//! Exercise the real layout -> terminal -> PTY resize path while the shell
//! scrolls. Marker strings are assembled in the shell, never echoed on input.
use super::{Action, Workbench, tui, type_text};
use anyhow::{Result, ensure};
use gpui::{AnyWindowHandle, AsyncApp, WeakEntity, px, size};
use qterm_runtime::Edit;
use std::time::Duration;

type View = WeakEntity<Workbench>;

async fn settle(cx: &mut AsyncApp, millis: u64) {
    cx.background_executor()
        .timer(Duration::from_millis(millis))
        .await;
}

async fn mark(handle: AnyWindowHandle, view: &View, cx: &mut AsyncApp, label: &str) -> Result<()> {
    let command = if cfg!(windows) {
        format!("echo %QTERM_TAG%-{label}\r")
    } else {
        format!("printf '%s-{label}\\n' \"$QTERM_TAG\"\r")
    };
    type_text(handle, cx, &command);
    let marker = format!("resize-probe-{label}");
    tui::until(view, cx, label, |f| {
        (0..f.size.rows).any(|i| f.text(i).trim() == marker)
    })
    .await?;
    Ok(())
}

fn emit(view: &View, cx: &mut AsyncApp, index: usize, tail: &str) -> Result<()> {
    let line = if cfg!(windows) {
        format!("echo %QTERM_TAG%-{index:03}-{tail}\r")
    } else {
        format!("printf '%s-{index:03}-{tail}\\n' \"$QTERM_TAG\"\r")
    };
    ensure!(
        view.update(cx, |v, _| v
            .terminal()
            .is_some_and(|s| s.write(line).is_ok()))?,
        "input rejected"
    );
    Ok(())
}

pub(super) async fn exercise(
    handle: AnyWindowHandle,
    view: &View,
    cx: &mut AsyncApp,
) -> Result<()> {
    let original = tui::until(view, cx, "initial", |_| true).await?;
    type_text(
        handle,
        cx,
        if cfg!(windows) {
            "set QTERM_TAG=resize-probe\rcls\r"
        } else {
            "QTERM_TAG=resize-probe\rprintf '\\033[H\\033[2J'\r"
        },
    );
    mark(handle, view, cx, "before").await?;
    let long = "0123456789".repeat(18);
    for i in 1..=40 {
        emit(view, cx, i, &long)?;
        if i % 5 == 0 {
            settle(cx, 15).await;
        }
    }
    emit(view, cx, 0, "repeat")?;
    emit(view, cx, 0, "repeat")?;
    mark(handle, view, cx, "filled").await?;
    let generation = view.update(cx, |v, _| v.terminal().map(|s| s.generation))?;
    for i in 41..=72 {
        let step = ((i - 41) % 8) as f32;
        let point = if ((i - 41) / 8) % 2 == 0 {
            step
        } else {
            7. - step
        };
        handle.update(cx, |_, w, _| {
            w.resize(size(px(590. + 60. * point), px(435. + 38. * point)))
        })?;
        emit(view, cx, i, "live")?;
        settle(cx, 16).await;
    }
    let narrow = tui::until(view, cx, "after rapid resize", |f| {
        f.size.columns < original.columns && f.size.rows < original.rows
    })
    .await?;
    mark(handle, view, cx, "narrow").await?;
    view.update(cx, |v, cx| v.change(Action::Add, cx))?;
    tui::until(view, cx, "second workspace", |_| true).await?;
    view.update(cx, |v, cx| {
        let first_tab = v.env.doc.workspaces[0].id.clone();
        v.change(Action::Switch(first_tab), cx);
    })?;
    handle.update(cx, |_, w, _| w.resize(size(px(1080.), px(690.))))?;
    tui::until(view, cx, "restored", |f| {
        f.size.columns > narrow.columns && f.size.rows > narrow.rows
    })
    .await?;
    mark(handle, view, cx, "after").await?;
    settle(cx, 250).await;
    ensure!(
        view.update(cx, |v, _| v.terminal().is_some_and(|s| Some(s.generation)
            == generation
            && s.edit(Edit::SelectAll)))?
    );
    tui::until(view, cx, "scrollback", |f| {
        f.selection
            .as_ref()
            .is_some_and(|s| s.contains("resize-probe-after"))
    })
    .await?;
    let selected = view
        .update(cx, |v, _| v.env.pane()?.frame.as_ref()?.selection.clone())?
        .unwrap_or_default();
    for label in ["before", "filled", "narrow", "after"] {
        let count = selected.matches(&format!("resize-probe-{label}")).count();
        ensure!(count == 1, "marker {label} occurred {count} times");
    }
    let repeats = selected.matches("resize-probe-000-repeat").count();
    ensure!(repeats == 2, "two identical lines became {repeats}");
    let mut cursor = 0;
    for i in 1..=72 {
        let suffix = if i <= 40 { long.as_str() } else { "live" };
        let expected = format!("resize-probe-{i:03}-{suffix}");
        let mut hits = selected.match_indices(&expected);
        let start = hits
            .next()
            .ok_or_else(|| anyhow::anyhow!("line {i} missing or truncated"))?
            .0;
        ensure!(
            hits.next().is_none() && start >= cursor,
            "line {i} duplicated or out of order"
        );
        cursor = start + expected.len();
    }
    eprintln!("Resize probe passed with 40 wrapped, 2 identical and 32 live rows");
    Ok(())
}
