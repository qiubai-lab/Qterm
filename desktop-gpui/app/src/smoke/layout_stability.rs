//! Real-window regression scene verifying zero layout shift when opening
//! dialogs, triggering validation errors, opening popovers, toggling pin,
//! and switching across Dark / Light / Cyberpunk themes.
use super::Workbench;
use crate::dialogs::Dialog;
use crate::popover::Popover;
use anyhow::{Context, Result, ensure};
use gpui::{AnyWindowHandle, AsyncApp, Bounds, Pixels, WeakEntity, point, px};
use qterm_core::domain::settings::AppTheme;
use std::time::Duration;

async fn settle(cx: &mut AsyncApp) {
    cx.background_executor()
        .timer(Duration::from_millis(80))
        .await;
}

fn active_bounds(this: &WeakEntity<Workbench>, cx: &mut AsyncApp) -> Option<Bounds<Pixels>> {
    this.update(cx, |v, _| {
        v.env.pane().and_then(|p| p.grid).map(|g| g.bounds)
    })
    .ok()
    .flatten()
}

pub(super) async fn exercise(
    handle: AnyWindowHandle,
    this: &WeakEntity<Workbench>,
    cx: &mut AsyncApp,
) -> Result<()> {
    let mut baseline = None;
    for _ in 0..80 {
        baseline = active_bounds(this, cx);
        if baseline.is_some() {
            break;
        }
        settle(cx).await;
    }
    let expected = baseline.context("active terminal pane never reported bounds")?;

    macro_rules! check_bounds {
        ($label:expr) => {
            settle(cx).await;
            let current = active_bounds(this, cx);
            ensure!(
                current == Some(expected),
                "layout shift during {}: expected {:?}, got {:?}",
                $label,
                expected,
                current
            );
        };
    }

    // 1. Open modal dialog with form field, trigger validation error, dismiss.
    let _ = this.update(cx, |v, cx| {
        v.show(
            Dialog::new("布局稳定性校验").field("名称", "").action(
                "check",
                "确定",
                |_, _, _, _| {},
            ),
            cx,
        );
    });
    check_bounds!("dialog-open");

    let _ = this.update(cx, |v, cx| {
        v.message("必填字段不能为空", cx);
    });
    check_bounds!("dialog-error");

    let _ = handle.update(cx, |_, window, cx| {
        let _ = this.update(cx, |v, cx| v.dismiss(window, cx));
    });
    check_bounds!("dialog-close");

    // 2. Open and close anchored popover.
    let _ = this.update(cx, |v, cx| {
        let pop = Popover::new(point(px(140.), px(90.))).title("菜单").item(
            "terminal",
            "新建终端",
            |_, _, _| {},
        );
        v.open_popover(pop, cx);
    });
    check_bounds!("popover-open");

    let _ = this.update(cx, |v, cx| v.close_popover(cx));
    check_bounds!("popover-close");

    // 3. Toggle window pin on and off.
    let _ = handle.update(cx, |_, window, cx| {
        let _ = this.update(cx, |v, cx| v.toggle_pin(window, cx));
    });
    check_bounds!("pin-on");
    let _ = handle.update(cx, |_, window, cx| {
        let _ = this.update(cx, |v, cx| v.toggle_pin(window, cx));
    });
    check_bounds!("pin-off");

    // 4. Switch across all three themes.
    for theme in [AppTheme::Light, AppTheme::Cyberpunk, AppTheme::Dark] {
        let _ = this.update(cx, |v, cx| {
            v.env.settings.appearance.theme = theme;
            cx.notify();
        });
        check_bounds!(format!("theme-{theme:?}"));
        #[cfg(target_os = "macos")]
        {
            let native = handle.update(cx, |_, window, _| window.appearance())?;
            let expected = match theme {
                AppTheme::Light => gpui::WindowAppearance::Light,
                AppTheme::Dark | AppTheme::Cyberpunk => gpui::WindowAppearance::Dark,
            };
            ensure!(native == expected, "{theme:?} has {native:?} window chrome");
        }
    }

    println!("QTERM_LAYOUT_STABILITY_OK {:?}", expected);
    Ok(())
}
