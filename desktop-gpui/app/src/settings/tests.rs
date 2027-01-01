use super::*;

#[test]
fn only_environment_settings_have_remote_requests() {
    for setting in [
        Setting::Appearance(
            AppTheme::Light,
            WorkspacePreferences {
                effect: SwitchEffect::Float,
                layout: WorkspaceTabLayout::Sidebar,
                ..Default::default()
            },
        ),
        Setting::Typography(Default::default(), FontPreset::Studio),
        Setting::Updates(Default::default()),
        Setting::Activity(ActivityProtocol::Osc7501, false),
        Setting::Activity(ActivityProtocol::Osc133, false),
        Setting::Activity(ActivityProtocol::Osc9_4, false),
    ] {
        assert!(setting.request().is_none());
    }
    let security = SecuritySettings::new(Some(900), None).unwrap();
    let terminal = TerminalSettings {
        remote_shell_integration_enabled: false,
        history_free_bash_enabled: true,
    };
    let (path, locks) = Setting::Security(security).request().unwrap();
    assert_eq!(path, "/settings/security");
    let (path, shell) = Setting::Terminal(terminal).request().unwrap();
    assert_eq!(path, "/settings/terminal");
    let mut doc = json!({"security":locks,"terminal":shell});
    let expected = EnvironmentPreferences { security, terminal };
    assert_eq!(EnvironmentPreferences::parse(&doc).unwrap(), expected);
    // Older servers may return an unrelated or invalid appearance in every response.
    doc["appearance"] = json!({"theme":"legacy","fileBrowserFontSize":23});
    assert_eq!(EnvironmentPreferences::parse(&doc).unwrap(), expected);
    doc["security"]["terminalAutoLockAfterSeconds"] = json!(59);
    assert!(EnvironmentPreferences::parse(&doc).is_err());
    doc["security"]["terminalAutoLockAfterSeconds"] = Value::Null;
    doc["terminal"]["historyFreeBashEnabled"] = json!("false");
    assert!(EnvironmentPreferences::parse(&doc).is_err());
}

#[tokio::test]
async fn shared_appearance_survives_page_saves_restart_and_backup() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("desktop");
    let connections = br#"{"schemaVersion":6,"profiles":[
        {"id":"jump","name":"Gateway","host":"gateway.test","port":22,"username":"dev","authPreference":"privateKey","credentialId":"jump-key"},
        {"id":"app","name":"App","host":"app.test","port":2222,"username":"dev","authPreference":"privateKey","credentialId":"key-1","jumpProfileIds":["jump"]}
    ]}"#;
    let servers = br#"{"schemaVersion":1,"entries":[{"name":"dev","origin":"https://dev.test"}]}"#;
    std::fs::create_dir_all(root.join("data")).unwrap();
    std::fs::create_dir_all(root.join("device")).unwrap();
    std::fs::write(root.join("data/connections.json"), connections).unwrap();
    std::fs::write(root.join("device/servers-gpui.json"), servers).unwrap();
    let open = |path| Desktop::open(path, tokio::runtime::Handle::current()).unwrap();
    let host = open(root.clone());
    let mut app = AppPreferences::default();
    let sizes = AppearanceSettings {
        terminal_font_size: 22.try_into().unwrap(),
        file_browser_font_size: 15.try_into().unwrap(),
        git_font_size: 17.try_into().unwrap(),
        ..Default::default()
    };
    for protocol in ActivityProtocol::ALL {
        Setting::Activity(protocol, false)
            .save_local(&host, &mut app)
            .unwrap();
    }
    Setting::Activity(ActivityProtocol::Osc133, true)
        .save_local(&host, &mut app)
        .unwrap();
    // Both appearance drafts predate the protocol toggles.
    Setting::Appearance(
        AppTheme::Light,
        WorkspacePreferences {
            effect: SwitchEffect::Float,
            layout: WorkspaceTabLayout::Sidebar,
            ..Default::default()
        },
    )
    .save_local(&host, &mut app)
    .unwrap();
    Setting::Typography(sizes, FontPreset::Studio)
        .save_local(&host, &mut app)
        .unwrap();
    assert_eq!(app.appearance.theme, AppTheme::Light);
    Setting::Appearance(
        AppTheme::Dark,
        WorkspacePreferences {
            effect: SwitchEffect::Float,
            layout: WorkspaceTabLayout::Sidebar,
            ..Default::default()
        },
    )
    .save_local(&host, &mut app)
    .unwrap();
    assert_eq!(
        app.appearance,
        AppearanceSettings {
            theme: AppTheme::Dark,
            ..sizes
        }
    );
    assert_eq!(app.font_preset, FontPreset::Studio);
    assert_eq!(app.workspace.effect, SwitchEffect::Float);
    assert_eq!(app.workspace.layout, WorkspaceTabLayout::Sidebar);
    assert!(!app.workspace.osc7501_enabled);
    assert!(app.workspace.osc133_enabled);
    assert!(!app.workspace.osc9_4_enabled);
    assert!(WorkspacePreferences::load(&host.root).osc133_enabled);
    assert!(host.security.load().unwrap().is_none());
    assert!(host.terminal.load().unwrap().is_none());
    let backup = host.backup(dir.path()).unwrap();
    drop(host);
    for path in [root, backup] {
        let host = open(path);
        let mut warning = None;
        let loaded = AppPreferences::load(&host, &mut warning);
        assert!(warning.is_none());
        assert_eq!(loaded, app);
        let route = host.profiles.route("app").unwrap();
        assert_eq!(route.len(), 2);
        assert_eq!(route[0].id().as_str(), "jump");
        assert_eq!(route[1].credential_id().unwrap().as_str(), "key-1");
        assert_eq!(host.saved_servers().unwrap()[0].origin, "https://dev.test");
        assert_eq!(
            std::fs::read(host.root.join("data/connections.json")).unwrap(),
            connections
        );
        assert_eq!(
            std::fs::read(host.root.join("device/servers-gpui.json")).unwrap(),
            servers
        );
        for local in [true, false] {
            let security =
                SecuritySettings::new(if local { None } else { Some(900) }, None).unwrap();
            let editor = SettingsEditor::new(
                loaded,
                security,
                local,
                false,
                String::new(),
                None,
                SettingsTab::Typography,
            );
            assert_eq!(
                editor.parse_typography(editor.theme).unwrap(),
                app.appearance
            );
            assert_eq!(editor.font_preset, app.font_preset);
            assert_eq!(editor.workspace, app.workspace);
            assert_eq!(editor.parse_security().unwrap(), security);
        }
    }
}

