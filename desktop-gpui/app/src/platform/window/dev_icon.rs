//! Development binaries run directly under Cargo, outside a packaged app.
const PNG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dev.png"));

pub(crate) fn install(window: &gpui::Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let id = match handle.as_raw() {
        RawWindowHandle::Xcb(h) => h.window.get(),
        RawWindowHandle::Xlib(h) => h.window as u32,
        // Wayland delegates icon selection to the compositor via app_id.
        _ => return,
    };
    if let Err(error) = set_x11_icon(id) {
        eprintln!("无法设置开发版图标：{error}");
    }
}

fn set_x11_icon(window: u32) -> anyhow::Result<()> {
    use x11rb::{
        protocol::xproto::{AtomEnum, ConnectionExt, PropMode},
        wrapper::ConnectionExt as _,
    };
    let (conn, _) = x11rb::connect(None)?;
    let atom = conn.intern_atom(false, b"_NET_WM_ICON")?.reply()?.atom;
    let icon = image::load_from_memory(PNG)?
        .thumbnail(128, 128)
        .into_rgba8();
    let mut data = vec![icon.width(), icon.height()];
    data.extend(
        icon.pixels()
            .map(|p| u32::from_be_bytes([p[3], p[0], p[1], p[2]])),
    );
    conn.change_property32(PropMode::REPLACE, window, atom, AtomEnum::CARDINAL, &data)?
        .check()?;
    Ok(())
}
