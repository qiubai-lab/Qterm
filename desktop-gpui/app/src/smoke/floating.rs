//! Two real windows and PTYs in a disposable profile. Dispatch only to the
//! test windows, without global input injection or reading the clipboard.
pub(super) mod connections;
use super::{Workbench, tui, type_text};
use crate::{
    design::{self, Type, size as geometry, space},
    terminal::paint::GridBox,
    workspace::model::{self, Action},
};
use anyhow::{Context, Result, ensure};
use gpui::{
    AnyWindowHandle, AsyncApp, EntityInputHandler, Keystroke, MouseButton, MouseDownEvent,
    PlatformInput, WeakEntity, WindowHandle, px, size,
};
use qterm_core::domain::{settings::AppTheme, workspace::SplitDirection};
use std::time::Duration;

type View = WeakEntity<Workbench>;
type Handle = WindowHandle<Workbench>;

#[cfg(windows)]
fn check_floating_frame(window: &gpui::Window) -> Result<()> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_NCRENDERING_ENABLED, DwmGetWindowAttribute};

    let handle = HasWindowHandle::window_handle(window)
        .ok()
        .context("missing native window handle")?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        anyhow::bail!("expected a Win32 floating window");
    };
    let mut enabled = 0i32;
    // SAFETY: Both the borrowed HWND and the BOOL output live through the call.
    let result = unsafe {
        DwmGetWindowAttribute(
            handle.hwnd.get() as _,
            DWMWA_NCRENDERING_ENABLED as u32,
            std::ptr::from_mut(&mut enabled).cast(),
            size_of_val(&enabled) as u32,
        )
    };
    ensure!(result >= 0, "failed to query the DWM frame: {result:#x}");
    ensure!(
        enabled == 0,
        "DWM still paints the floating window's non-client frame"
    );
    Ok(())
}

async fn pause(cx: &mut AsyncApp) {
    cx.background_executor()
        .timer(Duration::from_millis(60))
        .await;
}

async fn click(
    window: AnyWindowHandle,
    position: gpui::Point<gpui::Pixels>,
    cx: &mut AsyncApp,
) -> Result<()> {
    for event in [
        PlatformInput::MouseMove(gpui::MouseMoveEvent {
            position,
            ..Default::default()
        }),
        PlatformInput::MouseDown(MouseDownEvent {
            position,
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        }),
        PlatformInput::MouseUp(gpui::MouseUpEvent {
            position,
            button: MouseButton::Left,
            click_count: 1,
            ..Default::default()
        }),
    ] {
        window.update(cx, |_, w, cx| w.dispatch_event(event, cx))?;
        pause(cx).await;
    }
    Ok(())
}

// Both headers align their actions to the right edge. A detached pane has no
// grid, so use the grid measured immediately before it was floated.
fn header_button(grid: GridBox, from_right: u8) -> gpui::Point<gpui::Pixels> {
    let center = (f32::from(from_right) + 0.5) * geometry::CONTROL_SM;
    gpui::point(
        grid.bounds.right()
            + px(design::TERMINAL_PADDING - geometry::BLOCK_HEADER_END_PADDING - center),
        grid.bounds.top() - px(crate::terminal::GRID_PADDING_Y + design::HEADER_HEIGHT / 2.),
    )
}

async fn detach_from_header(
    main: Handle,
    view: &View,
    id: &str,
    cx: &mut AsyncApp,
) -> Result<Handle> {
    wait_for(main, cx, "toolbar ready", |v| {
        v.closing_popovers.is_empty() && !v.stage_motion.is_animating()
    })
    .await?;
    let grid = view.update(cx, |v, _| v.env.panes[id].grid.unwrap())?;
    // The floating action sits immediately before Close in both header sizes.
    let position = header_button(grid, 1);
    main.update(cx, |_, w, _| w.activate_window())?;
    pause(cx).await;
    click(main.into(), position, cx).await?;
    detached(view, id, cx).await
}

