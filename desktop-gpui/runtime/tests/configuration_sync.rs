//! Build qterm-server in crates/, then run
//! cargo test --locked -p qterm-runtime --test configuration_sync -- --ignored
#[path = "../../../crates/qterm-client/tests/support/mod.rs"]
mod support;
use qterm_core::{
    domain::{
        auth::SecretText,
        configuration_merge::MergeOptions,
        configuration_sync::{Action, Direction, Key, Kind},
        credential::CredentialId,
        network::{ForwardRule, ForwardRuleKind, NetworkRuleId},
        profile::*,
    },
    infrastructure::persistence::{
        configuration_sync::history, json_network_repository::JsonNetworkRepository,
        json_profile_repository::JsonProfileRepository,
    },
    ports::{
        credential_vault::CredentialVault, network_repository::NetworkRepository,
        profile_repository::ProfileRepository,
    },
};
use qterm_runtime::{
    Desktop,
    configuration_sync::{Passwords, SyncSession},
};
use serde_json::json;
use tokio::runtime::Handle;

fn secret(s: &str) -> SecretText {
    SecretText::new(s.into())
}
const LOCAL: &str = "local-master-for-fixture";
const REMOTE: &str = "remote-master-for-fixture";

async fn setup() -> (
    support::Fixture,
    std::sync::Arc<qterm_client::Client>,
    tempfile::TempDir,
    std::sync::Arc<Desktop>,
) {
    let server = support::Fixture::start().await;
    assert!(server.tmp.path().is_dir());
    let c = server.login().await;
    let recovery = c.post("/vault/recovery", json!(null)).await.unwrap();
    let _file = c
        .recovery_file(recovery["id"].as_str().unwrap())
        .await
        .unwrap();
    c.post(
        "/vault/initialize",
        json!({"masterPassword":REMOTE,"recoveryId":recovery["id"],"savedRecovery":true}),
    )
    .await
    .unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let host = Desktop::open(tmp.path().to_owned(), Handle::current()).unwrap();
    host.vault
        .initialize(
            secret(LOCAL),
            host.vault.prepare_initial_recovery().unwrap(),
        )
        .unwrap();
    (server, c, tmp, host)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "build qterm-server first"]
