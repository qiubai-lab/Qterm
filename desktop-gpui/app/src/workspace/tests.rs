use super::{SaveQueue, model::*};
use qterm_core::domain::workspace::{LayoutNode as Node, SplitDirection};
use qterm_runtime::Desktop;

#[test]
fn changing_a_background_terminal_preserves_focus_and_split_layout() {
    let mut doc = initial();
    let target = terminal(Some("old".into()), Some("/work".into()));
    let id = key(&target).to_owned();
    apply(&mut doc, Action::Split(target, SplitDirection::Vertical)).unwrap();
    apply(&mut doc, Action::Add).unwrap();
    doc.recent_profile_ids = vec!["old".into(), "new".into()];
    let mut expected = doc.clone();
    let Some(Node::Terminal {
        profile_id,
        restore_directory,
        ..
    }) = find_mut(&mut expected.workspaces[0].layout, &id)
    else {
        panic!("missing terminal")
    };
    *profile_id = Some("new".into());
    *restore_directory = None;
    expected.recent_profile_ids.swap(0, 1);
    apply(
        &mut doc,
        Action::SetTerminalProfile(id.clone(), Some("new".into())),
    )
    .unwrap();
    assert_eq!(doc, expected);
    assert!(apply(&mut doc, Action::SetTerminalProfile("closed".into(), None)).is_err());
    assert_eq!(doc, expected);
    apply(&mut doc, Action::SetTerminalProfile(id.clone(), None)).unwrap();
    assert!(matches!(
        lookup(&doc, &id),
        Some(Node::Terminal {
            profile_id: None,
            ..
        })
    ));
    assert_eq!(doc.recent_profile_ids, expected.recent_profile_ids);
}

#[test]
fn moving_keeps_ids_and_closing_collapses_splits() {
    let mut doc = initial();
    let a = key(block(&doc)).to_string();
    let b = terminal(Some("profile".into()), Some("/tmp".into()));
    apply(&mut doc, Action::Split(b.clone(), SplitDirection::Vertical)).unwrap();
    let id = key(&b).to_string();
    apply(
        &mut doc,
        Action::Move {
            block: id.clone(),
            onto: a.clone(),
            direction: SplitDirection::Horizontal,
            before: true,
        },
    )
    .unwrap();
    assert_eq!(all(&current(&doc).layout)[0], &b);
    apply(&mut doc, Action::Close(id)).unwrap();
    assert_eq!(key(block(&doc)), a);
    let prev = doc.clone();
    assert!(apply(&mut doc, Action::Close(a)).is_err());
    assert_eq!(doc, prev);
}
#[test]
fn tab_bounds_reordering_and_cross_tab_move() {
    let mut doc = initial();
    let first = current(&doc).id.clone();
    for _ in 1..MAX_WORKSPACES {
        apply(&mut doc, Action::Add).unwrap();
    }
    let last = current(&doc).id.clone();
    assert!(apply(&mut doc, Action::Add).is_err());
    apply(&mut doc, Action::Reorder(last.clone(), first.clone())).unwrap();
    assert_eq!(doc.workspaces[0].id, last);
    apply(
        &mut doc,
        Action::Split(terminal(None, None), SplitDirection::Horizontal),
    )
    .unwrap();
    let moved = key(block(&doc)).to_string();
    apply(
        &mut doc,
        Action::MoveToTab {
            block: moved.clone(),
            tab: first.clone(),
        },
    )
    .unwrap();
    assert_eq!(current(&doc).id, first);
    assert_eq!(key(block(&doc)), moved);
    let tabs = close_targets(&doc, &first, CloseSide::Others);
    apply(
        &mut doc,
        Action::CloseTabs {
            anchor: first,
            tabs,
        },
    )
    .unwrap();
    assert_eq!(doc.workspaces.len(), 1);
}

