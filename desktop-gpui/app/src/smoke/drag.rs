//! Dispatch only to the temporary smoke window. This uses GPUI's real hit
//! testing, active drag and drop callbacks without moving the OS cursor.
use super::{Workbench, tui, type_text};
use crate::{
    design::{size, space},
    workspace::model,
};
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

fn press(position: Point<Pixels>) -> PlatformInput {
    PlatformInput::MouseDown(MouseDownEvent {
        position,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    })
}

fn release(position: Point<Pixels>) -> PlatformInput {
    PlatformInput::MouseUp(MouseUpEvent {
        position,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    })
}

fn sidebar_row(index: usize) -> Point<Pixels> {
    point(
        px(size::WORKSPACE_SIDEBAR / 2.),
        px(size::TITLEBAR
            + size::ROW_DETAIL
            + size::WORKSPACE_LIST_TOP
            + size::WORKSPACE_GROUP
            + space::SM
            + index as f32 * (size::WORKSPACE_ROW + size::WORKSPACE_ROW_GAP)
            + size::WORKSPACE_ROW / 2.),
    )
}

async fn tab_gestures(
    handle: AnyWindowHandle,
    view: &View,
    cx: &mut AsyncApp,
    vertical: bool,
) -> Result<()> {
    let send = |event, cx: &mut AsyncApp| handle.update(cx, |_, w, cx| w.dispatch_event(event, cx));
    let key = |key, cx: &mut AsyncApp| {
        handle.update(cx, |_, w, cx| {
            w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx)
        })
    };
    let first = view.update(cx, |v, _| v.env.doc.active_workspace_id.clone())?;
    if vertical {
        let add = point(
            px(size::WORKSPACE_SIDEBAR - space::MD - size::CONTROL_SM / 2.),
            px(size::TITLEBAR + size::ROW_DETAIL / 2.),
        );
        send(press(add), cx)?;
        send(release(add), cx)?;
    } else {
        view.update(cx, |v, cx| v.new_workspace(cx))?;
    }
    wait(cx, 350).await;
    ensure!(
        view.update(cx, |v, _| v.env.doc.workspaces.len() == 2)?,
        "new workspace button failed"
    );
    let start = if vertical {
        sidebar_row(0)
    } else {
        point(
            px(size::TITLEBAR_BRAND_WIDTH + 40.),
            px(size::TITLEBAR / 2.),
        )
    };
    let perpendicular = start
        + if vertical {
            point(px(110.), px(0.))
        } else {
            point(px(0.), px(110.))
        };
    let across = if vertical {
        sidebar_row(1)
    } else {
        perpendicular + point(px(115.), px(0.))
    };
    for (end, cancel) in [(perpendicular, false), (across, true), (across, false)] {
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
        let close = if vertical {
            point(
                px(size::WORKSPACE_SIDEBAR - 10. - space::SM - size::CONTROL_XS / 2.),
                sidebar_row(usize::from(!confirm)).y,
            )
        } else {
            point(px(size::TITLEBAR_BRAND_WIDTH + x), start.y)
        };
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

    Ok(())
}

/// Exercise the real hitboxes, including a frame between press and release
/// where the path preview has been replaced by its editable control.
pub(super) async fn horizontal(
    handle: AnyWindowHandle,
    view: &View,
    cx: &mut AsyncApp,
) -> Result<()> {
    let send = |event, cx: &mut AsyncApp| handle.update(cx, |_, w, cx| w.dispatch_event(event, cx));
    let key = |key, cx: &mut AsyncApp| {
        handle.update(cx, |_, w, cx| {
            w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx)
        })
    };
    tab_gestures(handle, view, cx, false).await?;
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
        press(start),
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
    handle.update(cx, |_, w, cx| w.dispatch_event(release(end), cx))?;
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

