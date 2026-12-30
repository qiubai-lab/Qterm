//! Keep native window handles scoped to GPUI's UI-thread callback.
use gpui::Window;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub(super) fn set(window: &Window, pinned: bool, _floating: bool) -> Result<(), &'static str> {
    let handle = HasWindowHandle::window_handle(window).map_err(|_| "无法获取窗口句柄")?;
    match handle.as_raw() {
        #[cfg(target_os = "macos")]
        RawWindowHandle::AppKit(handle) => {
            use objc2::{msg_send, runtime::AnyObject};
            let view = handle.ns_view.as_ptr().cast::<AnyObject>();
            // SAFETY: AppKitWindowHandle borrows a live NSView on the main thread.
            // NSWindowLevel is NSInteger. Normal and floating levels are 0 and 3.
            unsafe {
                let native: *mut AnyObject = msg_send![view, window];
                if native.is_null() {
                    return Err("当前窗口尚未就绪");
                }
                if _floating {
                    // Normal NSWindow (not a transient NSPanel) stays visible
                    // when another app becomes active. Opt only this window
                    // into Spaces and eligible full-screen app collections.
                    const ALL_SPACES: usize = 1 << 0;
                    const FULL_SCREEN_AUXILIARY: usize = 1 << 8;
                    const ALL_APPLICATIONS: usize = 1 << 18;
                    let mut behavior = 0usize;
                    if pinned {
                        behavior = ALL_SPACES | FULL_SCREEN_AUXILIARY;
                        if objc2::available!(macos = 13.0) {
                            behavior |= ALL_APPLICATIONS;
                        }
                    }
                    let _: () = msg_send![native, setCollectionBehavior: behavior];
                }
                let level: isize = if pinned { 3 } else { 0 };
                let _: () = msg_send![native, setLevel: level];
                let actual: isize = msg_send![native, level];
                if actual != level {
                    return Err("系统未应用窗口置顶状态");
                }
            }
            Ok(())
        }
        #[cfg(windows)]
        RawWindowHandle::Win32(handle) => {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
            };
            // SAFETY: GPUI owns the live HWND for this synchronous call. Do not
            // change bounds, focus or activation when updating the Z order.
            let ok = unsafe {
                SetWindowPos(
                    handle.hwnd.get() as _,
                    if pinned { HWND_TOPMOST } else { HWND_NOTOPMOST },
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                )
            };
            if ok == 0 {
                Err("系统未应用窗口置顶状态")
            } else {
                Ok(())
            }
        }
        #[cfg(target_os = "linux")]
        RawWindowHandle::Xcb(handle) => {
            set_x11(handle.window.get(), pinned).map_err(|_| "窗口管理器不支持置顶")
        }
        #[cfg(target_os = "linux")]
        RawWindowHandle::Xlib(handle) => {
            set_x11(handle.window as u32, pinned).map_err(|_| "窗口管理器不支持置顶")
        }
        #[cfg(target_os = "linux")]
        RawWindowHandle::Wayland(_) => Err("Wayland 下请使用系统窗口菜单设置置顶"),
        _ => Err("当前窗口系统不支持置顶"),
    }
}

#[cfg(target_os = "linux")]
fn set_x11(window: u32, pinned: bool) -> anyhow::Result<()> {
    use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConnectionExt, EventMask};
    let (conn, _) = x11rb::connect(None)?;
    let root = conn.query_tree(window)?.reply()?.root;
    let above = conn
        .intern_atom(true, b"_NET_WM_STATE_ABOVE")?
        .reply()?
        .atom;
    let state = conn.intern_atom(true, b"_NET_WM_STATE")?.reply()?.atom;
    let supported = conn.intern_atom(true, b"_NET_SUPPORTED")?.reply()?.atom;
    anyhow::ensure!(supported != 0 && above != 0 && state != 0);
    let properties = conn
        .get_property(false, root, supported, AtomEnum::ATOM, 0, 4096)?
        .reply()?;
    anyhow::ensure!(
        properties
            .value32()
            .is_some_and(|mut atoms| atoms.any(|atom| atom == above))
    );
    let message = ClientMessageEvent::new(32, window, state, [u32::from(pinned), above, 0, 1, 0]);
    conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        message,
    )?
    .check()?;
    Ok(())
}
