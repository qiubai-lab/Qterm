#[cfg(all(qterm_dev, target_os = "linux"))]
pub(crate) mod dev_icon;
mod pin;
use crate::workbench::Workbench;
use gpui::{prelude::*, *};
use qterm_runtime::Desktop;
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{Read, Write},
};

/// The floating terminal touches the OS window mask on all four sides.
/// An ordinary split's smaller radius would put its stroke outside that mask.
pub(crate) fn floating_corner_radius(window: &Window) -> Pixels {
    use crate::design::radius;
    if window.is_fullscreen()
        || window.is_simple_fullscreen()
        || (cfg!(windows) && window.is_maximized())
    {
        return px(0.);
    }
    #[cfg(target_os = "macos")]
    {
        use objc2::{msg_send, runtime::AnyObject};
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if objc2::available!(macos = 27.0)
            && let Ok(handle) = HasWindowHandle::window_handle(window)
            && let RawWindowHandle::AppKit(handle) = handle.as_raw()
        {
            // SAFETY: GPUI lends a live NSView on the UI thread. Read the
            // resolved AppKit geometry synchronously, without retaining it.
            unsafe {
                let view = handle.ns_view.as_ptr().cast::<AnyObject>();
                let radii: *mut AnyObject = msg_send![view, effectiveCornerRadii];
                if !radii.is_null() {
                    let radius: f64 = msg_send![radii, topLeft];
                    if radius > 0. {
                        return px(radius as f32);
                    }
                }
            }
        }
        if objc2::available!(macos = 26.0) {
            px(radius::MAC_WINDOW)
        } else {
            px(radius::XL)
        }
    }
    #[cfg(not(target_os = "macos"))]
    px(radius::LG)
}

pub(crate) fn titlebar_drag_region() -> Div {
    let region = div().h_full();
    if cfg!(windows) {
        // HTCAPTION lets Windows handle dragging, snapping and double-clicks.
        return region.window_control_area(WindowControlArea::Drag);
    }
    region.on_mouse_down(MouseButton::Left, |event, window, _| {
        if event.click_count >= 2 {
            window.zoom_window();
        } else {
            window.start_window_move();
        }
    })
}

pub(crate) fn bind_maximize(button: Stateful<Div>) -> Stateful<Div> {
    // GPUI's Windows backend toggles on HTMAXBUTTON. A second click handler
    // would race that transition, and zoom_window() only maximizes on Windows.
    let button = button.window_control_area(WindowControlArea::Max);
    #[cfg(windows)]
    let button = button.on_a11y_action(AccessibleAction::Click, |_, window, _| {
        // AccessKit invokes the control directly, bypassing native hit testing.
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            PostMessageW, SC_MAXIMIZE, SC_RESTORE, WM_SYSCOMMAND,
        };
        if let Ok(handle) = HasWindowHandle::window_handle(window)
            && let RawWindowHandle::Win32(handle) = handle.as_raw()
        {
            let command = if window.is_maximized() {
                SC_RESTORE
            } else {
                SC_MAXIMIZE
            };
            // SAFETY: the handle belongs to this live GPUI window. The queued
            // command carries no pointers and runs after the current callback.
            unsafe { PostMessageW(handle.hwnd.get() as _, WM_SYSCOMMAND, command as _, 0) };
        }
    });
    button
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Placement {
    schema_version: u8,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    maximized: bool,
}
impl Placement {
    fn bounds(&self, displays: &[Bounds<Pixels>]) -> Option<WindowBounds> {
        if self.schema_version != 1
            || !(520.0..=16384.).contains(&self.width)
            || !(410.0..=16384.).contains(&self.height)
            || !self.x.is_finite()
            || !self.y.is_finite()
        {
            return None;
        }
        // Require a reachable title bar even if the previous monitor is gone.
        let area = displays.iter().find(|d| {
            self.x >= f32::from(d.origin.x)
                && self.x + 120. <= f32::from(d.right())
                && self.y >= f32::from(d.origin.y) - 12.
                && self.y + crate::design::size::TITLEBAR <= f32::from(d.bottom())
        })?;
        let width = px(self.width).min(area.size.width);
        let height = px(self.height).min(area.size.height);
        let bounds = Bounds::new(
            point(
                px(self.x).min(area.right() - width),
                px(self.y).max(area.top()).min(area.bottom() - height),
            ),
            size(width, height),
        );
        Some(if self.maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        })
    }
}
pub fn restore(host: &Desktop, cx: &App) -> WindowBounds {
    let load = || -> Option<WindowBounds> {
        let mut bytes = Vec::new();
        File::open(host.root.join("device/window-gpui.json"))
            .ok()?
            .take(4097)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() > 4096 {
            return None;
        }
        let p: Placement = serde_json::from_slice(&bytes).ok()?;
        p.bounds(
            &cx.displays()
                .iter()
                .map(|d| d.visible_bounds())
                .collect::<Vec<_>>(),
        )
    };
    load().unwrap_or_else(|| {
        let mut initial = size(px(1120.), px(720.));
        if let Some(d) = cx.primary_display() {
            let visible = d.visible_bounds();
            initial.width = initial.width.min(visible.size.width);
            initial.height = initial.height.min(visible.size.height);
        }
        WindowBounds::centered(None, initial, cx)
    })
}
impl Workbench {
    pub(crate) fn toggle_pin(&mut self, window: &Window, cx: &mut Context<Self>) {
        let requested = !self.tab_ui.pinned;
        match pin::set(window, requested, self.owner.is_some()) {
            Ok(()) => {
                self.tab_ui.pinned = requested;
                cx.notify();
            }
            Err(reason) => self.message(reason, cx),
        }
    }

