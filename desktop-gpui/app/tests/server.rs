//! Deliberately opt-in: launches a real window, temporary API service and PTYs.
#[path = "../../../crates/qterm-client/tests/support/mod.rs"]
mod support;
use serde_json::json;
use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

// The opt-in integration test can also run an extracted release candidate.
fn desktop() -> PathBuf {
    std::env::var_os("QTERM_TEST_DESKTOP")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_qterm-desktop")))
}

#[tokio::test]
#[ignore = "requires a display and a compiled qterm-server"]
async fn real_window_locks_resumes_restarts_and_preserves_local_terminal() {
    window_with_vault("server").await;
}

#[tokio::test]
#[ignore = "requires a display and a compiled qterm-server"]
async fn real_window_sync_requires_three_passwords_and_applies_preview() {
    window_with_vault("sync").await;
}
#[tokio::test]
#[ignore = "requires a display and a compiled qterm-server"]
async fn real_window_changes_login_password_without_disconnecting() {
    window_with_vault("login-password").await;
}

async fn window_with_vault(scene: &str) {
    let fixture = support::Fixture::start().await;
    let client = fixture.login().await;
    let recovery = client.post("/vault/recovery", json!(null)).await.unwrap();
    let key = client
        .recovery_file(recovery["id"].as_str().unwrap())
        .await
        .unwrap();
    std::fs::write(fixture.tmp.path().join("test.key"), key.as_slice()).unwrap();
    let master = uuid::Uuid::new_v4().to_string();
    client
        .post(
            "/vault/initialize",
            json!({"masterPassword":master,"recoveryId":recovery["id"],"savedRecovery":true}),
        )
        .await
        .unwrap();
    if scene == "sync" {
        client
            .post("/groups", json!({"name":"smoke group"}))
            .await
            .unwrap();
    }
    client.logout().await.unwrap();
    let mut app = Command::new(desktop())
        .arg("--smoke")
        .current_dir(fixture.tmp.path())
        .env("QTERM_SMOKE_SCENE", scene)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        app.stdin.take().unwrap(),
        "{} {} {}",
        fixture.origin,
        fixture.password.as_str(),
        master
    )
    .unwrap();
    assert!(app.wait().unwrap().success());
    if matches!(scene, "sync" | "login-password") {
        return;
    }
    let client = fixture.client();
    if client.login(fixture.password.clone()).await.unwrap() == qterm_client::Access::Locked {
        client
            .unlock(zeroize::Zeroizing::new(master))
            .await
            .unwrap();
    }
    assert_eq!(
        client.get("/workspace").await.unwrap()["document"]["workspaces"][0]["name"],
        "API workspace"
    );
    for session in client.sessions().await.unwrap() {
        client.stop(&session.session_id).await.unwrap();
    }
    client.logout().await.unwrap();
}

async fn seed(fixture: &support::Fixture, marker: &str) {
    let root = fixture.tmp.path().join("files");
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join("sample.txt"), marker).unwrap();
    let c = fixture.login().await;
    let mut document = c.get("/workspace").await.unwrap();
    document["document"] = json!({
        "schemaVersion":10,"activeWorkspaceId":"same-workspace","recentProfileIds":[],"recentGitRepositories":[],
        "workspaces":[{"id":"same-workspace","name":"same-layout","activeBlockId":"same-files",
            "layout":{"type":"split","id":"same-split","direction":"horizontal","ratio":0.5,
                "first":{"type":"terminal","blockId":"same-shell","profileId":null,"restoreDirectory":root},
                "second":{"type":"files","blockId":"same-files","profileId":null,"path":root}}}]
    });
    c.put("/workspace", document).await.unwrap();
    c.logout().await.unwrap();
}

#[tokio::test]
#[ignore = "requires a display and a compiled qterm-server"]
async fn matching_block_ids_isolate_file_drafts_across_two_origins_and_relogin() {
    let a = support::Fixture::start().await;
    let b = support::Fixture::start().await;
    seed(&a, "alpha").await;
    seed(&b, "bravo").await;
    let client = a.login().await;
    client
        .put(
            "/settings/security",
            json!({"credentialAutoLockAfterSeconds":900}),
        )
        .await
        .unwrap();
    client.logout().await.unwrap();
    let mut app = Command::new(desktop())
        .arg("--smoke")
        .current_dir(a.tmp.path())
        .env("QTERM_SMOKE_SCENE", "realms")
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        app.stdin.take().unwrap(),
        "{} {} {} {}",
        a.origin,
        a.password.as_str(),
        b.origin,
        b.password.as_str()
    )
    .unwrap();
    assert!(app.wait().unwrap().success());
    for (fixture, marker) in [(&a, "alpha"), (&b, "bravo")] {
        assert!(
            !fixture
                .tmp
                .path()
                .join("data/device/appearance.json")
                .exists()
        );
        let c = fixture.login().await;
        let draft = c.get("/runtime/panes/same-files:local").await.unwrap();
        assert_eq!(draft["value"]["content"], format!("draft-{marker}"));
        assert_eq!(draft["value"]["original"], marker);
        assert_eq!(
            std::fs::read_to_string(fixture.tmp.path().join("files/sample.txt")).unwrap(),
            marker
        );
        let sessions = c.sessions().await.unwrap();
        assert_eq!(sessions.len(), 1);
        for s in sessions {
            c.stop(&s.session_id).await.unwrap()
        }
        c.logout().await.unwrap();
    }
}

#[tokio::test]
#[ignore = "requires a display and a compiled qterm-server"]
async fn terminal_file_paste_inserts_paths_without_dialog_and_preserves_input_order() {
    let fixture = support::Fixture::start().await;
    let mut app = Command::new(desktop())
        .arg("--smoke")
        .current_dir(fixture.tmp.path())
        .env("QTERM_SMOKE_SCENE", "server-paste")
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(
        app.stdin.take().unwrap(),
        "{} {}",
        fixture.origin,
        fixture.password.as_str()
    )
    .unwrap();
    assert!(app.wait().unwrap().success());
}
