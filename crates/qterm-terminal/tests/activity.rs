use qterm_terminal::{ActivityProtocol::*, Effect, Role, Screen, Size};

#[test]
fn program_status_supports_split_reports_and_ignores_titles() {
    let mut screen = Screen::new(Role::Desktop, Size::new(20, 5));
    let other = b"\x1b]0;Working\x07\x1b]21337;state=working\x07";
    screen.write(other);
    assert!(!screen.task_running());
    for state in ["idle", "done", "blocked:kind=permission", "error", "clear"] {
        for byte in b"\x1b]7501;state=working\x1b\\" {
            assert!(screen.write(&[*byte]).is_empty());
        }
        screen.write(b"\x1b]9;4;0\x07\x1b[?1049h\x1b[?1049l");
        assert!(screen.task_running());
        screen.write(format!("\x1b]7501;state={state}\x07").as_bytes());
        assert!(!screen.task_running());
    }
    assert!(screen.frame().text(0).trim().is_empty());
}

#[test]
fn shell_markers_distinguish_typing_execution_and_return_to_prompt() {
    for role in [Role::Desktop, Role::Server, Role::Viewer] {
        let mut screen = Screen::new(role, Size::new(20, 5));
        for end in ["D", "D;0", "D;127;aid=42", "D;-1", "A;aid=42", "B"] {
            screen.write(b"\x1b]133;A\x07\x1b]133;B\x07\x1b]133;");
            assert!(!screen.task_running());
            assert!(screen.write(b"C;aid=42\x1b\\").is_empty());
            screen.write(b"\x1b]133;D;bad\x07\x1b]133;unknown\x07");
            assert!(screen.task_running());
            screen.write(format!("\x1b]133;{end}\x07").as_bytes());
            assert!(!screen.task_running());
        }
        assert!(screen.frame().text(0).trim().is_empty());
    }
}

#[test]
fn progress_is_not_a_notification_and_only_explicit_running_states_spin() {
    let mut screen = Screen::new(Role::Desktop, Size::new(20, 5));
    for start in ["1;0", "1;42", "1;100", "3", "3;", "3;;", "3;0"] {
        for stop in ["0", "0;", "0;0", "2;33", "4;0"] {
            for byte in format!("\x1b]9;4;{start}\x1b\\").bytes() {
                assert!(screen.write(&[byte]).is_empty());
            }
            assert!(screen.task_running(), "{start}");
            assert!(
                screen
                    .write(format!("\x1b]9;4;{stop}\x07").as_bytes())
                    .is_empty()
            );
            assert!(!screen.task_running(), "{stop}");
        }
    }
    for invalid in ["1", "1;", "1;-1", "1;101", "3;xx", "1;42;3", "5;1"] {
        assert!(
            screen
                .write(format!("\x1b]9;4;{invalid}\x07").as_bytes())
                .is_empty()
        );
        assert!(!screen.task_running(), "{invalid}");
    }
    assert_eq!(
        screen.write(b"\x1b]9;ready\x07"),
        [Effect::Attention("ready".into())]
    );
}

#[test]
fn interactive_programs_do_not_leave_an_outer_command_spinning() {
    let mut screen = Screen::new(Role::Desktop, Size::new(20, 5));
    for idle in ["\x1b[?1049h", "\x1b[?2004h", "\x1b]7501;state=idle\x07"] {
        screen.write(b"\x1b]133;C\x07");
        assert!(screen.task_running());
        screen.write(idle.as_bytes());
        assert!(!screen.task_running());
        screen.write(b"\x1b]9;4;3;\x07");
        assert!(screen.task_running());
        screen.write(b"\x1b]9;4;0;\x07");
        assert!(!screen.task_running());
        screen.write(b"\x1b]7501;state=working\x07\x1b[?1049l\x1b[?2004l");
        assert!(screen.task_running());
        screen.write(b"\x1b]133;D;0\x07");
        assert!(!screen.task_running());
    }
    screen.write(b"\x1b]133;C\x07\x1b]9;4;1;10\x07\x1b]7501;state=blocked\x07");
    assert!(!screen.task_running());
}

#[test]
fn each_protocol_can_be_disabled_independently_and_mid_report() {
    for (protocol, prefix, suffix) in [
        (Osc133, "\x1b]133;", "C\x07"),
        (Osc9_4, "\x1b]9;4;", "3\x07"),
        (Osc7501, "\x1b]7501;", "state=working\x07"),
    ] {
        let mut screen = Screen::new(Role::Desktop, Size::new(20, 5));
        let full = format!("{prefix}{suffix}");
        screen.write(full.as_bytes());
        assert!(screen.task_running());
        screen.reset_activity(protocol, false);
        assert!(!screen.task_running());
        screen.write(full.as_bytes());
        assert!(!screen.task_running());
        screen.write(prefix.as_bytes());
        screen.reset_activity(protocol, true);
        screen.write(suffix.as_bytes());
        assert!(!screen.task_running());
        screen.write(full.as_bytes());
        screen.reset_activity(if protocol == Osc133 { Osc7501 } else { Osc133 }, false);
        assert!(screen.task_running());
    }
}

