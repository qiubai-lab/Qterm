#[path = "../../../crates/qterm-client/tests/support/mod.rs"]
mod support;
use qterm_core::{
    application::{profile_service::ProfileInput, ssh_config_import::SshConfigImportItem},
    domain::{auth::SecretText, credential::GeneratedPrivateKeyAlgorithm, profile::AuthPreference},
    infrastructure::ssh::auth::generate_private_key_bytes,
};
use qterm_runtime::{
    Desktop,
    account::{Account, import::Preview, profiles::Edit},
};
use tokio::runtime::Handle;

async fn profiles(account: impl Fn() -> Account) {
    let d = account()
        .directory(Edit::SaveGroup(None, "团队".into()))
        .await
        .unwrap();
    let group = d.groups[0].id.clone();
    let make = |name: &str| ProfileInput {
        name: name.into(),
        host: "127.0.0.1".into(),
        port: 2222,
        username: "guest".into(),
        auth_preference: AuthPreference::Manual,
        credential_id: None,
        group_id: Some(group.clone()),
        jump_profile_ids: vec![],
    };
    let d = account()
        .directory(Edit::Save(None, make("First")))
        .await
        .unwrap();
    let id = d.profiles[0].id().as_str().to_owned();
    let d = account()
        .directory(Edit::Save(Some(id.clone()), make("Second")))
        .await
        .unwrap();
    assert_eq!(d.profiles[0].name(), "Second");
    let mut invalid = make("Loop");
    invalid.jump_profile_ids.push(id.clone());
    assert!(
        account()
            .directory(Edit::Save(Some(id.clone()), invalid))
            .await
            .is_err()
    );
    let d = account()
        .directory(Edit::SaveGroup(Some(group.clone()), "renamed".into()))
        .await
        .unwrap();
    assert_eq!(d.groups[0].name, "renamed");
    let d = account().directory(Edit::RemoveGroup(group)).await.unwrap();
    assert!(d.profiles[0].group_id().is_none());
    let d = account().directory(Edit::Remove(id)).await.unwrap();
    assert!(d.profiles.is_empty() && d.groups.is_empty());
}
#[tokio::test]
async fn local_groups_and_profile_edits() {
    let root = tempfile::tempdir().unwrap();
    let h = Desktop::open(root.path().to_owned(), Handle::current()).unwrap();
    profiles(|| Account::Native(h.clone())).await;
}
#[tokio::test]
#[ignore = "build qterm-server first"]
async fn server_groups_and_profile_edits() {
    let fixture = support::Fixture::start().await;
    let c = fixture.login().await;
    assert!(fixture.tmp.path().is_dir());
    profiles(|| Account::Server(c.clone())).await;
    c.logout().await.unwrap();
}
#[tokio::test]
async fn import_requires_current_preview_and_rolls_back_only_new_credentials() {
    let root = tempfile::tempdir().unwrap();
    let h = Desktop::open(root.path().to_owned(), Handle::current()).unwrap();
    let key = h.credentials.prepare_initial_recovery().unwrap();
    h.credentials
        .initialize(
            SecretText::new(uuid::Uuid::new_v4().to_string()),
            key,
            Default::default(),
        )
        .unwrap();
    let source = h.root.join("config");
    let material =
        generate_private_key_bytes(GeneratedPrivateKeyAlgorithm::Ed25519, "fixture").unwrap();
    std::fs::write(h.root.join("first.key"), &*material).unwrap();
    std::fs::write(h.root.join("bad.key"), b"invalid").unwrap();
    let base = h.root.display().to_string().replace('\\', "/");
    let config = format!(
        "Host apple\n  HostName one.example\n  User guest\n  IdentityFile {base}/first.key\nHost lemon\n  HostName two.example\n  User guest\n  IdentityFile {base}/bad.key\n"
    );
    std::fs::write(&source, &config).unwrap();
    let preview = Preview::open(&h, source.clone()).unwrap();
    assert_eq!(preview.rows.len(), 2);
    let items = || {
        preview
            .rows
            .iter()
            .map(|p| SshConfigImportItem {
                alias: p.alias.clone(),
                identity_file_index: Some(p.identity_files[0].index as u32),
                passphrase: None,
            })
            .collect::<Vec<_>>()
    };
    std::fs::write(&source, config.replace("one.", "new.")).unwrap();
    assert!(
        preview
            .commit(&h, items())
            .unwrap_err()
            .contains("重新预览")
    );
    std::fs::write(&source, &config).unwrap();
    assert!(preview.commit(&h, items()).is_err());
    assert!(h.profiles.list().unwrap().is_empty());
    assert!(h.credentials.list().unwrap().is_empty());
    std::fs::write(h.root.join("bad.key"), &*material).unwrap();
    let current = Preview::open(&h, source.clone()).unwrap();
    let result = current.commit(&h, items()).unwrap();
    assert_eq!((result.imported, result.imported_private_keys), (2, 1));
    let profiles = h.profiles.list().unwrap();
    assert!(profiles[0].credential_id().is_some());
    assert_eq!(profiles[0].credential_id(), profiles[1].credential_id());
    assert_eq!(Preview::open(&h, source).unwrap().disabled.len(), 2);
}

