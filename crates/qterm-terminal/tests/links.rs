use qterm_terminal::{LinkSource, Position, Role, Screen, Size};

#[test]
fn explicit_links_prefer_the_real_target_and_survive_remote_restore() {
    let size = Size::new(16, 4);
    let mut server = Screen::new(Role::Server, size);
    let url = "https://example.org/docs?a=1&b=2#topic";
    let bytes = format!("\x1b]8;id=42;{url}\x1b\\打开 https://label.test\x1b]8;;\x1b\\ end");
    for chunk in bytes.as_bytes().chunks(3) {
        server.write(chunk);
    }
    let mut viewer = Screen::new(Role::Viewer, size);
    viewer.restore(
        server.snapshot().unwrap().as_bytes(),
        server.pending(),
        None,
    );
    for f in [server.frame(), viewer.frame()] {
        for i in 0..23 {
            let link = f
                .link_span_at(Position {
                    row: i / 16,
                    col: i % 16,
                })
                .unwrap();
            assert_eq!(link.source, LinkSource::Osc8);
            assert_eq!(link.uri, url);
            assert_eq!(link.cells, 0..23);
        }
        assert!(f.link_at(Position { row: 1, col: 7 }).is_none());
    }
}

#[test]
fn invalid_osc8_never_activates_the_visible_url() {
    let mut screen = Screen::new(Role::Desktop, Size::new(60, 1));
    screen.write(b"\x1b]8;;javascript:alert(1)\x07https://label.test\x1b]8;;\x07");
    assert!(screen.frame().link_at(Position::default()).is_none());
}

#[test]
fn text_links_cover_soft_wrapped_port_and_exclude_punctuation() {
    let mut screen = Screen::new(Role::Desktop, Size::new(36, 4));
    let url = "http://192.168.100.101:3000";
    screen.write(format!("局域网访问 {url}。\r\n(http://[::1]:3000/a_(b)).").as_bytes());
    let f = screen.frame();
    for i in 11..11 + url.len() {
        let link = f
            .link_span_at(Position {
                row: i / 36,
                col: i % 36,
            })
            .unwrap();
        assert_eq!(link.uri, url);
        assert_eq!(link.source, LinkSource::Text);
        assert_eq!(link.cells, 11..11 + url.len());
    }
    assert!(f.link_at(Position { row: 0, col: 10 }).is_none());
    assert!(f.link_at(Position { row: 1, col: 2 }).is_none());
    assert_eq!(
        f.link_at(Position { row: 2, col: 4 }).as_deref(),
        Some("http://[::1]:3000/a_(b)")
    );
    for col in [0, 24, 25] {
        assert!(f.link_at(Position { row: 2, col }).is_none());
    }
}

#[test]
fn hard_breaks_and_osc8_boundaries_stop_text_links() {
    let mut screen = Screen::new(Role::Desktop, Size::new(16, 4));
    screen.write(b"http://localhost\r\n:3000\r\nhttp://a\x1b]8;;https://b\x07LABEL\x1b]8;;\x07");
    let f = screen.frame();
    assert_eq!(
        f.link_at(Position::default()).as_deref(),
        Some("http://localhost")
    );
    assert!(f.link_at(Position { row: 1, col: 0 }).is_none());
    assert_eq!(
        f.link_at(Position { row: 2, col: 7 }).as_deref(),
        Some("http://a")
    );
    assert_eq!(
        f.link_at(Position { row: 2, col: 8 }).as_deref(),
        Some("https://b")
    );
}

#[test]
fn full_width_punctuation_does_not_extend_links_and_clipped_tokens_are_inactive() {
    let mut screen = Screen::new(Role::Desktop, Size::new(30, 2));
    screen
        .write("地址：http://127.0.0.1:3000。\r\nhttps://example.org/really/long/path".as_bytes());
    screen.scroll(1);
    let frame = screen.frame();
    let link = frame.link_span_at(Position { row: 0, col: 6 }).unwrap();
    assert_eq!(link.uri, "http://127.0.0.1:3000");
    assert_eq!(link.cells, 6..27);
    assert!(frame.link_at(Position { row: 0, col: 5 }).is_none());
    assert!(frame.link_at(Position { row: 1, col: 5 }).is_none());
}
