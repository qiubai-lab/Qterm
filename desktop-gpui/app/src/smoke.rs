//! A real window with a temporary profile and real PTYs. No OS-global input
//! injection, clipboard access or changes to the currently selected profile.
use crate::{
    workbench::Workbench,
    workspace::model::{self, Action},
};
use gpui::{AnyWindowHandle, AsyncApp, Context, EntityInputHandler, Keystroke};
use qterm_core::domain::{settings::AppTheme, workspace::SplitDirection};
use qterm_runtime::Phase;
use std::time::Duration;
mod accessibility;
mod activity;
mod auth_progress;
mod closing;
mod drag;
mod editor;
mod floating;
mod guide;
mod key_generation;
mod layout_stability;
mod links;
pub mod metrics;
mod motion;
mod notifications;
mod panel_ime;
mod parity;
mod password;
mod paste;
mod picker;
#[cfg(feature = "frame-profile")]
pub mod profile;
mod public_key;
mod realms;
mod resize;
mod server;
mod server_editor;
mod ssh;
mod tui;
#[cfg(all(windows, feature = "windows-ime-probe"))]
mod windows_ime;

pub(super) fn type_text(handle: AnyWindowHandle, cx: &mut AsyncApp, text: &str) {
    let _ = handle.update(cx, |_, window, cx| {
        for c in text.chars() {
            let key = if c == '\r' {
                Keystroke::parse("enter").unwrap()
            } else {
                Keystroke {
                    key: c.to_string(),
                    key_char: Some(c.to_string()),
                    modifiers: Default::default(),
                }
            };
            window.dispatch_keystroke(key, cx);
        }
    });
}

fn found(view: &Workbench) -> bool {
    view.env
        .pane()
        .and_then(|p| p.frame.as_ref())
        .is_some_and(|f| (0..f.size.rows).any(|y| f.text(y).trim() == "native-ready"))
}

pub fn run(handle: AnyWindowHandle, cx: &mut Context<Workbench>) {
    cx.spawn(async move |this, cx| drive(handle, this, cx).await)
        .detach();
}

