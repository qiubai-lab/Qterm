use super::Workbench;
use crate::{
    settings::{EnvironmentPreferences, editor::SettingsTab},
    theme::{FontPreset, SERVER_ICON_PRESETS, current_font_preset},
};
use gpui::{AsyncApp, Context, WeakEntity};
use qterm_client::{Access, Client};
use qterm_core::domain::settings::AppTheme;
use qterm_runtime::{
    Phase,
    servers::{Change, Entry},
};
use std::time::Duration;
use zeroize::Zeroizing;

const FILES: &str = "same-files";

fn check_preferences(v: &Workbench, first_server: bool) {
    let a = v.app_settings.appearance;
    assert_eq!(a.theme, AppTheme::Light);
    assert_eq!(a.terminal_font_size.pixels(), 16);
    assert_eq!(a.file_browser_font_size.pixels(), 14);
    assert_eq!(a.git_font_size.pixels(), 12);
    assert_eq!(current_font_preset(), FontPreset::Studio);
    let mut expected = EnvironmentPreferences::default();
    if first_server {
        expected.security.credential_auto_lock_after_seconds = Some(900);
        expected.terminal.remote_shell_integration_enabled = false;
    }
    assert_eq!(v.env.settings, expected);
}

fn ready(v: &Workbench, origin: &str) -> Option<String> {
    if v.env.title() != origin || v.env.locked || v.env.active() != FILES {
        return None;
    }
    let state = v.env.tools.get(FILES)?;
    if !state.files.draft.loaded || state.running.is_some() || state.files.draft.token.is_some() {
        return None;
    }
    let status = v.env.panes.get("same-shell")?.session.as_ref()?.status();
    (status.phase == Phase::Ready)
        .then_some(status.session_id)
        .flatten()
}

fn edited(v: &Workbench, expected: &str) -> bool {
    v.env.tools.get(FILES).is_some_and(|state| {
        let files = &state.files;
        files.dirty()
            && !files.unsent()
            && files.draft.error.is_none()
            && files
                .editor
                .as_ref()
                .is_some_and(|e| e.buffer.text == expected)
    })
}

fn prepare(v: &mut Workbench, marker: &str, cx: &mut Context<Workbench>) -> bool {
    if let Some(editor) = v.editor_mut() {
        if editor.buffer.text == marker {
            v.edit_text("draft-", cx);
        }
        return edited(v, &format!("draft-{marker}"));
    }
    let entry = v
        .env
        .tools
        .get(FILES)
        .and_then(|state| state.files.listing.as_ref())
        .and_then(|d| d.entries.iter().find(|e| e.name == "sample.txt"))
        .cloned();
    if let Some(entry) = entry {
        v.open_entry(FILES, entry, cx);
    }
    false
}