async fn sync_both_directions_is_incremental_and_preserves_references() {
    let (server, c, tmp, host) = setup().await;
    let credential = CredentialId::parse("saved").unwrap();
    host.vault
        .save_password(
            credential.clone(),
            "alpha".into(),
            secret("test-only-material"),
        )
        .unwrap();
    host.vault
        .save_password(
            CredentialId::parse("omit").unwrap(),
            "private".into(),
            secret("not-selected"),
        )
        .unwrap();
    host.vault.lock();
    let profiles = JsonProfileRepository::new(tmp.path().join("data/connections.json"));
    let group = ProfileGroup::new(ProfileGroupId::parse("g").unwrap(), "work").unwrap();
    profiles.insert_group(group.clone()).unwrap();
    let profile = |id: &str, port| {
        ConnectionProfile::new(
            ProfileId::parse(id).unwrap(),
            id,
            "example.test",
            port,
            "dev",
            AuthPreference::Password,
            Some(credential.clone()),
        )
        .unwrap()
        .with_group_id(Some(group.id().clone()))
    };
    let jump = profile("jump", 22);
    let main = |port| profile("main", port).with_jump_profile_ids(vec![jump.id().clone()]);
    profiles.insert_many(vec![jump.clone(), main(22)]).unwrap();
    let network = JsonNetworkRepository::new(tmp.path().join("data/network-forwards.json"));
    network
        .insert(
            ForwardRule::new(
                NetworkRuleId::parse("r").unwrap(),
                main(22).id().clone(),
                "socks",
                ForwardRuleKind::socks5("127.0.0.1", 12345).unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
    let begin = |direction| {
        SyncSession::begin(
            host.clone(),
            c.clone(),
            direction,
            MergeOptions {
                credentials: true,
                connections: true,
                network: true,
            },
            c.scope().unwrap().child_token(),
            Passwords {
                local: secret(LOCAL),
                login: secret(&server.password),
                remote: secret(REMOTE),
            },
        )
    };
    let mut session = begin(Direction::Upload).await.unwrap();
    session
        .selection
        .excluded
        .insert(Key(Kind::Credential, "omit".into()));
    session.refresh().unwrap();
    let record = session.commit().await.unwrap();
    assert_eq!(record.added, 5);
    assert!(!host.vault.status().unwrap().unlocked);
    assert_eq!(
        c.get("/credentials")
            .await
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let reverse = begin(Direction::Download).await.unwrap();
    assert!(
        reverse.preview.changes.is_empty(),
        "{:?}",
        reverse.preview.rows
    );
    reverse.commit().await.unwrap();
    profiles.update(main(2222)).unwrap();
    let mut update = begin(Direction::Upload).await.unwrap();
    update
        .selection
        .excluded
        .insert(Key(Kind::Credential, "omit".into()));
    update.refresh().unwrap();
    assert_eq!(update.preview.changes.len(), 1);
    assert!(
        update
            .preview
            .rows
            .iter()
            .any(|r| r.action == Action::Update && r.name == "main")
    );
    update.commit().await.unwrap();
    let records = history(tmp.path(), &c.origin()).unwrap();
    assert_eq!(records.len(), 3);
    let ledger = std::fs::read_to_string(tmp.path().join("data/config-sync.json")).unwrap();
    for raw in [
        "test-only-material",
        "not-selected",
        LOCAL,
        REMOTE,
        server.password.as_str(),
    ] {
        assert!(!ledger.contains(raw))
    }
    // A new disposable local root must receive usable credentials and remapped jumps/rules.
    let other = tempfile::tempdir().unwrap();
    let second = Desktop::open(other.path().to_owned(), Handle::current()).unwrap();
    second
        .vault
        .initialize(
            secret(LOCAL),
            second.vault.prepare_initial_recovery().unwrap(),
        )
        .unwrap();
    let down = SyncSession::begin(
        second.clone(),
        c.clone(),
        Direction::Download,
        MergeOptions {
            credentials: true,
            connections: true,
            network: true,
        },
        c.scope().unwrap().child_token(),
        Passwords {
            local: secret(LOCAL),
            login: secret(&server.password),
            remote: secret(REMOTE),
        },
    )
    .await
    .unwrap();
    assert_eq!(down.commit().await.unwrap().added, 5);
    let list = second.profiles.list().unwrap();
    assert_eq!(list.len(), 2);
    let p = list.iter().find(|p| p.name() == "main").unwrap();
    assert_eq!(p.port(), 2222);
    assert_eq!(p.jump_profile_ids().len(), 1);
    let rules = JsonNetworkRepository::new(other.path().join("data/network-forwards.json"))
        .list()
        .unwrap();
    assert_eq!(rules[0].profile_id(), p.id());
    let material = second.vault.load(p.credential_id().unwrap()).unwrap();
    assert!(
        matches!(material,qterm_core::domain::credential::CredentialMaterial::Password(v) if v.expose()=="test-only-material")
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "build qterm-server first"]
async fn all_passwords_are_required_even_for_unlocked_connection_only_sync() {
    let (server, c, tmp, host) = setup().await;
    let begin = |local: &str, login: &str, remote: &str| {
        SyncSession::begin(
            host.clone(),
            c.clone(),
            Direction::Download,
            MergeOptions {
                connections: true,
                ..Default::default()
            },
            c.scope().unwrap().child_token(),
            Passwords {
                local: secret(local),
                login: secret(login),
                remote: secret(remote),
            },
        )
    };
    for (local, login, remote) in [
        ("wrong", server.password.as_str(), REMOTE),
        (LOCAL, "wrong", REMOTE),
        (LOCAL, server.password.as_str(), "wrong"),
    ] {
        assert!(begin(local, login, remote).await.is_err());
        assert_eq!(c.access(), qterm_client::Access::Ready);
        assert!(host.vault.status().unwrap().unlocked);
        assert!(history(tmp.path(), &c.origin()).unwrap().is_empty());
    }
    let session = begin(LOCAL, &server.password, REMOTE).await.unwrap();
    c.post("/groups", json!({"name":"changed"})).await.unwrap();
    assert!(session.commit().await.is_err());
    assert!(history(tmp.path(), &c.origin()).unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "build qterm-server first"]
async fn cancelling_or_locking_either_environment_revokes_a_preview() {
    use qterm_core::application::credential_lifecycle::LockReason;
    let (server, c, tmp, host) = setup().await;
    c.post("/groups", json!({"name":"proposed"})).await.unwrap();
    let begin = |scope| {
        SyncSession::begin(
            host.clone(),
            c.clone(),
            Direction::Download,
            MergeOptions {
                connections: true,
                ..Default::default()
            },
            scope,
            Passwords {
                local: secret(LOCAL),
                login: secret(&server.password),
                remote: secret(REMOTE),
            },
        )
    };
    let scope = c.scope().unwrap().child_token();
    let session = begin(scope.clone()).await.unwrap();
    scope.cancel();
    assert!(!session.available());
    assert!(session.commit().await.is_err());
    let session = begin(c.scope().unwrap().child_token()).await.unwrap();
    host.credentials.lock(LockReason::Manual);
    assert!(!session.available());
    assert!(session.commit().await.is_err());
    let session = begin(c.scope().unwrap().child_token()).await.unwrap();
    c.lock().await.unwrap();
    assert!(session.commit().await.is_err());
    assert!(host.profiles.list_groups().unwrap().is_empty());
    assert!(history(tmp.path(), &c.origin()).unwrap().is_empty());
}
