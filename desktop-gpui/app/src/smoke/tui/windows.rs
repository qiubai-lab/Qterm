use super::{AnyWindowHandle, AsyncApp, Keystroke, View, contains, px, size, type_text, until};
use anyhow::{Result, ensure};
use qterm_terminal::Frame;
use std::{env, fs, io::Write, path::PathBuf};

fn has_line(frame: &Frame, line: &str) -> bool {
    (0..frame.size.rows).any(|i| frame.text(i).trim() == line)
}

pub(super) async fn exercise(
    handle: AnyWindowHandle,
    view: &View,
    cx: &mut AsyncApp,
) -> Result<()> {
    let system = PathBuf::from(env::var_os("SystemRoot").unwrap_or_default());
    ensure!(
        system.is_absolute() && system.join("System32/edit.exe").is_file(),
        "requires Microsoft Edit in System32"
    );
    let path = view.update(cx, |v, _| v.host.root.join("edit-fixture.txt"))?;
    ensure!(path.is_absolute(), "expected an isolated smoke profile");
    let filename = path
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("unsupported test path"))?;
    ensure!(
        !filename.contains(['\r', '\n', '%', '!', '"']),
        "unsupported test path"
    );
    fs::File::create_new(&path)?.write_all(b"edit-tui-seed\r\n")?;
    until(view, cx, "cmd", |f| !f.modes.alternate).await?;
    type_text(
        handle,
        cx,
        "set QTERM_TUI=gpui-tui\recho %QTERM_TUI%-before\r",
    );
    until(view, cx, "main screen", |f| has_line(f, "gpui-tui-before")).await?;
    type_text(
        handle,
        cx,
        &format!("\"%SystemRoot%\\System32\\edit.exe\" \"{filename}\"\r"),
    );
    let original = until(view, cx, "Edit", |f| {
        contains(f, "edit-tui-seed") && !has_line(f, "gpui-tui-before")
    })
    .await?;
    type_text(handle, cx, "native-");
    until(view, cx, "Edit insert", |f| {
        contains(f, "native-edit-tui-seed")
    })
    .await?;
    handle.update(cx, |_, window, _| window.resize(size(px(824.), px(540.))))?;
    until(view, cx, "Edit reflow", |f| {
        f.size != original && contains(f, "native-edit-tui-seed")
    })
    .await?;
    handle.update(cx, |_, window, cx| {
        window.dispatch_keystroke(Keystroke::parse("ctrl-s").unwrap(), cx)
    })?;
    until(view, cx, "Edit save", |_| {
        fs::read_to_string(&path).is_ok_and(|s| s.trim_end() == "native-edit-tui-seed")
    })
    .await?;
    handle.update(cx, |_, window, cx| {
        window.dispatch_keystroke(Keystroke::parse("ctrl-q").unwrap(), cx)
    })?;
    until(view, cx, "return to cmd", |f| {
        !f.modes.alternate && has_line(f, "gpui-tui-before") && !contains(f, "native-edit-tui-seed")
    })
    .await?;
    type_text(handle, cx, "echo %QTERM_TUI%-after\r");
    until(view, cx, "cmd input restored", |f| {
        has_line(f, "gpui-tui-after")
    })
    .await?;
    Ok(())
}