async fn detach(main: Handle, view: &View, id: &str, cx: &mut AsyncApp) -> Result<Handle> {
    // A closing menu occludes the stage until its exit animation completes.
    wait_for(main, cx, "menu exit", |v| {
        v.closing_popovers.is_empty() && !v.stage_motion.is_animating()
    })
    .await?;
    let point = view.update(cx, |v, _| v.env.panes[id].grid.unwrap().bounds.center())?;
    let handle: AnyWindowHandle = main.into();
    handle.update(cx, |_, w, cx| {
        w.activate_window();
        w.dispatch_event(
            PlatformInput::MouseMove(gpui::MouseMoveEvent {
                position: point,
                ..Default::default()
            }),
            cx,
        );
    })?;
    pause(cx).await;
    handle.update(cx, |_, w, cx| {
        w.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Right,
                position: point,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        );
    })?;
    view.update(cx, |v, _| -> Result<()> {
        ensure!(
            v.env.active() == id,
            "right click targeted a different pane at {point:?}, menu={}, target={id}, actual={}",
            v.popover.is_some(),
            v.env.active()
        );
        let menu = v.popover.as_mut().context("no terminal menu")?;
        menu.selected = menu
            .items
            .iter()
            .position(|item| item.label == "悬浮终端")
            .context("missing float command")?;
        Ok(())
    })??;
    handle.update(cx, |_, w, cx| {
        w.dispatch_keystroke(Keystroke::parse("enter").unwrap(), cx);
    })?;
    detached(view, id, cx).await
}

async fn detached(view: &View, id: &str, cx: &mut AsyncApp) -> Result<Handle> {
    for _ in 0..100 {
        pause(cx).await;
        if let Some(child) = view.update(cx, |v, _| v.env.panes[id].floating)? {
            return Ok(child);
        }
    }
    anyhow::bail!("window not created")
}

async fn wait_for(
    handle: Handle,
    cx: &mut AsyncApp,
    label: &str,
    condition: impl Fn(&Workbench) -> bool,
) -> Result<()> {
    for _ in 0..100 {
        pause(cx).await;
        if handle.read_with(cx, |v, _| condition(v))? {
            return Ok(());
        }
    }
    let (visible, active, resized, dirty) = handle.update(cx, |v, w, _| {
        (
            w.is_visible(),
            (w.is_window_active(), v.active),
            v.env.pane().and_then(|p| p.grid),
            v.env.pane().is_some_and(|p| p.damaged),
        )
    })?;
    anyhow::bail!(
        "timeout at {label}, visible={visible}, active={active:?}, grid={resized:?}, dirty={dirty}"
    )
}

fn has_line(v: &Workbench, line: &str) -> bool {
    v.env
        .pane()
        .and_then(|p| p.frame.as_ref())
        .is_some_and(|frame| (0..frame.size.rows).any(|row| frame.text(row).trim() == line))
}

async fn mark_shell(main: Handle, tag: &str, cx: &mut AsyncApp) -> Result<()> {
    let command = if cfg!(windows) {
        format!("set QTERM_TAG={tag}\recho %QTERM_TAG%-start\r")
    } else {
        format!("QTERM_TAG={tag}\recho ${{QTERM_TAG}}-start\r")
    };
    type_text(main.into(), cx, &command);
    let line = format!("{tag}-start");
    wait_for(main, cx, "mark original shell", |v| has_line(v, &line)).await
}