pub async fn run(this: WeakEntity<Workbench>, cx: &mut AsyncApp) {
    let mut input = Zeroizing::new(String::new());
    let _ = std::io::stdin().read_line(&mut input);
    let parts = input.split_whitespace().collect::<Vec<_>>();
    let [addr_a, pass_a, addr_b, pass_b] = parts.as_slice() else {
        cx.update(|cx| cx.quit());
        return;
    };
    if ![addr_a, addr_b]
        .iter()
        .all(|address| address.starts_with("http://127.0.0.1:"))
    {
        cx.update(|cx| cx.quit());
        return;
    }
    let a = Client::new(addr_a, false).unwrap();
    let b = Client::new(addr_b, false).unwrap();
    let again = Client::new(addr_a, false).unwrap();
    // Identical display names and workspace IDs must not alias icon choices.
    let red = SERVER_ICON_PRESETS[0].1;
    let blue = SERVER_ICON_PRESETS[6].1;
    let custom = 0x33dc87;
    let host = this.update(cx, |v, _| v.host.clone()).unwrap();
    for (origin, color) in [(*addr_a, red), (*addr_b, blue)] {
        let entry = Entry::with_icon_color("dev", origin, Some(color)).unwrap();
        host.change_server(Change::Save {
            previous: None,
            entry,
        })
        .unwrap();
    }
    let mut step = 0;
    let mut local = None;
    let mut first = None;
    let mut second = None;
    let mut retained = None;
    for _ in 0..540 {
        cx.background_executor()
            .timer(Duration::from_millis(60))
            .await;
        let result = this.update(cx, |v, cx| {
            let machine = v
                .terminal()
                .filter(|s| s.status().phase == Phase::Ready)
                .map(|s| (v.env.id, s.generation));
            match step {
                0 if machine.is_some() && local.is_none() => {
                    local = machine;
                    v.servers(cx);
                    return;
                }
                0 if v.dialogs.last().is_some_and(|d| d.env_menu.is_some()) => {
                    v.close_top_dialog(cx);
                    v.admission(a.clone(), Some(Zeroizing::new(pass_a.to_string())), cx);
                }
                1 if first.is_none()
                    && ready(v, &a.origin()).is_some()
                    && prepare(v, "alpha", cx) =>
                {
                    first = Some(v.env.id);
                    retained = ready(v, &a.origin());
                    v.settings_at(1, cx);
                    let ed = v
                        .dialogs
                        .last_mut()
                        .unwrap()
                        .settings_editor
                        .as_mut()
                        .unwrap();
                    ed.theme = AppTheme::Light;
                    v.apply_settings_appearance(cx);
                    let ed = v
                        .dialogs
                        .last_mut()
                        .unwrap()
                        .settings_editor
                        .as_mut()
                        .unwrap();
                    ed.select_tab(SettingsTab::Typography);
                    ed.font_preset = FontPreset::Studio;
                    for (i, size) in ["16", "14", "12"].iter().enumerate() {
                        ed.set_field_value(i, size);
                    }
                    v.apply_settings_typography(cx);
                    v.toggle_osc7_setting(cx);
                    return;
                }
                1 if first.is_some()
                    && v.settings_queue.is_empty()
                    && !v.env.settings.terminal.remote_shell_integration_enabled =>
                {
                    check_preferences(v, true);
                    v.close_top_dialog(cx);
                    v.admission(b.clone(), Some(Zeroizing::new(pass_b.to_string())), cx);
                }
                2 if ready(v, &b.origin()).is_some() && prepare(v, "bravo", cx) => {
                    check_preferences(v, false);
                    assert_eq!(
                        v.server_icon_color(&a.origin()),
                        Some(v.theme().server_icon(red))
                    );
                    assert_eq!(
                        v.server_icon_color(&b.origin()),
                        Some(v.theme().server_icon(blue))
                    );
                    second = Some(v.env.id);
                    assert_ne!(first, second);
                    assert_ne!(retained, ready(v, &b.origin()));
                    v.open_server_manager(false, Some(a.origin()), cx);
                }
                3 if let Some(mgr) =
                    v.dialogs.last_mut().and_then(|d| d.server_manager.as_mut()) =>
                {
                    assert_eq!(mgr.icon_color, Some(red));
                    mgr.icon_color = Some(custom);
                    v.submit_server_manager(false, cx);
                }
                4 if v.server_icon_color(&a.origin()) == Some(v.theme().server_icon(custom)) => {
                    assert_eq!(
                        v.server_icon_color(&b.origin()),
                        Some(v.theme().server_icon(blue))
                    );
                    v.close_top_dialog(cx);
                    v.switch(first.unwrap(), cx);
                }
                5 if ready(v, &a.origin()) == retained && edited(v, "draft-alpha") => {
                    assert_eq!(v.tab_ui.active_index(), 1);
                    v.leave_server(true, cx);
                }
                6 if machine == local && a.access() == Access::Closed => {
                    check_preferences(v, false);
                    assert_eq!(v.remote_tabs.groups.len(), 2);
                    assert_eq!(v.remote_tabs.groups[0].origin, a.origin());
                    assert_eq!(v.remote_tabs.groups[1].origin, b.origin());
                    v.admission(again.clone(), Some(Zeroizing::new(pass_a.to_string())), cx);
                }
                7 if ready(v, &again.origin()) == retained && edited(v, "draft-alpha") => {
                    check_preferences(v, true);
                    assert_eq!(v.tab_ui.active_index(), 1);
                    assert_eq!(v.remote_tabs.groups.len(), 2);
                    assert_ne!(first, Some(v.env.id));
                    assert_eq!(
                        v.server_icon_color(&v.env.title()),
                        Some(v.theme().server_icon(custom))
                    );
                    v.leave_server(true, cx);
                }
                8 if machine == local && again.access() == Access::Closed => {
                    v.switch(second.unwrap(), cx);
                }
                9 if ready(v, &b.origin()).is_some() && edited(v, "draft-bravo") => {
                    assert_eq!(v.tab_ui.active_index(), 2);
                    v.leave_server(true, cx);
                }
                10 if machine == local && b.access() == Access::Closed => {
                    std::fs::write(v.host.root.join("smoke.ok"), "realms").unwrap();
                }
                _ => return,
            }
            step += 1;
        });
        if result.is_err() || step == 11 {
            break;
        }
    }
    eprintln!(
        "GPUI two-server workflow {step}/11 · {:?} {:?} {:?}",
        a.access(),
        b.access(),
        again.access()
    );
    let _ = this.update(cx, |v, cx| {
        v.env.panes.clear();
        cx.quit()
    });
}
