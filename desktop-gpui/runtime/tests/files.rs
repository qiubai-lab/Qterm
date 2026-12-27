#[path = "../../../crates/qterm-client/tests/support/mod.rs"]
mod support;
use qterm_runtime::{
    Desktop, SessionPurpose,
    tools::{
        Endpoint,
        files::{CONFLICT, Mutation},
    },
};
use std::path::Path;
use tokio::runtime::Handle;

async fn exercise(endpoint: &Endpoint, root: &Path) {
    let binary = root.join("binary sample.png");
    let bytes = [0xff, 0xfa, 0, 10, 13];
    std::fs::write(&binary, bytes).unwrap();
    assert_eq!(
        endpoint
            .preview(binary.to_string_lossy().into_owned())
            .await
            .unwrap(),
        bytes
    );
    let parent = root.to_str().unwrap().to_owned();
    endpoint
        .mutate(parent.clone(), Mutation::Create("folder".into(), true))
        .await
        .unwrap();
    endpoint
        .mutate(parent.clone(), Mutation::Create("notes.txt".into(), false))
        .await
        .unwrap();
    assert!(
        endpoint
            .mutate(parent.clone(), Mutation::Create("../invalid".into(), false))
            .await
            .is_err()
    );
    let listing = endpoint.list(parent).await.unwrap();
    let file = listing
        .entries
        .into_iter()
        .find(|e| e.name == "notes.txt")
        .unwrap()
        .path;
    let first = endpoint.read(file.clone()).await.unwrap();
    let second = endpoint
        .write(file.clone(), "行一\r\n行二".into(), first.revision)
        .await
        .unwrap();
    assert_eq!(second.content, "行一\r\n行二");
    std::fs::write(&file, "another writer").unwrap();
    assert_eq!(
        endpoint
            .write(file.clone(), "stale".into(), second.revision)
            .await
            .unwrap_err(),
        CONFLICT
    );
    assert_eq!(
        endpoint.read(file.clone()).await.unwrap().content,
        "another writer"
    );
    endpoint
        .mutate(file.clone(), Mutation::Copy("copy.txt".into()))
        .await
        .unwrap();
    endpoint
        .mutate(file, Mutation::Rename("new.txt".into()))
        .await
        .unwrap();
    let renamed = root.join("new.txt");
    assert_eq!(std::fs::read_to_string(&renamed).unwrap(), "another writer");
    endpoint
        .mutate(renamed.to_string_lossy().into_owned(), Mutation::Delete)
        .await
        .unwrap();
    assert!(!renamed.exists());
    assert!(root.join("copy.txt").exists());

    // A stale selection between two valid entries must not stop the batch.
    let batch = root.join("batch");
    std::fs::create_dir_all(batch.join("folder")).unwrap();
    for name in ["folder/child", "remove.txt", "gone.txt", "keep.txt"] {
        std::fs::write(batch.join(name), name).unwrap();
    }
    let mut listing = endpoint
        .list(batch.to_string_lossy().into_owned())
        .await
        .unwrap();
    listing.entries.retain(|e| e.name != "keep.txt");
    listing.entries.sort_by(|a, b| a.name.cmp(&b.name));
    std::fs::remove_file(batch.join("gone.txt")).unwrap();
    let error = endpoint.delete_entries(listing.entries).await.unwrap_err();
    assert!(error.contains("已删除 2 项，1 项失败"));
    assert!(error.contains("gone.txt"));
    assert!(!batch.join("folder").exists());
    assert!(!batch.join("remove.txt").exists());
    assert!(batch.join("keep.txt").exists());
}

#[tokio::test]
async fn native_files_protect_against_stale_edits_and_mixed_purposes() {
    let dir = tempfile::tempdir().unwrap();
    let host = Desktop::open(dir.path().to_owned(), Handle::current()).unwrap();
    let unrelated = Endpoint::native(host.clone(), SessionPurpose::Git, None);
    assert!(
        unrelated
            .list(dir.path().to_string_lossy().into_owned())
            .await
            .is_err()
    );
    let files = Endpoint::native(host, SessionPurpose::Files, None);
    exercise(&files, dir.path()).await;
}

