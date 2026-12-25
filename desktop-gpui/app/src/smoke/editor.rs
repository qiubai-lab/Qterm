use super::Workbench;
use gpui::{App, Keystroke, WeakEntity, Window};

pub(super) fn check_selection(window: &mut Window, view: &WeakEntity<Workbench>, cx: &mut App) {
    let snapshot = |cx: &mut App| {
        view.update(cx, |v, _| {
            let b = &v.editor_mut().unwrap().buffer;
            (b.text.clone(), b.range(), b.dirty())
        })
        .unwrap()
    };
    let mut send = |key, cx: &mut App| {
        window.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
    };
    let mac = cfg!(target_os = "macos");
    let (original, _, dirty) = snapshot(cx);
    assert!(!dirty && original.contains("\r\n"));
    let full = (original.clone(), 0..original.len(), false);
    send(if mac { "cmd-a" } else { "ctrl-a" }, cx);
    assert_eq!(snapshot(cx), full);
    send("tab", cx);
    let indented: String = original
        .split_inclusive('\n')
        .map(|s| format!("\t{s}"))
        .collect();
    let changed = (indented.clone(), 0..indented.len(), true);
    assert_eq!(snapshot(cx), changed);
    send(if mac { "cmd-z" } else { "ctrl-z" }, cx);
    assert_eq!(snapshot(cx), full);
    send(if mac { "cmd-shift-z" } else { "ctrl-shift-z" }, cx);
    assert_eq!(snapshot(cx), changed);
    send("shift-tab", cx);
    assert_eq!(snapshot(cx), full);
    send("left", cx);
    assert_eq!(snapshot(cx), (original, 0..0, false));
    eprintln!("Editor selection, indentation, undo, redo and CRLF preserved");
}
