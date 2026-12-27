//! Dispatch only to the temporary smoke window. This uses GPUI's real hit
//! testing, active drag and drop callbacks without moving the OS cursor.
use super::{Workbench, tui, type_text};
use crate::{design::size, workspace::model};
use anyhow::{Context, Result, ensure};
use gpui::{
    AnyWindowHandle, AsyncApp, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    PlatformInput, Point, WeakEntity, point, px,
};
use qterm_core::domain::workspace::{LayoutNode, SplitDirection};
use qterm_runtime::Phase;
use std::time::Duration;
use uuid::Uuid;

type View = WeakEntity<Workbench>;

async fn wait(cx: &mut AsyncApp, ms: u64) {
    cx.background_executor()
        .timer(Duration::from_millis(ms))
        .await;
}

fn leaves(view: &Workbench) -> Option<Vec<(String, Uuid)>> {
    model::all(&model::current(&view.env.doc).layout)
        .iter()
        .map(|node| {
            let id = model::key(node);
            let pane = view.env.panes.get(id)?;
            let session = pane.session.as_ref()?;
            let frame = pane.frame.as_ref()?;
            (session.status().phase == Phase::Ready && frame.size == pane.grid?.size())
                .then(|| (id.to_owned(), session.generation))
        })
        .collect()
}

fn pointer(position: Point<Pixels>, down: bool) -> PlatformInput {
    PlatformInput::MouseMove(MouseMoveEvent {
        position,
        pressed_button: down.then_some(MouseButton::Left),
        ..Default::default()
    })
}

