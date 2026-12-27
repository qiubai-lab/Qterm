mod support;
use qterm_client::{Access, Channel, Client, Error, Open, Packet};
use serde_json::json;
use std::time::Duration;
use support::Fixture;
use tokio::time::timeout;
use zeroize::Zeroizing;

#[tokio::test]
#[ignore = "requires a compiled qterm-server executable"]
async fn login_password_rotation_retires_device_and_keeps_the_same_workspace() {
    let fixture = Fixture::start().await;
    let setup = fixture.login().await;
    assert!(setup.supports_password_change());
    let recovery = setup.post("/vault/recovery", json!(null)).await.unwrap();
    let _file = setup
        .recovery_file(recovery["id"].as_str().unwrap())
        .await
        .unwrap();
    let master = uuid::Uuid::new_v4().to_string();
    setup
        .post(
            "/vault/initialize",
            json!({"masterPassword": master, "recoveryId": recovery["id"], "savedRecovery": true}),
        )
        .await
        .unwrap();
    setup.logout().await.unwrap();

    let client = fixture.client();
    let key = qterm_client::DeviceKey::generate().unwrap();
    assert_eq!(
        client
            .login_with_enrollment(fixture.password.clone(), Some(&key))
            .await
            .unwrap(),
        Access::Locked
    );
    client.unlock(Zeroizing::new(master.clone())).await.unwrap();
    assert!(client.device_trusted());
    let scope = client.scope().unwrap();
    let new = Zeroizing::new(uuid::Uuid::new_v4().to_string());
    client
        .change_login_password(&fixture.password, &master, &new)
        .await
        .unwrap();
    assert!(!client.device_trusted());
    assert!(!scope.is_cancelled());
    assert_eq!(client.access(), Access::Ready);
    assert!(client.get("/workspace").await.is_ok());
    assert!(fixture.client().login_with_device(&key).await.is_err());
    client.leave().await.unwrap();
    assert!(matches!(
        fixture.client().login(fixture.password.clone()).await,
        Err(Error::Server { status: 401, .. })
    ));
    let fresh = fixture.client();
    assert_eq!(fresh.login(new).await.unwrap(), Access::Locked);
    fresh.unlock(Zeroizing::new(master)).await.unwrap();
    fresh.logout().await.unwrap();
}

impl Fixture {
    async fn terminal(&self, owner: &Client) -> Channel {
        let open = Open::Local {
            cwd: Some(self.tmp.path().to_str().unwrap().to_string()),
            osc7: true,
        };
        let mut channel = owner.open("block-1", open, 90, 30).await.unwrap();
        assert!(channel.input(b"before-ready").await.is_err());
        let _ = restore(&mut channel).await;
        channel
    }
}

async fn restore(c: &mut Channel) -> Vec<u8> {
    let mut data = Vec::new();
    loop {
        match c.receive().await.unwrap() {
            Packet::Ready { .. } => assert!(!c.restored()),
            Packet::Data {
                bytes,
                snapshot: true,
            } => {
                assert!(c.input(b"before-restored").await.is_err());
                data.extend(bytes);
                c.consumed().await.unwrap();
            }
            Packet::Restored => return data,
            other => panic!("unexpected {other:?}"),
        }
    }
}
async fn read_marker(channel: &mut Channel, marker: &[u8]) {
    let mut data = Vec::new();
    loop {
        if let Packet::Data { bytes, snapshot } = channel.receive().await.unwrap() {
            assert!(!snapshot);
            data.extend(bytes);
            channel.consumed().await.unwrap();
            if data.windows(marker.len()).any(|b| b == marker) {
                return;
            }
        }
    }
}