async fn drive(handle: AnyWindowHandle, this: gpui::WeakEntity<Workbench>, cx: &mut AsyncApp) {
    let mode = std::env::var("QTERM_SMOKE_SCENE").unwrap_or_else(|_| "split".into());
    if matches!(mode.as_str(), "performance" | "idle" | "stress" | "many") {
        metrics::run(handle, this, cx, mode).await;
        return;
    }
    // macOS stops requesting frames for a fully occluded window. Keep the
    // test window and its detached terminals laid out without presenting them.
    #[cfg(target_os = "macos")]
    let _hidden_frames = cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(40))
                .await;
            let windows = cx.update(|cx| cx.windows());
            if !windows.contains(&handle) {
                break;
            }
            for test_window in windows {
                let _ = test_window.update(cx, |_, window, cx| {
                    if !window.is_visible() {
                        // A manual draw skips the frame callbacks that normally
                        // invalidate cached panels during a transition.
                        window.refresh();
                        window.draw(cx).clear(cx);
                    }
                });
            }
        }
    });
    if mode == "closing" {
        closing::run(handle, this, cx).await;
        return;
    }
    if mode == "ssh" {
        ssh::run(handle, this, cx).await;
        return;
    }
    let validation = match mode.as_str() {
        "floating" => Some(floating::exercise(handle, &this, cx).await),
        "floating-connections" => Some(floating::connections::exercise(handle, &this, cx).await),
        "layout_stability" => Some(layout_stability::exercise(handle, &this, cx).await),
        "auth-progress" => Some(auth_progress::exercise(handle, &this, cx).await),
        "links" => Some(links::exercise(handle, &this, cx).await),
        "motion" => Some(motion::exercise(handle, &this, cx).await),
        "workspace-motion" | "workspace-sidebar" => {
            Some(motion::workspace_switch(handle, &this, cx, mode == "workspace-sidebar").await)
        }
        "guide" => Some(guide::exercise(handle, &this, cx).await),
        "key-generation" => Some(key_generation::exercise(handle, &this, cx).await),
        "public-key" => Some(public_key::exercise(handle, &this, cx).await),
        "parity" => Some(parity::exercise(handle, &this, cx).await),
        "panel-ime" => Some(panel_ime::exercise(handle, &this, cx).await),
        "terminal-ime" => Some(panel_ime::terminal(handle, &this, cx).await),
        "file-filter" => Some(parity::file_filter(handle, &this, cx).await),
        "file-selection" => Some(parity::file_selection(handle, &this, cx).await),
        "notifications" => Some(notifications::exercise(&this, cx).await),
        "activity" => Some(activity::exercise(&this, cx).await),
        "picker" | "picker-error" => {
            Some(picker::exercise(handle, &this, cx, mode == "picker-error").await)
        }
        "accessibility" => Some(accessibility::exercise(handle, &this, cx).await),
        "drag" => Some(drag::exercise(handle, &this, cx).await),
        "scrollbar" => Some(drag::scrollbar(handle, &this, cx).await),
        "horizontal-drag" => Some(drag::horizontal(handle, &this, cx).await),
        "resize" => Some(resize::exercise(handle, &this, cx).await),
        "server-paste" => Some(paste::exercise(&this, cx).await),
        "server-editor" => Some(server_editor::exercise(handle, &this, cx).await),
        "password" => Some(password::exercise(handle, &this, cx).await),
        "tui" => Some(tui::exercise(handle, &this, cx).await),
        #[cfg(all(windows, feature = "windows-ime-probe"))]
        "windows-ime" => Some(windows_ime::exercise(handle, &this, cx).await),
        _ => None,
    };
    if let Some(result) = validation {
        let _ = this.update(cx, |v, cx| {
            match result {
                Ok(()) => std::fs::write(v.host.root.join("smoke.ok"), "ready").unwrap(),
                Err(e) => eprintln!("GPUI {mode} probe failed: {e}"),
            }
            v.env.panes.clear();
            cx.quit();
        });
        return;
    }
    if mode == "realms" {
        realms::run(this, cx).await;
        return;
    }
    if matches!(mode.as_str(), "server" | "sync" | "login-password") {
        server::run(handle, this, cx).await;
        return;
    }
    let mut step = 0;
    let mut first = None;
    for _ in 0..180 {
        cx.background_executor()
            .timer(Duration::from_millis(70))
            .await;
        let next = this.update(cx, |v, cx| {
            let ready = v
                .terminal()
                .is_some_and(|s| s.status().phase == Phase::Ready);
            match step {
                0 if ready => {
                    first = Some((v.env.active().to_owned(), v.terminal().unwrap().generation));
                    step = 1;
                    return 1;
                }
                1 if found(v) => {
                    let f = v.env.pane().unwrap().frame.as_ref().unwrap();
                    eprintln!(
                        "GPUI keyboard and shell ready {}x{}",
                        f.size.columns, f.size.rows
                    );
                    v.app_settings.appearance.theme =
                        match std::env::var("QTERM_SMOKE_THEME").as_deref() {
                            Ok("dark") => AppTheme::Dark,
                            Ok("light") => AppTheme::Light,
                            _ => AppTheme::Cyberpunk,
                        };
                    cx.notify();
                    if matches!(
                        mode.as_str(),
                        "files" | "editor" | "conflict" | "image" | "code"
                    ) {
                        if mode == "image" {
                            std::fs::write(
                                v.host.root.join("qterm.png"),
                                include_bytes!("../assets/icons/128x128.png"),
                            )
                            .unwrap();
                        }
                        if mode == "code" {
                            std::fs::write(
                                v.host.root.join("preview.rs"),
                                concat!(
                                    "// 检查本地终端的初始目录\n",
                                    "use std::path::Path;\n\n",
                                    "fn initial_dir(path: &Path) -> Option<&Path> {\n",
                                    "\tif path.is_dir() {\n",
                                    "\t\treturn Some(path);\n",
                                    "\t}\n",
                                    "\tNone\n",
                                    "}\n",
                                ),
                            )
                            .unwrap();
                        }
                        let path = v.host.root.join("notes.md");
                        std::fs::write(
                            path,
                            "# Release checklist\r\n\r\n- Verify settings\r\n- Check transfers\r\n",
                        )
                        .unwrap();
                        v.open_tool_at(
                            "files",
                            None,
                            Some(v.host.root.to_string_lossy().into_owned()),
                            cx,
                        );
                        step = 11;
                        return 0;
                    }
                    if mode == "git" {
                        let repo = v.host.root.join("sample");
                        std::fs::create_dir_all(&repo).unwrap();
                        let path = repo.display().to_string();
                        v.host.git.initialize(path.clone()).unwrap();
                        std::fs::write(
                            repo.join("README.md"),
                            "# Qterm\n\n- 本地终端\n- 文件浏览\n",
                        )
                        .unwrap();
                        v.host
                            .git
                            .stage(path.clone(), vec!["README.md".into()])
                            .unwrap();
                        std::fs::write(
                            repo.join("README.md"),
                            "# Qterm\n\n- 本地与远程终端\n- 文件浏览\n- Git 面板\n",
                        )
                        .unwrap();
                        v.open_tool_at("git", None, Some(path), cx);
                        step = 21;
                        return 0;
                    }
                    if mode == "single" {
                        return 9;
                    }
                    v.toggle_search(cx);
                    step = 2;
                    return 2;
                }
                2 if v.terminal().is_some_and(|s| s.status().search == (1, 1)) => {
                    eprintln!("GPUI search found 1/1");
                    if mode == "search" {
                        return 9;
                    }
                    v.toggle_search(cx);
                    v.split(SplitDirection::Horizontal, cx);
                    v.split(SplitDirection::Vertical, cx);
                    let id = first.as_ref().unwrap().0.clone();
                    v.change(Action::Focus(id.clone()), cx);
                    v.split(SplitDirection::Vertical, cx);
                    v.change(Action::Focus(id), cx);
                    step = 3;
                }
                3 if v.env.panes.len() == 4
                    && v.env.panes.values().all(|p| {
                        p.frame
                            .as_ref()
                            .is_some_and(|f| Some(f.size) == p.grid.map(|g| g.size()))
                            && p.session
                                .as_ref()
                                .is_some_and(|s| s.status().phase == Phase::Ready)
                    }) =>
                {
                    eprintln!("GPUI 4 live panes reflowed");
                    v.change(Action::Add, cx);
                    step = 4;
                }
                4 if ready && v.env.panes.len() == 5 => {
                    let tab = v.env.doc.workspaces[0].id.clone();
                    v.change(Action::Switch(tab), cx);
                    step = 5;
                }
                5 if found(v)
                    && v.terminal()
                        .is_some_and(|s| s.generation == first.as_ref().unwrap().1) =>
                {
                    let keep = v.env.doc.active_workspace_id.clone();
                    let tabs = model::close_targets(&v.env.doc, &keep, model::CloseSide::Others);
                    v.change(Action::CloseTabs { anchor: keep, tabs }, cx);
                    eprintln!("GPUI background session survived switch");
                    if mode == "hidpi" {
                        step = 8;
                        return 7;
                    }
                    if matches!(mode.as_str(), "narrow" | "tabs") {
                        let original = v.env.doc.active_workspace_id.clone();
                        for _ in 0..9 {
                            v.change(Action::Add, cx);
                        }
                        v.change(Action::Switch(original.clone()), cx);
                        v.change(
                            Action::Rename(original, "多窗口测试 · 工作区 001".into()),
                            cx,
                        );
                        assert_eq!(v.env.doc.workspaces.len(), 10);
                        if mode == "tabs" {
                            return 9;
                        }
                        step = 7;
                        return 6;
                    }
                    if mode == "dialog" {
                        v.settings(cx)
                    }
                    if mode == "lock" {
                        v.env.locked = true;
                        cx.notify()
                    }
                    if mode == "ime" {
                        step = 6;
                        return 3;
                    }
                    return 9;
                }
                21 => {
                    let id = v.env.active().to_string();
                    if v.env
                        .tools
                        .get(&id)
                        .and_then(|t| t.git.snapshot.as_ref())
                        .is_some_and(|s| s.changes.len() >= 2)
                    {
                        v.git_diff(&id, "README.md".into(), false, false, None, cx);
                        step = 22
                    }
                }
                22 if v
                    .env
                    .tools
                    .get(v.env.active())
                    .and_then(|t| t.git.difference())
                    == Some((2, 1)) =>
                {
                    return 9;
                }
                11 => {
                    let id = v.env.active().to_owned();
                    if let Some(row) = v
                        .env
                        .tools
                        .get(&id)
                        .and_then(|t| t.files.listing.as_ref())
                        .and_then(|dir| {
                            dir.entries.iter().find(|e| {
                                e.name
                                    == if mode == "image" {
                                        "qterm.png"
                                    } else if mode == "code" {
                                        "preview.rs"
                                    } else {
                                        "notes.md"
                                    }
                            })
                        })
                        .cloned()
                    {
                        if mode == "files" {
                            return 9;
                        }
                        v.open_entry(&id, row, cx);
                        step = 12;
                    }
                }
                12 if mode == "image"
                    && v.env.tools.get(v.env.active()).is_some_and(|s| {
                        s.files.image.as_ref().is_some_and(|p| p.picture.is_some())
                    }) =>
                {
                    return 9;
                }
                12 if mode == "code" && v.editor_mut().is_some() => {
                    let b = &mut v.editor_mut().unwrap().buffer;
                    assert!(b.find("Some(path)", false));
                    assert!(!b.dirty());
                    cx.notify();
                    return 9;
                }
                12 if v.editor_mut().is_some() => {
                    step = 13;
                    return 4;
                }
                13 if v.editor_mut().is_some_and(|e| {
                    e.buffer.text.starts_with("中文输入") && !e.buffer.dirty()
                }) =>
                {
                    assert!(
                        std::fs::read_to_string(v.host.root.join("notes.md"))
                            .unwrap()
                            .starts_with("中文输入")
                    );
                    if mode == "editor" {
                        return 9;
                    }
                    std::fs::write(v.host.root.join("notes.md"), "External change\n").unwrap();
                    step = 14;
                    return 5;
                }
                14 if v
                    .editor_mut()
                    .is_some_and(|e| e.conflict.is_some() && e.buffer.dirty()) =>
                {
                    v.close_panel(cx);
                    assert!(v.editor_mut().is_some());
                    assert_eq!(
                        std::fs::read_to_string(v.host.root.join("notes.md")).unwrap(),
                        "External change\n"
                    );
                    eprintln!("External conflict preserved and dirty close blocked");
                    return 9;
                }
                6 if v.marked.as_str() == "中文输入" => return 9,
                8 if v.env.panes.len() == 4
                    && v.env.panes.values().all(|p| {
                        p.frame.as_ref().is_some_and(|f| {
                            f.size.columns >= 145
                                && f.size.rows >= 27
                                && Some(f.size) == p.grid.map(|g| g.size())
                        })
                    }) =>
                {
                    assert!(found(v));
                    eprintln!("High DPI resize retained four panes and the original shell");
                    return 9;
                }
                7 if v.env.panes.len() == 4
                    && v.env.panes.values().all(|p| {
                        p.frame.as_ref().is_some_and(|f| {
                            f.size.columns < 40 && Some(f.size) == p.grid.map(|g| g.size())
                        }) && p
                            .session
                            .as_ref()
                            .is_some_and(|s| s.status().phase == Phase::Ready)
                    }) =>
                {
                    eprintln!("Narrow window, 10 workspaces and 4 live panes");
                    return 9;
                }
                _ => {}
            }
            0
        });
        match next {
            Ok(1) => type_text(
                handle,
                cx,
                if cfg!(windows) {
                    "set QTERM_PROBE=native\recho %QTERM_PROBE%-ready\r"
                } else {
                    "printf 'native-%s\\n' ready\r"
                },
            ),
            Ok(2) => type_text(handle, cx, "native-ready"),
            Ok(3) => {
                let _ = handle.update(cx, |_, window, cx| {
                    let _ = this.update(cx, |view, cx| {
                        view.replace_and_mark_text_in_range(None, "中文输入", None, window, cx)
                    });
                });
            }
            Ok(i @ (4 | 5)) => {
                let _ = handle.update(cx, |_, w, cx| {
                    if i == 4 {
                        editor::check_selection(w, &this, cx);
                    }
                    let _ = this.update(cx, |v, cx| {
                        v.replace_and_mark_text_in_range(None, "中文", None, w, cx);
                        v.replace_text_in_range(
                            None,
                            if i == 4 { "中文输入\r\n" } else { "草稿" },
                            w,
                            cx,
                        );
                    });
                    w.dispatch_keystroke(
                        Keystroke::parse(if cfg!(target_os = "macos") {
                            "cmd-s"
                        } else {
                            "ctrl-s"
                        })
                        .unwrap(),
                        cx,
                    );
                });
            }
            Ok(7) => {
                let _ = handle.update(cx, |_, w, _| {
                    eprintln!("Scaling factor {}", w.scale_factor());
                    assert!((w.scale_factor() - 1.5).abs() < 0.01);
                    w.resize(gpui::size(gpui::px(2440.), gpui::px(1320.)))
                });
            }
            Ok(6) => {
                let _ = handle.update(cx, |_, w, _| {
                    w.resize(gpui::size(gpui::px(540.), gpui::px(418.)))
                });
            }
            Ok(9) => {
                let _ = this.update(cx, |v, _| {
                    std::fs::write(v.host.root.join("smoke.ok"), "ready")
                });
                break;
            }
            Err(_) => return,
            _ => {}
        }
    }
    cx.background_executor()
        .timer(Duration::from_millis(2200))
        .await;
    let _ = this.update(cx, |v, cx| {
        eprintln!(
            "Probe step {step}, closing {} test panes",
            model::all(&model::current(&v.env.doc).layout).len()
        );
        v.env.panes.clear();
        cx.quit();
    });
}