pub(super) async fn exercise(
    handle: AnyWindowHandle,
    view: &View,
    cx: &mut AsyncApp,
) -> Result<()> {
    let main = handle.downcast::<Workbench>().unwrap();
    tui::until(view, cx, "first PTY", |_| true).await?;
    mark_shell(main, "alpha", cx).await?;
    let first = view.update(cx, |v, cx| {
        let id = v.env.active().to_string();
        v.split(SplitDirection::Horizontal, cx);
        id
    })?;
    tui::until(view, cx, "second PTY", |_| true).await?;
    wait_for(main, cx, "split settled", |v| {
        !v.stage_motion.is_animating()
            && v.env.panes[&first].grid.unwrap().size()
                == v.env.panes[&first].frame.as_ref().unwrap().size
    })
    .await?;
    mark_shell(main, "beta", cx).await?;
    let (second, layout, generations, grids) = view.update(cx, |v, _| {
        let second = v.env.active().to_string();
        let panes = [&v.env.panes[&first], &v.env.panes[&second]];
        let generations = panes.map(|p| p.generation().unwrap());
        let grids = panes.map(|p| p.grid.unwrap());
        (
            second,
            model::current(&v.env.doc).layout.clone(),
            generations,
            grids,
        )
    })?;
    let a = detach(main, view, &first, cx).await?;
    ensure!(
        main.read_with(cx, |v, _| v.env.panes[&second].grid == Some(grids[1])
            && v.terminal().is_none())?
    );
    let b = detach_from_header(main, view, &second, cx).await?;
    ensure!(a != b);
    for (index, child) in [a, b].into_iter().enumerate() {
        wait_for(child, cx, "independent PTY", |v| {
            v.terminal()
                .is_some_and(|s| s.generation == generations[index])
                && v.env.pane().unwrap().grid.is_some()
        })
        .await?;
        child.update(cx, |v, w, _| -> Result<()> {
            #[cfg(windows)]
            check_floating_frame(w)?;
            let detached = v.env.pane().unwrap().grid.unwrap();
            let original = grids[index];
            let grid = detached.bounds;
            let tolerance = px(1. / w.scale_factor());
            ensure!(
                (grid.size.width - original.bounds.size.width).abs() <= tolerance
                    && (grid.size.height - original.bounds.size.height).abs() <= tolerance
                    && detached.size() == original.size(),
                "detaching pane {index} changed the terminal from {:?} ({:?}) to {:?} ({:?})",
                original.bounds.size,
                original.size(),
                grid.size,
                detached.size()
            );
            let panel = v.content_bounds(w);
            // GPUI snaps padding, header and border separately at fractional scales.
            let snap = |value| w.pixel_snap(px(value));
            let x = snap(design::TERMINAL_PADDING);
            let y = snap(crate::terminal::GRID_PADDING_Y);
            for edge in [
                grid.left() - panel.left() - x,
                panel.right() - grid.right() - x,
                grid.top() - panel.top() - y - snap(geometry::FLOAT_HEADER_HEIGHT),
                panel.bottom() - grid.bottom() - y,
            ] {
                ensure!(
                    w.pixel_snap(edge) == snap(design::TERMINAL_BORDER),
                    "unexpected floating terminal inset: {edge:?}"
                );
            }
            Ok(())
        })??;
        #[cfg(any(windows, target_os = "macos"))]
        ensure!(
            child.read_with(cx, |v, _| v.tab_ui.pinned)?,
            "small window is not pinned"
        );
    }
    let before = b.read_with(cx, |v, _| v.env.pane().unwrap().grid.unwrap().size())?;
    a.update(cx, |v, w, cx| {
        v.toggle_pin(w, cx);
        w.activate_window();
        // Keep both windows exposed. macOS suspends presentation when
        // another pinned window completely covers a smaller test surface.
        w.resize(size(px(420.), px(420.)));
    })?;
    wait_for(a, cx, "resize", |v| {
        let p = v.env.pane().unwrap();
        p.grid.is_some_and(|g| {
            g.size().columns < before.columns
                && p.frame.as_ref().is_some_and(|f| f.size == g.size())
        })
    })
    .await?;
    #[cfg(any(windows, target_os = "macos"))]
    ensure!(!a.read_with(cx, |v, _| v.tab_ui.pinned)? && b.read_with(cx, |v, _| v.tab_ui.pinned)?);
    ensure!(
        b.read_with(cx, |v, _| v.env.pane().unwrap().grid.unwrap().size()
            == before)?
    );
    a.update(cx, |v, w, cx| {
        if !v.tab_ui.pinned {
            v.toggle_pin(w, cx);
        }
    })?;
    view.update(cx, |v, cx| {
        assert_eq!(model::current(&v.env.doc).layout, layout);
        assert!(
            v.env
                .panes
                .values()
                .all(|p| p.grid.is_none() && p.viewer().is_none())
        );
        v.change(Action::Add, cx);
    })?;
    tui::until(view, cx, "background workspace", |_| true).await?;
    // No redraw of the main window should be required to receive output.
    main.update(cx, |_, w, _| w.minimize_window())?;
    cx.background_executor()
        .timer(Duration::from_millis(450))
        .await;
    for child in [a, b] {
        child.update(cx, |_, w, _| w.activate_window())?;
        pause(cx).await;
        let command = if cfg!(windows) {
            "echo %QTERM_TAG%-float\r"
        } else {
            // The first window will lose focus before its output arrives.
            "sleep 1; echo ${QTERM_TAG}-float\r"
        };
        type_text(child.into(), cx, command);
    }
    wait_for(a, cx, "first shell", |v| has_line(v, "alpha-float")).await?;
    wait_for(b, cx, "second shell", |v| has_line(v, "beta-float")).await?;
    ensure!(!a.read_with(cx, |v, _| has_line(v, "beta-float"))?);
    b.update(cx, |v, w, cx| {
        v.toggle_search(cx);
        v.replace_and_mark_text_in_range(None, "zhong", None, w, cx);
        assert_eq!(v.marked.as_str(), "zhong");
        v.replace_text_in_range(None, "中文", w, cx);
        assert_eq!(v.search_query().unwrap().value(), "中文");
        v.toggle_search(cx);
    })?;
    ensure!(a.read_with(cx, |v, _| v.marked.is_empty()
        && v.env.pane().unwrap().search.is_none())?);
    main.update(cx, |_, w, _| w.activate_window())?;
    cx.background_executor()
        .timer(Duration::from_millis(450))
        .await;
    for theme in [AppTheme::Light, AppTheme::Cyberpunk, AppTheme::Dark] {
        view.update(cx, |v, cx| {
            v.app_settings.appearance.theme = theme;
            cx.notify();
        })?;
        wait_for(b, cx, "theme sync", |v| {
            v.app_settings.appearance.theme == theme
                && v.env
                    .pane()
                    .unwrap()
                    .frame
                    .as_ref()
                    .is_some_and(|f| f.colors.background == v.theme().canvas)
        })
        .await?;
    }
    for _ in 0..2 {
        let high_contrast = view.update(cx, |v, cx| {
            v.toggle_contrast(cx);
            v.display.manual
        })?;
        wait_for(b, cx, "contrast", |v| v.display.manual == high_contrast).await?;
    }
    main.update(cx, |_, w, _| w.minimize_window())?;
    cx.background_executor()
        .timer(Duration::from_millis(450))
        .await;
    // Use the actual titlebar button, including hover and pointer routing.
    let a_window: AnyWindowHandle = a.into();
    let position = a.update(cx, |v, w, _| {
        w.activate_window();
        let extra = if crate::platform::window::needs_floating_close_button(w) {
            29.
        } else {
            0.
        };
        let panel = v.content_bounds(w);
        gpui::point(panel.right() - px(18. + extra), panel.top() + px(14.))
    })?;
    pause(cx).await;
    click(a_window, position, cx).await?;
    wait_for(main, cx, "restore from background", |v| {
        v.env.active() == first && v.env.panes[&first].grid == Some(grids[0])
    })
    .await?;
    // Synthetic clicks also work while another app owns the desktop.
    // Check the local focus unconditionally, and the native window if active.
    main.update(cx, |v, w, cx| -> Result<()> {
        ensure!(v.focus.is_focused(w), "terminal did not regain input focus");
        ensure!(
            cx.active_window().is_none_or(|focused| focused == handle),
            "another Qterm window received focus after restore"
        );
        Ok(())
    })??;
    let command = if cfg!(windows) {
        "echo %QTERM_TAG%-back\r"
    } else {
        "printf '%s-back\\n' \"$QTERM_TAG\"\r"
    };
    type_text(handle, cx, command);
    wait_for(main, cx, "original shell", |v| has_line(v, "alpha-back")).await?;
    b.update(cx, |v, w, cx| {
        assert!(v.request_close(w, cx));
        w.remove_window();
    })?;
    wait_for(main, cx, "native close restores", |v| {
        v.env.panes[&second].grid == Some(grids[1])
    })
    .await?;
    view.update(cx, |v, _| -> Result<()> {
        ensure!(model::current(&v.env.doc).layout == layout);
        for (i, id) in [&first, &second].into_iter().enumerate() {
            let pane = &v.env.panes[id];
            ensure!(pane.generation() == Some(generations[i]) && pane.floating.is_none());
        }
        Ok(())
    })??;
    let shortcut: AnyWindowHandle = detach(main, view, &second, cx).await?.into();
    let key = if cfg!(target_os = "macos") {
        "cmd-w"
    } else {
        "ctrl-w"
    };
    shortcut.update(cx, |_, w, cx| {
        w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
    })?;
    wait_for(main, cx, "shortcut restores", |v| {
        let p = &v.env.panes[&second];
        p.floating.is_none() && p.grid == Some(grids[1]) && p.generation() == Some(generations[1])
    })
    .await?;
    let docked = detach_from_header(main, view, &first, cx).await?;
    main.update(cx, |v, w, cx| {
        w.activate_window();
        v.change(Action::Focus(second.clone()), cx);
    })?;
    pause(cx).await;
    click(handle, header_button(grids[0], 1), cx).await?;
    wait_for(main, cx, "inactive placeholder header restores", |v| {
        v.env.active() == first
            && v.env.panes[&first].grid == Some(grids[0])
            && v.env.panes[&first].generation() == Some(generations[0])
    })
    .await?;
    ensure!(docked.read_with(cx, |_, _| ()).is_err());
    // Exercise the compact toolbar and the icon-only restore action in the
    // same split. The original grid must return intact.
    view.update(cx, |v, cx| {
        v.change(Action::Resize(model::key(&layout).to_owned(), 0.18), cx)
    })?;
    wait_for(main, cx, "narrow split", |v| {
        v.env.panes[&first].grid.is_some_and(|g| {
            g.bounds.size.width
                < px(geometry::FLOAT_ACTIONS_WIDTH - 2. * crate::design::TERMINAL_PADDING)
        })
    })
    .await?;
    let narrow = main.read_with(cx, |v, _| v.env.panes[&first].grid.unwrap())?;
    let small = detach_from_header(main, view, &first, cx).await?;
    main.update(cx, |_, w, _| w.activate_window())?;
    pause(cx).await;
    click(handle, header_button(narrow, 2), cx).await?;
    view.update(cx, |v, cx| -> Result<()> {
        let menu = v.popover.as_ref().context("missing placeholder actions")?;
        let labels = menu
            .items
            .iter()
            .map(|item| item.label.as_str())
            .collect::<Vec<_>>();
        ensure!(
            labels == ["打开仓库管理", "打开终端文件夹", "左右分割", "上下分割"],
            "unexpected local actions: {labels:?}"
        );
        v.close_popover(cx);
        Ok(())
    })??;
    wait_for(main, cx, "compact menu exit", |v| {
        v.closing_popovers.is_empty()
    })
    .await?;
    let offset = gpui::point(
        px((geometry::CONTROL_MD + space::MD) / 2.),
        px((geometry::FLOAT_PREVIEW_HEIGHT + Type::TITLE.line) / 2. + space::XL),
    );
    click(handle, narrow.bounds.center() + offset, cx).await?;
    wait_for(main, cx, "compact placeholder restore", |v| {
        let p = &v.env.panes[&first];
        p.floating.is_none() && p.grid == Some(narrow) && p.generation() == Some(generations[0])
    })
    .await?;
    ensure!(small.read_with(cx, |_, _| ()).is_err());
    let wide = main.read_with(cx, |v, _| v.env.panes[&second].grid.unwrap())?;
    let orphan = detach(main, view, &second, cx).await?;
    main.update(cx, |_, w, _| w.activate_window())?;
    wait_for(main, cx, "placeholder toolbar", |v| {
        v.closing_popovers.is_empty()
    })
    .await?;
    // Split under the detached surface, then close only the new test pane.
    click(handle, header_button(wide, 2), cx).await?;
    view.update(cx, |v, cx| -> Result<()> {
        let added = v.env.active().to_owned();
        ensure!(added != first && added != second);
        ensure!(model::all(&model::current(&v.env.doc).layout).len() == 3);
        ensure!(v.env.panes[&second].floating == Some(orphan));
        ensure!(v.env.panes[&second].grid.is_none());
        v.change(Action::Close(added), cx);
        Ok(())
    })??;
    wait_for(main, cx, "placeholder after split", |v| {
        !v.stage_motion.is_animating()
    })
    .await?;
    click(handle, header_button(wide, 0), cx).await?;
    main.update(cx, |v, w, cx| -> Result<()> {
        ensure!(v.dialogs.last().is_some_and(|d| d.title == "关闭终端？"));
        ensure!(v.env.panes[&second].floating == Some(orphan));
        v.submit_top_dialog(w, cx);
        Ok(())
    })??;
    wait_for(main, cx, "close source", |v| {
        !v.env.panes.contains_key(&second) && v.closing_dialogs.is_empty()
    })
    .await?;
    ensure!(
        orphan.read_with(cx, |_, _| ()).is_err(),
        "closed pane left a window behind"
    );
    let locked = detach(main, view, &first, cx).await?;
    view.update(cx, |v, cx| {
        v.env.locked = true;
        cx.notify();
    })?;
    wait_for(main, cx, "lock retires floating viewer", |v| {
        v.env.panes[&first].floating.is_none()
    })
    .await?;
    ensure!(locked.read_with(cx, |_, _| ()).is_err());
    eprintln!(
        "Floating windows passed: two PTYs, header, resize, pin, background output, restore, placeholder toolbar, split, close confirmation, lock"
    );
    Ok(())
}