#[tokio::test]
#[ignore = "requires a compiled qterm-server executable"]
async fn native_session_recovers_and_only_current_owner_can_write() {
    timeout(Duration::from_secs(90), async {
        let server = Fixture::start().await;
        let first = server.client();
        assert!(matches!(
            first.login(Zeroizing::new("wrong".into())).await,
            Err(Error::Server { status: 401, .. })
        ));
        assert_eq!(
            first.login(server.password.clone()).await.unwrap(),
            Access::Ready
        );
        let mut ws = server.terminal(&first).await;
        ws.resize(100, 31).await.unwrap();
        let command = if cfg!(windows) {
            "set QTERM_TEST=native\recho %QTERM_TEST%-state\r"
        } else {
            "printf 'native-%s\\n' state\r"
        };
        ws.input(command.as_bytes()).await.unwrap();
        read_marker(&mut ws, b"native-state").await;
        let id = ws.id().unwrap().to_owned();
        drop(ws);
        let list = first.bootstrap().await.unwrap().sessions;
        assert_eq!(list[0].runtime_key.as_deref(), Some("block-1"));
        assert_eq!(list[0].session_id, id);
        for (key, sid, expected) in [
            ("another-pane", id.clone(), "sessionMismatch"),
            ("block-1", uuid::Uuid::new_v4().to_string(), "sessionGone"),
        ] {
            let mut rejected = first
                .open(key, Open::Attach { session_id: sid }, 90, 30)
                .await
                .unwrap();
            assert!(
                matches!(rejected.receive().await,Err(Error::Server{code,..}) if code==expected)
            );
        }
        let mut ws = first
            .open(
                "block-1",
                Open::Attach {
                    session_id: id.clone(),
                },
                90,
                30,
            )
            .await
            .unwrap();
        let data = restore(&mut ws).await;
        assert!(String::from_utf8_lossy(&data).contains("native-state"));
        let second = server.client();
        assert_eq!(
            second.login(server.password.clone()).await.unwrap(),
            Access::Occupied
        );
        assert!(second.sessions().await.is_err());
        let lease = first.scope().unwrap();
        assert_eq!(second.takeover().await.unwrap(), Access::Ready);
        lease.cancelled().await;
        assert!(matches!(first.access(), Access::Replaced | Access::Expired));
        assert!(ws.input(b"stale").await.is_err());
        assert!(first.sessions().await.is_err());
        assert_eq!(second.sessions().await.unwrap()[0].session_id, id);
        second.stop(&id).await.unwrap();
        assert!(second.sessions().await.unwrap().is_empty());
        second.logout().await.unwrap();
    })
    .await
    .expect("native takeover timed out")
}

#[tokio::test]
#[ignore = "requires a compiled qterm-server executable"]
async fn independent_environments_restore_lock_and_reject_lost_updates() {
    timeout(Duration::from_secs(100),async{
        let a=Fixture::start().await;
        let b=Fixture::start().await;
        let left=a.login().await;
        let right=b.login().await;
        let boot=left.bootstrap().await.unwrap();
        assert!(boot.sessions.is_empty());
        let mut doc=left.get("/workspace").await.unwrap();
        assert_eq!(boot.workspace.revision,doc["revision"]);
        let scope=left.scope().unwrap();
        let base=json!({"content":"旧文档","original":"旧文档"});
        let next=json!({"content":"新文档🙂","original":"旧文档"});
        assert_eq!(left.save_draft(&scope,"notes:local",0,None,&base).await.unwrap(),1);
        assert_eq!(left.save_draft(&scope,"notes:local",1,Some(&base),&next).await.unwrap(),2);
        assert_eq!(left.get("/runtime/panes/notes:local").await.unwrap()["value"],next);
        let refreshed=left.bootstrap().await.unwrap();
        assert_eq!(refreshed.drafts["notes:local"].revision,2);
        assert_eq!(left.bootstrap().await.unwrap().instance_id,refreshed.instance_id);
        assert_eq!(left.load_draft(&scope,"notes:local").await.unwrap(),(2,next.clone()));
        assert_eq!(right.bootstrap().await.unwrap().drafts.len(),0);
        assert!(right.get("/runtime/panes/notes:local").await.unwrap()["value"].is_null());
        doc["document"]["workspaces"][0]["name"]=json!("edited A");
        left.put("/workspace",doc.clone()).await.unwrap();
        assert!(matches!(left.put("/workspace",doc).await,Err(Error::Server{status:409,..})));
        assert_ne!(right.get("/workspace").await.unwrap()["document"]["workspaces"][0]["name"],"edited A");
        let recovery=left.post("/vault/recovery",json!(null)).await.unwrap();
        let key=left.recovery_file(recovery["id"].as_str().unwrap()).await.unwrap();
        std::fs::write(a.tmp.path().join("test.key"),key.as_slice()).unwrap();
        let master=Zeroizing::new(uuid::Uuid::new_v4().to_string());
        left.post("/vault/initialize",json!({"masterPassword":master.as_str(),"recoveryId":recovery["id"],"savedRecovery":true})).await.unwrap();
        let mut old=a.terminal(&left).await;
        let other=b.terminal(&right).await;
        let id=old.id().unwrap().to_owned();
        assert_ne!(other.id(),old.id());
        left.lock().await.unwrap();
        assert!(matches!(left.get("/workspace").await,Err(Error::Locked)));
        assert!(matches!(left.bootstrap().await,Err(Error::Locked)));
        assert!(old.input(b"stale").await.is_err());
        assert_eq!(right.sessions().await.unwrap().len(),1);
        left.unlock(master).await.unwrap();
        assert_eq!(left.bootstrap().await.unwrap().sessions[0].session_id,id);
        assert!(matches!(left.save_draft(&scope,"notes:local",2,Some(&next),&base).await,Err(Error::Cancelled)));
        assert!(old.input(b"stale").await.is_err());
        let mut ws=left.open("block-1",Open::Attach{session_id:id.clone()},90,30).await.unwrap();
        restore(&mut ws).await;
        left.stop(&id).await.unwrap();
        right.stop(other.id().unwrap()).await.unwrap();
        left.logout().await.unwrap();right.logout().await.unwrap();
    }).await.expect("two-server test timed out")
}

