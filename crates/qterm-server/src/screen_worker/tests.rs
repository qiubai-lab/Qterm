use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::path::PathBuf;

fn create_screen(worker: &ScreenWorker, id: &str) {
    create(worker, id, TerminalSize::new(80, 24).unwrap(), None, None).unwrap();
}

fn worker() -> ScreenWorker {
    ScreenWorker::default()
}

// Run this exact test as a child to exercise the production protocol and supervisor.
#[test]
fn child_process() {
    if std::env::var_os("QTERM_SCREEN_TEST").is_some() {
        super::run().unwrap();
    }
}
fn write(worker: &ScreenWorker, id: &str, data: &[u8]) -> Value {
    worker
        .call(json!({"op":"write","id":id,"data":STANDARD.encode(data)}))
        .unwrap()
}
fn snapshot(worker: &ScreenWorker, id: &str) -> Value {
    worker.call(json!({"op":"snapshot","id":id})).unwrap()
}
fn kill(worker: &ScreenWorker) {
    worker
        .state
        .lock()
        .unwrap()
        .process
        .as_mut()
        .unwrap()
        .kill();
}

#[test]
fn crash_recovers_all_screens_checkpoint_tail_dimensions_cwd_and_partial_sequences() {
    let worker = worker();
    create_screen(&worker, "first");
    create_screen(&worker, "second");
    write(
        &worker,
        "first",
        "history\r\n\x1b[?1049h\x1b[2J\x1b[3;8H\x1b[31m中文 CLI\x1b[0m\x1b]7;file:///work\x07"
            .as_bytes(),
    );
    // Force a periodic checkpoint while an ANSI prefix is incomplete.
    for _ in 0..126 {
        write(&worker, "first", b"");
    }
    write(&worker, "first", b"\x1b[32");
    assert_eq!(
        worker.state.lock().unwrap().screens["first"].restore()["op"],
        "restore"
    );
    worker
        .call(json!({"op":"resize","id":"second","columns":100,"rows":30}))
        .unwrap();
    write(&worker, "second", b"other terminal");
    let first = snapshot(&worker, "first");
    let second = snapshot(&worker, "second");
    kill(&worker);
    assert_eq!(snapshot(&worker, "first"), first);
    assert_eq!(snapshot(&worker, "second"), second);
    write(&worker, "first", b"mGREEN");
    assert!(
        snapshot(&worker, "first")["data"]
            .as_str()
            .unwrap()
            .contains("GREEN")
    );
    let utf8 = "文".as_bytes();
    write(&worker, "second", &utf8[..2]);
    kill(&worker);
    write(&worker, "second", &utf8[2..]);
    assert!(
        snapshot(&worker, "second")["data"]
            .as_str()
            .unwrap()
            .contains("文")
    );
}

#[test]
fn rejected_request_and_repeated_destroy_do_not_poison_other_screens() {
    let worker = worker();
    create_screen(&worker, "live");
    write(&worker, "live", b"keep");
    assert!(
        worker
            .call(json!({"op":"snapshot","id":"missing"}))
            .is_err()
    );
    assert!(worker.call(json!({"op":"invalid","id":"live"})).is_err());
    for _ in 0..2 {
        worker.call(json!({"op":"destroy","id":"missing"})).unwrap();
    }
    assert!(
        snapshot(&worker, "live")["data"]
            .as_str()
            .unwrap()
            .contains("keep")
    );
    create_screen(&worker, "new");
}

#[test]
fn temporary_startup_failure_retains_offline_output_and_delivers_queries_only_once() {
    let mut worker = worker();
    let script = worker.config.worker.clone();
    create_screen(&worker, "first");
    assert_eq!(
        write(&worker, "first", b"old\x1b[6n")["responses"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    kill(&worker);
    worker.config.worker = Some(PathBuf::from("missing-qterm-test-worker.exe"));
    assert!(
        worker
            .call(json!({"op":"write","id":"first","data":STANDARD.encode(b"new\x1b[6n")}))
            .is_err()
    );
    worker.config.worker = script;
    worker.state.lock().unwrap().retry_at = None;
    let result = snapshot(&worker, "first");
    assert!(result["data"].as_str().unwrap().contains("oldnew"));
    assert_eq!(result["responses"].as_array().unwrap().len(), 1);
    kill(&worker);
    assert_eq!(snapshot(&worker, "first")["responses"], json!([]));
    create_screen(&worker, "new");
}

#[test]
fn timeout_covers_a_worker_that_stops_reading_large_requests() {
    let config = Config {
        fault: Some("hang".into()),
        timeout: Duration::from_millis(300),
        ..Default::default()
    };
    let mut process = Process::start(&config).unwrap();
    let start = Instant::now();
    assert!(matches!(
        process.call(&json!({"data":"x".repeat(1024 * 1024)})),
        Err(Failure::Timeout)
    ));
    drop(process);
    assert!(start.elapsed() < Duration::from_secs(3));
}

#[test]
fn an_operation_completed_before_a_crash_is_replayed_exactly_once() {
    let mut worker = worker();
    let dir = tempfile::tempdir().unwrap();
    worker.config.fault = Some(format!("once:{}", dir.path().join("marker").display()));
    create_screen(&worker, "first");
    let result = write(&worker, "first", b"once\x1b[6n");
    assert_eq!(result["responses"].as_array().unwrap().len(), 1);
    assert_eq!(
        snapshot(&worker, "first")["data"]
            .as_str()
            .unwrap()
            .matches("once")
            .count(),
        1
    );
}

#[test]
fn rejected_replay_is_isolated_to_one_screen() {
    let mut worker = worker();
    worker.config.fault = Some("reject".into());
    create_screen(&worker, "bad");
    create_screen(&worker, "good");
    write(&worker, "good", b"retained");
    assert!(
        worker
            .call(json!({"op":"write","id":"bad","data":"eA=="}))
            .is_err()
    );
    worker.state.lock().unwrap().retry_at = None;
    assert!(
        snapshot(&worker, "good")["data"]
            .as_str()
            .unwrap()
            .contains("retained")
    );
    assert_eq!(
        worker
            .call(json!({"op":"snapshot","id":"bad"}))
            .unwrap_err()
            .code,
        "screenStateLost"
    );
    create_screen(&worker, "new");
}

#[test]
fn palette_update_and_partial_query_survive_checkpoint_and_recovery() {
    let worker = worker();
    create_screen(&worker, "theme");
    write(&worker, "theme", b"\x1b[?2031h\x1b]4;1;#123456\x07");
    let mut colors = qterm_terminal::Palette::default().rgb();
    colors[2] = [10, 20, 30];
    colors[17] = [255, 255, 255];
    let update = json!({"op":"palette","id":"theme","palette":colors});
    assert_eq!(
        worker.call(update.clone()).unwrap()["responses"],
        json!(["\x1b[?997;2n"])
    );
    kill(&worker);
    assert_eq!(worker.call(update).unwrap()["responses"], json!([]));
    for _ in 0..124 {
        write(&worker, "theme", b"");
    }
    write(&worker, "theme", b"\x1b]4;1;?;2;");
    assert_eq!(
        worker.state.lock().unwrap().screens["theme"].restore()["op"],
        "restore"
    );
    kill(&worker);
    assert_eq!(
        write(&worker, "theme", b"?\x07\x1b[?996n")["responses"],
        json!([
            "\x1b]4;1;rgb:1212/3434/5656\x07",
            "\x1b]4;2;rgb:0a0a/1414/1e1e\x07",
            "\x1b[?997;2n",
        ])
    );
    kill(&worker);
    assert_eq!(snapshot(&worker, "theme")["responses"], json!([]));
}
