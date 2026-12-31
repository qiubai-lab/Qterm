use qterm_terminal::{Color, Effect, MouseMode, Position, Role, Screen, SelectionKind, Size};
use serde_json::{Value, json};

#[test]
fn xterm6_streams_produce_same_cells_modes_cursor_and_query_replies() {
    let data: Vec<Value> = serde_json::from_str(include_str!("fixtures/xterm-6.json")).unwrap();
    for case in data {
        for chunk in [1, 7, 4096] {
            let mut screen = Screen::new(Role::Server, Size::new(20, 5));
            let mut replies = Vec::new();
            for bytes in case["input"].as_str().unwrap().as_bytes().chunks(chunk) {
                for e in screen.write(bytes) {
                    if let Effect::Reply(reply) = e {
                        replies.push(reply);
                    }
                }
            }
            if let Some(dims) = case["resize"].as_array() {
                screen.resize(Size::new(
                    dims[0].as_u64().unwrap() as usize,
                    dims[1].as_u64().unwrap() as usize,
                ));
            }
            let f = screen.frame();
            for row in 0..f.size.rows {
                assert_eq!(
                    f.text(row).trim_end(),
                    case["lines"][row].as_str().unwrap().trim_end(),
                    "{} line {row}",
                    case["name"]
                );
            }
            if let Some((p, _)) = f.cursor {
                assert_eq!(json!([p.col, p.row]), case["cursor"], "{}", case["name"]);
            }
            assert_eq!(json!(replies), case["replies"]);
            assert_eq!(case["paste"], f.modes.paste);
            assert_eq!(case["appCursor"], f.modes.app_cursor);
            assert_eq!(case["alternate"], f.modes.alternate);
            assert_eq!(case["mouse"] == "drag", f.modes.mouse == MouseMode::Drag);
            if case["name"] == "colors" {
                assert_eq!(f.row(0)[0].fg, Color::Palette(1));
                assert!(f.row(0)[0].bold);
                assert_eq!(f.row(0)[4].fg, Color::Rgb(0x73e6cf));
            }
            let snapshot = screen.snapshot().unwrap();
            let mut fresh = Screen::new(Role::Viewer, f.size);
            for bytes in snapshot.as_bytes().chunks(chunk) {
                fresh.replay(bytes);
            }
            let restored = fresh.frame();
            assert_eq!(restored.modes, f.modes);
            assert_eq!(restored.cursor, f.cursor, "{} cursor", case["name"]);
            assert_eq!(
                restored.cursor_position, f.cursor_position,
                "{}",
                case["name"]
            );
            assert_eq!(restored.history, f.history, "{} history", case["name"]);
            for row in 0..f.size.rows {
                for col in 0..f.size.columns {
                    assert_eq!(
                        restored.row(row)[col],
                        f.row(row)[col],
                        "{} cell {row}:{col}",
                        case["name"]
                    );
                }
            }
            screen.write(b" next\r\n\x1b[?1049lback");
            fresh.write(b" next\r\n\x1b[?1049lback");
            assert_eq!(
                screen.frame().cells,
                fresh.frame().cells,
                "{} suffix",
                case["name"]
            );
        }
    }
}

#[test]
fn hidden_cursor_tracks_a_tui_insertion_point_only_inside_the_viewport() {
    let mut screen = Screen::new(Role::Desktop, Size::new(20, 3));
    // Draw an inverse space and park the hidden cursor on it, as Kimi Code does.
    screen.write(b"\x1b[?25l\x1b[2;6H\x1b[7m \x1b[0m\x1b[6G");
    let frame = screen.frame();
    assert!(frame.row(1)[5].inverse);
    assert_eq!(frame.cursor, None);
    assert_eq!(frame.cursor_position, Some(Position { row: 1, col: 5 }));

    screen.write("中文".as_bytes());
    assert_eq!(
        screen.frame().cursor_position,
        Some(Position { row: 1, col: 9 })
    );
    screen.write(b"\x1b[2D");
    assert_eq!(
        screen.frame().cursor_position,
        Some(Position { row: 1, col: 7 })
    );
    screen.write(b"\r\n\r\n");
    assert_eq!(
        screen.frame().cursor_position,
        Some(Position { row: 2, col: 0 })
    );
    screen.scroll(1);
    assert_eq!(screen.frame().cursor_position, None);
    assert!(screen.live());
    assert_eq!(screen.frame().cursor, None);
    screen.write(b"\x1b[?25h");
    let frame = screen.frame();
    assert_eq!(frame.cursor.unwrap().0, frame.cursor_position.unwrap());
}

