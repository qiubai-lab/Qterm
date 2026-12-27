use super::*;
use crate::{domain::auth::SecretBytes, domain::credential::CredentialMaterial};
fn secret(s: &str) -> SecretText {
    SecretText::new(s.to_owned())
}
fn setup() -> (tempfile::TempDir, JsonCredentialVault) {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    std::fs::create_dir(&data).unwrap();
    let vault = JsonCredentialVault::new_for_test(data.join("secrets.vault"));
    vault
        .initialize(
            secret("example-master"),
            vault.prepare_initial_recovery().unwrap(),
        )
        .unwrap();
    (root, vault)
}
fn verify(root: &Path) -> Verified {
    Verified::open(
        root,
        secret("example-master"),
        MergeOptions {
            connections: true,
            credentials: true,
            network: true,
        },
    )
    .unwrap()
}
#[test]
fn wrong_scope_invalid_graph_and_revocation_leave_all_files_intact() {
    let (source, from) = setup();
    let (target, to) = setup();
    let id = CredentialId::parse("key").unwrap();
    from.save_private_key(
        id.clone(),
        "fixture".into(),
        SecretBytes::new(b"test-key-bytes".to_vec()),
        Some(secret("fixture-passphrase")),
        "fixture".into(),
    )
    .unwrap();
    let origin = verify(source.path());
    let key = TransferKey::generate().unwrap();
    let one = Change {
        from: "key".into(),
        item: origin.manifest().unwrap().items.remove(0),
    };
    let bad = Change {
        from: "network".into(),
        item: Item {
            id: "network".into(),
            name: "orphan".into(),
            data: Data::Network {
                profile: "absent".into(),
                rule: ForwardRuleKind::socks5("127.0.0.1", 8080).unwrap(),
            },
        },
    };
    let snapshot = || files::sync_snapshot(&target.path().join("data")).unwrap();
    let before = snapshot();
    let apply = |operation: &str, changes: &[Change], valid| {
        let parcels = origin.seal("operation", &["key".into()], &key).unwrap();
        let wire = serde_json::to_string(&parcels).unwrap();
        assert!(!wire.contains("fixture-passphrase"));
        assert!(!wire.contains("test-key-bytes"));
        verify(target.path()).apply(
            Patch {
                operation,
                changes,
                parcels,
                key: &key,
                local: None,
            },
            || valid,
        )
    };
    assert!(apply("other", std::slice::from_ref(&one), true).is_err());
    assert!(apply("operation", &[one.clone(), bad], true).is_err());
    assert!(apply("operation", std::slice::from_ref(&one), false).is_err());
    assert_eq!(before, snapshot());
    apply("operation", std::slice::from_ref(&one), true).unwrap();
    assert!(receipt(target.path(), "operation").unwrap().is_some());
    assert!(apply("operation", &[one], true).is_err());
    let CredentialMaterial::PrivateKey { data, passphrase } = to.load(&id).unwrap() else {
        panic!()
    };
    assert_eq!(data.expose(), b"test-key-bytes");
    assert_eq!(passphrase.unwrap().expose(), "fixture-passphrase");
}
#[test]
fn interrupted_write_restores_ledger_and_old_profiles_together() {
    let (root, _vault) = setup();
    let data = root.path().join("data");
    let before = files::sync_snapshot(&data).unwrap();
    let failed = files::commit_with(&data, &before, || {
        files::write(&data.join(FILES[0]), b"partial")?;
        files::write(&data.join(FILES[3]), b"partial ledger")?;
        Err("interrupted")
    });
    assert!(failed.is_err());
    assert_eq!(before, files::sync_snapshot(&data).unwrap());
}