/// Exercise the real hitboxes, including a frame between press and release
/// where the path preview has been replaced by its editable control.
pub(super) async fn horizontal(
    handle: AnyWindowHandle,
    view: &View,
    cx: &mut AsyncApp,
) -> Result<()> {
    let send = |event, cx: &mut AsyncApp| handle.update(cx, |_, w, cx| w.dispatch_event(event, cx));
    let press = |position| {
        PlatformInput::MouseDown(MouseDownEvent {
            position,
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        })
    };
    let release = |position| {
        PlatformInput::MouseUp(MouseUpEvent {
            position,
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        })
    };
    let key = |key, cx: &mut AsyncApp| {
        handle.update(cx, |_, w, cx| {
            w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx)
        })
    };
    let first = view.update(cx, |v, cx| {
        let first = v.env.doc.active_workspace_id.clone();
        v.new_workspace(cx);
        first
    })?;
    wait(cx, 350).await;
    let start = point(
        px(size::TITLEBAR_BRAND_WIDTH + 40.),
        px(size::TITLEBAR / 2.),
    );
    let below = start + point(px(0.), px(110.));
    let across = below + point(px(115.), px(0.));
    for (end, cancel) in [(below, false), (across, true), (across, false)] {
        send(press(start), cx)?;
        wait(cx, 60).await;
        send(pointer(end, true), cx)?;
        wait(cx, 100).await;
        ensure!(
            !cx.update(|cx| cx.has_active_drag()),
            "tab started a free-floating drag"
        );
        ensure!(
            view.update(cx, |v, _| v.tab_ui.pressed()
                && v.env.doc.active_workspace_id == first
                && v.env.doc.workspaces[0].id == first)?,
            "tab did not stay in preview until release"
        );
        if cancel {
            key("escape", cx)?;
        }
        send(release(end), cx)?;
        wait(cx, 300).await;
        let index = usize::from(end == across && !cancel);
        ensure!(
            view.update(cx, |v, _| !v.tab_ui.pressed()
                && v.env.doc.active_workspace_id == first
                && v.env.doc.workspaces[index].id == first)?,
            "unexpected order after tab release"
        );
    }

    // After reordering, cancel closing the active tab, then close the inactive one.
    // Each close icon sits on top of the tab's selection and drag target.
    for (x, confirm) in [(246., false), (115., true)] {
        let close = point(px(size::TITLEBAR_BRAND_WIDTH + x), start.y);
        send(pointer(close - point(px(50.), px(0.)), false), cx)?;
        wait(cx, 150).await;
        send(pointer(close, false), cx)?;
        wait(cx, 250).await;
        send(press(close), cx)?;
        wait(cx, 60).await;
        ensure!(
            view.update(cx, |v, _| !v.tab_ui.pressed()
                && v.env.doc.active_workspace_id == first
                && v.dialogs.is_empty())?,
            "pressing close changed selection or started a drag"
        );
        send(release(close), cx)?;
        wait(cx, 200).await;
        ensure!(
            view.update(cx, |v, _| v.dialogs.len() == 1
                && v.env.doc.workspaces.len() == 2)?,
            "tab close did not wait for confirmation"
        );
        if confirm {
            key("tab", cx)?;
            key("enter", cx)?;
        } else {
            key("escape", cx)?;
        }
        wait(cx, 250).await;
        let remaining = if confirm { 1 } else { 2 };
        ensure!(
            view.update(cx, |v, _| v.dialogs.is_empty()
                && v.env.doc.active_workspace_id == first
                && v.env.doc.workspaces.len() == remaining)?,
            "unexpected workspace after close confirmation"
        );
    }

    view.update(cx, |v, cx| {
        v.open_tool_at(
            "files",
            None,
            Some(v.host.root.to_string_lossy().into_owned()),
            cx,
        )
    })?;
    let mut bounds = None;
    for _ in 0..40 {
        wait(cx, 100).await;
        bounds = view.update(cx, |v, _| {
            let files = &v.env.tools.get(v.env.active())?.files;
            let b = files.scroll.0.borrow().base_handle.bounds();
            (files.listing.is_some() && b.size.height > px(0.)).then_some(b)
        })?;
        if bounds.is_some() {
            break;
        }
    }
    let bounds = bounds.context("file browser failed to load")?;
    let left = bounds.origin
        + point(
            px(116.),
            -px(size::FILE_COLUMN_HEADER + size::FILE_TOOLBAR / 2.),
        );
    let right = left + point(px(55.), px(0.));
    for (start, end) in [(left, right), (right, left)] {
        send(press(start), cx)?;
        wait(cx, 100).await;
        send(pointer(end, true), cx)?;
        wait(cx, 100).await;
        let before = view
            .update(cx, |v, _| {
                v.active_file_field()
                    .map(|f| (f.anchor, f.cursor, f.value().len()))
            })?
            .context("path did not enter editing mode")?;
        ensure!(
            before.0 > 0
                && before.1 < before.2
                && before.0 != before.1
                && (before.0 < before.1) == (start.x < end.x),
            "invalid path selection {before:?}"
        );
        send(release(end + point(px(0.), px(90.))), cx)?;
        send(pointer(start, false), cx)?;
        ensure!(
            view.update(cx, |v, _| v.field_drag.is_none()
                && v.active_file_field()
                    .is_some_and(|f| (f.anchor, f.cursor) == (before.0, before.1)))?,
            "release outside the field lost the selection"
        );
    }
    key(
        if cfg!(target_os = "macos") {
            "cmd-a"
        } else {
            "ctrl-a"
        },
        cx,
    )?;
    ensure!(
        view.update(cx, |v, _| v
            .active_file_field()
            .is_some_and(|f| f.range() == (0..f.value().len())))?,
        "select-all stopped working after pointer selection"
    );
    // Exercise the same field renderer in a dialog with proportional text.
    view.update(cx, |v, cx| {
        v.show(
            crate::dialogs::Dialog::new("拖选验证")
                .field("文件名", "测试-e\u{301}-资料-123456.txt"),
            cx,
        )
    })?;
    wait(cx, 300).await;
    let caret = view
        .update(cx, |v, _| v.dialogs.last()?.fields[0].layout.caret())?
        .context("dialog field did not report its caret")?
        .center();
    let middle = caret - point(px(42.), px(0.));
    send(press(caret), cx)?;
    send(pointer(middle, true), cx)?;
    send(release(middle), cx)?;
    let prefix = view
        .update(cx, |v, _| {
            let f = &v.dialogs.last()?.fields[0];
            (f.cursor > 0 && f.cursor < f.anchor && f.anchor == f.value().len())
                .then(|| f.value()[..f.cursor].to_string())
        })?
        .context("dialog did not select a suffix")?;
    type_text(handle, cx, "X");
    ensure!(
        view.update(cx, |v, _| v.dialogs.last().unwrap().fields[0].value()
            == format!("{prefix}X"))?,
        "typing did not replace only the dragged selection"
    );
    Ok(())
}

