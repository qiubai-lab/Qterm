//! No external SSH endpoint, credentials or clipboard. The fake profiles only
//! exist in memory, so even the failure path stops at local profile lookup.
use super::{Handle, View, Workbench, click, detach_from_header, pause, tui, wait_for};
use crate::design::size as geometry;
use crate::workspace::model::{self, Action};
use anyhow::{Result, ensure};
use gpui::{AnyWindowHandle, AsyncApp, EntityInputHandler, Keystroke, point, px};
use qterm_core::domain::profile::{AuthPreference, ConnectionProfile, ProfileId};
use qterm_runtime::Phase;

fn key(window: Handle, name: &'static str, cx: &mut AsyncApp) -> Result<()> {
    let handle: AnyWindowHandle = window.into();
    handle.update(cx, |_, w, cx| {
        w.dispatch_keystroke(Keystroke::parse(name).unwrap(), cx);
    })
}

async fn click_header(child: Handle, x: f32, cx: &mut AsyncApp) -> Result<()> {
    let origin = child.update(cx, |v, w, _| v.content_bounds(w).origin)?;
    let offset = point(
        px(geometry::FLOAT_HEADER_INSET + x),
        px(geometry::FLOAT_HEADER_HEIGHT / 2.),
    );
    click(child.into(), origin + offset, cx).await
}

async fn open(child: Handle, cx: &mut AsyncApp) -> Result<()> {
    child.update(cx, |_, w, _| w.activate_window())?;
    wait_for(child, cx, "close animation", |v| {
        v.closing_popovers.is_empty() && v.closing_dialogs.is_empty()
    })
    .await?;
    click_header(child, 36., cx).await?;
    wait_for(child, cx, "connection button", |v| {
        v.popover.as_ref().is_some_and(|p| p.picker.is_some())
    })
    .await
}