use qterm_runtime::account::vault::{Action as A, CONFIRM_CLEAR, Kind, Outcome as V};
async fn test_vault(account: impl Fn() -> Account) {
    let root = tempfile::tempdir().unwrap();
    let action = |a| async { account().vault(a, Default::default()).await };
    assert!(matches!(action(A::View).await.unwrap(), V::Empty));
    let password = uuid::Uuid::new_v4().to_string();
    let new = uuid::Uuid::new_v4().to_string();
    let secret = || SecretText::new(password.clone());
    let changed = || SecretText::new(new.clone());
    let first = root.path().join("original");
    let next = root.path().join("next");
    std::fs::write(&first, b"keep").unwrap();
    let create = || A::SetPassword {
        current: None,
        replacement: first.clone(),
        password: secret(),
    };
    assert!(action(create()).await.is_err());
    assert_eq!(std::fs::read(&first).unwrap(), b"keep");
    assert!(matches!(action(A::View).await.unwrap(), V::Empty));
    std::fs::remove_file(&first).unwrap();
    action(create()).await.unwrap();
    action(A::NewPassword("test".into(), changed()))
        .await
        .unwrap();
    action(A::Generate {
        algorithm: GeneratedPrivateKeyAlgorithm::Ed25519,
        name: "ssh".into(),
        comment: "example".into(),
    })
    .await
    .unwrap();
    let file = root.path().join("test.key");
    let bytes =
        generate_private_key_bytes(GeneratedPrivateKeyAlgorithm::EcdsaP256, "import").unwrap();
    std::fs::write(&file, &*bytes).unwrap();
    action(A::Import {
        name: "key".into(),
        file,
        phrase: None,
    })
    .await
    .unwrap();
    let V::Items(items) = action(A::View).await.unwrap() else {
        panic!()
    };
    assert_eq!(items.len(), 3);
    let id = |name: &str| items.iter().find(|i| i.name == name).unwrap().id.clone();
    let V::Copied(public) = action(A::Copy(id("ssh"), Kind::PrivateKey)).await.unwrap() else {
        panic!()
    };
    assert!(public.expose().starts_with("ssh-ed25519 "));
    let V::Copied(public) = action(A::Copy(id("key"), Kind::PrivateKey)).await.unwrap() else {
        panic!()
    };
    assert!(public.expose().starts_with("ecdsa-sha2-nistp256 "));
    action(A::Rename(id("test"), "renamed".into()))
        .await
        .unwrap();
    action(A::Change(secret(), changed())).await.unwrap();
    action(A::Lock).await.unwrap();
    assert!(matches!(action(A::View).await.unwrap(), V::Locked { .. }));
    assert!(action(A::Copy(id("test"), Kind::Password)).await.is_err());
    action(A::Unlock(changed())).await.unwrap();
    action(A::Lock).await.unwrap();
    action(A::SetPassword {
        current: Some(first.clone()),
        replacement: next.clone(),
        password: secret(),
    })
    .await
    .unwrap();
    assert_ne!(std::fs::read(first).unwrap(), std::fs::read(next).unwrap());
    let V::Copied(value) = action(A::Copy(id("test"), Kind::Password)).await.unwrap() else {
        panic!()
    };
    assert!(value.expose() == new);
    let directory = account()
        .directory(Edit::Save(
            None,
            ProfileInput {
                name: "test".into(),
                username: "u".into(),
                host: "localhost".into(),
                port: 22,
                credential_id: Some(id("test")),
                group_id: None,
                jump_profile_ids: vec![],
                auth_preference: AuthPreference::Password,
            },
        ))
        .await
        .unwrap();
    assert_eq!(directory.credentials.unwrap().len(), 3);
    action(A::Delete(id("test"))).await.unwrap();
    let d = account().directory(Edit::Load).await.unwrap();
    assert!(d.profiles[0].credential_id().is_none());
    assert!(action(A::Clear(String::new())).await.is_err());
    assert!(matches!(action(A::View).await.unwrap(), V::Items(_)));
    action(A::Clear(CONFIRM_CLEAR.into())).await.unwrap();
    assert!(matches!(action(A::View).await.unwrap(), V::Empty));
}
#[tokio::test]
async fn native_vault_lifecycle() {
    let root = tempfile::tempdir().unwrap();
    let h = Desktop::open(root.path().to_owned(), Handle::current()).unwrap();
    test_vault(|| Account::Native(h.clone())).await
}
#[tokio::test]
#[ignore = "build qterm-server first"]
async fn server_vault_lifecycle() {
    let fixture = support::Fixture::start().await;
    let c = fixture.login().await;
    test_vault(|| Account::Server(c.clone())).await;
    c.logout().await.unwrap();
}