#[tokio::test]
async fn updates_coalesce_into_last_valid_snapshot_and_legacy_nodes_roundtrip() {
    let root = tempfile::tempdir().unwrap();
    let host = Desktop::open(root.path().to_owned(), tokio::runtime::Handle::current()).unwrap();
    let (mut queue, results) = SaveQueue::local(host.clone());
    let mut doc = initial();
    let terminal = key(block(&doc)).to_string();
    apply(
        &mut doc,
        Action::Split(
            Node::Web {
                block_id: "retired".into(),
                profile_id: Some("legacy".into()),
            },
            SplitDirection::Horizontal,
        ),
    )
    .unwrap();
    for n in 0..40 {
        apply(
            &mut doc,
            Action::Directory(terminal.clone(), Some(format!("/test/{n}"))),
        )
        .unwrap();
        queue.enqueue(&doc);
    }
    while queue.pending() {
        let (version, result) = results.recv().await.unwrap();
        queue.complete(version, result);
        assert!(queue.error.is_none());
    }
    assert_eq!(host.workspaces.load().unwrap(), Some(doc.clone()));
    let json = std::fs::read_to_string(root.path().join("device/workspaces.json")).unwrap();
    for forbidden in [
        "sessionId",
        "password",
        "token",
        "accessKey",
        "data:image",
        "https://",
    ] {
        assert!(!json.contains(forbidden));
    }
    assert!(apply(&mut doc, Action::Close(terminal)).is_err());
}

#[tokio::test]
async fn only_latest_completion_can_clear_errors_and_remote_rejections_never_write_locally() {
    let root = tempfile::tempdir().unwrap();
    let host = Desktop::open(root.path().to_owned(), tokio::runtime::Handle::current()).unwrap();
    let client = qterm_client::Client::new("http://localhost:1", false).unwrap();
    let (mut queue, results) = SaveQueue::server(&host, client, 3);
    let doc = initial();
    queue.enqueue(&doc);
    queue.enqueue(&doc);
    let (version, result) = results.recv().await.unwrap();
    assert_eq!(version, 2);
    assert!(result.is_err());
    queue.complete(version, result);
    queue.complete(1, Ok(()));
    queue.complete(3, Ok(()));
    assert!(queue.error.is_some() && queue.pending());
    queue.enqueue(&doc);
    assert!(queue.error.is_none() && queue.pending());
    queue.complete(3, Ok(()));
    queue.complete(3, Err("duplicate".into()));
    assert!(!queue.pending() && queue.error.is_none());
    assert_eq!(host.workspaces.load().unwrap(), None);
}

/// scripts/test-gpui-migration.py builds the historical reader from a pinned git archive.
#[tokio::test]
#[ignore = "run python scripts/test-gpui-migration.py with the baseline commit available"]
async fn legacy_roundtrip() {
    use std::{fs, path::Path, process::Command};
    let legacy = std::env::var_os("QTERM_LEGACY_READER").unwrap();
    let check = |path: &Path, mode: &str| {
        assert!(
            Command::new(&legacy)
                .arg(path)
                .arg(mode)
                .status()
                .unwrap()
                .success()
        );
    };
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("copy");
    check(&root, "create");
    let old = root.join("cache/web/legacy");
    fs::create_dir_all(old.parent().unwrap()).unwrap();
    fs::write(&old, b"not-imported").unwrap();
    let open = |dir: &Path| Desktop::open(dir.to_owned(), tokio::runtime::Handle::current());
    let host = open(&root).unwrap();
    assert!(open(&root).is_err(), "second desktop took an active lease");
    let backup = host.backup(temp.path()).unwrap();
    assert!(!backup.join("cache/web/legacy").exists());
    let mut doc = host.workspaces.load().unwrap().unwrap();
    assert_eq!(all(&current(&doc).layout).len(), 5);
    assert!(matches!(lookup(&doc, "removed"), Some(Node::Web { .. })));
    for action in [
        Action::Rename("one".into(), "修改后".into()),
        Action::Directory("shell".into(), Some("/work/edited".into())),
        Action::Resize("main".into(), 0.65),
    ] {
        assert!(apply(&mut doc, action).unwrap());
    }
    host.workspaces.save(doc.clone()).unwrap();
    drop(host);
    check(&root, "edited");
    check(&backup, "original");
    assert_eq!(
        open(&root).unwrap().workspaces.load().unwrap(),
        Some(doc.clone())
    );
    let restored = open(&backup).unwrap().workspaces.load().unwrap().unwrap();
    assert_eq!(current(&restored).name, "初始");
    assert_eq!(fs::read(&old).unwrap(), b"not-imported");
    let path = root.join("device/workspaces.json");
    let mut raw: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(raw["schemaVersion"], 10);
    raw["schemaVersion"] = 11.into();
    let future = serde_json::to_vec(&raw).unwrap();
    fs::write(&path, &future).unwrap();
    let host = open(&root).unwrap();
    assert!(host.workspaces.load().is_err());
    assert!(host.workspaces.save(doc).is_err());
    assert_eq!(fs::read(&path).unwrap(), future);
}
