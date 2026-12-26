//! Measure the server form without contacting a server or saving credentials.
use super::{AppTheme, Workbench, tui, type_text};
use crate::{dialogs::Dialog, servers::manager::ServerManager, theme::SERVER_ICON_PRESETS};
use anyhow::{Context, Result, ensure};
use gpui::{
    AnyWindowHandle, AsyncApp, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PlatformInput, WeakEntity, point, px, size,
};
use qterm_runtime::servers::{Change, Entry};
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
    let host = view.update(cx, |v, _| v.host.clone())?;
    let entries = host
        .change_server(Change::Save {
            previous: None,
            entry,
        })
        .map_err(anyhow::Error::msg)?;
    let form = ServerManager::open(entries, true, None);
    let scroll = form.detail_scroll.clone();
    view.update(cx, |v, cx| {
        v.show(Dialog::new("服务器管理").server_manager(form), cx);
    })?;

    let key = |name, cx: &mut AsyncApp| {
        handle.update(cx, |_, window, cx| {
            window.dispatch_keystroke(Keystroke::parse(name).unwrap(), cx)
        })
    };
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
        key("shift-tab", cx)?;
        key("enter", cx)?;
        cx.background_executor()
            .timer(Duration::from_millis(300))
            .await;
        key("shift-tab", cx)?;
        key("right", cx)?;
        key("enter", cx)?;
        ensure!(
            view.update(cx, |v, _| manager(v).map(|m| m.icon_color))??
                == Some(SERVER_ICON_PRESETS[0].1)
        );
        cx.background_executor()
            .timer(Duration::from_millis(300))
            .await;
        ensure!(
            Some(scroll.bounds()) == baseline,
            "color selection moved the editor"
        );
    }

    // Exercise the full picker in high contrast at the minimum window size.
    view.update(cx, |v, cx| v.toggle_contrast(cx))?;
    key("enter", cx)?;
    cx.background_executor()
        .timer(Duration::from_millis(300))
        .await;
    // Hit the hue strip, then drag the saturation/value marker beyond
    // the top-right corner to test clamping and pointer release.
    handle.update(cx, |_, window, cx| {
        let vp = window.viewport_size();
        let at = |x, y| point(vp.width / 2. + px(x), vp.height / 2. + px(y));
        for (start, end) in [
            (at(-130., -87.), at(-130., -87.)),
            (at(171., -8.), at(171., -8.)),
            (at(0., 0.), at(160., -75.)),
        ] {
            for event in [
                PlatformInput::MouseDown(MouseDownEvent {
                    button: MouseButton::Left,
                    position: start,
                    click_count: 1,
                    ..Default::default()
                }),
                PlatformInput::MouseMove(MouseMoveEvent {
                    pressed_button: Some(MouseButton::Left),
                    position: end,
                    ..Default::default()
                }),
                PlatformInput::MouseUp(MouseUpEvent {
                    button: MouseButton::Left,
                    position: end,
                    click_count: 1,
                    ..Default::default()
                }),
            ] {
                window.dispatch_event(event, cx);
            }
            if start.x < vp.width / 2. {
                let hex = view
                    .update(cx, |v, _| {
                        v.dialogs.last().unwrap().fields[0].value().to_owned()
                    })
                    .unwrap();
                assert_eq!(hex, format!("#{:06X}", SERVER_ICON_PRESETS[1].1));
            }
        }
    })?;
    let hex = view
        .update(cx, |v, _| {
            v.dialogs
                .last()?
                .fields
                .first()
                .map(|f| f.value().to_owned())
        })?
        .context("missing HEX input")?;
    let rgb = u32::from_str_radix(hex.trim_start_matches('#'), 16)?;
    ensure!(
        rgb >> 16 == 0 && rgb & 255 > 180 && (rgb >> 8) & 255 > 180,
        "unexpected dragged color {hex}"
    );
    type_text(handle, cx, "xyz\r");
    ensure!(
        view.update(cx, |v, _| v.dialogs.len())? == 2,
        "accepted invalid HEX"
    );
    key("escape", cx)?;
    ensure!(
        view.update(cx, |v, _| manager(v).map(|m| m.icon_color))??
            == Some(SERVER_ICON_PRESETS[0].1)
    );
    key("enter", cx)?;
    type_text(handle, cx, "00aBcd\r");
    view.update(cx, |v, cx| v.submit_server_manager(false, cx))?;
    for _ in 0..100 {
        cx.background_executor()
            .timer(Duration::from_millis(40))
            .await;
        if view.update(cx, |v, _| manager(v).map(|m| !m.busy))?? {
            break;
        }
    }
    ensure!(
        view.update(cx, |v, _| v
            .server_icon_colors
            .get("http://dev.test:8080")
            .copied())?
            == Some(0x00abcd)
    );
    ensure!(host.saved_servers().map_err(anyhow::Error::msg)?[0].icon_color == Some(0x00abcd));
    // The reset action only changes the draft until the manager saves.
    key("shift-tab", cx)?;
    key("enter", cx)?;
    key("tab", cx)?;
    key("enter", cx)?;
    ensure!(view.update(cx, |v, _| manager(v).map(|m| m.icon_color.is_none()))??);
    ensure!(host.saved_servers().map_err(anyhow::Error::msg)?[0].icon_color == Some(0x00abcd));
    eprintln!("Server color presets, drag, HEX, cancel, save and reset passed");

    // The HTTP badge must not move the password input. Stop at the login
    // form so neither synthetic origin receives a network request.
    key("escape", cx)?;
    view.update(cx, |v, cx| v.toggle_contrast(cx))?;
    let mut password_caret = None;
    for (address, theme) in [
        ("http://dev.test:8080", AppTheme::Cyberpunk),
        ("https://dev.test", AppTheme::Light),
        ("http://dev.test:8080", AppTheme::Dark),
    ] {
        let entry = Entry::new("开发服务器", address).map_err(anyhow::Error::msg)?;
        view.update(cx, |v, cx| {
            v.env.settings.appearance.theme = theme;
            let form = ServerManager::open(vec![entry], false, None);
            v.show(Dialog::new("服务器管理").server_manager(form), cx);
            v.submit_server_manager(true, cx);
        })?;
        cx.background_executor()
            .timer(Duration::from_millis(400))
            .await;
        let caret = view
            .update(cx, |v, _| {
                let login = v.dialogs.last()?;
                (login.server_login_dialog.as_ref()?.address_locked
                    && login.fields[0].value() == address
                    && login.selected == 1)
                    .then_some(v.caret)
                    .flatten()
            })?
            .context("missing password input on server login")?;
        ensure!(
            *password_caret.get_or_insert(caret) == caret,
            "HTTP badge moved the password field"
        );
        let remember = view.update(cx, |v, _| {
            v.dialogs
                .last()
                .unwrap()
                .server_login_dialog
                .as_ref()
                .unwrap()
                .remember
                .clone()
        })?;
        ensure!(!remember.get(), "device trust must be opt-in");
        key("tab", cx)?;
        key("space", cx)?;
        ensure!(remember.get(), "device trust not enabled for {address}");
        key("shift-tab", cx)?;
        ensure!(view.update(cx, |v, _| v.dialogs.last().unwrap().selected)? == 1);
        key("escape", cx)?;
    }
    eprintln!("HTTP and HTTPS login dialogs keep the password input aligned");
    Ok(())
}
