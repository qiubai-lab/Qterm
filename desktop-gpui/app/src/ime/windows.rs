//! GPUI 0.3 handles WM_IME_COMPOSITION but a Windows IME may cancel
//! with just WM_IME_ENDCOMPOSITION. Without it a visible preedit can keep
//! consuming the next terminal shortcut. Observe only our own GPUI window.
use super::{Preedit, Workbench};
use async_channel::Sender;
use gpui::{Context, EntityInputHandler, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Input::{
            Ime::{CPS_CANCEL, ImmGetContext, ImmNotifyIME, ImmReleaseContext, NI_COMPOSITIONSTR},
            KeyboardAndMouse::GetFocus,
        },
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_STARTCOMPOSITION, WM_NCDESTROY,
        },
    },
};

// The sender lives exactly as long as the HWND. A thread-local map avoids
// passing a Rust allocation to the operating system as a raw pointer.
thread_local! {
    static WINDOWS: RefCell<HashMap<usize, Rc<Listener>>> = RefCell::new(HashMap::new());
}
const SUBCLASS: usize = 1;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
enum Pending {
    #[default]
    None,
    Clear,
    Cancel,
}

pub(super) struct Listener {
    pending: Cell<Pending>,
    signal: Sender<()>,
}

impl Listener {
    fn message(&self, event: u32) {
        match event {
            WM_IME_ENDCOMPOSITION => self.queue(Pending::Clear),
            WM_IME_STARTCOMPOSITION => self.pending.set(Pending::None),
            // An update of the old composition can still arrive before we
            // cancel it. A fresh composition supersedes a delayed End.
            WM_IME_COMPOSITION if self.pending.get() == Pending::Clear => {
                self.pending.set(Pending::None);
            }
            _ => {}
        }
    }

    pub(super) fn cancel(&self) {
        if self.pending.get() != Pending::Clear {
            self.queue(Pending::Cancel);
        }
    }

    fn queue(&self, next: Pending) {
        self.pending.set(next);
        let _ = self.signal.try_send(());
    }
}

// Invoked on the foreground executor *outside* the entity update: IMM may
// send window messages synchronously. Never cancel a different HWND's IME.
fn cancel_active(key: usize) {
    // SAFETY: GetFocus returns a window in our input queue. The key must
    // still name the same registered window. Do not retain the HIMC.
    unsafe {
        let hwnd = GetFocus();
        if hwnd.is_null() || hwnd as usize != key {
            return;
        }
        let context = ImmGetContext(hwnd);
        if !context.is_null() {
            ImmNotifyIME(context, NI_COMPOSITIONSTR, CPS_CANCEL, 0);
            ImmReleaseContext(hwnd, context);
        }
    }
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    event: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    match event {
        WM_IME_ENDCOMPOSITION | WM_IME_STARTCOMPOSITION | WM_IME_COMPOSITION => {
            let _ = WINDOWS.try_with(|windows| {
                if let Ok(map) = windows.try_borrow()
                    && let Some(listener) = map.get(&(hwnd as usize))
                {
                    listener.message(event);
                }
            });
        }
        WM_NCDESTROY => {
            // SAFETY: called by comctl32 with the registered window and ID
            // on the owning GUI thread, before forwarding destruction.
            unsafe {
                RemoveWindowSubclass(hwnd, Some(procedure), id);
            }
            let _ = WINDOWS.try_with(|windows| {
                if let Ok(mut map) = windows.try_borrow_mut() {
                    map.remove(&(hwnd as usize));
                }
            });
        }
        _ => {}
    }
    // SAFETY: always forward the original message and parameters. No GPUI
    // entity is borrowed while Windows is dispatching a native message.
    unsafe { DefSubclassProc(hwnd, event, wparam, lparam) }
}

pub(crate) fn observe(window: &Window, cx: &mut Context<Workbench>) -> Option<Preedit> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return None;
    };
    let key = handle.hwnd.get() as usize;
    // SAFETY: Workbench construction runs on this window's owning thread.
    // No user data pointer is passed. WM_NCDESTROY detaches the callback.
    if unsafe { SetWindowSubclass(key as HWND, Some(procedure), SUBCLASS, 0) } == 0 {
        return None;
    }
    let (signal, receiver) = async_channel::bounded(1);
    let listener = Rc::new(Listener {
        pending: Cell::default(),
        signal,
    });
    let weak = Rc::downgrade(&listener);
    WINDOWS.with(|windows| {
        windows.borrow_mut().insert(key, listener);
    });
    let mut marked = Preedit::default();
    marked.listener = weak.clone();
    cx.spawn_in(window, async move |view, cx| {
        while receiver.recv().await.is_ok() {
            let Some(listener) = weak.upgrade() else {
                break;
            };
            match listener.pending.take() {
                Pending::None => continue,
                Pending::Cancel => {
                    cancel_active(key);
                    continue;
                }
                Pending::Clear => {}
            }
            let result = cx.update(|window, cx| {
                view.update(cx, |v, cx| {
                    if v.marked.is_empty() {
                        // A focus switch can hide a pending preedit before End.
                        v.marked.unmark();
                    } else {
                        v.unmark_text(window, cx);
                    }
                })
            });
            if !matches!(result, Ok(Ok(()))) {
                break;
            }
        }
    })
    .detach();
    Some(marked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queued_end_never_clears_the_following_composition() {
        let (signal, receiver) = async_channel::bounded(1);
        let listener = Listener {
            pending: Cell::default(),
            signal,
        };
        for next in [WM_IME_STARTCOMPOSITION, WM_IME_COMPOSITION] {
            listener.message(WM_IME_ENDCOMPOSITION);
            listener.message(next);
            assert!(receiver.try_recv().is_ok());
            assert_eq!(listener.pending.take(), Pending::None);
        }
        listener.message(WM_IME_ENDCOMPOSITION);
        listener.message(WM_IME_STARTCOMPOSITION);
        listener.message(WM_IME_ENDCOMPOSITION);
        assert!(receiver.try_recv().is_ok());
        assert_eq!(listener.pending.take(), Pending::Clear);
        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn delayed_cancel_only_targets_the_old_composition() {
        let (signal, _rx) = async_channel::bounded(1);
        let listener = Listener {
            pending: Cell::default(),
            signal,
        };
        listener.cancel();
        listener.message(WM_IME_COMPOSITION);
        assert_eq!(listener.pending.get(), Pending::Cancel);
        listener.message(WM_IME_ENDCOMPOSITION);
        listener.cancel();
        assert_eq!(listener.pending.get(), Pending::Clear);
        listener.message(WM_IME_STARTCOMPOSITION);
        assert_eq!(listener.pending.take(), Pending::None);
        listener.cancel();
        listener.message(WM_IME_STARTCOMPOSITION);
        assert_eq!(listener.pending.take(), Pending::None);
    }
}
