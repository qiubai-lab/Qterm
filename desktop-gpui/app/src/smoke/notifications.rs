//! A real PTY drives a background pane using a fixture in the test profile.
//! The smoke host never calls the OS notification or clipboard adapters.
use super::{Action, Workbench, tui};
use anyhow::{Result, ensure};
use gpui::{AsyncApp, WeakEntity};
use qterm_core::domain::workspace::SplitDirection;
use qterm_runtime::{Target, notifications::Change};
use std::time::Duration;

type View = WeakEntity<Workbench>;

async fn wait(
    view: &View,
    cx: &mut AsyncApp,
    name: &str,
    check: impl Fn(&Workbench) -> bool,
) -> Result<()> {
    for _ in 0..200 {
        cx.background_executor()
            .timer(Duration::from_millis(50))
            .await;
        if view.update(cx, |v, _| check(v))? {
            eprintln!("Notification check: {name}");
            return Ok(());
        }
    }
    anyhow::bail!("timeout at {name}")
}

async fn signal(view: &View, cx: &mut AsyncApp, id: &str, n: u8, expected: bool) -> Result<()> {
    let marker = format!("signal-{n}");
    view.update(cx, |v, _| -> Result<()> {
        let filename = format!("bell-{n}.txt");
        std::fs::write(v.host.root.join(&filename), format!("\x07{marker}\r\n"))?;
        let command = if cfg!(windows) { "type" } else { "cat" };
        v.env.panes[id]
            .session
            .as_ref()
            .unwrap()
            .write(format!("{command} {filename}\r"))
            .map_err(anyhow::Error::msg)?;
        Ok(())
    })??;
    wait(view, cx, "shell output", |v| {
        v.env.panes[id]
            .frame
            .as_ref()
            .is_some_and(|f| (0..f.size.rows).any(|y| f.text(y).trim() == marker))
    })
    .await?;
    ensure!(
        view.update(cx, |v, _| v.env.panes[id].unread == expected)?,
        "unexpected unread state after signal {n}"
    );
    Ok(())
}

pub(super) async fn exercise(view: &View, cx: &mut AsyncApp) -> Result<()> {
    tui::until(view, cx, "notification shell", |_| true).await?;
    let id = view.update(cx, |v, cx| {
        v.reconnect(
            Target::Local {
                directory: Some(v.host.root.clone()),
            },
            cx,
        );
        v.env.active().to_owned()
    })?;
    tui::until(view, cx, "fixture shell", |_| true).await?;
    view.update(cx, |v, cx| v.split(SplitDirection::Horizontal, cx))?;
    tui::until(view, cx, "active sibling", |_| true).await?;
    signal(view, cx, &id, 1, true).await?;
    ensure!(
        view.update(cx, |v, _| !v.env.pane().unwrap().unread)?,
        "wrong pane marked"
    );
    view.update(cx, |v, cx| v.save_notifications(Change::Enabled(false), cx))?;
    wait(view, cx, "disabled", |v| {
        !v.notifications.preferences.enabled && !v.env.panes[&id].unread
    })
    .await?;
    signal(view, cx, &id, 2, false).await?;
    view.update(cx, |v, cx| v.save_notifications(Change::Enabled(true), cx))?;
    wait(view, cx, "enabled", |v| v.notifications.preferences.enabled).await?;
    view.update(cx, |v, _| {
        // Headless window managers need not activate the test window.
        v.active = true;
        v.notifications.smoke_delivery = None;
    })?;
    signal(view, cx, &id, 3, true).await?;
    ensure!(
        view.update(cx, |v, _| v.notifications.smoke_delivery.is_none())?,
        "visible split triggered a system notification"
    );
    view.update(cx, |v, cx| {
        v.change(Action::Focus(id.clone()), cx);
    })?;
    ensure!(
        view.update(cx, |v, _| !v.env.panes[&id].unread)?,
        "focus left unread marker"
    );
    signal(view, cx, &id, 4, false).await?;
    #[cfg(unix)]
    {
        let (tab, generation) = view.update(cx, |v, cx| {
            let tab = v.env.doc.active_workspace_id.clone();
            let generation = v.terminal().unwrap().generation;
            v.change(Action::Add, cx);
            v.env.panes[&id]
                .session
                .as_ref()
                .unwrap()
                .write("printf '\\033]9;ready\\007'\r")
                .unwrap();
            (tab, generation)
        })?;
        wait(view, cx, "hidden workspace OSC 9", |v| {
            v.env.panes[&id].unread && v.notifications.smoke_delivery == Some(generation)
        })
        .await?;
        view.update(cx, |v, cx| v.change(Action::Switch(tab), cx))?;
    }
    let previous = view.update(cx, |v, cx| {
        let generation = v.terminal().unwrap().generation;
        v.reconnect(Target::Local { directory: None }, cx);
        generation
    })?;
    tui::until(view, cx, "replacement", |_| true).await?;
    ensure!(
        view.update(cx, |v, _| !v.env.panes[&id].unread
            && v.terminal().unwrap().generation != previous)?,
        "new session inherited unread marker"
    );
    Ok(())
}
