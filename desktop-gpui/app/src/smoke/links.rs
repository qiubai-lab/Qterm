//! Real PTY and GPUI pointer events. The smoke profile records browser
//! requests locally instead of opening any URL or using the clipboard.
use super::{AppTheme, Workbench, tui};
use crate::design::{Type, space};
use anyhow::{Result, ensure};
use gpui::{
    AnyWindowHandle, AsyncApp, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, PlatformInput, ScrollDelta, ScrollEvent, WeakEntity, point, px,
};
use qterm_runtime::Target;
use qterm_terminal::Position;
use std::time::Duration;

async fn settle(cx: &mut AsyncApp) {
    cx.background_executor()
        .timer(Duration::from_millis(300))
        .await;
}

pub(super) async fn exercise(
    handle: AnyWindowHandle,
    view: &WeakEntity<Workbench>,
    cx: &mut AsyncApp,
) -> Result<()> {
    tui::until(view, cx, "link shell", |_| true).await?;
    let root = view.update(cx, |v, cx| {
        v.reconnect(
            Target::Local {
                directory: Some(v.host.root.clone()),
            },
            cx,
        );
        v.host.root.clone()
    })?;
    let request = root.join("browser.request");
    let size = tui::until(view, cx, "fixture shell", |_| true).await?;
    let real = format!("https://example.org/{}?q=test#docs", "a".repeat(1800));
    let medium = format!("https://example.org/{}docs", "section/".repeat(7));
    let plain = "http://192.168.100.101:3000";
    // Put the last two digits on the next row, as in a narrow split.
    ensure!(size.columns >= plain.len(), "fixture terminal too narrow");
    let padding = " ".repeat(size.columns - plain.len() + 2);
    std::fs::write(
        root.join("links.txt"),
        format!(
            "\x1b]8;;{real}\x1b\\https://label.test\x1b]8;;\x1b\\\r\n\
             {padding}{plain}\r\n\
             \x1b]8;;file:///tmp/test\x07https://blocked.test\x1b]8;;\x07\r\n\
             \x1b]8;;{medium}\x07medium-link\x1b]8;;\x07\r\n"
        ),
    )?;
    view.update(cx, |v, _| {
        let command = if cfg!(windows) { "type" } else { "cat" };
        v.terminal()
            .unwrap()
            .write(format!("{command} links.txt\r"))
    })?
    .map_err(anyhow::Error::msg)?;
    tui::until(view, cx, "link output", |f| {
        (0..f.size.rows).any(|y| f.text(y).starts_with("medium-link"))
    })
    .await?;
    let (label, end, port, blocked, medium_label) = view.update(cx, |v, _| {
        let pane = v.env.pane().unwrap();
        let f = pane.frame.as_ref().unwrap();
        let row = (0..f.size.rows)
            .find(|&y| f.text(y).starts_with("https://label.test"))
            .unwrap();
        let point = |row, col| pane.grid.unwrap().cell(Position { row, col }, 1).center();
        (
            point(row, 0),
            point(row, 5),
            point(row + 2, 1),
            point(row + 3, 0),
            point(row + 4, 0),
        )
    })?;
    let key = |name, cx: &mut AsyncApp| {
        handle.update(cx, |_, window, cx| {
            window.dispatch_keystroke(Keystroke::parse(name).unwrap(), cx)
        })
    };
    let dispatch =
        |event, cx: &mut AsyncApp| handle.update(cx, |_, w, cx| w.dispatch_event(event, cx));
    let press = |position, cx: &mut AsyncApp| {
        dispatch(
            PlatformInput::MouseDown(MouseDownEvent {
                position,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        )
    };
    let release = |position, cx: &mut AsyncApp| {
        dispatch(
            PlatformInput::MouseUp(MouseUpEvent {
                position,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        )
    };
    let target = |cx: &mut AsyncApp| {
        view.update(cx, |v, _| {
            let d = v.dialogs.last()?;
            Some((d.subtitle.clone()?, d.link_target.clone()?))
        })
    };
    let hover = |position, cx: &mut AsyncApp| {
        dispatch(
            PlatformInput::MouseMove(MouseMoveEvent {
                position,
                ..Default::default()
            }),
            cx,
        )
    };
    let cursor =
        |cx: &mut AsyncApp| cx.update(|cx| cx.debug_state()["windows"][0]["cursor_style"].clone());
    let preview_height = |lines: f32| px(space::MD * 2. + Type::BODY_SM.line * lines);
    let theme = |theme, cx: &mut AsyncApp| {
        view.update(cx, |v, cx| {
            v.env.settings.appearance.theme = theme;
            cx.notify();
        })
    };
    theme(AppTheme::Cyberpunk, cx)?;
    settle(cx).await;
    hover(port, cx)?;
    settle(cx).await;
    ensure!(cursor(cx) == "PointingHand", "no pointer over wrapped port");
    hover(blocked, cx)?;
    settle(cx).await;
    ensure!(
        cursor(cx) == "IBeam",
        "invalid destination appeared clickable"
    );
    press(blocked, cx)?;
    release(blocked, cx)?;
    ensure!(
        view.update(cx, |v, _| v.dialogs.is_empty())?,
        "unsafe target"
    );
    press(label, cx)?;
    dispatch(
        PlatformInput::MouseMove(MouseMoveEvent {
            position: end,
            pressed_button: Some(MouseButton::Left),
            ..Default::default()
        }),
        cx,
    )?;
    release(end, cx)?;
    tui::until(view, cx, "drag selection", |f| {
        f.selection.as_deref() == Some("https:")
    })
    .await?;
    ensure!(
        view.update(cx, |v, _| v.dialogs.is_empty())?,
        "drag activated a link"
    );

    press(port, cx)?;
    ensure!(target(cx)?.is_none(), "activated on mouse down");
    release(port, cx)?;
    let (source, text) = target(cx)?.ok_or_else(|| anyhow::anyhow!("missing text link dialog"))?;
    ensure!(source == "终端文本链接请求" && text.value() == plain);
    settle(cx).await;
    ensure!(
        text.scroll.bounds().size.height == preview_height(1.),
        "short URL reserved blank lines: {:?}",
        text.scroll.bounds()
    );
    hover(text.scroll.bounds().center(), cx)?;
    settle(cx).await;
    ensure!(
        !text.tip_scroll.bounds().is_empty(),
        "missing short URL tooltip"
    );
    key("escape", cx)?;
    settle(cx).await;
    ensure!(
        target(cx)?.is_none() && !request.exists(),
        "cancel opened browser"
    );

    theme(AppTheme::Light, cx)?;
    press(medium_label, cx)?;
    release(medium_label, cx)?;
    settle(cx).await;
    let (_, text) = target(cx)?.ok_or_else(|| anyhow::anyhow!("missing medium link dialog"))?;
    ensure!(
        text.value() == medium && text.scroll.bounds().size.height == preview_height(2.),
        "expected a two-line URL: {:?}",
        text.scroll.bounds()
    );
    key("escape", cx)?;
    settle(cx).await;

    theme(AppTheme::Dark, cx)?;
    hover(label, cx)?;
    settle(cx).await;
    ensure!(cursor(cx) == "PointingHand", "no pointer over OSC 8 label");
    press(label, cx)?;
    release(label, cx)?;
    settle(cx).await;
    let (source, text) = target(cx)?.ok_or_else(|| anyhow::anyhow!("missing OSC 8 dialog"))?;
    ensure!(source == "终端 OSC 8 链接请求" && text.value() == real);
    let bounds = text.scroll.bounds();
    ensure!(
        bounds.size.height == preview_height(3.) && text.scroll.max_offset().y == px(0.),
        "long URL should be clamped to three lines: {bounds:?}"
    );
    hover(bounds.center(), cx)?;
    settle(cx).await;
    ensure!(
        text.scroll.bounds() == bounds,
        "hover shifted the URL preview"
    );
    let overflow = text.tip_scroll.max_offset().y;
    ensure!(overflow > px(0.), "expected the full URL in the tooltip");
    dispatch(
        PlatformInput::Scroll(ScrollEvent {
            position: bounds.center(),
            delta: ScrollDelta::Pixels(point(px(0.), -overflow)),
            ..Default::default()
        }),
        cx,
    )?;
    settle(cx).await;
    ensure!(
        text.tip_scroll.offset().y == -overflow,
        "could not reach the end of the URL"
    );
    // Dragging through the ellipsis must include the original suffix.
    let inset = px(space::MD + Type::BODY_SM.line / 2.);
    press(
        point(bounds.left() + px(space::XS), bounds.top() + inset),
        cx,
    )?;
    release(
        point(bounds.right() - px(space::XS), bounds.bottom() - inset),
        cx,
    )?;
    ensure!(text.selected_text() == Some(real.as_str()));
    press(bounds.center(), cx)?;
    release(bounds.center(), cx)?;
    ensure!(text.selected_text().is_none());
    key(
        if cfg!(target_os = "macos") {
            "cmd-a"
        } else {
            "ctrl-a"
        },
        cx,
    )?;
    ensure!(text.selected_text() == Some(real.as_str()));
    ensure!(!request.exists(), "opened browser before confirmation");
    key("tab", cx)?;
    key("enter", cx)?;
    ensure!(target(cx)?.is_none() && std::fs::read_to_string(request)? == real);
    eprintln!(
        "GPUI links: drag, unsafe scheme, wrapped port, 1–3 line previews, hover, cancel and OSC 8 confirmation passed"
    );
    Ok(())
}