#[tokio::test]
#[ignore = "build qterm-server first"]
async fn server_files_use_same_contract_and_reject_stale_handles() {
    let fixture = support::Fixture::start().await;
    let c = fixture.login().await;
    let files = Endpoint::server(c.clone(), SessionPurpose::Files, None).unwrap();
    exercise(&files, fixture.tmp.path()).await;
    c.logout().await.unwrap();
    assert!(
        files
            .list(fixture.tmp.path().to_string_lossy().into_owned())
            .await
            .is_err()
    );
}

use qterm_runtime::tools::transfers::{Plan, State};
async fn execute(endpoint: &Endpoint, plan: Plan, cancel: bool) -> State {
    let (ticket, mut observer) = endpoint.clone().transfer(plan, &Handle::current());
    if cancel {
        ticket.cancel()
    }
    tokio::time::timeout(std::time::Duration::from_secs(30), async {
        while observer.changed().await.is_ok() {
            let state = observer.borrow_and_update().clone();
            if !matches!(state, State::Active { .. }) {
                return state;
            }
        }
        panic!("ended without a terminal event")
    })
    .await
    .unwrap()
}
#[tokio::test]
#[ignore = "build qterm-server first"]
async fn streaming_tree_upload_and_download_are_cancellable_and_never_clobber() {
    let fixture = support::Fixture::start().await;
    let client = fixture.login().await;
    let files = Endpoint::server(client.clone(), SessionPurpose::Files, None).unwrap();
    let source = tempfile::tempdir().unwrap();
    let target = tempfile::tempdir().unwrap();
    let project = source.path().join("Project A");
    std::fs::create_dir_all(project.join("empty")).unwrap();
    let name = "中文 & + #.dat";
    let data = (0..(8 * 1024 * 1024 + 3101))
        .map(|i| (i % 251) as u8)
        .collect::<Vec<_>>();
    std::fs::write(project.join(name), &data).unwrap();
    std::fs::write(project.join("empty.bin"), []).unwrap();
    let upload = || Plan::Upload {
        paths: vec![project.clone()],
        folder: target.path().to_string_lossy().into_owned(),
    };
    assert!(matches!(
        execute(&files, upload(), true).await,
        State::Cancelled
    ));
    assert!(std::fs::read_dir(target.path()).unwrap().next().is_none());
    let result = execute(&files, upload(), false).await;
    assert!(matches!(result, State::Complete), "{result:?}");
    let remote = target.path().join("Project A");
    assert!(remote.join("empty").is_dir());
    assert!(remote.join("empty.bin").is_file());
    assert_eq!(std::fs::read(remote.join(name)).unwrap(), data);
    let out = tempfile::tempdir().unwrap();
    let download = || Plan::Download {
        path: remote.join(name).display().to_string(),
        destination: out.path().join("report.dat"),
        directory: false,
        overwrite: false,
    };
    assert!(matches!(
        execute(&files, download(), true).await,
        State::Cancelled
    ));
    assert!(std::fs::read_dir(out.path()).unwrap().next().is_none());
    let result = execute(&files, download(), false).await;
    assert!(matches!(result, State::Complete), "{result:?}");
    assert_eq!(std::fs::read(out.path().join("report.dat")).unwrap(), data);
    std::fs::write(out.path().join("report.dat"), b"keep").unwrap();
    assert!(matches!(
        execute(&files, download(), false).await,
        State::Failed(_)
    ));
    assert_eq!(
        std::fs::read(out.path().join("report.dat")).unwrap(),
        b"keep"
    );
    let replace = Plan::Download {
        path: remote.join(name).display().to_string(),
        destination: out.path().join("report.dat"),
        directory: false,
        overwrite: true,
    };
    assert!(matches!(
        execute(&files, replace, false).await,
        State::Complete
    ));
    assert_eq!(std::fs::read(out.path().join("report.dat")).unwrap(), data);
    let archive = Plan::Download {
        path: remote.display().to_string(),
        destination: out.path().join("files.tar"),
        directory: true,
        overwrite: false,
    };
    assert!(matches!(
        execute(&files, archive, false).await,
        State::Complete
    ));
    assert!(
        std::fs::metadata(out.path().join("files.tar"))
            .unwrap()
            .len()
            > data.len() as u64
    );
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 2);
    client.logout().await.unwrap();
}
