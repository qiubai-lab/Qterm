use qterm_runtime::{Desktop, Edit, Phase, Session, Target};
use qterm_terminal::{Frame, Size};
use std::time::Duration;

async fn eventually(session: &Session, condition: impl Fn(&Frame) -> bool) {
    tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            if session.try_frame().as_ref().is_some_and(&condition) {
                break;
            }
            if let Phase::Failed(error) = session.status().phase {
                panic!("{error}")
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("terminal condition timed out");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_shell_honors_initial_directory_and_order_and_releases_session() {
    let dir = tempfile::tempdir().unwrap();
    let host = Desktop::open(dir.path().to_owned(), tokio::runtime::Handle::current()).unwrap();
    let session = host
        .connect(
            Target::Local {
                directory: Some(dir.path().to_owned()),
            },
            Size::new(80, 24),
        )
        .unwrap();
    eventually(&session, |_| session.status().phase == Phase::Ready).await;
    let id = session.status().session_id.unwrap();
    #[cfg(windows)]
    session
        .write("echo %TERM% %COLORTERM% %QTERM% %QTERM_SESSION_ID%\r")
        .unwrap();
    #[cfg(unix)]
    session
        .write("echo \"$TERM $COLORTERM $QTERM $QTERM_SESSION_ID\"\r")
        .unwrap();
    let identity = format!("xterm-256color truecolor 1 {id}");
    eventually(&session, |f| {
        (0..f.size.rows).any(|i| f.text(i).trim_end() == identity)
    })
    .await;
    assert!(session.resize(Size::new(103, 28)));
    eventually(&session, |f| f.size == Size::new(103, 28)).await;
    #[cfg(windows)]
    let input = "set QTERM_A=ordered\r\necho %QTERM_A%-proof>probe.txt\r\ntype probe.txt\r";
    #[cfg(not(windows))]
    let input = "printf 'ordered-%s\\n' proof >probe.txt; cat probe.txt\r";
    for chunk in input.as_bytes().chunks(5) {
        session.write(chunk.to_vec()).unwrap();
    }
    eventually(&session, |f| {
        (0..f.size.rows).any(|i| f.text(i).contains("ordered-proof"))
    })
    .await;
    assert_eq!(
        std::fs::read_to_string(dir.path().join("probe.txt"))
            .unwrap()
            .trim(),
        "ordered-proof"
    );
    session.edit(Edit::Search("ordered-proof".into(), 0));
    eventually(&session, |f| {
        f.selection.as_deref() == Some("ordered-proof")
    })
    .await;
    #[cfg(target_os = "macos")]
    {
        // The default macOS shell must still report changes via Apple's OSC 7 hook.
        let child = dir.path().join("osc7-child");
        std::fs::create_dir(&child).unwrap();
        let expected = child.canonicalize().unwrap();
        session.write("cd osc7-child\r").unwrap();
        eventually(&session, |_| {
            session
                .status()
                .cwd
                .as_deref()
                .and_then(|path| std::fs::canonicalize(path).ok())
                .as_ref()
                == Some(&expected)
        })
        .await;
    }
    session.write(b"exit\r".to_vec()).unwrap();
    eventually(&session, |_| session.status().phase == Phase::Closed).await;
    assert!(host.local.write(&id, b"x".to_vec()).is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stale_generations_cannot_receive_input_or_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let host = Desktop::open(dir.path().to_owned(), tokio::runtime::Handle::current()).unwrap();
    let old = host.connect(Target::local(), Size::new(80, 24)).unwrap();
    old.close();
    let new = host.connect(Target::local(), Size::new(80, 24)).unwrap();
    assert_ne!(old.generation, new.generation);
    eventually(&new, |_| new.status().phase == Phase::Ready).await;
    assert!(old.write("old").is_err());
    assert!(old.status().session_id.is_none());
    assert!(new.write(vec![0; 4 * 1024 * 1024 + 1]).is_err());
    let id = new.status().session_id.unwrap();
    new.close();
    tokio::time::timeout(Duration::from_secs(8), async {
        while host
            .local
            .resize(&id, portable_pty::PtySize::default())
            .is_ok()
        {
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .unwrap();
}
