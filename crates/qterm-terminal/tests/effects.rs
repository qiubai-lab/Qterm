use qterm_terminal::{Effect, Role, Screen, Size, http_link};

fn desktop() -> Screen {
    Screen::new(Role::Desktop, Size::new(20, 5))
}

#[test]
fn notifications_follow_the_desktop_protocol_across_arbitrary_boundaries() {
    let bytes = concat!(
        "\x07\x1b]9;4;1;2\x07\x1b]9; \u{202e}\x07",
        "\x1b]777;notify;;\x07\x1b]777;notify;Title; \x1b\\",
        "\x1b]777;notify; ;body\x07\x1b]9; valid \x07",
        "\u{009d}777;notify;测试\u{202e};正文\u{009c}",
        "\x1bPquoted\x07\x1b\\\x1b_noise\x07\x1b\\",
        "\x1b]9;cancelled\x18\x1b]9;aborted\x1a",
    )
    .as_bytes();
    let expected =
        ["", "Title", "body", "valid", "测试：正文"].map(|s| Effect::Attention(s.into()));
    for split in 0..=bytes.len() {
        let mut screen = desktop();
        let mut events = screen.write(&bytes[..split]);
        events.extend(screen.write(&bytes[split..]));
        assert_eq!(events, expected, "split at byte {split}");
    }
    let mut screen = desktop();
    let events = bytes
        .chunks(1)
        .flat_map(|piece| screen.write(piece))
        .collect::<Vec<_>>();
    assert_eq!(events, expected);
    assert!(
        Screen::new(Role::Server, Size::new(20, 5))
            .write(bytes)
            .is_empty()
    );
}

#[test]
fn bounded_notifications_and_clipboard_recover_after_rejected_input() {
    let mut screen = desktop();
    let text = "🌱".repeat(4095);
    assert_eq!(
        screen.write(format!("\x1b]9;{text}\x07").as_bytes()),
        [Effect::Attention(text.clone())]
    );
    assert!(
        screen
            .write(format!("\x1b]9;{text}x\x07").as_bytes())
            .is_empty()
    );
    let title = "示".repeat(130);
    assert_eq!(
        screen.write(format!("\x1b]777;notify;{title};A\x07").as_bytes()),
        [Effect::Attention(format!("{}：A", "示".repeat(128)))]
    );
    let large = vec![b'x'; 1024 * 1024];
    use base64::{Engine, engine::general_purpose::STANDARD};
    let encoded = STANDARD.encode(&large);
    let mut actual = screen.write(format!("\x1b]52;c;{encoded}\x07").as_bytes());
    assert_eq!(actual.len(), 1);
    assert!(matches!(actual.pop(), Some(Effect::Clipboard(value)) if value.as_bytes() == large));
    let encoded = STANDARD.encode(vec![b'x'; 1024 * 1024 + 1]);
    assert_eq!(
        screen.write(format!("\x1b]52;c;{encoded}\x07\x1b]52;c;YQ==\x07").as_bytes()),
        [Effect::Clipboard("a".into())]
    );
}

#[test]
fn restore_never_repeats_notifications_or_completes_a_stale_osc_action() {
    let mut viewer = Screen::new(Role::Viewer, Size::new(20, 5));
    viewer.restore(b"\x07\x1b]9;stored\x07", b"\x1b]777;notify;old", None);
    assert_eq!(
        viewer.write(b";body\x07\x1b]9;new\x07"),
        [Effect::Attention("new".into())]
    );
}

#[test]
fn external_links_require_an_explicit_unambiguous_http_authority() {
    for url in [
        "HTTPS://example.org",
        "http://example.org/a%20b",
        "https://[::1]:443/path#p",
    ] {
        assert_eq!(http_link(url).as_deref(), Some(url));
    }
    for url in [
        "file:///tmp/a",
        "javascript:alert(0)",
        "http:example.org/a://b",
        " https://example.org",
        "https:///a",
        "https://a\\b",
        "http://a b",
        "https://a/\u{202e}txt",
        "http://a/\r\n",
        "http://",
    ] {
        assert!(http_link(url).is_none(), "{url:?}");
    }
}
