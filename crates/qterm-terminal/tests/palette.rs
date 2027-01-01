use qterm_terminal::{Effect, Role, Screen, Size};

fn replies(screen: &mut Screen, input: &str, chunk: usize) -> Vec<String> {
    input
        .as_bytes()
        .chunks(chunk)
        .flat_map(|bytes| screen.write(bytes))
        .map(|event| match event {
            Effect::Reply(text) => text,
            other => panic!("unexpected event: {other:?}"),
        })
        .collect()
}

fn response(code: &str, color: u32, end: &str) -> String {
    let [_, r, g, b] = color.to_be_bytes();
    format!("\x1b]{code};rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}{end}")
}

#[test]
fn pi_system_theme_gets_the_real_ansi_palette_and_default_colors() {
    let dark = [
        0x15171a, 0xff7770, 0x74e6a5, 0xd4bd79, 0x79aef2, 0xc58ae8, 0x68cbd6, 0xd5d9dd, 0x707780,
        0xff9b96, 0x9bf5bd, 0xead797, 0x9fc5fa, 0xd9a8f3, 0x91e1e8, 0xffffff,
    ];
    for role in [Role::Desktop, Role::Server, Role::Viewer] {
        for end in ["\x07", "\x1b\\"] {
            for chunk in [1, 7, 4096] {
                let mut s = Screen::new(role, Size::new(80, 24));
                // Pi 1.9.0 probes input capabilities first. Its DA1 response
                // must precede, and stay distinct from, the color probe's DA1.
                let mut query = format!(
                    "\x1b[>7u\x1b[?u\x1b]7501;?\x1b\\\x1b[c\x1b[?2031h\x1b]10;?{end}\x1b]11;?{end}"
                );
                let mut expected = vec![
                    "\x1b]7501;?\x1b\\".into(),
                    "\x1b[?6c".into(),
                    response("10", 0xf1f3f5, end),
                    response("11", 0x090a0c, end),
                ];
                for (n, color) in dark.into_iter().enumerate() {
                    query.push_str(&format!("\x1b]4;{n};?{end}"));
                    expected.push(response(&format!("4;{n}"), color, end));
                }
                // Pi ends the probe with DA1. It must arrive after
                // all 18 color replies or Pi finishes with a partial palette.
                query.push_str("\x1b[c");
                expected.push("\x1b[?6c".into());
                if role == Role::Viewer {
                    expected.clear();
                }
                assert_eq!(replies(&mut s, &query, chunk), expected);
                let cursor = replies(&mut s, &format!("\x1b]12;?{end}"), chunk);
                if role == Role::Viewer {
                    assert!(cursor.is_empty());
                } else {
                    assert_eq!(cursor, [response("12", 0x74e6d1, end)]);
                }
                assert!(s.frame().text(0).trim().is_empty());
            }
        }
    }
}

#[test]
fn batched_queries_cover_the_full_cube_and_gray_ramp_in_order() {
    let mut s = Screen::new(Role::Desktop, Size::new(10, 3));
    let mut query = String::from("\x1b]4");
    for n in 0..256 {
        query.push_str(&format!(";{n};?"));
    }
    query.push('\x07');
    let answers = replies(&mut s, &query, 5);
    assert_eq!(answers.len(), 256);
    for (n, answer) in answers.iter().enumerate().skip(16) {
        let step = [0, 95, 135, 175, 215, 255];
        let i = n - 16;
        let color = if n < 232 {
            step[i / 36] << 16 | step[i / 6 % 6] << 8 | step[i % 6]
        } else {
            (8 + (n as u32 - 232) * 10) * 0x010101
        };
        assert_eq!(answer, &response(&format!("4;{n}"), color, "\x07"));
    }
}

#[test]
fn overrides_survive_snapshots_and_parameterless_resets_restore_defaults() {
    let mut s = Screen::new(Role::Server, Size::new(10, 3));
    s.write(b"\x1b]4;1;#010203;234;#040506\x07\x1b]10;#112233;#445566;#778899\x07");
    let query = "\x1b]4;1;?;234;?\x07\x1b]10;?;?;?\x07";
    let expected = replies(&mut s, query, 2);
    assert_eq!(expected.len(), 5);
    let snapshot = s.snapshot().unwrap();
    s.restore(snapshot.as_bytes(), b"", None);
    assert_eq!(replies(&mut s, query, 1), expected);
    s.write(b"\x1b]104\x07\x1b]110\x1b\\\x1b]111\x07\x1b]112\x1b\\");
    let mut fresh = Screen::new(Role::Server, s.size());
    assert_eq!(replies(&mut s, query, 1), replies(&mut fresh, query, 1));
}

