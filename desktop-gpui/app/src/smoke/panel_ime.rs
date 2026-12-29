//! Exercise the first frame after input and after unrelated Workbench updates.
//! A full window refresh would bypass GPUI's view cache and hide this regression.
use super::Workbench;
use anyhow::{Context, Result, ensure};
use gpui::{
    AnyWindowHandle, App, AsyncApp, Bounds, EntityInputHandler, Keystroke, MouseButton,
    MouseDownEvent, MouseUpEvent, Pixels, PlatformInput, WeakEntity, Window,
};
use std::time::Duration;

type View = WeakEntity<Workbench>;

async fn wait_for(
    view: &View,
    cx: &mut AsyncApp,
    ready: impl Fn(&Workbench) -> bool,
) -> Result<()> {
    for _ in 0..100 {
        cx.background_executor()
            .timer(Duration::from_millis(50))
            .await;
        if view.update(cx, |v, _| ready(v))? {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            return Ok(());
        }
    }
    anyhow::bail!("panel did not finish loading")
}

fn caret(view: &View, w: &mut Window, cx: &mut App) -> Result<Bounds<Pixels>> {
    w.draw(cx).clear(cx);
    view.update(cx, |v, cx| {
        let root = Bounds::new(Default::default(), w.viewport_size());
        let rect = v
            .bounds_for_range(0..0, root, w, cx)
            .context("missing IME anchor")?;
        ensure!(
            rect != root && v.caret == Some(rect),
            "IME and painted caret disagree: {rect:?} vs {:?}",
            v.caret
        );
        Ok(rect)
    })?
}

fn compose(view: &View, w: &mut Window, cx: &mut App, label: &str) -> Result<()> {
    // An occluded test window may not receive activation from the OS.
    view.update(cx, |v, cx| {
        v.active = true;
        v.replace_text_in_range(None, "x", w, cx);
    })?;
    let mut last = caret(view, w, cx)?;
    for text in ["ni", "ni ha", "ni hao"] {
        // The same parent-only notification as output from an adjacent terminal.
        view.update(cx, |_, cx| cx.notify())?;
        ensure!(
            caret(view, w, cx)? == last,
            "{label}: anchor lost on parent redraw"
        );
        view.update(cx, |v, cx| {
            v.replace_and_mark_text_in_range(None, text, None, w, cx)
        })?;
        let next = caret(view, w, cx)?;
        ensure!(
            next.left() > last.left(),
            "{label}: stale first frame for {text}, {last:?} -> {next:?}"
        );
        last = next;
    }
    view.update(cx, |v, cx| v.replace_text_in_range(None, "你好", w, cx))?;
    let committed = caret(view, w, cx)?;
    ensure!(committed != last, "{label}: stale composition after commit");
    view.update(cx, |v, _| {
        let tool = &v.env.tools[v.env.active()];
        let text = if tool.git.editing_text() {
            tool.git.commit_field().value()
        } else if let Some(field) = tool.files.input_field() {
            field.value()
        } else {
            &tool
                .files
                .editor
                .as_ref()
                .context("missing editor")?
                .buffer
                .text
        };
        ensure!(
            text == "x你好" && v.marked.is_empty(),
            "{label}: incorrect commit"
        );
        Ok::<_, anyhow::Error>(())
    })??;
    eprintln!("GPUI {label} first-frame preedit, commit and IME bounds passed");
    Ok(())
}

pub(super) async fn exercise(
    handle: AnyWindowHandle,
    view: &View,
    cx: &mut AsyncApp,
) -> Result<()> {
    let path = view.update(cx, |v, cx| {
        let repo = v.host.root.join("panel-ime");
        std::fs::create_dir_all(&repo)?;
        let path = repo.display().to_string();
        v.host
            .git
            .initialize(path.clone())
            .map_err(|e| anyhow::anyhow!("initialize test repo: {e:?}"))?;
        for i in 0..54 {
            std::fs::write(repo.join(format!("sample-{i}.txt")), "")?;
        }
        v.open_tool_at("git", None, Some(path.clone()), cx);
        Ok::<_, anyhow::Error>(path)
    })??;
    wait_for(view, cx, |v| {
        v.env
            .tools
            .get(v.env.active())
            .is_some_and(|t| t.git.commit_field().layout.caret().is_some())
    })
    .await?;
    handle.update(cx, |_, w, cx| {
        let list = view.update(cx, |v, _| {
            v.env.tools[v.env.active()]
                .git
                .changes_scroll
                .0
                .borrow()
                .base_handle
                .clone()
        })?;
        let before = list.bounds();
        let position = view
            .update(cx, |v, _| {
                v.env.tools[v.env.active()]
                    .git
                    .commit_field()
                    .layout
                    .caret()
            })?
            .context("missing Git input")?
            .center();
        w.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                position,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        );
        w.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                position,
                button: MouseButton::Left,
                click_count: 1,
                ..Default::default()
            }),
            cx,
        );
        compose(view, w, cx, "Git commit")?;
        ensure!(
            before == list.bounds(),
            "editing moved the Git changes list"
        );
        let commit = caret(view, w, cx)?;
        view.update(cx, |v, cx| {
            v.show(
                crate::dialogs::Dialog::new("改名").field("新名称", "示例"),
                cx,
            );
        })?;
        ensure!(caret(view, w, cx)? != commit, "dialog inherited Git caret");
        view.update(cx, |v, cx| v.close_top_dialog(cx))?;
        ensure!(
            caret(view, w, cx)? == commit,
            "Git caret not restored after dialog"
        );
        Ok::<_, anyhow::Error>(())
    })??;

    // A third pane also exercises the compact path editor.
    view.update(cx, |v, cx| v.open_tool_at("files", None, Some(path), cx))?;
    wait_for(view, cx, |v| {
        v.env
            .tools
            .get(v.env.active())
            .is_some_and(|t| t.files.listing.is_some())
    })
    .await?;
    let key = |key: &'static str, cx: &mut AsyncApp| {
        handle.update(cx, |_, w, cx| {
            w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx)
        })
    };
    let mac = cfg!(target_os = "macos");
    let search = if mac { "cmd-f" } else { "ctrl-f" };
    key(if mac { "cmd-l" } else { "ctrl-l" }, cx)?;
    key(if mac { "cmd-a" } else { "ctrl-a" }, cx)?;
    handle.update(cx, |_, w, cx| compose(view, w, cx, "file path"))??;
    key("escape", cx)?;
    key(search, cx)?;
    cx.background_executor()
        .timer(Duration::from_millis(350))
        .await;
    handle.update(cx, |_, w, cx| compose(view, w, cx, "file filter"))??;
    key("escape", cx)?;
    view.update(cx, |v, cx| {
        let id = v.env.active().to_owned();
        let file = v.env.tools[&id]
            .files
            .listing
            .as_ref()?
            .entries
            .iter()
            .find(|e| e.name == "sample-0.txt")?
            .clone();
        v.open_entry(&id, file, cx);
        Some(())
    })?
    .context("missing sample file")?;
    wait_for(view, cx, |v| {
        v.env.tools[v.env.active()].files.editor.is_some()
    })
    .await?;
    handle.update(cx, |_, w, cx| compose(view, w, cx, "editor"))??;
    key(search, cx)?;
    handle.update(cx, |_, w, cx| compose(view, w, cx, "editor search"))??;
    Ok(())
}
