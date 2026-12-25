//! Exercise public output selection with synthetic text and no system clipboard access.
use super::{AppTheme, Workbench, tui};
use crate::{
    design::{Type, size, space},
    dialogs::Dialog,
    ui::ReadOnlyText,
    vault::editor::{CredentialManager, VaultMode},
};
use anyhow::{Result, ensure};
use gpui::{
    AnyWindowHandle, AsyncApp, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PlatformInput, WeakEntity, point, px, size,
};
use qterm_runtime::account::vault::{Item, Kind};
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
    tui::until(view, cx, "public key", |_| true).await?;
    let key = |name, cx: &mut AsyncApp| {
        handle.update(cx, |_, window, cx| {
            window.dispatch_keystroke(Keystroke::parse(name).unwrap(), cx)
        })
    };
    let short = ReadOnlyText::new(format!(
        "ssh-ed25519 {} qterm-generated",
        "AbCdef01+/xZ45678".repeat(4)
    ));
    let public = ReadOnlyText::new(format!(
        "ssh-rsa {} 示例@qterm",
        "AbCdEF01234+/5".repeat(25)
    ));
    let item = Item {
        id: "demo".into(),
        name: "开发环境".into(),
        kind: Kind::PrivateKey,
        detail: Some("ed25519".into()),
    };
    let mut manager = CredentialManager::open(VaultMode::Unlocked, vec![item], None);
    manager.public_key = Some(("demo".into(), short.clone()));
    let detail = manager.detail_scroll.clone();
    view.update(cx, |v, cx| {
        v.env.settings.appearance.theme = AppTheme::Cyberpunk;
        v.show(Dialog::new("凭证管理").credential_manager(manager), cx);
    })?;
    handle.update(cx, |_, window, _| window.resize(size(px(930.), px(740.))))?;
    settle(cx).await;
    let bounds = short.scroll.bounds();
    ensure!(short.scroll.max_offset().y == px(0.));
    eprintln!("Public output short");
    settle(cx).await;
    view.update(cx, |v, cx| {
        let manager = v
            .dialogs
            .last_mut()
            .unwrap()
            .credential_manager
            .as_mut()
            .unwrap();
        manager.items[0].detail = Some("RSA".into());
        manager.public_key = Some(("demo".into(), public.clone()));
        cx.notify();
    })?;
    settle(cx).await;
    ensure!(
        public.scroll.bounds() == bounds,
        "changing output length shifted the frame"
    );
    eprintln!(
        "Public text viewport {bounds:?} detail {:?}",
        detail.bounds()
    );
    ensure!(bounds.size.height > px(size::READ_ONLY_TEXT_MIN));
    ensure!((detail.bounds().bottom() - bounds.bottom()).abs() < px(space::XL));

    let start = bounds.origin + point(px(space::MD + 64.), px(space::MD + Type::BODY_SM.line / 2.));
    let end = start + point(px(134.), px(2. * Type::BODY_SM.line));
    let dispatch =
        |event, cx: &mut AsyncApp| handle.update(cx, |_, w, cx| w.dispatch_event(event, cx));
    let down = |position| {
        PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position,
            click_count: 1,
            ..Default::default()
        })
    };
    let drag = |position| {
        PlatformInput::MouseMove(MouseMoveEvent {
            position,
            pressed_button: Some(MouseButton::Left),
            ..Default::default()
        })
    };
    let up = |position| {
        PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position,
            click_count: 1,
            ..Default::default()
        })
    };
    dispatch(down(start), cx)?;
    dispatch(drag(end), cx)?;
    dispatch(up(end), cx)?;
    let selected = public.selected_text().unwrap_or_default().to_owned();
    ensure!(
        selected.len() > 80 && selected.len() < public.value().len() && !selected.contains('\n'),
        "invalid cross-row selection of {} bytes",
        selected.len()
    );
    let mac = cfg!(target_os = "macos");
    key(if mac { "cmd-c" } else { "ctrl-c" }, cx)?;
    let feedback = |cx: &mut AsyncApp| {
        view.update(cx, |v, _| {
            v.dialogs
                .last()?
                .credential_manager
                .as_ref()?
                .feedback
                .clone()
        })
    };
    ensure!(feedback(cx)? == Some(("已复制选中内容".to_owned(), false)));
    for theme in [AppTheme::Cyberpunk, AppTheme::Light, AppTheme::Dark] {
        view.update(cx, |v, cx| {
            v.env.settings.appearance.theme = theme;
            cx.notify();
        })?;
        eprintln!("Public output {theme:?}");
        settle(cx).await;
        ensure!(
            public.scroll.bounds() == bounds && public.selected_text() == Some(selected.as_str())
        );
    }
    // The independent toolbar action always copies the entire original value.
    let copy = point(
        bounds.right() - px(space::XXL),
        bounds.top() - px(space::SM + size::CONTROL_SM / 2.),
    );
    dispatch(down(copy), cx)?;
    dispatch(up(copy), cx)?;
    ensure!(feedback(cx)? == Some(("已复制完整公钥".to_owned(), false)));
    ensure!(!public.focused());
    key(if mac { "cmd-a" } else { "ctrl-a" }, cx)?;
    ensure!(public.selected_text() == Some(public.value()));
    handle.update(cx, |_, w, _| w.resize(size(px(800.), px(610.))))?;
    view.update(cx, |v, cx| v.toggle_contrast(cx))?;
    settle(cx).await;
    let small = public.scroll.bounds();
    eprintln!(
        "Public text resized {small:?}, overflow {:?}",
        public.scroll.max_offset()
    );
    ensure!(
        small.size.height < bounds.size.height
            && small.size.height >= px(size::READ_ONLY_TEXT_MIN - 2.)
    );
    ensure!(
        public.scroll.max_offset().y > px(0.) && public.selected_text() == Some(public.value())
    );
    eprintln!("Public output contrast");
    settle(cx).await;
    key("escape", cx)?;
    ensure!(public.selected_text().is_none() && view.update(cx, |v, _| v.dialogs.len() == 1)?);
    let edge = point(
        small.right() - px(space::MD),
        small.bottom() - px(space::XXS),
    );
    dispatch(down(small.center()), cx)?;
    dispatch(drag(edge), cx)?;
    settle(cx).await;
    dispatch(up(edge), cx)?;
    ensure!(
        public.scroll.offset().y < px(0.)
            && public
                .selected_text()
                .is_some_and(|s| s.ends_with("示例@qterm")),
        "drag did not reach the last line"
    );
    handle.update(cx, |_, w, _| w.resize(size(px(720.), px(460.))))?;
    settle(cx).await;
    ensure!(
        detail.max_offset().y > px(0.)
            && public.scroll.bounds().size.height >= px(size::READ_ONLY_TEXT_MIN - 2.)
    );
    eprintln!("Public text selection and resizing OK");
    Ok(())
}