#[test]
fn scheme_reports_are_opt_in_and_survive_worker_recovery() {
    let mut s = Screen::new(Role::Server, Size::new(10, 3));
    assert_eq!(
        replies(&mut s, "\x1b[?2031$p\x1b[?996n", 1),
        ["\x1b[?2031;2$y", "\x1b[?997;1n"]
    );
    s.write(b"\x1b[?2031h");
    let snapshot = s.snapshot().unwrap();
    s.restore(snapshot.as_bytes(), b"", None);
    assert_eq!(replies(&mut s, "\x1b[?2031$p", 2), ["\x1b[?2031;1$y"]);
}

#[test]
fn mixed_sets_queries_and_resets_update_cached_frames_in_order() {
    use qterm_terminal::{Color, Palette};
    let mut s = Screen::new(Role::Desktop, Size::new(10, 3));
    let before = s.frame();
    let mixed = "\x1b]4;1;?;1;rgb:12/34/56;1;?;230;#abcdef;230;?\x07";
    assert_eq!(
        replies(&mut s, mixed, 3),
        [
            response("4;1", Palette::DARK.ansi[1], "\x07"),
            response("4;1", 0x123456, "\x07"),
            response("4;230", 0xabcdef, "\x07"),
        ]
    );
    let mut theme = Palette {
        background: 0xf0f0f0,
        ..Palette::DARK
    };
    theme.ansi[1] = 0x812345;
    assert_eq!(s.set_palette(theme), None);
    let colors = s.frame().colors;
    assert_eq!(colors.background, theme.background);
    assert_eq!(colors.resolve(Color::Palette(1), 0), 0x123456);
    assert_eq!(
        before.colors.resolve(Color::Palette(1), 0),
        Palette::DARK.ansi[1]
    );
    s.write(b"\x1b]104;1\x07");
    let reset = s.frame().colors;
    assert_eq!(reset.resolve(Color::Palette(1), 0), theme.ansi[1]);
    assert_eq!(reset.resolve(Color::Palette(230), 0), 0xabcdef);
    assert_eq!(
        replies(&mut s, "\x1b]4;1;?\x07", 1),
        [response("4;1", theme.ansi[1], "\x07")]
    );
    s.write(b"\x1b]11;#010203\x07\x1b[?2031h\x1bc");
    assert_eq!(s.frame().colors.background, theme.background);
    assert_eq!(s.frame().colors.resolve(Color::Palette(230), 0), 0xffffd7);
    assert_eq!(s.set_palette(Palette::DARK), None);
}

#[test]
fn malformed_colors_do_not_change_overrides_or_consume_the_next_query() {
    let mut s = Screen::new(Role::Desktop, Size::new(10, 3));
    s.write(b"\x1b]4;1;#012345\x07\x1b]10;#998877\x07");
    let cached = s.frame().colors;
    for invalid in [
        "4;1;#1234",
        "4;1;rgb:12/99",
        "4;1;#234567;2",
        "4;+1;?",
        "4;256;?",
        "4;-1;?",
        "104;256",
        "10;#abcdef00",
        "110;?",
        "0;title",
    ] {
        assert!(s.write(format!("\x1b]{invalid}\x07").as_bytes()).is_empty());
    }
    let query = "\u{9d}4;1;?\u{9c}\x1b]10;?\x07";
    assert_eq!(
        replies(&mut s, query, 1),
        [
            response("4;1", 0x012345, "\x1b\\"),
            response("10", 0x998877, "\x07"),
        ]
    );
    assert!(std::sync::Arc::ptr_eq(&cached, &s.frame().colors));
}

#[test]
fn only_the_live_reply_owner_notifies_subscribers_on_a_theme_change() {
    use qterm_terminal::Palette;
    let light = Palette {
        background: 0xffffff,
        ..Palette::DARK
    };
    assert_eq!(Palette::from(light.rgb()), light);
    for role in [Role::Desktop, Role::Server, Role::Viewer] {
        let mut s = Screen::new(role, Size::new(10, 3));
        s.write(b"\x1b[?2031h");
        let expected = (role != Role::Viewer).then(|| Effect::Reply("\x1b[?997;2n".into()));
        assert_eq!(s.set_palette(light), expected);
        assert_eq!(s.set_palette(light), None);
        s.write(b"\x1b[?2031l");
        assert_eq!(s.set_palette(Palette::DARK), None);
        s.replay(b"\x1b]4;1;?");
        let end = s.write(b"\x07");
        if role == Role::Server {
            assert_eq!(
                end,
                [Effect::Reply(response(
                    "4;1",
                    Palette::DARK.ansi[1],
                    "\x07"
                ))]
            );
        } else {
            assert!(end.is_empty());
        }
    }
}
