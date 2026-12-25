//! Desktop interaction regression probe, confined to the --smoke window.
use super::{Workbench, model, tui};
use anyhow::{Context, Result, ensure};
use gpui::{AnyWindowHandle, AsyncApp, EntityInputHandler, Keystroke, WeakEntity};
use qterm_core::domain::workspace::SplitDirection;
use std::time::Duration;

async fn frame(cx: &mut AsyncApp) {
    cx.background_executor()
        .timer(Duration::from_millis(200))
        .await;
}
pub(super) async fn exercise(
    handle: AnyWindowHandle,
    view: &WeakEntity<Workbench>,
    cx: &mut AsyncApp,
) -> Result<()> {
    tui::until(view, cx, "首个终端", |_| true).await?;
    let first = view.update(cx, |v, cx| {
        let first = v.env.active().to_owned();
        v.close_panel(cx);
        assert!(v.dialogs.is_empty());
        v.split(SplitDirection::Horizontal, cx);
        first
    })?;
    tui::until(view, cx, "分屏", |_| true).await?;
    let second = view.update(cx, |v, cx| {
        let pair = (v.env.active().to_owned(), v.terminal().unwrap().generation);
        v.close_panel(cx);
        pair
    })?;
    frame(cx).await;
    ensure!(
        view.update(cx, |v, _| v
            .dialogs
            .last()
            .is_some_and(|d| d.title == "关闭终端？"))?,
        "live close lacked confirmation"
    );
    let key = |key: &'static str, cx: &mut AsyncApp| {
        handle.update(cx, |_, w, cx| {
            w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx)
        })
    };
    key("escape", cx)?;
    ensure!(
        view.update(cx, |v, _| v.dialogs.is_empty()
            && v.env.active() == second.0
            && v.terminal().unwrap().generation == second.1)?,
        "cancel replaced live PTY"
    );
    key(
        if cfg!(target_os = "macos") {
            "cmd-f"
        } else {
            "ctrl-shift-f"
        },
        cx,
    )?;
    handle.update(cx, |_, w, cx| {
        view.update(cx, |v, cx| v.replace_text_in_range(None, "中文", w, cx))
    })??;
    key("left", cx)?;
    handle.update(cx, |_, w, cx| {
        view.update(cx, |v, cx| v.replace_text_in_range(None, "英", w, cx))
    })??;
    ensure!(
        view.update(cx, |v, _| v
            .env
            .pane()
            .and_then(|p| p.search.as_ref())
            .is_some_and(|f| f.value() == "中英文"))?,
        "terminal search lost Chinese caret"
    );
    key("escape", cx)?;
    view.update(cx, |v, cx| v.connections(cx))?;
    frame(cx).await;
    handle.update(cx, |_, w, cx| {
        view.update(cx, |v, cx| v.replace_text_in_range(None, "搜索连接", w, cx))
    })??;
    frame(cx).await;
    ensure!(
        view.update(cx, |v, _| v
            .popover
            .as_ref()
            .and_then(|p| p.picker.as_ref())
            .is_some_and(|p| p.query() == "搜索连接"))?,
        "picker lost IME input"
    );
    key("escape", cx)?;
    view.update(cx, |v, cx| v.close_panel(cx))?;
    key("tab", cx)?;
    key("enter", cx)?;
    frame(cx).await;
    ensure!(
        view.update(cx, |v, _| v.env.active() == first
            && model::all(&model::current(&v.env.doc).layout).len() == 1)?,
        "confirmed close affected wrong panel"
    );
    view.update(cx, |v, cx| v.new_workspace(cx))?;
    tui::until(view, cx, "新工作区", |_| true).await?;
    let original = view.update(cx, |v, cx| {
        v.rename_tab(v.env.doc.active_workspace_id.clone(), false, cx);
        model::current(&v.env.doc).name.clone()
    })?;
    handle.update(cx, |_, w, cx| {
        view.update(cx, |v, cx| v.replace_text_in_range(None, "开发", w, cx))
    })??;
    key("enter", cx)?;
    ensure!(
        view.update(cx, |v, _| model::current(&v.env.doc).name
            == format!("{original}开发"))?,
        "inline rename did not append to the original name"
    );
    view.update(cx, |v, cx| {
        v.tab_menu(v.env.doc.active_workspace_id.clone(), cx)
    })?;
    key("enter", cx)?;
    let caret_x = |cx: &mut AsyncApp| {
        view.update(cx, |v, _| v.tab_ui.caret().map(|b| f32::from(b.center().x)))?
            .context("missing tab rename caret")
    };
    frame(cx).await;
    key("backspace", cx)?;
    frame(cx).await;
    let center = caret_x(cx)?;
    handle.update(cx, |_, w, cx| {
        view.update(cx, |v, cx| v.replace_text_in_range(None, "开发环境", w, cx))
    })??;
    frame(cx).await;
    let right = caret_x(cx)?;
    key("home", cx)?;
    frame(cx).await;
    let left = caret_x(cx)?;
    ensure!(
        left < center && center < right && ((left + right) / 2. - center).abs() <= 1.,
        "tab name shifted off center during rename"
    );
    key("enter", cx)?;
    ensure!(
        view.update(cx, |v, _| model::current(&v.env.doc).name == "开发环境")?,
        "rename failed"
    );
    key(
        if cfg!(target_os = "macos") {
            "cmd-1"
        } else {
            "ctrl-shift-1"
        },
        cx,
    )?;
    frame(cx).await;
    ensure!(
        view.update(cx, |v, _| v.env.active() == first)?,
        "direct tab shortcut failed"
    );
    view.update(cx, |v, cx| v.manage_profiles(cx))?;
    for _ in 0..30 {
        frame(cx).await;
        if view.update(cx, |v, _| {
            v.dialogs
                .last()
                .is_some_and(|d| d.connection_editor.is_some())
        })? {
            break;
        }
    }
    ensure!(
        view.update(cx, |v, _| v
            .dialogs
            .last()
            .is_some_and(|d| d.connection_editor.is_some()))?,
        "connection manager failed"
    );
    key("escape", cx)?;
    view.update(cx, |v, cx| v.settings(cx))?;
    frame(cx).await;
    key("escape", cx)?;
    view.update(cx, |v, cx| {
        v.open_tool_at(
            "files",
            None,
            Some(v.host.root.to_string_lossy().into_owned()),
            cx,
        )
    })?;
    let mut listed = false;
    for _ in 0..30 {
        frame(cx).await;
        listed = view.update(cx, |v, _| {
            v.env
                .tools
                .get(v.env.active())
                .is_some_and(|t| t.files.listing.is_some())
        })?;
        if listed {
            break;
        }
    }
    ensure!(listed, "file browser failed to list the temporary profile");
    eprintln!(
        "GPUI parity: live close, picker, rename, keyboard, connections, settings, files passed"
    );
    Ok(())
}