async fn drag(
    handle: AnyWindowHandle,
    view: &View,
    cx: &mut AsyncApp,
    from: &str,
    to: &str,
    center: bool,
) -> Result<()> {
    let (start, end) = view
        .update(cx, |v, _| {
            let src = v.env.panes[from].grid?.bounds;
            let dst = v.env.panes[to].grid?.bounds;
            let start = src.origin + point(px(62.), px(-22.));
            let y = if center { 0.5 } else { 0.88 };
            let end = dst.origin + point(dst.size.width * 0.5, dst.size.height * y);
            Some((start, end))
        })?
        .ok_or_else(|| anyhow::anyhow!("unmeasured drag target"))?;
    for event in [
        pointer(start, false),
        PlatformInput::MouseDown(MouseDownEvent {
            position: start,
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        }),
        pointer(start + point(px(16.), px(0.)), true),
        pointer(end - point(px(2.), px(0.)), true),
        pointer(end, true),
    ] {
        handle.update(cx, |_, w, cx| w.dispatch_event(event, cx))?;
        wait(cx, 70).await;
    }
    ensure!(
        cx.update(|cx| cx.has_active_drag()),
        "header did not start a drag"
    );
    if !center {
        view.update(cx, |v, _| {
            std::fs::write(v.host.root.join("drag.preview"), "ready")
        })??;
        wait(cx, 650).await;
    }
    handle.update(cx, |_, w, cx| {
        w.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                position: end,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        )
    })?;
    wait(cx, 350).await;
    Ok(())
}

pub(super) async fn exercise(
    handle: AnyWindowHandle,
    view: &View,
    cx: &mut AsyncApp,
) -> Result<()> {
    tui::until(view, cx, "first shell", |_| true).await?;
    view.update(cx, |v, cx| v.split(SplitDirection::Horizontal, cx))?;
    let mut pair = Vec::new();
    for _ in 0..200 {
        wait(cx, 60).await;
        if let Some(ready) = view.update(cx, |v, _| leaves(v))?
            && ready.len() == 2
        {
            pair = ready;
            break;
        }
    }
    ensure!(pair.len() == 2, "expected two live terminals");
    let first = pair[0].0.clone();
    let second = pair[1].0.clone();
    drag(handle, view, cx, &first, &second, true).await?;
    pair.swap(0, 1);
    ensure!(
        view.update(cx, |v, _| leaves(v).as_ref() == Some(&pair)
            && v.env.active() == first)?,
        "center drop did not swap"
    );
    drag(handle, view, cx, &first, &second, false).await?;
    let mut moved = false;
    for _ in 0..140 {
        wait(cx, 60).await;
        moved = view.update(cx, |v, _| {
            leaves(v).as_ref() == Some(&pair)
                && matches!(
                    model::current(&v.env.doc).layout,
                    LayoutNode::Split {
                        direction: SplitDirection::Vertical,
                        ..
                    }
                )
                && v.env.active() == first
        })?;
        if moved {
            break;
        }
    }
    ensure!(moved, "edge drop did not preserve both sessions");
    type_text(
        handle,
        cx,
        if cfg!(windows) {
            "set QTERM_DRAG=drop\recho %QTERM_DRAG%-ready\r"
        } else {
            "printf 'drop-%s\\n' ready\r"
        },
    );
    tui::until(view, cx, "keyboard after drop", |f| {
        (0..f.size.rows).any(|r| f.text(r).trim() == "drop-ready")
    })
    .await?;
    Ok(())
}