#[test]
fn retained_command_and_progress_replay_without_payloads() {
    let size = Size::new(20, 5);
    for (start, stop) in [("133;C;cmdline=secret", "133;D;0"), ("9;4;1;42", "9;4;0")] {
        let mut server = Screen::new(Role::Server, size);
        server.write(format!("\x1b]{start}\x07").as_bytes());
        let snapshot = server.snapshot().unwrap();
        assert!(!snapshot.contains("secret") && !snapshot.contains("9;4;1;42"));
        let mut replica = Screen::new(Role::Viewer, size);
        replica.restore(snapshot.as_bytes(), server.pending(), None);
        assert!(replica.task_running());
        replica.write(format!("\x1b]{stop}\x07").as_bytes());
        assert!(!replica.task_running());
    }
}

#[test]
fn disabling_clears_activity_and_suppresses_reports_queries_and_replay() {
    let mut screen = Screen::new(Role::Desktop, Size::new(20, 5));
    let working = b"\x1b]7501;state=working\x07";
    screen.write(working);
    assert!(screen.task_running());
    screen.reset_activity(Osc7501, false);
    assert!(!screen.task_running());
    screen.restore(working, &[], None);
    screen.write(b"\x1bc");
    assert!(screen.write(b"\x1b]7501;?\x07").is_empty());
    screen.write(working);
    screen.write(b"\x1b]7501;state=work");
    screen.reset_activity(Osc7501, true);
    screen.write(b"ing\x07");
    assert!(!screen.task_running());
    screen.write(working);
    assert!(screen.task_running());
    screen.write(b"\x1bc");
    assert!(!screen.task_running());
}

#[test]
fn working_children_survive_root_idle_and_snapshot_without_program_text() {
    let size = Size::new(20, 5);
    let mut server = Screen::new(Role::Server, size);
    server.write(b"\x1b]7501;state=working:app=example\x07");
    server.write(b"\x1b]7501;id=a/child:state=working:msg=cHJpdmF0ZQ==\x07");
    server.write(b"\x1b]7501;state=working:id=ab:title=cHJpdmF0ZQ\x07");
    server.write(b"\x1b]7501;state=idle:app=example\x07");
    assert!(server.task_running());
    let snapshot = server.snapshot().unwrap();
    assert!(!snapshot.contains("cHJpdmF0ZQ"));
    assert!(!snapshot.contains("example"));
    let mut replica = Screen::new(Role::Viewer, size);
    replica.restore(snapshot.as_bytes(), server.pending(), None);
    for screen in [&mut server, &mut replica] {
        screen.write(b"\x1b]7501;state=clear:id=a\x07");
        assert!(screen.task_running());
        screen.write(b"\x1b]7501;id=ab:state=done\x07");
        assert!(!screen.task_running());
        screen.write(b"\x1b]7501;id=x:state=working\x07\x1b]7501;state=clear\x07");
        assert!(!screen.task_running());
    }
}

#[test]
fn program_status_queries_and_invalid_reports_do_not_change_activity() {
    for role in [Role::Desktop, Role::Server, Role::Viewer] {
        let mut screen = Screen::new(role, Size::new(20, 5));
        screen.write(b"\x1b]7501;state=working\x07");
        let effects = screen.write(b"\x1b]7501;?\x07");
        if role == Role::Viewer {
            assert!(effects.is_empty());
        } else {
            assert_eq!(effects, [Effect::Reply("\x1b]7501;?\x1b\\".into())]);
        }
        for bad in [
            "state=unknown",
            "app=codex",
            "state=idle:id=",
            "state=idle:id=bad//id",
            "state=idle:id=a/b/c/d/e/f/g/h/i",
            "state=idle:msg=invalid!",
            "state=idle:title=Cg==",
            &format!("state=idle:extra={}", "a".repeat(4096)),
        ] {
            assert!(
                screen
                    .write(format!("\x1b]7501;{bad}\x07").as_bytes())
                    .is_empty()
            );
            assert!(screen.task_running());
        }
    }
}

#[test]
fn reattach_continues_a_partial_status_report() {
    let size = Size::new(20, 5);
    let mut server = Screen::new(Role::Server, size);
    server.write(b"\x1b]7501;state=working\x07\x1b]7501;state=");
    let snapshot = server.snapshot().unwrap();
    for role in [Role::Viewer, Role::Server] {
        let mut replica = Screen::new(role, size);
        replica.restore(snapshot.as_bytes(), server.pending(), None);
        assert!(replica.task_running());
        assert!(replica.write(b"idle\x07").is_empty());
        assert!(!replica.task_running());
    }
}
