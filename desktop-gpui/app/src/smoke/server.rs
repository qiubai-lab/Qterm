use super::{Action, Workbench, tui, type_text};
use crate::servers::log::LogTab;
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
    let scene = std::env::var("QTERM_SMOKE_SCENE");
    let sync = scene.as_deref() == Ok("sync");
    let rotate = scene.as_deref() == Ok("login-password");
    let local_master = zeroize::Zeroizing::new(uuid::Uuid::new_v4().to_string());
    let mut client = None;
    let mut step = 0;
    let mut original = None;
    let mut local = None;
    let mut retained = None;
    let mut retained_size = None;
    let mut password_bounds = None;

    for _ in 0..500 {
        cx.background_executor()
            .timer(Duration::from_millis(60))
            .await;
        if sync && matches!(step, 30..=35 | 40..=45 | 48..=49) {
            cx.background_executor()
                .timer(Duration::from_millis(220))
                .await;
        }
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
            if sync && matches!(step, 33..=35 | 40) {
                let wizard = v.dialogs.last().unwrap().sync_wizard.as_ref().unwrap();
                assert!(wizard.scroll.bounds().size.height > px(0.));
                assert_eq!(wizard.scroll.max_offset().y, px(0.), "sync step {step}");
            }
            match step {
                0 if ready && sync => {
                    use qterm_core::{
                        domain::auth::SecretText, ports::credential_vault::CredentialVault,
                    };
                    v.host
                        .vault
                        .initialize(
                            SecretText::new(local_master.to_string()),
                            v.host.vault.prepare_initial_recovery().unwrap(),
                        )
                        .unwrap();
                    use qterm_core::domain::settings::AppTheme;
                    v.app_settings.appearance.theme =
                        match std::env::var("QTERM_SMOKE_THEME").as_deref() {
                            Ok("dark") => AppTheme::Dark,
                            Ok("light") => AppTheme::Light,
                            _ => AppTheme::Cyberpunk,
                        };
                    v.settings(cx);
                    v.open_sync(
                        qterm_core::domain::configuration_sync::Direction::Download,
                        cx,
                    );
                    assert!(v.dialogs.last().unwrap().settings_editor.is_some());
                    step = 30;
                }
                30 => {
                    let ed = v.dialogs.last().unwrap().settings_editor.as_ref().unwrap();
                    assert!(ed.detail_scroll.bounds().size.height > px(0.));
                    assert_eq!(ed.detail_scroll.max_offset().y, px(0.));
                    v.close_top_dialog(cx);
                    v.servers(cx);
                    step = 8;
                }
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
                    if sync {
                        step = 1;
                        return Some("enter");
                    }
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
                1 | 10 if rotate && ready && v.env.remote.is_some() => {
                    assert!(client.as_ref().unwrap().device_trusted());
                    retained = v.terminal().unwrap().status().session_id;
                    v.show_login_password_change(cx);
                    step = 50;
                }
                50 if v.dialogs.last().is_some_and(|d| d.title == "修改连接密码") => {
                    let prompt = v.dialogs.last_mut().unwrap();
                    assert_eq!(prompt.fields.len(), 4);
                    assert!(prompt.fields.iter().all(|f| f.secret && f.required));
                    for (field, value) in prompt.fields.iter_mut().zip([
                        *password,
                        *master,
                        local_master.as_str(),
                        local_master.as_str(),
                    ]) {
                        field.insert(value);
                    }
                    cx.notify();
                    step = 51;
                    return Some("enter");
                }
                51 if v.dialogs.is_empty() => {
                    assert_eq!(access, Some(Access::Ready));
                    assert!(!client.as_ref().unwrap().device_trusted());
                    assert!(v.device_store.lookup(address).unwrap().is_none());
                    assert_eq!(v.terminal().unwrap().status().session_id, retained);
                    std::fs::write(v.host.root.join("smoke.ok"), "login-password").unwrap();
                    step = 7;
                }
                1 | 10 if sync && ready && v.env.remote.is_some() => {
                    v.settings(cx);
                    step = 31;
                }
                31 | 32 => {
                    let ed = v.dialogs.last().unwrap().settings_editor.as_ref().unwrap();
                    assert!(ed.detail_scroll.bounds().size.height > px(0.));
                    assert_eq!(ed.detail_scroll.max_offset().y, px(0.));
                    if step == 31 {
                        step = 32;
                        return Some("resize-sync");
                    }
                    v.open_sync(
                        qterm_core::domain::configuration_sync::Direction::Download,
                        cx,
                    );
                    step = 33;
                }
                33 => {
                    step = 34;
                    return Some("enter");
                }
                34 => {
                    let d = v.dialogs.last_mut().unwrap();
                    assert_eq!(d.fields.len(), 3);
                    assert!(d.fields.iter().all(|f| f.secret));
                    password_bounds = Some(
                        d.fields
                            .iter()
                            .map(|f| f.layout.reveal_bounds().unwrap())
                            .collect::<Vec<_>>(),
                    );
                    step = 35;
                    return Some("enter");
                }
                35 => {
                    let d = v.dialogs.last_mut().unwrap();
                    assert!(d.sync_wizard.as_ref().unwrap().error.is_some());
                    assert_eq!(
                        password_bounds.as_ref().unwrap(),
                        &d.fields
                            .iter()
                            .map(|f| f.layout.reveal_bounds().unwrap())
                            .collect::<Vec<_>>()
                    );
                    d.current_field().unwrap().insert(&local_master);
                    step = 36;
                    return Some("tab");
                }
                36 => {
                    let d = v.dialogs.last_mut().unwrap();
                    assert_eq!(d.selected, 1);
                    d.current_field().unwrap().insert(password);
                    step = 37;
                    return Some("tab");
                }
                37 => {
                    let d = v.dialogs.last_mut().unwrap();
                    assert_eq!(d.selected, 2);
                    d.current_field().unwrap().insert(master);
                    step = 38;
                    return Some("enter");
                }
                38 | 39 if v.dialogs.last().is_some_and(|d| !d.persistent) => {
                    let d = v.dialogs.last().unwrap();
                    let w = d.sync_wizard.as_ref().unwrap();
                    assert!(w.error.is_none(), "{:?}", w.error);
                    assert!(d.fields.is_empty());
                    if step == 38 {
                        assert_eq!(w.session.as_ref().unwrap().preview.changes.len(), 1);
                        step = 39;
                        return Some("enter");
                    }
                    assert_eq!(w.result.as_ref().unwrap().added, 1);
                    assert_eq!(
                        v.host.profiles.list_groups().unwrap()[0].name(),
                        "smoke group"
                    );
                    step = 40;
                }
                40 => {
                    v.close_top_dialog(cx);
                    assert!(
                        v.dialogs
                            .last()
                            .unwrap()
                            .settings_editor
                            .as_ref()
                            .unwrap()
                            .last_sync
                            .is_some()
                    );
                    v.close_top_dialog(cx);
                    v.show_logs(cx);
                    step = 41;
                }
                41 | 44 => {
                    let d = v.dialogs.last().unwrap();
                    assert_eq!(d.title, "日志记录");
                    let log = d.log_dialog.as_ref().unwrap();
                    assert!(log.tab == LogTab::Access);
                    if !log.access_ready() {
                        return None;
                    }
                    step += 1;
                    return Some("right");
                }
                42 => {
                    let log = v.dialogs.last().unwrap().log_dialog.as_ref().unwrap();
                    assert!(log.tab == LogTab::Sync);
                    if log.sync_records().count() == 0 {
                        return None;
                    }
                    assert_eq!(log.sync_records().count(), 1);
                    assert_eq!(log.sync_records().next().unwrap().added, 1);
                    step = 43;
                    return Some("resize-logs");
                }
                43 => {
                    step = 44;
                    return Some("left");
                }
                // Reverse mid-transition, then interrupt with reduced motion. Both
                // tabs must keep their records when a departing page is reused.
                45 | 47 => {
                    let log = v.dialogs.last().unwrap().log_dialog.as_ref().unwrap();
                    assert!(log.tab == LogTab::Sync);
                    assert_eq!(log.sync_records().count(), 1);
                    if step == 47 {
                        v.display.manual = true;
                        v.display.sync(cx);
                    }
                    step += 1;
                    return Some("left");
                }
                46 | 48 => {
                    let log = v.dialogs.last().unwrap().log_dialog.as_ref().unwrap();
                    assert!(log.tab == LogTab::Access && log.access_ready());
                    step += 1;
                    return Some("right");
                }
                49 => {
                    let log = v.dialogs.last().unwrap().log_dialog.as_ref().unwrap();
                    assert!(cx.reduce_motion());
                    assert!(log.tab == LogTab::Sync);
                    assert_eq!(log.sync_records().count(), 1);
                    std::fs::write(v.host.root.join("smoke.ok"), "sync").unwrap();
                    step = 7;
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
                    v.change(Action::Add, cx);
                    step = 22;
                }
                22 if ready && saved => {
                    assert_eq!(v.env.doc.workspaces.len(), 2);
                    assert_eq!(v.env.doc.active_workspace_id, v.env.doc.workspaces[1].id);
                    v.leave_server(false, cx);
                    step = 6;
                }
                6 if ready
                    && Some(v.env.id) == local
                    && Some(v.terminal().unwrap().generation) == original
                    && access == Some(Access::Closed) =>
                {
                    // Reload the device index with no live server. Allow the
                    // background writer to finish before checking the rows.
                    v.restore_remote_tabs();
                    let [group] = &v.remote_tabs.groups[..] else {
                        return None;
                    };
                    if group.workspaces.len() != 2 {
                        return None;
                    }
                    client = None;
                    assert_eq!(group.origin, *address);
                    assert_eq!(group.workspaces[0].name, "API workspace");
                    assert!(v.parked.is_empty() && v.dialogs.is_empty());
                    v.app_settings.workspace.layout =
                        crate::workspace::tabs::WorkspaceTabLayout::Sidebar;
                    cx.notify();
                    step = 17;
                    return Some("click-disconnected");
                }
                17 if access == Some(Access::Locked) && v.env.locked => {
                    assert!(client.as_ref().unwrap().device_trusted());
                    assert!(v.dialogs.iter().all(|d| d.server_login_dialog.is_none()));
                    assert_eq!(v.tab_ui.active_index(), 1);
                    v.unlock(cx);
                    step = 23;
                }
                23 if v
                    .dialogs
                    .last()
                    .is_some_and(|d| d.title == "解锁服务端工作区") =>
                {
                    v.dialogs
                        .last_mut()
                        .unwrap()
                        .current_field()
                        .unwrap()
                        .insert(master);
                    step = 24;
                    return Some("enter");
                }
                24 if ready && saved && !v.env.locked => {
                    assert_eq!(v.env.doc.active_workspace_id, v.env.doc.workspaces[0].id);
                    assert_eq!(v.remote_tabs.groups.len(), 1);
                    assert_eq!(v.tab_ui.active_index(), 1);
                    v.exit_server(false, true, cx);
                    step = 18;
                }
                18 if access == Some(Access::Closed) && Some(v.env.id) == local => {
                    v.select_workspace_number(2, cx);
                    step = 19;
                }
                19 if v
                    .dialogs
                    .last()
                    .is_some_and(|d| d.server_login_dialog.is_some()) =>
                {
                    assert!(v.device_store.lookup(address).unwrap().is_none());
                    assert_eq!(v.dialogs.last().unwrap().fields[0].value(), *address);
                    v.close_top_dialog(cx);
                    assert_eq!(v.remote_tabs.groups[0].workspaces.len(), 2);
                    assert!(v.parked.is_empty());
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
            if key == "click-disconnected" {
                use super::password::{press, release};
                use crate::design::{size, space};
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
                let p = gpui::point(
                    px(size::WORKSPACE_SIDEBAR / 2.),
                    px(size::TITLEBAR
                        + size::ROW_DETAIL
                        + size::WORKSPACE_LIST_TOP
                        + 2. * (size::WORKSPACE_GROUP + space::SM)
                        + size::WORKSPACE_ROW
                        + size::WORKSPACE_ROW_GAP
                        + size::WORKSPACE_GROUP_GAP
                        + size::WORKSPACE_ROW / 2.),
                );
                handle
                    .update(cx, |_, w, cx| {
                        w.dispatch_event(press(p), cx);
                        w.dispatch_event(release(p), cx);
                    })
                    .unwrap();
                continue;
            }
            if key == "resize-logs" {
                handle
                    .update(cx, |_, w, _| w.resize(size(px(940.), px(640.))))
                    .unwrap();
                continue;
            }
            if key == "resize-sync" {
                handle
                    .update(cx, |_, w, _| w.resize(size(px(520.), px(410.))))
                    .unwrap();
                continue;
            }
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