/// Exercise the three scroll backends with real pointer dispatch and redraws.
pub(super) async fn scrollbar(
    handle: AnyWindowHandle,
    view: &View,
    cx: &mut AsyncApp,
) -> Result<()> {
    use super::AppTheme;
    let send = |event, cx: &mut AsyncApp| handle.update(cx, |_, w, cx| w.dispatch_event(event, cx));
    let dir = tempfile::tempdir()?;
    let path = dir.path();
    std::fs::write(
        path.join("lines.txt"),
        "sample\n".repeat(600) + "last-line\n",
    )?;
    for i in 0..120 {
        std::fs::write(path.join(format!("row-{i}")), "")?;
    }
    tui::until(view, cx, "initial shell", |_| true).await?;
    view.update(cx, |v, cx| {
        v.reconnect(
            qterm_runtime::Target::Local {
                directory: Some(path.to_owned()),
            },
            cx,
        )
    })?;
    tui::until(view, cx, "scrollbar shell", |_| true).await?;
    let command = if cfg!(windows) { "type" } else { "cat" };
    view.update(cx, |v, _| {
        v.terminal()
            .unwrap()
            .write(format!("{command} lines.txt\r"))
    })?
    .map_err(anyhow::Error::msg)?;
    tui::until(view, cx, "scrollback", |f| {
        f.history > 500 && (0..f.size.rows).any(|r| f.text(r).trim() == "last-line")
    })
    .await?;
    wait(cx, 300).await;
    let grid = view.update(cx, |v, _| v.env.pane().unwrap().grid.unwrap().bounds)?;
    let edge = point(grid.right() + px(4.), grid.center().y);
    send(pointer(edge, false), cx)?;
    wait(cx, 100).await;
    ensure!(
        view.update(cx, |v, _| v
            .env
            .pane()
            .unwrap()
            .frame
            .as_ref()
            .unwrap()
            .offset
            == 0)?,
        "edge hover scrolled the terminal"
    );
    // Reverse halfway through the expansion, then re-enter mid-fade.
    send(pointer(grid.center(), false), cx)?;
    wait(cx, 65).await;
    send(pointer(edge, false), cx)?;
    wait(cx, 200).await;
    send(press(edge), cx)?;
    tui::until(view, cx, "track press", |f| {
        f.offset.abs_diff(f.history / 2) < 3
    })
    .await?;
    let top = point(grid.center().x, grid.top());
    send(pointer(top, true), cx)?;
    tui::until(view, cx, "drag outside edge", |f| f.offset == f.history).await?;
    let bottom = point(top.x, grid.bottom());
    send(pointer(edge, true), cx)?;
    send(pointer(top, true), cx)?;
    send(release(bottom), cx)?;
    tui::until(view, cx, "release at live output", |f| {
        f.offset == 0 && f.selection.is_none()
    })
    .await?;
    ensure!(view.update(cx, |v, _| v.selection.is_none()
        && v.env.pane().unwrap().grid.unwrap().bounds == grid)?);

    view.update(cx, |v, cx| {
        v.open_tool_at("files", None, Some(path.to_string_lossy().into_owned()), cx)
    })?;
    let mut list = None;
    for _ in 0..50 {
        wait(cx, 100).await;
        list = view.update(cx, |v, _| {
            let files = &v.env.tools.get(v.env.active())?.files;
            let h = files.scroll.0.borrow().base_handle.clone();
            (h.max_offset().y > px(0.)).then_some(h)
        })?;
        if list.is_some() {
            break;
        }
    }
    let list = list.context("scrollable directory did not load")?;
    wait(cx, 350).await;
    let bounds = list.bounds();
    for dy in [-60., 60.] {
        send(
            PlatformInput::Scroll(gpui::ScrollEvent {
                position: bounds.center(),
                delta: gpui::ScrollDelta::Pixels(point(px(0.), px(dy))),
                ..Default::default()
            }),
            cx,
        )?;
        wait(cx, 140).await;
        ensure!(
            view.update(cx, |v, _| v.env.tools[v.env.active()]
                .files
                .scroll_reveal
                .visible)?,
            "wheel did not reveal the slim file scrollbar"
        );
    }
    let first = point(bounds.right() - px(3.), bounds.top() + px(10.));
    let last = point(first.x, bounds.bottom() - px(10.));
    for (theme, contrast, down) in [
        (AppTheme::Dark, false, true),
        (AppTheme::Light, false, false),
        (AppTheme::Cyberpunk, false, true),
        (AppTheme::Cyberpunk, true, false),
    ] {
        view.update(cx, |v, cx| {
            v.app_settings.appearance.theme = theme;
            v.display.manual = contrast;
            v.display.sync(cx);
            cx.notify();
        })?;
        let (from, to) = if down { (first, last) } else { (last, first) };
        let end = point(
            bounds.center().x,
            if down { bounds.bottom() } else { bounds.top() },
        );
        for event in [
            pointer(from, false),
            press(from),
            pointer(to, true),
            release(end),
        ] {
            send(event, cx)?;
            wait(cx, 80).await;
        }
        let expected = if down { -list.max_offset().y } else { px(0.) };
        ensure!(
            (list.offset().y - expected).abs() < px(1.) && list.bounds() == bounds,
            "file list drag failed in {theme:?}: {:?} vs {expected:?}",
            list.offset()
        );
        ensure!(
            view.update(cx, |v, _| v.env.tools[v.env.active()]
                .files
                .selected
                .is_empty()
                && v.popover.is_none())?,
            "scrollbar activated a file row"
        );
    }

    let files_id = view.update(cx, |v, cx| {
        let id = v.env.active().to_owned();
        let file = v.env.tools[&id]
            .files
            .listing
            .as_ref()
            .unwrap()
            .entries
            .iter()
            .find(|e| e.name == "lines.txt")
            .unwrap()
            .clone();
        v.open_entry(&id, file, cx);
        id
    })?;
    for _ in 0..50 {
        wait(cx, 100).await;
        if let Some(editor) = view.update(cx, |v, _| {
            v.env.tools[&files_id]
                .files
                .editor
                .as_ref()
                .map(|e| e.scroll.clone())
        })? && editor.viewport_bounds().size.height > px(0.)
        {
            let bounds = editor.viewport_bounds();
            let start = point(bounds.right() - px(3.), bounds.top() + px(10.));
            let end = point(bounds.center().x, bounds.bottom());
            for event in [
                pointer(start, false),
                press(start),
                pointer(end, true),
                release(end),
            ] {
                send(event, cx)?;
                wait(cx, 80).await;
            }
            ensure!(
                editor.logical_scroll_top().item_ix > 500
                    && editor.bounds_for_item(600).is_some()
                    && !editor.is_scrollbar_dragging(),
                "editor drag did not reach the last page"
            );
            eprintln!("GPUI scrollbar passed for terminal, files, editor and theme changes");
            return Ok(());
        }
    }
    let status = view.update(cx, |v, _| {
        let tool = &v.env.tools[&files_id];
        (
            tool.running.is_some(),
            tool.error.clone(),
            tool.files.editor.is_some(),
        )
    })?;
    anyhow::bail!("scrollable document did not load (busy, error, open) = {status:?}")
}

