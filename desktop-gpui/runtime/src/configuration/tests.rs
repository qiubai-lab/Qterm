use super::*;
use qterm_core::{
    application::profile_service::ProfileInput,
    domain::{profile::AuthPreference, settings::UpdateSettings},
    ports::settings_repository::{SettingsRepository, UpdateSettingsRepository},
};

fn input(name: &str) -> ProfileInput {
    ProfileInput {
        name: name.into(),
        host: "localhost".into(),
        port: 22,
        username: "test".into(),
        auth_preference: AuthPreference::Manual,
        credential_id: None,
        group_id: None,
        jump_profile_ids: Vec::new(),
    }
}

#[tokio::test]
async fn development_and_preview_have_independent_data_locks_and_locations() {
    let home = tempfile::tempdir().unwrap();
    let start = |profile: DesktopProfile| profile.open_in(home.path(), Handle::current());
    let dev = || start(DesktopProfile::DEVELOPMENT);
    let preview = || start(DesktopProfile::PREVIEW);
    let installed = preview().unwrap();
    installed.profiles.create(input("Installed")).unwrap();
    let development = dev().unwrap();
    let root = dunce::canonicalize(home.path()).unwrap();
    assert_eq!(installed.root, root.join(".qterm-gpui"));
    assert_eq!(development.root, root.join(".qterm-gpui-dev"));
    assert!(development.profiles.list().unwrap().is_empty());
    development.profiles.create(input("Dev")).unwrap();
    assert!(dev().is_err());
    assert!(preview().is_err());
    assert!(development.change_location(&installed.root).is_err());

    let other = home.path().join("other");
    fs::create_dir(&other).unwrap();
    development.change_location(&other).unwrap();
    let dev_locator = home.path().join(".qterm-location.gpui.dev.json");
    let preview_locator = home.path().join(".qterm-location.gpui.json");
    assert!(dev_locator.is_file());
    assert!(!preview_locator.exists());
    assert_eq!(installed.next_directory().unwrap(), installed.root);
    drop(development);
    drop(installed);
    let installed = preview().unwrap();
    let profiles = installed.profiles.list().unwrap();
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles[0].name(), "Installed");
    drop(installed);

    // A broken preview locator must neither affect dev nor trigger a fallback.
    fs::write(&preview_locator, b"broken").unwrap();
    let development = dev().unwrap();
    assert_eq!(development.root, dunce::canonicalize(other).unwrap());
    assert!(preview().is_err());
    assert_eq!(fs::read(preview_locator).unwrap(), b"broken");
}

#[tokio::test]
async fn locator_is_independent_and_switches_only_after_restart() {
    let root = tempfile::tempdir().unwrap();
    let first = root.path().join("first");
    let second = root.path().join("second");
    let locator = root.path().join("location.gpui.json");
    let launch = || Desktop::located(Handle::current(), locator.clone(), first.clone());
    let host = launch().unwrap();
    host.profiles.create(input("First")).unwrap();
    let other = Desktop::open(second.clone(), Handle::current()).unwrap();
    assert!(host.change_location(&second).is_err());
    assert!(other.change_location(&first).is_err());
    assert!(!locator.exists());
    assert!(Desktop::open(first.clone(), Handle::current()).is_err());
    drop(other);
    host.change_location(&second).unwrap();
    assert_eq!(host.root, dunce::canonicalize(&first).unwrap());
    assert!(host.scan(&second).is_err());
    drop(host);
    let host = launch().unwrap();
    assert_eq!(host.root, dunce::canonicalize(&second).unwrap());
    assert!(host.profiles.list().unwrap().is_empty());
    host.change_location(&first).unwrap();
    drop(host);
    assert_eq!(
        launch().unwrap().profiles.list().unwrap()[0].name(),
        "First"
    );
    std::fs::write(&locator, b"broken").unwrap();
    assert!(launch().is_err());
    assert_eq!(std::fs::read(locator).unwrap(), b"broken");
}
#[tokio::test]
async fn backup_reopens_and_stale_merge_never_replaces_a_previous_generation() {
    let root = tempfile::tempdir().unwrap();
    let source = Desktop::open(root.path().join("source"), Handle::current()).unwrap();
    let target = Desktop::open(root.path().join("target"), Handle::current()).unwrap();
    source.profiles.create(input("Alpha")).unwrap();
    source.security.save(Default::default()).unwrap();
    source
        .updates
        .save(UpdateSettings {
            auto_check_on_startup: true,
        })
        .unwrap();
    std::fs::write(source.root.join("cache/ignore"), b"not portable").unwrap();
    std::fs::write(source.root.join("device/other.json"), b"not portable").unwrap();
    let backup = source.backup(root.path()).unwrap();
    assert!(!backup.join(".qterm-desktop.lock").exists());
    assert!(!backup.join("cache").exists());
    assert!(!backup.join("device/other.json").exists());
    let copy = Desktop::open(backup, Handle::current()).unwrap();
    assert_eq!(
        copy.profiles.list().unwrap(),
        source.profiles.list().unwrap()
    );
    assert_eq!(
        copy.security.load().unwrap(),
        source.security.load().unwrap()
    );
    assert_eq!(
        copy.updates.load().unwrap(),
        Some(UpdateSettings {
            auto_check_on_startup: true,
        })
    );
    assert!(target.scan(&target.root).is_err());
    let preview = || {
        let service = target.scan(&source.root).unwrap();
        service
            .preview(
                &target,
                MergeOptions {
                    connections: true,
                    ..Default::default()
                },
                None,
            )
            .unwrap()
    };
    let staged = preview();
    assert!(staged.changed);
    source.profiles.create(input("Beta")).unwrap();
    assert!(staged.commit(&target).is_err());
    assert!(target.profiles.list().unwrap().is_empty());
    let staged = preview();
    target.profiles.create(input("Gamma")).unwrap();
    assert!(staged.commit(&target).is_err());
    assert_eq!(target.profiles.list().unwrap().len(), 1);
    let prepared = preview();
    assert!(prepared.commit(&copy).is_err());
    assert_eq!(copy.profiles.list().unwrap().len(), 1);
    preview().commit(&target).unwrap();
    assert_eq!(target.profiles.list().unwrap().len(), 3);
    let staged = preview();
    assert!(!staged.changed);
}
