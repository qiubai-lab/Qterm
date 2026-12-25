//! Measure the server form without contacting a server or saving credentials.
use super::{AppTheme, Workbench, tui};
use crate::{dialogs::Dialog, servers::manager::ServerManager};
use anyhow::{Context, Result, ensure};
use gpui::{AnyWindowHandle, AsyncApp, WeakEntity, px, size};
use qterm_runtime::servers::Entry;
use std::time::Duration;

fn manager(view: &mut Workbench) -> Result<&mut ServerManager> {
    view.dialogs
        .last_mut()
        .and_then(|dialog| dialog.server_manager.as_mut())
        .context("server manager closed")
}

pub(super) async fn exercise(
    handle: AnyWindowHandle,
    view: &WeakEntity<Workbench>,
    cx: &mut AsyncApp,
) -> Result<()> {
    tui::until(view, cx, "server editor", |_| true).await?;
    let entry = Entry::new("开发服务器", "http://dev.test:8080").map_err(anyhow::Error::msg)?;
    let form = ServerManager::open(vec![entry], true, None);
    let scroll = form.detail_scroll.clone();
    view.update(cx, |v, cx| {
        v.show(Dialog::new("服务器管理").server_manager(form), cx);
    })?;

    for (width, height, theme) in [
        (768., 564., AppTheme::Cyberpunk),
        (640., 480., AppTheme::Light),
        (520., 410., AppTheme::Dark),
    ] {
        handle.update(cx, |_, w, _| w.resize(size(px(width), px(height))))?;
        let mut baseline = None;
        for (selected, validate) in [(None, false), (None, true), (Some(0), false)] {
            view.update(cx, |v, cx| -> Result<()> {
                v.env.settings.appearance.theme = theme;
                if validate {
                    v.submit_server_manager(false, cx);
                    ensure!(
                        matches!(manager(v)?.status, Some((_, true))),
                        "empty server address did not trigger validation"
                    );
                } else {
                    manager(v)?.select(selected);
                }
                cx.notify();
                Ok(())
            })??;
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            let bounds = scroll.bounds();
            ensure!(
                bounds.size.height > px(0.)
                    && scroll.bounds_for_item(0).is_some()
                    && scroll.max_offset().y == px(0.),
                "server form at {width}×{height} ({selected:?}) has {:?} overflow in {bounds:?}",
                scroll.max_offset()
            );
            ensure!(
                *baseline.get_or_insert(bounds) == bounds,
                "server form moved during validation or selection"
            );
        }
        eprintln!("Server editor fits at {width}×{height} in {theme:?}");
    }
    Ok(())
}
