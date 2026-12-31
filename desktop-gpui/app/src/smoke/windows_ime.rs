//! Exercise the IMM context of the current GPUI test window. The sample is
//! synthetic. No input method switch, OS key injection or global hooks.
use super::{Action, Workbench, tui, type_text};
use anyhow::{Result, ensure};
use gpui::{AnyWindowHandle, AsyncApp, Keystroke, WeakEntity, px, size};
use qterm_terminal::Frame;
use std::time::Duration;
use windows_sys::Win32::UI::{
    Input::{
        Ime::{
            CANDIDATEFORM, CFS_CANDIDATEPOS, CFS_POINT, COMPOSITIONFORM, CPS_CANCEL, CPS_COMPLETE,
            HIMC, ImmGetCandidateWindow, ImmGetCompositionWindow, ImmGetContext, ImmNotifyIME,
            ImmReleaseContext, ImmSetCompositionStringW, NI_COMPOSITIONSTR, SCS_SETSTR,
        },
        KeyboardAndMouse::GetFocus,
    },
    WindowsAndMessaging::GetWindowThreadProcessId,
};

type View = WeakEntity<Workbench>;
type Position = (i32, i32);

fn with_context<T>(apply: impl FnOnce(HIMC) -> T) -> Option<T> {
    // SAFETY: GetFocus runs on the GPUI thread. Check the HWND belongs to
    // this process. Do not retain the context across an event loop turn.
    unsafe {
        let window = GetFocus();
        let mut pid = 0;
        if window.is_null()
            || GetWindowThreadProcessId(window, &mut pid) == 0
            || pid != std::process::id()
        {
            return None;
        }
        let context = ImmGetContext(window);
        if context.is_null() {
            return None;
        }
        let result = apply(context);
        ImmReleaseContext(window, context);
        Some(result)
    }
}

fn system_positions() -> Option<(Position, Position)> {
    // SAFETY: both output structures live through the synchronous calls.
    with_context(|context| unsafe {
        let mut candidate = CANDIDATEFORM::default();
        let mut composition = COMPOSITIONFORM::default();
        let valid = ImmGetCandidateWindow(context, 0, &mut candidate) != 0
            && ImmGetCompositionWindow(context, &mut composition) != 0;
        if !valid || candidate.dwStyle != CFS_CANDIDATEPOS || composition.dwStyle != CFS_POINT {
            return None;
        }
        let a = candidate.ptCurrentPos;
        let b = composition.ptCurrentPos;
        Some(((a.x, a.y), (b.x, b.y)))
    })?
}

async fn state(
    view: &View,
    cx: &mut AsyncApp,
    name: &str,
    expected: impl Fn(&Workbench) -> bool,
) -> Result<()> {
    for _ in 0..80 {
        cx.background_executor()
            .timer(Duration::from_millis(45))
            .await;
        if view.update(cx, |v, _| expected(v))? {
            return Ok(());
        }
    }
    anyhow::bail!("Windows IMM did not reach {name}")
}

async fn compose(view: &View, cx: &mut AsyncApp, text: &str) -> Result<()> {
    let sample: Vec<u16> = text.encode_utf16().collect();
    let len = u32::try_from(std::mem::size_of_val(sample.as_slice()))?;
    // SAFETY: IMM expects the UTF-16 length in bytes. There is no reading string.
    let ok = with_context(|context| unsafe {
        ImmSetCompositionStringW(
            context,
            SCS_SETSTR,
            sample.as_ptr().cast(),
            len,
            std::ptr::null(),
            0,
        )
    });
    ensure!(
        ok.is_some_and(|v| v != 0),
        "a Windows input method supporting SCS_SETSTR is required"
    );
    state(view, cx, "preedit", |v| v.marked.as_str() == text).await
}

async fn finish(view: &View, cx: &mut AsyncApp, commit: bool) -> Result<()> {
    let action = if commit { CPS_COMPLETE } else { CPS_CANCEL };
    // SAFETY: only the test thread's active IMM context is eligible.
    let ok = with_context(|ctx| unsafe { ImmNotifyIME(ctx, NI_COMPOSITIONSTR, action, 0) });
    ensure!(
        ok.is_some_and(|v| v != 0),
        "Windows rejected the composition action"
    );
    let finish = if commit { "commit" } else { "cancel" };
    state(view, cx, finish, |v| v.marked.is_empty() && context_empty()).await
}

fn context_empty() -> bool {
    use windows_sys::Win32::UI::Input::Ime::{GCS_COMPSTR, ImmGetCompositionStringW};
    // SAFETY: query the byte count only. No system composition text is read.
    with_context(|ctx| unsafe {
        ImmGetCompositionStringW(ctx, GCS_COMPSTR, std::ptr::null_mut(), 0)
    }) == Some(0)
}

fn screen(frame: &Frame) -> String {
    // Long prompts can place a command or a wide character across rows.
    let mut text = String::new();
    for row in 0..frame.size.rows {
        text.push_str(frame.text(row).trim_end());
    }
    text
}