    pub(crate) fn on_primary(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        action: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        if let Some(owner) = self.owner {
            cx.defer(move |cx| {
                let _ = owner.update(cx, |main, w, cx| {
                    w.activate_window();
                    action(main, w, cx);
                });
            });
        } else {
            action(self, window, cx);
        }
    }

    pub(crate) fn workspace_menu_enabled(&self) -> bool {
        !self.env.locked
            && self.dialogs.is_empty()
            && self.popover.is_none()
            && !self.tab_ui.editing()
    }

    pub fn save_placement(&self, window: &Window) {
        if self.smoke {
            return;
        }
        let current = window.window_bounds();
        let b = current.get_bounds();
        let placement = Placement {
            schema_version: 1,
            x: b.origin.x.into(),
            y: b.origin.y.into(),
            width: b.size.width.into(),
            height: b.size.height.into(),
            maximized: matches!(current, WindowBounds::Maximized(_)),
        };
        let target = self.host.root.join("device");
        if let Ok(bytes) = serde_json::to_vec(&placement)
            && let Ok(mut temp) = tempfile::NamedTempFile::new_in(&target)
            && temp.write_all(&bytes).is_ok()
            && temp.as_file().sync_all().is_ok()
        {
            let _ = temp.persist(target.join("window-gpui.json"));
        }
    }
}

actions!(
    qterm,
    [
        Preferences,
        NewWorkspace,
        ShowAbout,
        QuitDesktop,
        LockWorkspace
    ]
);
pub fn setup(cx: &mut App) {
    cx.set_menus([
        Menu::new(crate::APP_TITLE).items([
            MenuItem::action(format!("关于 {}", crate::APP_TITLE), ShowAbout),
            MenuItem::action("设置…", Preferences),
            MenuItem::separator(),
            MenuItem::action(format!("退出 {}", crate::APP_TITLE), QuitDesktop),
        ]),
        Menu::new("工作区").items([
            MenuItem::action("新建工作区", NewWorkspace),
            MenuItem::action("锁定工作区", LockWorkspace),
        ]),
    ]);
    if cfg!(target_os = "macos") {
        cx.bind_keys([
            KeyBinding::new("cmd-q", QuitDesktop, None),
            KeyBinding::new("cmd-,", Preferences, None),
        ]);
    }
}

pub fn bind_menu(element: Stateful<Div>, cx: &mut Context<Workbench>) -> Stateful<Div> {
    element
        .on_action(cx.listener(|v, _: &Preferences, w, cx| {
            v.on_primary(w, cx, |v, _, cx| {
                if v.workspace_menu_enabled() {
                    v.settings(cx)
                }
            });
        }))
        .on_action(cx.listener(|v, _: &NewWorkspace, w, cx| {
            v.on_primary(w, cx, |v, _, cx| {
                if v.workspace_menu_enabled() {
                    v.new_workspace(cx)
                }
            });
        }))
        .on_action(cx.listener(|v, _: &ShowAbout, w, cx| {
            v.on_primary(w, cx, |v, _, cx| {
                if v.workspace_menu_enabled() {
                    v.about(cx)
                }
            });
        }))
        .on_action(cx.listener(|v, _: &LockWorkspace, _, cx| {
            if v.workspace_menu_enabled() {
                v.lock(cx)
            }
        }))
        .on_action(cx.listener(|v, _: &QuitDesktop, w, cx| {
            v.on_primary(w, cx, |v, w, cx| {
                if v.request_close(w, cx) {
                    w.remove_window()
                }
            });
        }))
}

#[cfg(test)]
mod tests {
    use super::Placement;
    use gpui::{Bounds, WindowBounds, point, px, size};
    #[test]
    fn restore_keeps_window_controls_on_screen() {
        let area = Bounds::new(point(px(-1920.), px(0.)), size(px(1920.), px(1080.)));
        let mut p = Placement {
            schema_version: 1,
            x: -800.,
            y: 2.,
            width: 1130.,
            height: 910.,
            maximized: true,
        };
        let Some(WindowBounds::Maximized(bounds)) = p.bounds(&[area]) else {
            panic!()
        };
        assert_eq!(bounds.right(), px(0.));
        p.x = 5000.;
        assert!(p.bounds(&[area]).is_none());
        p.x = -1800.;
        p.width = f32::NAN;
        assert!(p.bounds(&[area]).is_none());
    }
}
