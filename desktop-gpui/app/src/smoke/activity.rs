//! Exercise the tab signal through two real PTYs, including hidden workspaces.
use super::{Action, Workbench, model, tui};
use crate::{settings::Setting, workspace::tabs::WorkspaceTabLayout};
use anyhow::{Result, ensure};
use gpui::{AsyncApp, WeakEntity};
use qterm_core::domain::{settings::AppTheme, workspace::SplitDirection};
use qterm_terminal::ActivityProtocol;
use std::time::Duration;

type View = WeakEntity<Workbench>;

async fn expect(view: &View, cx: &mut AsyncApp, ids: [&str; 2], expected: [bool; 2]) -> Result<()> {
    for _ in 0..120 {
        cx.background_executor()
            .timer(Duration::from_millis(50))
            .await;
        let matched = view.update(cx, |v, _| {
            let ws = &v.env.doc.workspaces;
            v.settings_queue.is_empty()
                && ids.map(|id| v.env.panes[id].task_running) == expected
                && v.env.has_running_task(&model::all(&ws[0].layout)) == expected.contains(&true)
                && ws
                    .iter()
                    .skip(1)
                    .all(|w| !v.env.has_running_task(&model::all(&w.layout)))
                && ids.iter().all(|id| !v.env.panes[*id].unread)
        })?;
        if matched {
            eprintln!("Workspace activity passed {expected:?}");
            return Ok(());
        }
    }
    anyhow::bail!("expected pane activity {expected:?}");
}

pub(super) async fn exercise(view: &View, cx: &mut AsyncApp) -> Result<()> {
    tui::until(view, cx, "first shell", |_| true).await?;
    let first = view.update(cx, |v, cx| {
        let first = v.env.active().to_owned();
        v.split(SplitDirection::Horizontal, cx);
        first
    })?;
    tui::until(view, cx, "second shell", |_| true).await?;
    let (second, bounds) = view.update(cx, |v, _| {
        (
            v.env.active().to_owned(),
            v.env.pane().unwrap().grid.unwrap().bounds,
        )
    })?;
    let ids = [first.as_str(), second.as_str()];
    let send = |id: &str, command: &str, cx: &mut AsyncApp| -> Result<()> {
        view.update(cx, |v, _| {
            v.env.panes[id]
                .session
                .as_ref()
                .unwrap()
                .write(command.to_owned())
        })?
        .map_err(anyhow::Error::msg)
    };
    view.update(cx, |v, _| -> Result<()> {
        for (file, body) in [
            ("working", "7501;state=working"),
            ("blocked", "7501;state=blocked"),
            ("done", "7501;state=done"),
            ("command", "133;C"),
            ("finished", "133;D;0"),
            ("progress", "9;4;1;42"),
            ("cleared", "9;4;0"),
        ] {
            std::fs::write(v.host.root.join(file), format!("\x1b]{body}\x07"))?;
        }
        Ok(())
    })??;
    let hold = |start: &str, end: &str| {
        if cfg!(windows) {
            format!("type {start} & set /p QTERM_TEST=wait & type {end}\r")
        } else {
            format!("cat {start}; read QTERM_TEST; cat {end}\r")
        }
    };
    for (protocol, start, end) in [
        (ActivityProtocol::Osc7501, "working", "done"),
        (ActivityProtocol::Osc133, "command", "finished"),
        (ActivityProtocol::Osc9_4, "progress", "cleared"),
    ] {
        eprintln!("Testing {protocol:?}");
        send(&first, &hold(start, end), cx)?;
        expect(view, cx, ids, [true, false]).await?;
        view.update(cx, |v, cx| {
            v.settings_at(4, cx);
            v.save_settings(Setting::Activity(protocol, false), cx);
        })?;
        expect(view, cx, ids, [false, false]).await?;
        view.update(cx, |v, cx| {
            v.save_settings(Setting::Activity(protocol, true), cx)
        })?;
        expect(view, cx, ids, [false, false]).await?;
        view.update(cx, |v, cx| v.close_top_dialog(cx))?;
        send(&first, "done\r", cx)?;
    }

    // The foreground process stays open while waiting for user input.
    let turns = if cfg!(windows) {
        "type working & set /p QTERM_TEST=wait & type blocked & set /p QTERM_TEST=wait & type working & set /p QTERM_TEST=wait & type done\r"
    } else {
        "cat working; read QTERM_TEST; cat blocked; read QTERM_TEST; cat working; read QTERM_TEST; cat done\r"
    };
    send(&first, turns, cx)?;
    expect(view, cx, ids, [true, false]).await?;
    send(&first, "next\r", cx)?;
    expect(view, cx, ids, [false, false]).await?;
    send(&first, "next\r", cx)?;
    expect(view, cx, ids, [true, false]).await?;
    ensure!(
        view.update(cx, |v, _| v.env.pane().unwrap().grid.unwrap().bounds
            == bounds)?
    );
    view.update(cx, |v, cx| v.change(Action::Add, cx))?;
    tui::until(view, cx, "other workspace", |_| true).await?;
    send(&second, &hold("progress", "cleared"), cx)?;
    expect(view, cx, ids, [true, true]).await?;
    send(&first, "done\r", cx)?;
    expect(view, cx, ids, [false, true]).await?;
    for layout in [WorkspaceTabLayout::Top, WorkspaceTabLayout::Sidebar] {
        for theme in [AppTheme::Dark, AppTheme::Light, AppTheme::Cyberpunk] {
            view.update(cx, |v, cx| {
                v.app_settings.workspace.layout = layout;
                v.app_settings.appearance.theme = theme;
                cx.notify();
            })?;
            cx.background_executor()
                .timer(Duration::from_millis(300))
                .await;
        }
    }
    send(&second, "done\r", cx)?;
    expect(view, cx, ids, [false, false]).await
}
