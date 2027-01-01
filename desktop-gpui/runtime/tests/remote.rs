#[path = "../../../crates/qterm-client/tests/support/mod.rs"]
mod support;

use qterm_client::Open;
use qterm_runtime::{Phase, Session};
use qterm_terminal::Size;
use std::time::Duration;
use support::Fixture;
use tokio::{
    runtime::Handle,
    time::{sleep, timeout},
};

async fn ready(s: &Session, marker: bool) {
    loop {
        match s.status().phase {
            Phase::Failed(e) => panic!("server viewer: {e}"),
            Phase::Ready
                if !marker
                    || s.try_frame().is_some_and(|f| {
                        let Some(row) =
                            (0..f.size.rows).find(|&i| f.text(i).trim() == "remote-restored")
                        else {
                            return false;
                        };
                        // Check the live stream and the server snapshot after reattachment.
                        if cfg!(unix) {
                            let link = f
                                .link_span_at(qterm_terminal::Position { row, col: 2 })
                                .unwrap();
                            assert_eq!(link.source, qterm_terminal::LinkSource::Osc8);
                            assert_eq!(link.uri, "https://example.org/actual");
                        }
                        true
                    }) =>
            {
                return;
            }
            _ => sleep(Duration::from_millis(20)).await,
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "build qterm-server first"]
async fn viewer_replays_retained_screen_and_waits_for_explicit_termination() {
    timeout(Duration::from_secs(70), async {
        let server = Fixture::start().await;
        let client = server.login().await;
        let connect = |open| {
            Session::remote(
                &Handle::current(),
                client.clone(),
                "same-key".into(),
                open,
                Size::new(97, 24),
            )
            .unwrap()
        };
        let local = || Open::Local {
            cwd: Some(server.tmp.path().display().to_string()),
            osc7: true,
        };
        let s = connect(local());
        ready(&s, false).await;
        let initial = s.status().session_id.unwrap();
        let source = tempfile::tempdir().unwrap();
        let path = source.path().join("private clipboard label.png");
        std::fs::write(&path, b"known file data").unwrap();
        let get_files =
            || qterm_runtime::paste::read(source.path().to_owned(), Some(vec![path.clone()]));
        for cancel in [true, false] {
            use qterm_runtime::paste::{Payload, Target};
            let Payload::Files(files) = get_files().await.unwrap() else {
                panic!()
            };
            let scope = qterm_client::Scope::new();
            if cancel {
                scope.cancel()
            }
            let output = files
                .stage(
                    Target::Server(client.clone(), initial.clone(), client.scope().unwrap()),
                    scope,
                    std::sync::Arc::new(|_, _| {}),
                )
                .await;
            if cancel {
                assert!(output.is_err());
                continue;
            }
            let staged = output.unwrap();
            let dest = std::path::Path::new(staged.text.trim_matches(['\'', '"']));
            assert!(
                dest.canonicalize()
                    .unwrap()
                    .starts_with(server.tmp.path().canonicalize().unwrap())
            );
            assert!(!staged.text.contains("private clipboard label"));
            assert_eq!(std::fs::read(dest).unwrap(), b"known file data");
            staged.accepted();
        }
        assert!(path.is_file());
        // One batch spans two files and several body chunks. Cancel a first
        // attempt during streaming, then paste again into the same session.
        let large = source.path().join("large.bin");
        let len = 256 * 1024;
        std::fs::File::create(&large).unwrap().set_len(len).unwrap();
        let first = std::fs::metadata(&path).unwrap().len();
        let total = first + len;
        for cancel in [true, false] {
            use qterm_runtime::paste::{Payload, Target};
            let Payload::Files(batch) = qterm_runtime::paste::read(
                source.path().to_owned(),
                Some(vec![path.clone(), large.clone()]),
            )
            .await
            .unwrap() else {
                panic!()
            };
            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
            let scope = qterm_client::Scope::new();
            let result = batch
                .stage(
                    Target::Server(client.clone(), initial.clone(), client.scope().unwrap()),
                    scope.clone(),
                    std::sync::Arc::new(move |sent, total| {
                        let _ = tx.send((sent, total));
                        if cancel && sent > 0 {
                            scope.cancel();
                        }
                    }),
                )
                .await;
            let mut sent = Vec::new();
            while let Ok((n, size)) = rx.try_recv() {
                assert_eq!(size, total);
                sent.push(n);
            }
            assert!(sent.starts_with(&[0, first]) && sent.is_sorted());
            if cancel {
                assert!(result.is_err());
            } else {
                result.unwrap().accepted();
                assert!(sent.len() > 3);
                assert_eq!(sent.last(), Some(&total));
            }
        }
        assert!(s.resize(Size::new(123, 31)));
        let cmd = if cfg!(windows) {
            "set SAVED=remote\recho %SAVED%-restored\r"
        } else {
            "printf '\\033]8;;https://example.org/actual\\007remote-%s\\033]8;;\\007\\n' restored\r"
        };
        s.write(cmd).unwrap();
        ready(&s, true).await;
        // Hold an application open while the viewer is detached. Wait for
        // text following the OSC so we know the server processed the report.
        std::fs::write(
            server.tmp.path().join("activity.txt"),
            b"\x1b]7501;state=working:id=ses_a\x07\x1b]7501;state=idle\x07task-active\r\n",
        )
        .unwrap();
        std::fs::write(
            server.tmp.path().join("idle.txt"),
            b"\x1b]7501;state=clear:id=ses_a\x07",
        )
        .unwrap();
        s.write(if cfg!(windows) {
            "type activity.txt & set /p QTERM_WAIT=wait & type idle.txt\r"
        } else {
            "cat activity.txt; read QTERM_WAIT; cat idle.txt\r"
        })
        .unwrap();
        while !s
            .try_frame()
            .is_some_and(|f| (0..f.size.rows).any(|i| f.text(i).trim() == "task-active"))
        {
            sleep(Duration::from_millis(20)).await;
        }
        assert!(s.task_running());
        drop(s);
        let again = connect(Open::Attach {
            session_id: initial.clone(),
        });
        ready(&again, true).await;
        assert_eq!(again.try_frame().unwrap().size, Size::new(123, 31));
        assert!(again.task_running());
        again.write("done\r").unwrap();
        while again.task_running() {
            sleep(Duration::from_millis(20)).await;
        }
        again.terminate().unwrap().await.unwrap().unwrap();
        assert!(client.sessions().await.unwrap().is_empty());
        let new = connect(local());
        ready(&new, false).await;
        assert_ne!(new.status().session_id.as_ref(), Some(&initial));
        new.write("exit\r").unwrap();
        while !new.status().phase.ended() {
            sleep(Duration::from_millis(10)).await
        }
        new.terminate().unwrap().await.unwrap().unwrap();
        assert!(client.sessions().await.unwrap().is_empty());
        for delay in [0, 1, 4, 15, 40] {
            let racing = connect(local());
            sleep(Duration::from_millis(delay)).await;
            racing.terminate().unwrap().await.unwrap().unwrap();
            assert!(client.sessions().await.unwrap().is_empty());
        }
        client.logout().await.unwrap();
    })
    .await
    .expect("remote viewer timeout")
}
