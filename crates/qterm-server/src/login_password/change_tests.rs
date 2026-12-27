use super::*;
use crate::{
    access::Admission,
    config::Config,
    state::ServerState,
    tests::{call, fixture},
};
use axum::http::StatusCode;
use qterm_core::{application::credential_lifecycle::LockReason, domain::auth::SecretText};
use serde_json::{Value, json};
use std::sync::Arc;

const OLD: &str = "deployment password";
const NEW: &str = "  new password 新  ";
const MASTER: &str = "server master password";
const CHANGE: &str = "/api/v2/auth/password";

fn body(old: &str, master: &str, new: &str) -> Value {
    json!({"oldPassword":old, "masterPassword":master, "newPassword":new})
}
async fn setup() -> (tempfile::TempDir, Arc<ServerState>, String) {
    let (dir, state, token) = fixture();
    *state.config.password_hash.write().await = hash(OLD).unwrap();
    let recovery = state.vault.prepare_initial_recovery().unwrap();
    state
        .vault
        .initialize(
            SecretText::new(MASTER.into()),
            recovery,
            state.settings.security(),
        )
        .unwrap();
    (dir, state, token)
}

#[tokio::test]
async fn rotation_preserves_owner_and_locked_vault_and_retires_grants_across_restart() {
    let (_dir, state, token) = setup().await;
    let root = state.config.data.clone();
    let vault_before = std::fs::read(root.join("data/secrets.vault")).unwrap();
    state.vault.lock(LockReason::Manual);
    let before = state.vault.subscribe();
    let reader = crate::data_access::Permit::new(&state, &token).unwrap();
    let Admission::Occupied { ticket } = state.auth.access.login("waiting", true).unwrap() else {
        panic!()
    };
    let sync = json!({"direction":"Download","password":OLD,"master":MASTER,"key":vec![7;32],
        "options":{"connections":true,"network":false,"credentials":false}});
    assert_eq!(
        call(
            state.clone(),
            &token,
            "POST",
            "/api/v2/config-sync/authorize",
            sync
        )
        .await
        .0,
        StatusCode::OK
    );
    assert!(state.sync_grant.lock().unwrap().is_some());
    assert_eq!(
        call(state.clone(), &token, "PUT", CHANGE, body(OLD, MASTER, NEW))
            .await
            .0,
        StatusCode::OK
    );
    assert!(!state.vault.status().unwrap().unlocked);
    assert!(!before.has_changed().unwrap());
    assert_eq!(
        vault_before,
        std::fs::read(root.join("data/secrets.vault")).unwrap()
    );
    assert!(reader.check().is_ok());
    assert!(state.sync_grant.lock().unwrap().is_none());
    assert!(
        state
            .auth
            .access
            .takeover(&ticket, "waiting", true)
            .is_err()
    );
    let (_, logs) = call(
        state.clone(),
        &token,
        "GET",
        "/api/v2/access-log",
        Value::Null,
    )
    .await;
    assert_eq!(logs["entries"][0]["kind"], "loginPasswordChange");
    let saved = std::fs::read_to_string(root.join("auth/login-password.json")).unwrap();
    assert!(saved.contains("$argon2id$"));
    for secret in [OLD, NEW, MASTER] {
        assert!(!logs.to_string().contains(secret));
        assert!(!saved.contains(secret));
    }
    drop(reader);
    drop(state);
    let state = ServerState::new(Config {
        origin: "http://localhost:1423".into(),
        listen: "127.0.0.1:0".parse().unwrap(),
        secure_cookie: false,
        trusted_proxies: vec![],
        data: root,
        password_hash: hash(OLD).unwrap().into(),
    })
    .unwrap();
    for (password, expected) in [(OLD, StatusCode::UNAUTHORIZED), (NEW, StatusCode::OK)] {
        let (status, _) = call(
            state.clone(),
            "",
            "POST",
            "/api/v2/login",
            json!({"password":password, "clientId":"new-client"}),
        )
        .await;
        assert_eq!(status, expected);
    }
}