async fn check(view: &View, cx: &mut AsyncApp, name: &str) -> Result<Position> {
    let mut last = None;
    for _ in 0..100 {
        cx.background_executor()
            .timer(Duration::from_millis(50))
            .await;
        let Some(target) = view.update(cx, |v, _| {
            let caret = v.caret?;
            let pane = v.env.pane()?;
            if pane.search.is_none() {
                let pos = pane.frame.as_ref()?.cursor_position?;
                let grid = pane.grid?;
                if caret != grid.cell(pos, 1) {
                    return None;
                }
            }
            let scale = v.caret_scale;
            Some((
                (f32::from(caret.origin.x) * scale) as i32,
                (f32::from(caret.origin.y) * scale) as i32
                    + (f32::from(caret.size.height) * scale) as i32 / 2,
            ))
        })?
        else {
            continue;
        };
        let actual = system_positions();
        if actual == Some((target, target)) {
            eprintln!("Windows IMM {name} {target:?}");
            return Ok(target);
        }
        last = Some((target, actual));
    }
    anyhow::bail!("Windows IME position mismatch at {name}: {last:?}")
}

pub(super) async fn exercise(
    handle: AnyWindowHandle,
    view: &View,
    cx: &mut AsyncApp,
) -> Result<()> {
    tui::until(view, cx, "IME fixture", |f| !f.modes.alternate).await?;
    type_text(handle, cx, "echo qterm-ime-ready\r");
    tui::until(view, cx, "prompt", |f| {
        (0..f.size.rows).any(|row| f.text(row).trim() == "qterm-ime-ready")
    })
    .await?;
    let initial = check(view, cx, "terminal").await?;
    type_text(handle, cx, "qterm-ime-probe");
    tui::until(view, cx, "cursor", |f| {
        screen(f).contains("qterm-ime-probe")
    })
    .await?;
    let moved = check(view, cx, "input").await?;
    ensure!(moved.0 > initial.0 + 40 || moved.1 > initial.1);
    compose(view, cx, "你好").await?;
    finish(view, cx, true).await?;
    compose(view, cx, "取消").await?;
    finish(view, cx, false).await?;
    type_text(handle, cx, "z");
    tui::until(view, cx, "commit and cancel", |f| {
        screen(f).contains("qterm-ime-probe你好z")
    })
    .await?;
    let restored = check(view, cx, "committed").await?;
    handle.update(cx, |_, w, cx| {
        w.dispatch_keystroke(Keystroke::parse("ctrl-shift-f").unwrap(), cx)
    })?;
    let search = check(view, cx, "search").await?;
    ensure!(search != restored);
    compose(view, cx, "搜索").await?;
    finish(view, cx, true).await?;
    state(view, cx, "search query", |v| {
        v.env
            .pane()
            .and_then(|p| p.search.as_ref().map(|field| field.value()))
            == Some("搜索")
    })
    .await?;
    handle.update(cx, |_, w, cx| {
        w.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx)
    })?;
    ensure!(check(view, cx, "restored").await? == restored);
    let first = view.update(cx, |v, _| v.env.active().to_owned())?;

    handle.update(cx, |_, w, cx| {
        w.dispatch_keystroke(Keystroke::parse("ctrl-shift-d").unwrap(), cx)
    })?;
    tui::until(view, cx, "split", |f| f.size.columns < 100).await?;
    type_text(handle, cx, "echo qterm-ime-ready\r");
    let previous = tui::until(view, cx, "right", |f| {
        (0..f.size.rows).any(|row| f.text(row).trim() == "qterm-ime-ready")
    })
    .await?;
    let split = check(view, cx, "right").await?;
    let right_origin = view
        .update(cx, |v, _| {
            v.env
                .pane()?
                .grid
                .map(|g| f32::from(g.bounds.left()) * v.caret_scale)
        })?
        .unwrap();
    ensure!(right_origin > 200. && split.0 >= right_origin as i32);
    handle.update(cx, |_, w, _| w.resize(size(px(910.), px(570.))))?;
    tui::until(view, cx, "resized", |f| f.size != previous).await?;
    let resized = check(view, cx, "resized").await?;
    let resized_origin = view
        .update(cx, |v, _| {
            v.env
                .pane()?
                .grid
                .map(|g| f32::from(g.bounds.left()) * v.caret_scale)
        })?
        .unwrap();
    ensure!(resized_origin + 40. < right_origin && resized.0 >= resized_origin as i32);
    compose(view, cx, "旧字").await?;
    view.update(cx, |v, cx| v.change(Action::Focus(first), cx))?;
    check(view, cx, "left").await?;
    state(view, cx, "automatic cancellation on pane switch", |v| {
        v.marked.is_empty() && context_empty()
    })
    .await?;
    eprintln!("Windows IMM old composition cleared on pane switch");
    compose(view, cx, "新字").await?;
    finish(view, cx, true).await?;
    tui::until(view, cx, "fresh target", |f| {
        screen(f).contains("你好z新字")
    })
    .await?;
    ensure!(
        view.update(cx, |v, _| v.env.panes.values().all(|p| p
            .frame
            .as_ref()
            .is_some_and(|f| {
                let contents = screen(f);
                !["旧字", "取消", "搜索"]
                    .iter()
                    .any(|s| contents.contains(s))
            })))?,
        "stale input reached a terminal"
    );
    eprintln!("Windows IMM composition, cancel, search and pane isolation passed");
    Ok(())
}
