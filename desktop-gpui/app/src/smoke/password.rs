//! Dispatch to a disposable window only. No credentials are submitted.
use super::{AppTheme, Workbench, tui};
use crate::dialogs::field_line::FieldLayout;
use anyhow::{Context, Result, ensure};
use gpui::{
    AnyWindowHandle, AsyncApp, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    PlatformInput, Point, WeakEntity, point, px, size,
};
use std::time::Duration;

async fn settle(cx: &mut AsyncApp) {
    cx.background_executor()
        .timer(Duration::from_millis(250))
        .await;
}

pub(super) fn press(position: Point<Pixels>) -> PlatformInput {
    PlatformInput::MouseDown(MouseDownEvent {
        position,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    })
}

pub(super) fn release(position: Point<Pixels>) -> PlatformInput {
    PlatformInput::MouseUp(MouseUpEvent {
        position,
        button: MouseButton::Left,
        click_count: 1,
        ..Default::default()
    })
}

pub(super) async fn exercise(
    handle: AnyWindowHandle,
    view: &WeakEntity<Workbench>,
    cx: &mut AsyncApp,
) -> Result<()> {
    tui::until(view, cx, "password inputs", |_| true).await?;
    handle.update(cx, |_, w, _| w.resize(size(px(580.), px(500.))))?;
    let send = |event, cx: &mut AsyncApp| handle.update(cx, |_, w, cx| w.dispatch_event(event, cx));

    // Clicking a different row's eye must preserve the edit focus and selection.
    let fields = view.update(cx, |v, cx| {
        v.app_settings.appearance.theme = AppTheme::Light;
        v.show_change_master_dialog(cx);
        let d = v.dialogs.last_mut().unwrap();
        for f in &mut d.fields {
            f.insert("Test-密码-2026");
        }
        d.fields[0].anchor = 0;
        d.fields
            .iter()
            .map(|f| f.layout.clone())
            .collect::<Vec<_>>()
    })?;
    settle(cx).await;
    ensure!(fields.iter().all(FieldLayout::is_masked));
    let eye = fields[1]
        .reveal_bounds()
        .context("missing master password eye")?;
    send(press(eye.center()), cx)?;
    settle(cx).await;
    ensure!(fields[0].is_masked() && !fields[1].is_masked() && fields[2].is_masked());
    ensure!(fields[1].reveal_bounds() == Some(eye), "eye moved on press");
    ensure!(
        view.update(cx, |v, _| {
            let d = v.dialogs.last().unwrap();
            d.selected == 0
                && d.fields[0].range() == (0..d.fields[0].value().len())
                && v.field_drag.is_none()
                && d.fields.iter().all(|f| f.secret)
        })?,
        "revealing changed the selection or field semantics"
    );
    let outside = eye.center() - point(eye.size.width, px(0.));
    send(
        PlatformInput::MouseMove(MouseMoveEvent {
            position: outside,
            pressed_button: Some(MouseButton::Left),
            ..Default::default()
        }),
        cx,
    )?;
    settle(cx).await;
    ensure!(
        fields.iter().all(FieldLayout::is_masked),
        "moving off the eye left a password visible"
    );
    send(release(outside), cx)?;

    // A locked, temporary workspace opens login directly without device lookup.
    let login = view.update(cx, |v, cx| {
        v.close_top_dialog(cx);
        v.env.locked = true;
        v.app_settings.appearance.theme = AppTheme::Cyberpunk;
        v.connect_saved_server("http://127.0.0.1:8080".into(), cx);
        let f = &mut v.dialogs.last_mut().unwrap().fields[1];
        f.insert("Example-2026");
        f.layout.clone()
    })?;
    eprintln!("Checking server password hold and release");
    settle(cx).await;
    let eye = login.reveal_bounds().context("missing login eye")?;
    ensure!(login.is_masked());
    let caret = login.caret();
    send(press(eye.center()), cx)?;
    settle(cx).await;
    ensure!(!login.is_masked() && login.reveal_bounds() == Some(eye));
    send(release(eye.center()), cx)?;
    settle(cx).await;
    ensure!(
        login.is_masked() && login.caret() == caret,
        "release did not restore masking and caret"
    );

    let lock = view.update(cx, |v, cx| {
        v.close_top_dialog(cx);
        v.app_settings.appearance.theme = AppTheme::Dark;
        v.lock_password.insert("Example-2026");
        v.lock_password.layout.clone()
    })?;
    settle(cx).await;
    let eye = lock.reveal_bounds().context("missing lock screen eye")?;
    ensure!(lock.is_masked());
    send(press(eye.center()), cx)?;
    settle(cx).await;
    ensure!(!lock.is_masked());
    send(PlatformInput::MouseExited(Default::default()), cx)?;
    settle(cx).await;
    ensure!(lock.is_masked(), "window exit left the password visible");
    send(release(eye.center()), cx)?;
    Ok(())
}
