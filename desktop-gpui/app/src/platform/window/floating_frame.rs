//! The GPUI shadow is part of the transparent client area. Keep native
//! resizing at the visible panel edge, even after a DPI or maximize change.
use crate::workbench::Workbench;
use gpui::{Context, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{
        Dwm::{
            DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_NCRENDERING_POLICY,
            DwmSetWindowAttribute,
        },
        Gdi::ScreenToClient,
    },
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GetClientRect, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTLEFT, HTRIGHT, HTTOP,
            HTTOPLEFT, HTTOPRIGHT, HTTRANSPARENT, WM_NCDESTROY, WM_NCHITTEST,
        },
    },
};

pub(crate) fn install(window: &mut Window, cx: &Context<Workbench>) {
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let hwnd = handle.hwnd.get() as HWND;
    // DWM cuts its shadow out around smaller system corners. Disable the
    // whole non-client effect, retaining WS_THICKFRAME for native sizing.
    let policy = DWMNCRP_DISABLED;
    // SAFETY: GPUI owns this live HWND. DWM reads the typed values synchronously.
    unsafe {
        if DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY as u32,
            std::ptr::from_ref(&policy).cast(),
            size_of_val(&policy) as u32,
        ) < 0
        {
            let color = DWMWA_COLOR_NONE;
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR as u32,
                std::ptr::from_ref(&color).cast(),
                size_of_val(&color) as u32,
            );
        }
    }

    let mut last = None;
    let mut sync = move |window: &Window| {
        let margin =
            (f32::from(super::floating_inset(window)) * window.scale_factor()).round() as usize;
        if last == Some(margin) {
            return;
        }
        // SAFETY: This runs on the owning thread. Only a pixel count is stored,
        // and WM_NCDESTROY removes the hook before the HWND goes away.
        if unsafe { SetWindowSubclass(hwnd, Some(procedure), 1, margin) } != 0 {
            last = Some(margin);
        }
    };
    sync(window);
    cx.observe_window_bounds(window, move |_, w, _| sync(w))
        .detach();
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    event: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    margin: usize,
) -> LRESULT {
    if event == WM_NCHITTEST && margin > 0 {
        // Signed screen coordinates also cover monitors left of the primary.
        let mut p = POINT {
            x: lparam as i16 as i32,
            y: (lparam >> 16) as i16 as i32,
        };
        let mut rect = RECT::default();
        // SAFETY: comctl32 supplies the live HWND and both outputs are local.
        if unsafe { ScreenToClient(hwnd, &mut p) != 0 && GetClientRect(hwnd, &mut rect) != 0 }
            && let Some(hit) = hit_test(p, rect, margin as i32)
        {
            return hit;
        }
    } else if event == WM_NCDESTROY {
        // SAFETY: Unregister this exact callback on the owning thread.
        unsafe { RemoveWindowSubclass(hwnd, Some(procedure), id) };
    }
    // SAFETY: Keep GPUI's titlebar, input and all other native handling intact.
    unsafe { DefSubclassProc(hwnd, event, wparam, lparam) }
}

fn hit_test(p: POINT, rect: RECT, inset: i32) -> Option<LRESULT> {
    let x = p.x.min(rect.right - 1 - p.x);
    let y = p.y.min(rect.bottom - 1 - p.y);
    // Treat the outer half of the shadow as transparent. Extend corner
    // grips just inside the rounded cutouts, clear of titlebar controls.
    if x.min(y) < inset / 2 {
        return Some(HTTRANSPARENT as LRESULT);
    }
    let left = p.x < rect.right / 2;
    let top = p.y < rect.bottom / 2;
    let hit = if x.max(y) <= inset + inset / 4 {
        match (left, top) {
            (true, true) => HTTOPLEFT,
            (true, false) => HTBOTTOMLEFT,
            (false, true) => HTTOPRIGHT,
            (false, false) => HTBOTTOMRIGHT,
        }
    } else if x <= inset {
        if left { HTLEFT } else { HTRIGHT }
    } else if y <= inset {
        if top { HTTOP } else { HTBOTTOM }
    } else {
        return None;
    };
    Some(hit as LRESULT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_resizes_at_the_panel_and_leaves_the_outer_margin_transparent() {
        let rect = RECT {
            right: 600,
            bottom: 400,
            ..Default::default()
        };
        for inset in [16, 20, 24, 32] {
            let hit = |x, y| hit_test(POINT { x, y }, rect, inset);
            let near = inset - 1;
            let right = rect.right - inset;
            let bottom = rect.bottom - inset;
            for (x, y, expected) in [
                (near, 200, HTLEFT),
                (right, 200, HTRIGHT),
                (300, near, HTTOP),
                (300, bottom, HTBOTTOM),
                (near, near, HTTOPLEFT),
                (right, near, HTTOPRIGHT),
                (near, bottom, HTBOTTOMLEFT),
                (right, bottom, HTBOTTOMRIGHT),
            ] {
                assert_eq!(hit(x, y), Some(expected as LRESULT));
            }
            assert_eq!(hit(1, 200), Some(HTTRANSPARENT as LRESULT));
            assert_eq!(hit(300, inset + 1), None);
            assert_eq!(hit(inset + 1, 200), None);
        }
    }
}