async fn wait_for_dock(view: &View, cx: &mut AsyncApp, open: bool) -> Result<()> {
    for _ in 0..60 {
        wait(cx, 25).await;
        if view.update(cx, |v, _| {
            v.tab_ui.sidebar_visible() == open
                && !v.tab_ui.sidebar_animating()
                && v.tab_ui.sidebar_visual_inset() == v.tab_ui.sidebar_inset()
        })? {
            return Ok(());
        }
    }
    anyhow::bail!("sidebar did not finish docking (open={open})")
}

// Exercise the same real title/row hitboxes with live PTYs, including a
// moving terminal and a drawer over a minimum-size terminal grid.
pub(super) async fn sidebar(handle: AnyWindowHandle, view: &View, cx: &mut AsyncApp) -> Result<()> {
    use gpui::{EntityInputHandler, Keystroke};
    let send = |event, cx: &mut AsyncApp| handle.update(cx, |_, w, cx| w.dispatch_event(event, cx));
    let key = |key, cx: &mut AsyncApp| {
        handle.update(cx, |_, w, cx| {
            w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx)
        })
    };
    let grid = |cx: &mut AsyncApp| {
        view.update(cx, |v, _| v.env.pane()?.grid)?
            .context("missing sidebar grid")
    };
    let toggle = point(
        px(size::TITLEBAR_BRAND_WIDTH + size::TAB / 2.),
        px(size::TITLEBAR / 2.),
    );
    let first = sidebar_row(0);
    let second = sidebar_row(1);
    let docked = grid(cx)?;
    ensure!(
        docked.bounds.left() >= px(size::WORKSPACE_SIDEBAR),
        "sidebar overlapped the terminal"
    );
    tab_gestures(handle, view, cx, true).await?;
    send(
        PlatformInput::MouseDown(MouseDownEvent {
            position: first,
            button: MouseButton::Left,
            click_count: 2,
            ..Default::default()
        }),
        cx,
    )?;
    send(release(first), cx)?;
    wait(cx, 100).await;
    ensure!(
        view.update(cx, |v, _| v
            .tab_ui
            .caret()
            .is_some_and(|b| b.left() < px(size::WORKSPACE_SIDEBAR)))?,
        "missing sidebar IME caret"
    );
    handle.update(cx, |_, w, cx| {
        view.update(cx, |v, cx| v.replace_text_in_range(None, "开发", w, cx))
    })??;
    key("enter", cx)?;
    ensure!(view.update(cx, |v, _| model::current(&v.env.doc).name.ends_with("开发"))?);
    view.update(cx, |v, cx| v.new_workspace(cx))?;
    tui::until(view, cx, "sidebar second shell", |_| true).await?;
    wait(cx, 400).await;
    send(
        PlatformInput::MouseDown(MouseDownEvent {
            position: second,
            button: MouseButton::Right,
            click_count: 1,
            ..Default::default()
        }),
        cx,
    )?;
    ensure!(
        view.update(cx, |v, _| v.popover.as_ref().is_some_and(|m| m
            .items
            .iter()
            .any(|i| i.label == "关闭上方工作区")))?,
        "vertical context menu did not open"
    );
    key("escape", cx)?;
    wait(cx, 180).await;
    send(press(toggle), cx)?;
    send(release(toggle), cx)?;
    wait_for_dock(view, cx, false).await?;
    let wide = grid(cx)?;
    ensure!(
        wide.bounds.left() + px(size::WORKSPACE_SIDEBAR) == docked.bounds.left(),
        "folding did not release the full width"
    );
    let keys = if cfg!(target_os = "macos") {
        ["cmd-1", "cmd-2"]
    } else {
        ["ctrl-shift-1", "ctrl-shift-2"]
    };
    for (index, chord) in keys.into_iter().enumerate() {
        key(chord, cx)?;
        wait(cx, 130).await;
        ensure!(
            view.update(cx, |v, _| v.tab_ui.active_index() == index
                && v.env.doc.active_workspace_id == v.env.doc.workspaces[index].id
                && v.tab_ui.sidebar_inset() == 0.)?,
            "hidden sidebar lost keyboard order"
        );
    }
    send(press(toggle), cx)?;
    send(release(toggle), cx)?;
    wait_for_dock(view, cx, true).await?;
    ensure!(grid(cx)? == docked, "reopening sidebar moved grid");
    view.update(cx, |v, cx| v.split(SplitDirection::Vertical, cx))?;
    tui::until(view, cx, "sidebar split shell", |_| true).await?;
    wait(cx, 300).await;
    let session = view.update(cx, |v, _| v.terminal().unwrap().generation)?;
    let start = grid(cx)?.bounds.origin + point(px(62.), px(-22.));
    for event in [
        pointer(start, false),
        press(start),
        pointer(start + point(px(16.), px(0.)), true),
        pointer(first, true),
        release(first),
    ] {
        send(event, cx)?;
        wait(cx, 70).await;
    }
    wait(cx, 500).await;
    ensure!(
        view.update(cx, |v, _| v.tab_ui.active_index() == 0
            && v.terminal().is_some_and(|s| s.generation == session)
            && model::all(&model::current(&v.env.doc).layout).len() == 2)?,
        "panel drop did not preserve its PTY"
    );
    handle.update(cx, |_, w, _| {
        w.resize(gpui::size(px(size::MAIN_MIN_WIDTH), px(410.)))
    })?;
    wait(cx, 400).await;
    let small = grid(cx)?;
    // The moved pane is the right child of the destination split.
    ensure!(
        view.update(cx, |v, _| v.tab_ui.sidebar_inset() == 0.
            && model::all(&model::current(&v.env.doc).layout)
                .iter()
                .filter_map(|n| v
                    .env
                    .panes
                    .get(model::key(n))?
                    .grid
                    .map(|g| g.bounds.left()))
                .min()
                == Some(wide.bounds.left()))?,
        "narrow window retained docked space"
    );
    for rename in [false, true] {
        send(press(toggle), cx)?;
        send(release(toggle), cx)?;
        for _ in 0..8 {
            wait(cx, 30).await;
            ensure!(grid(cx)? == small, "drawer animation resized the terminal");
        }
        ensure!(
            view.update(cx, |v, _| v.tab_ui.sidebar_visible())?,
            "drawer did not open"
        );
        if rename {
            // The first click queues dismissal. The second must keep the
            // editor open even after that deadline, and own the first Escape.
            send(press(first), cx)?;
            send(release(first), cx)?;
            wait(cx, 80).await;
            send(
                PlatformInput::MouseDown(MouseDownEvent {
                    position: first,
                    button: MouseButton::Left,
                    click_count: 2,
                    ..Default::default()
                }),
                cx,
            )?;
            send(release(first), cx)?;
            wait(cx, 450).await;
            ensure!(view.update(cx, |v, _| v.tab_ui.sidebar_visible() && v.tab_ui.editing())?);
            key("escape", cx)?;
            ensure!(view.update(cx, |v, _| v.tab_ui.sidebar_visible() && !v.tab_ui.editing())?);
        }
        key("escape", cx)?;
        wait(cx, 200).await;
        ensure!(
            !view.update(cx, |v, _| v.tab_ui.sidebar_visible())?,
            "drawer did not close"
        );
        ensure!(grid(cx)? == small);
    }
    send(press(toggle), cx)?;
    send(release(toggle), cx)?;
    wait(cx, 200).await;
    send(press(second), cx)?;
    send(release(second), cx)?;
    wait(cx, 650).await;
    ensure!(
        view.update(cx, |v, _| v.tab_ui.active_index() == 1
            && !v.tab_ui.sidebar_visible())?,
        "drawer failed to switch workspaces"
    );
    Ok(())
}
