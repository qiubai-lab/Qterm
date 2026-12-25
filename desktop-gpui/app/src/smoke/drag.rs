//! Dispatch only to the temporary smoke window. This uses GPUI's real hit
//! testing, active drag and drop callbacks without moving the OS cursor.
use super::{Workbench, tui, type_text};
use crate::workspace::model;
use anyhow::{Result, ensure};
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
