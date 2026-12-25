#[path = "../../../crates/qterm-client/tests/support/mod.rs"]
mod support;
use qterm_protocol::git::RemoteGitActionDto::*;
use qterm_runtime::{Desktop, SessionPurpose, tools::Endpoint};
use std::{path::Path, process::Command, time::Duration};
use tokio::{runtime::Handle, time::timeout};

fn configure(root: &Path) {
    for args in [
        ["user.name", "Qterm Test"],
        ["user.email", "test@example.invalid"],
        ["commit.gpgSign", "false"],
        ["core.autocrlf", "false"],
    ] {
        assert!(
            Command::new("git")
                .arg("config")
                .arg("--local")
                .args(args)
                .current_dir(root)
                .status()
                .unwrap()
                .success()
        );
    }
}

async fn exercise(endpoint: Endpoint, root: &Path) {
    let path = root.display().to_string();
    let initial = endpoint.git(Initialize { path }).await.unwrap();
    let repo = initial.repository_path;
    configure(root);
    let stop = qterm_client::Scope::new();
    let (tx, mut events) = tokio::sync::watch::channel(None);
    let observe = tokio::spawn(endpoint.clone().observe(repo.clone(), stop.clone(), tx));
    let filename = "中文 notes.txt";
    std::fs::write(root.join(filename), "one\ntwo\n").unwrap();
    let staged = endpoint
        .git(Stage {
            repository: repo.clone(),
            paths: vec![filename.into()],
        })
        .await
        .unwrap();
    assert!(staged.changes[0].staged);
    let commit = endpoint
        .git(Commit {
            repository: repo.clone(),
            message: "test: first commit".into(),
        })
        .await
        .unwrap();
    assert!(commit.changes.is_empty());
    let oid = commit.commits[0].oid.clone();
    let rows = endpoint
        .commit_files(repo.clone(), oid.clone())
        .await
        .unwrap();
    assert_eq!(rows[0].path, filename);
    let history = endpoint
        .commit_diff(repo.clone(), oid, filename.into())
        .await
        .unwrap();
    assert_eq!(history.added, 2);
    let branch = endpoint
        .git(CreateBranch {
            repository: repo.clone(),
            name: "test-branch".into(),
        })
        .await
        .unwrap();
    assert!(branch.branches.iter().any(|b| b.name == "test-branch"));
    std::fs::write(root.join(filename), "one\nthree\n").unwrap();
    let diff = endpoint
        .change_diff(repo.clone(), filename.into(), false)
        .await
        .unwrap();
    assert_eq!((diff.added, diff.removed), (1, 1));
    assert!(
        endpoint
            .git(Stage {
                repository: repo.clone(),
                paths: vec!["../outside".into()]
            })
            .await
            .is_err()
    );
    timeout(Duration::from_secs(35), async {
        loop {
            events.changed().await.unwrap();
            let value = events.borrow_and_update().clone().unwrap().unwrap();
            if value
                .changes
                .iter()
                .any(|c| c.path == filename && !c.staged)
            {
                return;
            }
        }
    })
    .await
    .expect("no Git invalidation");
    stop.cancel();
    timeout(Duration::from_secs(5), observe)
        .await
        .unwrap()
        .unwrap();
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn native_git_can_stage_diff_commit_and_observe() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    let host = Desktop::open(tmp.path().to_owned(), Handle::current()).unwrap();
    exercise(
        Endpoint::native(host, SessionPurpose::Git, None),
        root.path(),
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "build qterm-server first"]
async fn api_git_uses_existing_actions_and_versioned_notifications() {
    let server = support::Fixture::start().await;
    let client = server.login().await;
    let root = tempfile::tempdir_in(server.tmp.path()).unwrap();
    exercise(
        Endpoint::server(client.clone(), SessionPurpose::Git, None).unwrap(),
        root.path(),
    )
    .await;
    client.logout().await.unwrap();
}
