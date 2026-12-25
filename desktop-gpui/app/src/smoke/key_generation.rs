//! Verify the draft-only key configuration flow with a disposable, empty manager.
use super::{AppTheme, Workbench, tui, type_text};
use crate::{
    dialogs::Dialog,
    vault::editor::{CredentialManager, PrivateKeyDraft, VaultMode},
};
use anyhow::{Result, ensure};
use gpui::{
    AnyWindowHandle, AsyncApp, Keystroke, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput,
    WeakEntity, point, px, size,
};
use qterm_core::domain::credential::GeneratedPrivateKeyAlgorithm as Algorithm;
use qterm_runtime::account::vault::Kind;
use std::time::Duration;

async fn settle(cx: &mut AsyncApp) {
    cx.background_executor()
        .timer(Duration::from_millis(380))
        .await;
}

pub(super) async fn exercise(
    handle: AnyWindowHandle,
    view: &WeakEntity<Workbench>,
    cx: &mut AsyncApp,
) -> Result<()> {
    tui::until(view, cx, "key options", |_| true).await?;
    let key = |name, cx: &mut AsyncApp| {
        handle.update(cx, |_, window, cx| {
            window.dispatch_keystroke(Keystroke::parse(name).unwrap(), cx)
        })
    };
    let draft = |cx: &mut AsyncApp| {
        view.update(cx, |v, _| {
            v.dialogs
                .first()?
                .credential_manager
                .as_ref()?
                .private_key_draft
                .clone()
        })
    };
    view.update(cx, |v, cx| {
        let mut manager = CredentialManager::open(VaultMode::Unlocked, vec![], None);
        manager.start_create(Kind::PrivateKey);
        v.show(Dialog::new("凭证管理").credential_manager(manager), cx);
        v.show_generate_key_dialog(cx);
    })?;
    handle.update(cx, |_, window, _| window.resize(size(px(660.), px(470.))))?;
    settle(cx).await;
    let selection = |cx: &mut AsyncApp| {
        view.update(cx, |v, _| {
            Some(v.dialogs.last()?.key_algorithm.as_ref()?.selected())
        })
    };
    ensure!(selection(cx)? == Some(Algorithm::Ed25519));
    for theme in [AppTheme::Cyberpunk, AppTheme::Light, AppTheme::Dark] {
        view.update(cx, |v, cx| {
            v.env.settings.appearance.theme = theme;
            cx.notify();
        })?;
        eprintln!("Key options {theme:?}");
        settle(cx).await;
    }
    type_text(handle, cx, "deploy@example.com");
    key("shift-tab", cx)?;
    key("right", cx)?;
    key("down", cx)?;
    eprintln!("Key options selected");
    settle(cx).await;
    ensure!(
        draft(cx)?.is_none(),
        "selecting an algorithm submitted the draft"
    );
    key("enter", cx)?;
    let confirmed = |cx: &mut AsyncApp| -> Result<()> {
        ensure!(matches!(draft(cx)?, Some(PrivateKeyDraft::Generated {
            algorithm: Algorithm::EcdsaP521, comment
        }) if comment == "deploy@example.com"));
        Ok(())
    };
    confirmed(cx)?;
    settle(cx).await;
    view.update(cx, |v, cx| {
        v.show_generate_key_dialog(cx);
        v.toggle_contrast(cx);
    })?;
    handle.update(cx, |_, window, _| window.resize(size(px(520.), px(410.))))?;
    settle(cx).await;
    ensure!(view.update(cx, |v, _| v.dialogs.last().is_some_and(|d| {
        d.fields
            .first()
            .is_some_and(|field| field.value() == "deploy@example.com")
    }))?);
    ensure!(selection(cx)? == Some(Algorithm::EcdsaP521));
    eprintln!("Key options contrast");
    settle(cx).await;
    key("backspace", cx)?;
    handle.update(cx, |_, window, cx| {
        // Click the top-left card on the small window.
        let vp = window.viewport_size();
        let position = point(vp.width / 2. - px(90.), vp.height / 2. - px(33.));
        for event in [
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position,
                click_count: 1,
                ..Default::default()
            }),
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position,
                click_count: 1,
                ..Default::default()
            }),
        ] {
            window.dispatch_event(event, cx);
        }
    })?;
    ensure!(selection(cx)? == Some(Algorithm::Ed25519));
    key("escape", cx)?;
    confirmed(cx)?;
    ensure!(view.update(cx, |v, _| v.dialogs.len() == 1)?);
    eprintln!("Key options confirmed and cancelled without saving");
    Ok(())
}