#[tokio::test]
#[ignore = "build qterm-server first, then run cargo test -p qterm-client --test live device_login -- --ignored"]
async fn device_login_over_http_still_requires_master_and_logout_revokes_it() {
    let fixture = Fixture::start().await;
    let key = qterm_client::DeviceKey::generate().unwrap();
    let setup = fixture.client();
    assert_eq!(
        setup
            .login_with_enrollment(fixture.password.clone(), Some(&key))
            .await
            .unwrap(),
        Access::Ready
    );
    assert!(!setup.device_trusted(), "no master password yet");
    let recovery = setup.post("/vault/recovery", json!(null)).await.unwrap();
    let _file = setup
        .recovery_file(recovery["id"].as_str().unwrap())
        .await
        .unwrap();
    let master = uuid::Uuid::new_v4().to_string();
    setup
        .post(
            "/vault/initialize",
            json!({"masterPassword":master,"recoveryId":recovery["id"],"savedRecovery":true}),
        )
        .await
        .unwrap();
    setup.logout().await.unwrap();

    let initial = fixture.client();
    assert_eq!(
        initial
            .login_with_enrollment(fixture.password.clone(), Some(&key))
            .await
            .unwrap(),
        Access::Locked
    );
    assert!(initial.device_trusted());
    initial
        .unlock(Zeroizing::new(master.clone()))
        .await
        .unwrap();
    initial.leave().await.unwrap();
    let next = fixture.client();
    assert_eq!(next.login_with_device(&key).await.unwrap(), Access::Locked);
    assert!(matches!(next.get("/workspace").await, Err(Error::Locked)));
    next.unlock(Zeroizing::new(master.clone())).await.unwrap();
    assert!(next.get("/workspace").await.is_ok());
    next.logout().await.unwrap();
    assert!(matches!(
        fixture.client().login_with_device(&key).await,
        Err(Error::Server { status: 401, .. })
    ));

    let changed = fixture.client();
    changed
        .login_with_enrollment(fixture.password.clone(), Some(&key))
        .await
        .unwrap();
    assert!(changed.device_trusted());
    changed
        .unlock(Zeroizing::new(master.clone()))
        .await
        .unwrap();
    changed
        .put(
            "/vault/password",
            json!({"oldPassword":master, "newPassword":uuid::Uuid::new_v4().to_string()}),
        )
        .await
        .unwrap();
    changed.leave().await.unwrap();
    assert!(matches!(
        fixture.client().login_with_device(&key).await,
        Err(Error::Server { status: 401, .. })
    ));
}

#[tokio::test]
#[ignore = "requires a compiled qterm-server and git"]
async fn shared_git_observers_receive_updates_and_release_on_disconnect() {
    timeout(Duration::from_secs(40), async {
        let server = Fixture::start().await;
        let repo = server.tmp.path().join("test-repo");
        std::fs::create_dir(&repo).unwrap();
        assert!(
            std::process::Command::new("git")
                .args(["init", "--quiet"])
                .current_dir(&repo)
                .status()
                .unwrap()
                .success()
        );
        let client = server.login().await;
        let mut catalog = client.catalog_changes().unwrap();
        let mut first = client
            .observe_git(repo.to_str().unwrap(), None)
            .await
            .unwrap();
        let mut second = client
            .observe_git(repo.to_str().unwrap(), None)
            .await
            .unwrap();
        let (a, b) = tokio::join!(first.next_snapshot(), second.next_snapshot());
        assert_eq!(
            serde_json::to_value(a.unwrap()).unwrap(),
            serde_json::to_value(b.unwrap()).unwrap()
        );
        drop(first);
        std::fs::write(repo.join("edit.txt"), "test").unwrap();
        let changed = serde_json::to_value(second.next_snapshot().await.unwrap()).unwrap();
        assert!(
            changed["changes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["path"] == "edit.txt")
        );
        client
            .put(
                "/settings/terminal",
                json!({"historyFreeBashEnabled":false}),
            )
            .await
            .unwrap();
        while catalog.borrow_and_update().settings == 0 {
            catalog.changed().await.unwrap();
        }
        client.disconnect();
        assert!(matches!(
            second.next_snapshot().await,
            Err(Error::Cancelled)
        ));
    })
    .await
    .expect("event stream did not resume");
}