pub(in crate::smoke) async fn exercise(
    handle: AnyWindowHandle,
    view: &View,
    cx: &mut AsyncApp,
) -> Result<()> {
    let main = handle.downcast::<Workbench>().unwrap();
    tui::until(view, cx, "floating connection source", |_| true).await?;
    let (id, original) = main.read_with(cx, |v, _| {
        (v.env.active().to_owned(), v.terminal().unwrap().generation)
    })?;
    let child = detach_from_header(main, view, &id, cx).await?;
    wait_for(child, cx, "floating grid", |v| {
        v.env.pane().is_some_and(|p| p.grid.is_some())
    })
    .await?;
    open(child, cx).await?;
    key(child, "enter", cx)?;
    ensure!(child.read_with(cx, |v, _| v.terminal().unwrap().generation == original)?);

    for downs in [1, 2] {
        open(child, cx).await?;
        for _ in 0..downs {
            key(child, "down", cx)?;
        }
        key(child, "enter", cx)?;
        wait_for(main, cx, "profile editor", |v| {
            v.dialogs
                .last()
                .is_some_and(|d| d.connection_editor.is_some())
        })
        .await?;
        key(main, "escape", cx)?;
        wait_for(main, cx, "editor dismissed", |v| {
            v.dialogs.is_empty() && v.closing_dialogs.is_empty()
        })
        .await?;
    }
    eprintln!("Floating picker: local, add SSH and manage profiles");
    view.update(cx, |v, cx| {
        for (label, auth) in [
            ("手动认证", AuthPreference::Manual),
            ("fixture", AuthPreference::SshAgent),
        ] {
            let key = if auth == AuthPreference::Manual {
                "manual"
            } else {
                "missing"
            };
            v.env.profiles.push(
                ConnectionProfile::new(
                    ProfileId::parse(key).unwrap(),
                    label,
                    "demo.invalid",
                    22,
                    "tester",
                    auth,
                    None,
                )
                .unwrap(),
            );
        }
        v.change(Action::Add, cx);
    })?;
    tui::until(view, cx, "unrelated workspace", |_| true).await?;
    let other = main.read_with(cx, |v, _| v.terminal().unwrap().generation)?;
    wait_for(child, cx, "profiles synced", |v| v.env.profiles.len() == 2).await?;
    child.update(cx, |_, w, _| {
        w.resize(gpui::size(
            px(geometry::FLOAT_MIN_WIDTH + 2. * geometry::FLOAT_SHADOW_INSET),
            px(geometry::FLOAT_MIN_HEIGHT + 2. * geometry::FLOAT_SHADOW_INSET),
        ))
    })?;
    wait_for(child, cx, "compact picker", |v| {
        v.env
            .pane()
            .and_then(|p| p.grid)
            .is_some_and(|g| g.bounds.size.width <= px(geometry::FLOAT_MIN_WIDTH))
    })
    .await?;
    open(child, cx).await?;
    child.update(cx, |v, w, cx| v.replace_text_in_range(None, "手动", w, cx))?;
    key(child, "enter", cx)?;
    wait_for(child, cx, "manual authentication", |v| {
        v.dialogs.last().is_some_and(|d| d.title == "SSH 身份认证")
    })
    .await?;
    key(child, "escape", cx)?;
    ensure!(child.read_with(cx, |v, _| v.terminal().unwrap().generation == original)?);
    open(child, cx).await?;
    child.update(cx, |v, w, cx| {
        v.replace_text_in_range(None, "fixture", w, cx)
    })?;
    key(child, "enter", cx)?;
    wait_for(child, cx, "switch SSH", |v| {
        v.terminal()
            .is_some_and(|s| s.generation != original && s.status().phase.ended())
    })
    .await?;
    ensure!(main.read_with(cx, |v, _| {
        v.terminal().unwrap().generation == other
            && v.env.panes[&id].floating == Some(child)
            && crate::panels::binding(model::lookup(&v.env.doc, &id).unwrap())
                .0
                .as_deref()
                == Some("missing")
    })?);
    eprintln!("Floating picker: manual auth cancelled, changed only background block");
    pause(cx).await;
    click_header(child, 97., cx).await?;
    wait_for(child, cx, "host info", |v| {
        v.dialogs
            .last()
            .is_some_and(|d| d.host_info_dialog.is_some())
    })
    .await?;
    key(child, "escape", cx)?;
    open(child, cx).await?;
    key(child, "enter", cx)?;
    wait_for(child, cx, "switch back to local", |v| {
        v.terminal()
            .is_some_and(|s| s.status().phase == Phase::Ready)
    })
    .await?;
    let local = child.read_with(cx, |v, _| v.terminal().unwrap().generation)?;
    child.update(cx, |v, _, cx| v.restart(cx))?;
    wait_for(child, cx, "reconnect", |v| {
        v.terminal()
            .is_some_and(|s| s.generation != local && s.status().phase == Phase::Ready)
    })
    .await?;
    let reconnected = child.read_with(cx, |v, _| v.terminal().unwrap().generation)?;
    child.update(cx, |v, _, cx| v.cancel_connection(cx))?;
    wait_for(child, cx, "disconnected", |v| {
        v.terminal().is_none()
            && v.env
                .pane()
                .is_some_and(|p| !p.stopping && p.error.is_some())
    })
    .await?;
    open(child, cx).await?;
    key(child, "enter", cx)?;
    wait_for(child, cx, "restart disconnected local from picker", |v| {
        v.terminal()
            .is_some_and(|s| s.generation != reconnected && s.status().phase == Phase::Ready)
    })
    .await?;
    let last = child.read_with(cx, |v, _| v.terminal().unwrap().generation)?;
    child.update(cx, |v, w, cx| v.restore_terminal(w, cx))?;
    wait_for(main, cx, "restore switched session", |v| {
        v.env.active() == id && v.terminal().is_some_and(|s| s.generation == last)
    })
    .await?;
    eprintln!("Floating connections passed");
    Ok(())
}
