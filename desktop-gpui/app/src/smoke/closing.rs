//! Exercise the real close path with a transient filesystem failure. This
//! only runs inside the temporary root allocated for --smoke.
use super::{Action, Workbench};
use gpui::{AnyWindowHandle, AsyncApp, Keystroke, WeakEntity};
use std::{fs, time::Duration};

pub async fn run(handle: AnyWindowHandle, view: WeakEntity<Workbench>, cx: &mut AsyncApp) {
    let mut phase = 0;
    for _ in 0..150 {
        cx.background_executor()
            .timer(Duration::from_millis(80))
            .await;
        if handle
            .update(cx, |_, w, cx| {
                let keys = view
                    .update(cx, |v, cx| -> &[&str] {
                        let file = v.host.root.join("device/workspaces.json");
                        let pending = v.env.queue.as_ref().is_none_or(|q| q.pending());
                        let id = v.env.doc.active_workspace_id.clone();
                        match phase {
                            0 if !pending && v.terminal().is_some() => {
                                // Occupy the target with a directory. Keep even the
                                // temporary prior file to prove the retry is a new save.
                                if file.is_file() {
                                    fs::rename(&file, file.with_extension("before")).unwrap();
                                }
                                fs::create_dir_all(&file).unwrap();
                                v.change(Action::Rename(id, "pending".into()), cx);
                                assert!(!v.request_close(w, cx));
                                assert!(v.dialogs.last().unwrap().close_after_save);
                                phase = 1;
                            }
                            1 if v.dialogs.last().is_some_and(|d| d.title == "工作区未保存") =>
                            {
                                assert!(file.is_dir());
                                phase = 2;
                                return &["enter"];
                            }
                            2 | 3 if v.dialogs.is_empty() => {
                                // Enter defaults to cancel. Escape must also be safe
                                // when the destructive action has keyboard focus.
                                assert!(pending && file.is_dir());
                                assert!(!v.request_close(w, cx));
                                assert_eq!(v.dialogs.last().unwrap().title, "工作区未保存");
                                if phase == 2 {
                                    phase = 3;
                                    return &["left", "escape"];
                                }
                                fs::remove_dir(file).unwrap();
                                phase = 4;
                                return &["tab", "enter"];
                            }
                            4 if !pending && v.dialogs.is_empty() => {
                                assert!(fs::read_to_string(&file).unwrap().contains("pending"));
                                v.change(Action::Rename(id.clone(), "cancel".into()), cx);
                                assert!(!v.request_close(w, cx));
                                v.dismiss(w, cx);
                                assert!(v.dialogs.is_empty());
                                v.change(Action::Rename(id, "saved-on-close".into()), cx);
                                assert!(!v.request_close(w, cx));
                                assert!(v.dialogs.last().unwrap().close_after_save);
                                fs::write(v.host.root.join("smoke.ok"), "closing").unwrap();
                                phase = 5;
                            }
                            _ => {}
                        }
                        &[]
                    })
                    .unwrap_or_default();
                for key in keys {
                    w.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
                }
            })
            .is_err()
        {
            return;
        }
    }
    eprintln!("Timed out waiting for deferred close at step {phase}");
    let _ = view.update(cx, |v, cx| {
        let _ = fs::remove_file(v.host.root.join("smoke.ok"));
        cx.quit();
    });
}
