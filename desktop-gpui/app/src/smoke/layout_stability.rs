//! Real-window regression scene verifying zero layout shift when opening
//! dialogs, triggering validation errors, opening popovers, toggling pin,
//! and switching across Dark / Light / Cyberpunk themes.
use super::Workbench;
use crate::design::space;
use crate::dialogs::Dialog;
use crate::popover::Popover;
use crate::settings::editor::{FONT_ROWS, SettingsTab};
use anyhow::{Context, Result, ensure};
use gpui::{AnyWindowHandle, AsyncApp, Bounds, Keystroke, Pixels, WeakEntity, point, px, size};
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

    // 4. Switch themes with a multiline paste pending, without reading the clipboard.
    this.update(cx, |v, cx| {
        let dialog = crate::terminal::paste::confirmation_dialog(
            uuid::Uuid::nil(),
            "one\ntwo".to_owned().into(),
        );
        v.show(dialog, cx);
    })?;
    let key = |key, cx: &mut AsyncApp| {
        handle.update(cx, |_, w, cx| {
            w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx)
        })
    };
    for theme in [AppTheme::Light, AppTheme::Cyberpunk, AppTheme::Dark] {
        let _ = this.update(cx, |v, cx| {
            v.app_settings.appearance.theme = theme;
            cx.notify();
        });
        check_bounds!(format!("theme-{theme:?}"));
        key("enter", cx)?;
        ensure!(
            this.update(cx, |v, _| v.dialogs.len() == 1)?,
            "Enter activated a paste action without a selection"
        );
        // Check the cached frame that GPUI actually paints. Palette updates
        // cross the parser thread and may arrive on the next render.
        let mut applied = false;
        for _ in 0..25 {
            applied = this.update(cx, |v, _| {
                let t = v.theme();
                v.env
                    .pane()
                    .and_then(|p| p.frame.as_ref())
                    .is_some_and(|frame| {
                        let colors = &frame.colors;
                        colors.foreground == t.foreground
                            && colors.background == t.canvas
                            && colors.cursor == t.cursor
                            && t.ansi.iter().enumerate().all(|(i, &value)| {
                                colors.resolve(qterm_terminal::Color::Palette(i as u8), 0) == value
                            })
                    })
            })?;
            if applied {
                break;
            }
            settle(cx).await;
        }
        ensure!(applied, "terminal frame did not follow {theme:?}");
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
    key("escape", cx)?;
    ensure!(this.update(cx, |v, _| v.dialogs.is_empty())?);
    check_bounds!("paste-dismissed");

    // The font presets, size controls and preview must fit even at minimum window size.
    let scroll = this
        .update(cx, |v, cx| {
            v.settings(cx);
            let ed = v.dialogs.last_mut()?.settings_editor.as_mut()?;
            ed.select_tab(SettingsTab::Typography);
            Some(ed.detail_scroll.clone())
        })?
        .context("settings did not open")?;
    for (width, height, theme) in [
        (768., 564., AppTheme::Cyberpunk),
        (640., 480., AppTheme::Light),
        (520., 410., AppTheme::Dark),
    ] {
        handle.update(cx, |_, w, _| w.resize(size(px(width), px(height))))?;
        for (row, value) in std::iter::once((0, FONT_ROWS[0].default))
            .chain(FONT_ROWS.iter().enumerate().map(|(i, spec)| (i, spec.max)))
        {
            this.update(cx, |v, cx| -> Result<()> {
                v.app_settings.appearance.theme = theme;
                let ed = v
                    .dialogs
                    .last_mut()
                    .and_then(|d| d.settings_editor.as_mut())
                    .context("settings closed during resize")?;
                ed.select_font_tab(row);
                ed.set_field_value(row, &value.to_string());
                cx.notify();
                Ok(())
            })??;
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            let page = scroll.bounds_for_item(0).context("missing font page")?;
            let bottom = scroll.bounds().bottom() - page.bottom();
            ensure!(
                page.size.height > px(0.)
                    && scroll.max_offset().y == px(0.)
                    && (px(space::MD)..=px(space::LG)).contains(&bottom),
                "font page {width}×{height} ({row}) has {:?} overflow and {bottom:?} bottom gap",
                scroll.max_offset()
            );
        }
    }

    // The General page should fit with the last path row still visible,
    // including the smallest supported window and a long directory notice.
    for (width, height, theme) in [
        (768., 564., AppTheme::Cyberpunk),
        (640., 480., AppTheme::Light),
        (520., 410., AppTheme::Dark),
    ] {
        handle.update(cx, |_, w, _| w.resize(size(px(width), px(height))))?;
        this.update(cx, |v, cx| {
            v.app_settings.appearance.theme = theme;
            let ed = v
                .dialogs
                .last_mut()
                .unwrap()
                .settings_editor
                .as_mut()
                .unwrap();
            ed.select_tab(SettingsTab::General);
            ed.location_managed = true;
            ed.pending_root = Some("long-configuration-directory/".repeat(6));
            cx.notify();
        })?;
        cx.background_executor()
            .timer(Duration::from_millis(350))
            .await;
        let page = scroll.bounds_for_item(0).context("missing general page")?;
        ensure!(
            page.size.height > px(0.)
                && scroll.max_offset().y == px(0.)
                && page.bottom() <= scroll.bounds().bottom(),
            "General page {width}×{height} has {:?} overflow, {:?} available",
            scroll.max_offset(),
            scroll.bounds()
        );
    }

    println!("QTERM_LAYOUT_STABILITY_OK {:?}", expected);
    Ok(())
}
