use super::*;

fn session() -> Arc<SessionEntry> {
    let (session_cancel, _session_cancel_receiver) = oneshot::channel();
    let (control, _controls) = mpsc::channel(1);
    Arc::new(SessionEntry::new(
        route_metadata("example.com", 22),
        SessionPurpose::Terminal,
        None,
        Arc::new(|_| {}),
        session_cancel,
        control,
    ))
}

#[test]
fn cancelled_staging_remains_active_until_the_worker_finishes() {
    let entry = session();
    let (upload_cancel, mut upload_cancel_receiver) = oneshot::channel();
    assert!(entry.try_register_clipboard_upload("task-1".into(), upload_cancel));
    assert!(!entry.try_register_clipboard_upload("another".into(), oneshot::channel().0));

    assert!(entry.cancel_clipboard_upload("task-1"));
    assert!(!entry.try_register_clipboard_upload("another".into(), oneshot::channel().0));
    assert!(upload_cancel_receiver.try_recv().is_ok());
    entry.finish_clipboard_upload("task-1");
    assert!(entry.try_register_clipboard_upload("another".into(), oneshot::channel().0));
}

#[test]
fn notification_can_immediately_start_the_next_paste() {
    let entry = session();
    let session = entry.clone();
    assert!(entry.try_register_clipboard_upload("first".into(), oneshot::channel().0));
    let (ready, next) = std_mpsc::channel();
    entry.publish_clipboard_result(
        "first",
        Some("/tmp/example".into()),
        TerminalStagingEvent::Completed {
            remote_paths: vec!["/tmp/example/image.png".into()],
        },
        Arc::new(move |event| {
            assert!(matches!(event, TerminalStagingEvent::Completed { .. }));
            assert!(session.clipboard_directories().contains("/tmp/example"));
            assert!(session.try_register_clipboard_upload("second".into(), oneshot::channel().0));
            ready.send(()).unwrap();
        }),
    );
    next.try_recv().unwrap();
    assert!(entry.cancel_clipboard_upload("second"));
}