#[test]
fn only_live_desktop_sessions_can_emit_replies_and_clipboard_writes_together() {
    let bytes = b"\x1b[6n\x1b]52;c;SGk=\x07\x1b]52;c;?\x07\x1b]52;p;SGk=\x07\x1b]52;;\x1b\\\x1b]52;c;/w==\x07\x1b]52;c;Zh==\x07";
    let size = Size::new(20, 5);
    let reply = Effect::Reply("\x1b[1;1R".into());
    let clip = || {
        vec![
            Effect::Clipboard("Hi".into()),
            Effect::Clipboard(String::new()),
        ]
    };
    assert_eq!(Screen::new(Role::Server, size).write(bytes), [reply]);
    assert_eq!(Screen::new(Role::Viewer, size).write(bytes), clip());
    let mut screen = Screen::new(Role::Desktop, size);
    assert_eq!(
        screen.write(bytes),
        [vec![Effect::Reply("\x1b[1;1R".into())], clip()].concat()
    );
    screen.replay(b"\x1b]52;c;SG");
    assert!(screen.write(b"k=\x07").is_empty());
    assert!(
        screen
            .write(format!("\x1b]52;c;{}\x07", "A".repeat(1_500_000)).as_bytes())
            .is_empty()
    );
    assert_eq!(
        screen.write(b"\x1b]7;file://host/tmp/a%20b\x1b\\\x1b]9;4;1;2\x07\x1b]777;notify;X;Y\x07"),
        [
            Effect::Cwd("/tmp/a b".into()),
            Effect::Attention("X：Y".into())
        ]
    );
}

#[test]
fn snapshot_keeps_pending_bytes_and_excludes_side_effects() {
    let input = "a\r\n中\u{1b}[?1049h\u{1b}[2J\u{1b}[2;3H\u{1b}[31m彩色\u{1b}[?1002h\u{1b}[?1006h";
    let size = Size::new(22, 5);
    for split in 0..input.len() {
        let (prefix, suffix) = input.as_bytes().split_at(split);
        let mut first = Screen::new(Role::Server, size);
        first.write(prefix);
        let mut second = Screen::new(Role::Server, size);
        second.restore(first.snapshot().unwrap().as_bytes(), first.pending(), None);
        first.write(suffix);
        second.write(suffix);
        assert_eq!(first.snapshot(), second.snapshot(), "split {split}");
        assert_eq!(first.frame().cells, second.frame().cells);
    }
}

#[test]
fn scrolling_selection_search_and_links_use_grid_coordinates() {
    let mut s = Screen::new(Role::Desktop, Size::new(12, 3));
    s.write("中test\r\nrow two\r\nhttps://example.org/\r\nlast".as_bytes());
    assert_eq!(s.search("TEST", 0), (1, 1));
    assert_eq!(s.frame().selection.as_deref(), Some("test"));
    assert!(s.frame().offset > 0);
    assert!(s.live());
    assert!(!s.live());
    assert_eq!(
        s.frame().link_at(Position { row: 1, col: 3 }).as_deref(),
        Some("https://example.org/")
    );
    s.select(Position { row: 2, col: 0 }, SelectionKind::Simple);
    s.extend(Position { row: 2, col: 3 });
    assert_eq!(s.frame().selection.as_deref(), Some("last"));
    s.reset();
    assert_eq!(s.frame().history, 0);
    assert!(s.frame().selection.is_none());
}
