//! Paste into real local and API terminals, without changing the OS clipboard.
use super::{Workbench, tui};
use anyhow::{Result, ensure};
use gpui::{AsyncApp, WeakEntity};
use qterm_client::Client;
use std::time::Duration;
use zeroize::Zeroizing;

pub(super) async fn exercise(view: &WeakEntity<Workbench>, cx: &mut AsyncApp) -> Result<()> {
    let mut input = Zeroizing::new(String::new());
    std::io::stdin().read_line(&mut input)?;
    let mut parts = input.split_whitespace();
    let origin = parts.next().unwrap_or_default();
    ensure!(origin.starts_with("http://127.0.0.1:"));
    let client = Client::new(origin, false).map_err(|_| anyhow::anyhow!("fixture origin"))?;
    let password = Zeroizing::new(parts.next().unwrap_or_default().to_owned());
    let root = view.update(cx, |v, _| v.host.root.clone())?;
    for remote in [false, true] {
        let (name, marker) = if remote {
            ("workspace.zip", "file-1.zip")
        } else {
            ("clipboard.png", "clipboard.png")
        };
        let path = root.join(name);
        if remote {
            std::fs::File::create(&path)?.set_len(32 * 1024 * 1024)?;
        } else {
            std::fs::write(&path, include_bytes!("../../assets/icons/128x128.png"))?;
        }
        let grid = tui::until(view, cx, name, |_| true).await?;
        view.update(cx, |v, cx| {
            v.paste_paths(Some(vec![path]), cx);
            v.send("-after", cx);
        })?;
        let after = tui::until(view, cx, "path inserted", |frame| {
            let text: String = (0..frame.size.rows).map(|row| frame.text(row)).collect();
            text.split_once(marker)
                .is_some_and(|(_, rest)| rest.contains("-after"))
        })
        .await?;
        ensure!(grid == after, "paste changed terminal dimensions");
        ensure!(view.update(cx, |v, _| v.dialogs.is_empty()
            && v.pasting.is_none()
            && v.env.pane().is_some_and(|p| p.paste_status.is_some()))?);
        if !remote {
            view.update(cx, |v, cx| {
                v.admission(client.clone(), Some(password.clone()), cx)
            })?;
            for _ in 0..200 {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                if view.update(cx, |v, _| v.env.remote.is_some())? {
                    break;
                }
            }
            ensure!(view.update(cx, |v, _| v.env.remote.is_some())?);
        }
    }
    cx.background_executor()
        .timer(Duration::from_millis(
            crate::design::motion::NOTICE_DISMISS_INFO_MS + 200,
        ))
        .await;
    ensure!(view.update(cx, |v, _| {
        v.env.pane().is_some_and(|p| p.paste_status.is_none())
    })?);
    Ok(())
}