#[tokio::test]
async fn failed_font_preset_write_does_not_activate_it() {
    let root = tempfile::tempdir().unwrap();
    let host = Desktop::open(root.path().to_owned(), tokio::runtime::Handle::current()).unwrap();
    std::fs::create_dir(host.root.join("device/font-preset-gpui.json")).unwrap();
    let mut app = AppPreferences::default();
    let setting = Setting::Typography(app.appearance, FontPreset::Classic);
    assert!(setting.save_local(&host, &mut app).is_err());
    assert_eq!(app, AppPreferences::default());
}

#[test]
fn workspace_preference_reads_legacy_files_and_falls_back_per_field() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let device = root.join("device");
    fs::create_dir(&device).unwrap();
    let path = device.join(WORKSPACE_FILE);
    assert_eq!(
        WorkspacePreferences::load(root),
        WorkspacePreferences::default()
    );
    for (bytes, effect, layout) in [
        (
            r#"{"effect":"float"}"#,
            SwitchEffect::Float,
            WorkspaceTabLayout::Top,
        ),
        (
            r#"{"effect":"float","layout":"future"}"#,
            SwitchEffect::Float,
            WorkspaceTabLayout::Top,
        ),
        (
            r#"{"effect":"future","layout":"sidebar"}"#,
            SwitchEffect::Slide,
            WorkspaceTabLayout::Sidebar,
        ),
        ("bad", SwitchEffect::Slide, WorkspaceTabLayout::Top),
    ] {
        fs::write(&path, bytes).unwrap();
        let prefs = WorkspacePreferences {
            effect,
            layout,
            ..Default::default()
        };
        assert!(
            ActivityProtocol::ALL
                .iter()
                .all(|&p| prefs.activity_enabled(p))
        );
        assert_eq!(WorkspacePreferences::load(root), prefs);
        assert_eq!(fs::read_to_string(&path).unwrap(), bytes);
        prefs.save(root).unwrap();
        assert_eq!(WorkspacePreferences::load(root), prefs);
        assert!(prefs.save(&path).is_err());
    }
    fs::write(&path, r#"{"layout":"sidebar","osc7501_enabled":false}"#).unwrap();
    let prefs = WorkspacePreferences::load(root);
    assert_eq!(prefs.layout, WorkspaceTabLayout::Sidebar);
    assert!(!prefs.osc7501_enabled && prefs.osc133_enabled && prefs.osc9_4_enabled);
}

#[tokio::test]
async fn failed_workspace_write_keeps_layout_and_animation() {
    let root = tempfile::tempdir().unwrap();
    let host = Desktop::open(root.path().to_owned(), tokio::runtime::Handle::current()).unwrap();
    fs::create_dir(host.root.join("device").join(WORKSPACE_FILE)).unwrap();
    let mut app = AppPreferences::default();
    let setting = Setting::Appearance(
        app.appearance.theme,
        WorkspacePreferences {
            effect: SwitchEffect::Float,
            layout: WorkspaceTabLayout::Sidebar,
            ..Default::default()
        },
    );
    assert!(setting.save_local(&host, &mut app).is_err());
    for protocol in ActivityProtocol::ALL {
        assert!(
            Setting::Activity(protocol, false)
                .save_local(&host, &mut app)
                .is_err()
        );
    }
    assert_eq!(app, AppPreferences::default());
}
