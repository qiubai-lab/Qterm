use super::{Action, Workbench, tui, type_text};
use gpui::{AnyWindowHandle, AsyncApp, WeakEntity, px, size};
use qterm_client::Access;
use qterm_runtime::Phase;
use std::time::Duration;
use zeroize::Zeroizing;

pub async fn run(handle: AnyWindowHandle, this: WeakEntity<Workbench>, cx: &mut AsyncApp) {
    let mut input = Zeroizing::new(String::new());
    let _ = std::io::stdin().read_line(&mut input);
    let parts = input.split_whitespace().collect::<Vec<_>>();
    let [address, password, master] = parts.as_slice() else {
        cx.update(|cx| cx.quit());
        return;
    };
    if !address.starts_with("http://127.0.0.1:") {
        cx.update(|cx| cx.quit());
        return;
    }
    let mut client = None;
    let mut step = 0;
    let mut original = None;
    let mut local = None;
    let mut retained = None;
    let mut retained_size = None;

    for _ in 0..500 {
        cx.background_executor()
            .timer(Duration::from_millis(60))
            .await;
        let result = this.update(cx, |v, cx| {
            let ready = v
                .terminal()
                .is_some_and(|s| s.status().phase == Phase::Ready);
            let found = v
                .env
                .pane()
                .and_then(|p| p.frame.as_ref())
                .is_some_and(|f| (0..f.size.rows).any(|y| f.text(y).trim() == "viewer-ready"));
            let saved = v.env.queue.as_ref().is_some_and(|q| !q.pending());
            if client.is_none() {
                client = v.remote_client();
            }
            let access = client.as_ref().map(|client| client.access());
            match step {
                0 if ready => {
                    original = Some(v.terminal().unwrap().generation);
                    local = Some(v.env.id);
                    v.servers(cx);
                    step = 8;
                }
                8 if v.dialogs.last().is_some_and(|d| d.env_menu.is_some()) => {
                    v.connect_new_server(cx);
                    step = 9;
                }
                9 if v.dialogs.last().is_some_and(|d| d.server_manager.is_some()) => {
                    let form = v.dialogs.last_mut().unwrap();
                    form.current_field().unwrap().insert(address);
                    cx.notify();
                    step = 13;
                    return Some("enter");
                }
                13 if v
                    .dialogs
                    .last()
                    .is_some_and(|d| d.server_login_dialog.is_some()) =>
                {
                    let prompt = v.dialogs.last_mut().unwrap();
                    assert_eq!(prompt.fields[0].value(), *address);
                    assert_eq!(prompt.selected, 1);
                    assert!(!prompt.server_login_dialog.as_ref().unwrap().remember.get());
                    prompt.current_field().unwrap().insert(password);
                    cx.notify();
                    step = 20;
                    return Some("tab");
                }
                20 => {
                    assert_eq!(v.dialogs.last().unwrap().selected, 2);
                    step = 21;
                    return Some("space");
                }
                21 => {
                    let prompt = v.dialogs.last().unwrap();
                    assert!(prompt.server_login_dialog.as_ref().unwrap().remember.get());
                    step = 1;
                    return Some("enter");
                }
                1 if access == Some(Access::Locked) && v.env.locked => {
                    v.unlock(cx);
                    step = 11;
                }
                11 | 12
                    if v.dialogs
                        .last()
                        .is_some_and(|d| d.title == "解锁服务端工作区") =>
                {
                    let prompt = v.dialogs.last_mut().unwrap();
                    prompt.current_field().unwrap().insert(master);
                    cx.notify();
                    step = if step == 11 { 10 } else { 4 };
                    return Some("enter");
                }
                1 | 10 if ready && v.env.remote.is_some() => {
                    v.change(
                        Action::Rename(
                            v.env.doc.active_workspace_id.clone(),
                            "API workspace".into(),
                        ),
                        cx,
                    );
                    step = if cfg!(unix) { 14 } else { 2 };
                    return Some("type");
                }
                #[cfg(unix)]
                14 if found && saved => {
                    // Move back to the local workspace before GPUI can consume
                    // the remote PTY's OSC. Keep the window in the foreground.
                    v.active = true;
                    v.notifications.smoke_delivery = None;
                    v.terminal()
                        .unwrap()
                        .write("printf '\\033]777;notify;remote;ready\\007'\r")
                        .unwrap();
                    v.switch(local.unwrap(), cx);
                    step = 15;
                }
                #[cfg(unix)]
                15 => {
                    let remote = &v.parked[0];
                    let pane = remote.pane().unwrap();
                    if pane.unread {
                        assert_eq!(v.notifications.smoke_delivery, pane.generation());
                        v.switch(remote.id, cx);
                        assert!(!v.env.pane().unwrap().unread);
                        eprintln!("GPUI parked remote OSC notification routed");
                        step = 2;
                    }
                }
                2 if found && saved => {
                    retained = v.terminal().unwrap().status().session_id;
                    retained_size = v.env.pane().unwrap().frame.as_ref().map(|f| f.size);
                    v.lock(cx);
                    step = 3;
                }
                3 if access == Some(Access::Locked) && v.env.locked && v.env.panes.is_empty() => {
                    v.unlock(cx);
                    step = 12;
                    return Some("resize");
                }
                4 if ready
                    && found
                    && !v.env.locked
                    && v.terminal().unwrap().status().session_id == retained
                    && v.env.doc.workspaces[0].name == "API workspace" =>
                {
                    return Some("restored");
                }
                5 if ready && v.terminal().unwrap().status().session_id != retained && saved => {
                    v.leave_server(false, cx);
                    step = 6;
                }
                6 if ready
                    && Some(v.env.id) == local
                    && Some(v.terminal().unwrap().generation) == original
                    && access == Some(Access::Closed) =>
                {
                    client = None;
                    v.connect_saved_server(address.to_string(), cx);
                    step = 17;
                }
                17 if access == Some(Access::Locked) && v.env.locked => {
                    assert!(client.as_ref().unwrap().device_trusted());
                    assert!(v.dialogs.iter().all(|d| d.server_login_dialog.is_none()));
                    v.exit_server(false, true, cx);
                    step = 18;
                }
                18 if access == Some(Access::Closed) && Some(v.env.id) == local => {
                    v.connect_saved_server(address.to_string(), cx);
                    step = 19;
                }
                19 if v
                    .dialogs
                    .last()
                    .is_some_and(|d| d.server_login_dialog.is_some()) =>
                {
                    assert!(v.device_store.lookup(address).unwrap().is_none());
                    eprintln!("GPUI HTTP device trust, locked reconnect and logout passed");
                    std::fs::write(v.host.root.join("smoke.ok"), "server").unwrap();
                    step = 7;
                }
                _ => {}
            }
            None
        });
        if result.is_err() || step == 7 {
            break;
        }
        if let Ok(Some(key)) = result {
            if key == "resize" {
                // Change the window only while the viewer is detached.
                handle
                    .update(cx, |_, w, _| w.resize(size(px(770.), px(510.))))
                    .unwrap();
                continue;
            }
            if key == "restored" {
                let before = retained_size.unwrap();
                let after = tui::until(&this, cx, "reattached terminal", |f| f.size != before)
                    .await
                    .expect("restored terminal did not fit the current pane");
                let remote = client.as_ref().unwrap().clone();
                let runtime = this.update(cx, |v, _| v.host.handle.clone()).unwrap();
                let sessions = runtime
                    .spawn(async move { remote.sessions().await })
                    .await
                    .unwrap()
                    .unwrap();
                let session = sessions
                    .iter()
                    .find(|s| Some(&s.session_id) == retained.as_ref())
                    .unwrap();
                assert_eq!(
                    (session.columns as usize, session.rows as usize),
                    (after.columns, after.rows)
                );
                eprintln!("GPUI remote terminal resized on attach: {before:?} -> {after:?}");
                this.update(cx, |v, cx| v.restart(cx)).unwrap();
                step = 5;
                continue;
            }
            if key != "type" {
                let _ = handle.update(cx, |_, w, cx| {
                    w.dispatch_keystroke(gpui::Keystroke::parse(key).unwrap(), cx);
                });
                continue;
            }
            type_text(
                handle,
                cx,
                if cfg!(windows) {
                    "set QTERM_SIGNAL=viewer\recho %QTERM_SIGNAL%-ready\r"
                } else {
                    "printf 'viewer-%s\\n' ready\r"
                },
            );
        }
    }
    eprintln!(
        "GPUI server workflow {step}/7 · {:?}",
        client.as_ref().map(|c| c.access())
    );
    let _ = this.update(cx, |v, cx| {
        v.env.panes.clear();
        cx.quit()
    });
}
