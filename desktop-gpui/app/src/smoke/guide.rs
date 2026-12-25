//! Exercise onboarding and replay via the normal dialog actions in a disposable window.
use super::{Workbench, tui};
use crate::design::{size, space};
use anyhow::{Result, ensure};
use gpui::{
    AnyWindowHandle, AsyncApp, Keystroke, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput,
    WeakEntity, point, px,
};
use std::time::Duration;

pub(super) async fn exercise(
    handle: AnyWindowHandle,
    view: &WeakEntity<Workbench>,
    cx: &mut AsyncApp,
) -> Result<()> {
    tui::until(view, cx, "首个终端", |_| true).await?;
    let key = |key, cx: &mut AsyncApp| {
        handle.update(cx, |_, w, cx| {
            w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx)
        })
    };
    let title =
        |cx: &mut AsyncApp| view.update(cx, |v, _| v.dialogs.last().map(|d| d.title.clone()));
    view.update(cx, |v, cx| v.about(cx))?;
    for pass in 0..2 {
        cx.background_executor()
            .timer(Duration::from_millis(400))
            .await;
        key("tab", cx)?; // From Close to the header's replay action.
        key("enter", cx)?;
        ensure!(
            title(cx)?.as_deref() == Some("欢迎使用 Qterm"),
            "replay did not start at the welcome step"
        );
        if pass == 1 {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            handle.update(cx, |_, w, cx| {
                // Click the bottom-left action on the welcome card using real hit testing.
                let vp = w.viewport_size();
                let position = point(
                    (vp.width - px(size::RAIL_WIDTH + size::GUIDE_WIDTH)) / 2.
                        + px(space::XL + space::XXL),
                    (vp.height + px(size::TITLEBAR + size::GUIDE_HEIGHT)) / 2.
                        - px(space::XL + size::CONTROL_MD / 2.),
                );
                w.dispatch_event(
                    PlatformInput::MouseDown(MouseDownEvent {
                        button: MouseButton::Left,
                        position,
                        click_count: 1,
                        ..Default::default()
                    }),
                    cx,
                );
                w.dispatch_event(
                    PlatformInput::MouseUp(MouseUpEvent {
                        button: MouseButton::Left,
                        position,
                        click_count: 1,
                        ..Default::default()
                    }),
                    cx,
                );
            })?;
            break;
        }
        for step in 1..=8 {
            cx.background_executor()
                .timer(Duration::from_millis(400))
                .await;
            eprintln!("GPUI guide {step}/8");
            if step == 3 {
                ensure!(title(cx)?.as_deref() == Some("切换终端连接"));
                key("shift-tab", cx)?;
                key("enter", cx)?; // Back
                ensure!(title(cx)?.as_deref() == Some("组织你的工作区"));
                key("enter", cx)?;
            }
            key("enter", cx)?;
        }
        ensure!(title(cx)?.is_none(), "finish left a dialog open");
        view.update(cx, |v, cx| v.about(cx))?;
    }
    ensure!(title(cx)?.is_none(), "skip left a dialog open");
    Ok(())
}