#[tokio::test]
async fn bad_credentials_are_indistinguishable_even_with_an_unlocked_vault() {
    let (_dir, state, token) = setup().await;
    assert!(state.vault.status().unwrap().unlocked);
    let wrong_old = call(
        state.clone(),
        &token,
        "PUT",
        CHANGE,
        body("wrong", MASTER, NEW),
    )
    .await;
    let wrong_master = call(
        state.clone(),
        &token,
        "PUT",
        CHANGE,
        body(OLD, "wrong", NEW),
    )
    .await;
    assert_eq!(wrong_old, wrong_master);
    assert_eq!(wrong_old.0, StatusCode::FORBIDDEN);
    assert_eq!(wrong_old.1["code"], "passwordVerificationFailed");
    assert!(state.vault.status().unwrap().unlocked);
    assert!(state.auth.valid(&token));
    assert!(!state.config.data.join("auth").exists());
    for new in [MASTER, OLD, "too short"] {
        assert_eq!(
            call(state.clone(), &token, "PUT", CHANGE, body(OLD, MASTER, new))
                .await
                .0,
            StatusCode::BAD_REQUEST
        );
    }
    let limited = call(state.clone(), &token, "PUT", CHANGE, body(OLD, MASTER, NEW)).await;
    assert_eq!(limited, wrong_old);
    assert!(!state.config.data.join("auth").exists());
}

#[tokio::test]
async fn owner_transport_and_initialized_master_required() {
    let (_dir, mut state, token) = fixture();
    *state.config.password_hash.write().await = hash(OLD).unwrap();
    let req = body(OLD, MASTER, NEW);
    assert_eq!(
        call(state.clone(), "wrong", "PUT", CHANGE, req.clone())
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    state.auth.access.set_terminal_locked(&token, true).unwrap();
    assert_eq!(
        call(state.clone(), &token, "PUT", CHANGE, req.clone())
            .await
            .0,
        StatusCode::LOCKED
    );
    state
        .auth
        .access
        .set_terminal_locked(&token, false)
        .unwrap();
    assert_eq!(
        call(state.clone(), &token, "PUT", CHANGE, req.clone())
            .await
            .0,
        StatusCode::CONFLICT
    );
    Arc::get_mut(&mut state).unwrap().config.origin = "http://192.0.2.1".into();
    let response = change::submit(
        axum::extract::State(state.clone()),
        axum::Extension(crate::auth::Identity(token)),
        axum::Json(serde_json::from_value(req).unwrap()),
    )
    .await;
    assert_eq!(response.unwrap_err().status, StatusCode::FORBIDDEN);
    assert!(!state.config.data.join("auth").exists());
}

#[tokio::test]
async fn two_concurrent_changes_cannot_both_use_the_same_old_password() {
    let (_dir, state, token) = setup().await;
    let change = |new| call(state.clone(), &token, "PUT", CHANGE, body(OLD, MASTER, new));
    let (first, second) = tokio::join!(change(NEW), change("another replacement"));
    assert!(matches!(
        (first.0, second.0),
        (StatusCode::OK, StatusCode::FORBIDDEN) | (StatusCode::FORBIDDEN, StatusCode::OK)
    ));
    assert_eq!(
        store::load(&state.config.data).unwrap().unwrap(),
        *state.config.password_hash.read().await
    );
}

#[tokio::test]
async fn failed_storage_does_not_switch_password_or_retire_grants() {
    let (_dir, state, token) = setup().await;
    let original = state.config.password_hash.read().await.clone();
    let Admission::Occupied { ticket } = state.auth.access.login("pending", true).unwrap() else {
        panic!()
    };
    std::fs::write(state.config.data.join("auth"), "not a directory").unwrap();
    assert_eq!(
        call(state.clone(), &token, "PUT", CHANGE, body(OLD, MASTER, NEW))
            .await
            .0,
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert_eq!(original, *state.config.password_hash.read().await);
    assert!(state.auth.access.takeover(&ticket, "pending", true).is_ok());
}

#[test]
fn missing_or_corrupt_record_cannot_silently_restore_initial_password() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert_eq!(store::load(root).unwrap(), None);
    store::save(root, store::Credential::Hash(hash(OLD).unwrap())).unwrap();
    let file = root.join("auth/login-password.json");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o077,
            0
        );
    }
    std::fs::remove_file(&file).unwrap();
    assert!(store::load(root).is_err());
    for broken in [
        "{",
        r#"{"version":1,"changedAt":1,"credential":{"hash":"not-a-hash"}}"#,
        r#"{"version":2,"changedAt":1,"credential":"initial"}"#,
    ] {
        std::fs::write(&file, broken).unwrap();
        assert!(store::load(root).is_err());
    }
    store::save(root, store::Credential::Initial).unwrap();
    assert_eq!(store::load(root).unwrap(), None);
}
