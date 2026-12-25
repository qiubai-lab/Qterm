use super::{Duration, Instant, Notifications, Recent};

#[test]
fn notification_rate_limits_are_global_and_per_generation() {
    let start = Instant::now();
    let at = |s| start + Duration::from_secs(s);
    let mut queue = Notifications::default();
    let (mut a, mut b) = (Recent::default(), Recent::default());
    assert!(queue.allow(&mut a, "hello", at(0)));
    assert!(!queue.allow(&mut b, "other", at(1)));
    assert!(queue.allow(&mut b, "hello", at(2)));
    assert!(!queue.allow(&mut a, "hello", at(4)));
    assert!(queue.allow(&mut a, "hello", at(5)));
    assert!(queue.allow(&mut a, "new", at(7)));
}

use super::{Alert, Destination, Focus, Preferences, attention_message};

fn enabled() -> Notifications {
    Notifications {
        preferences: Preferences {
            enabled: true,
            body: false,
        },
        ..Default::default()
    }
}

fn background() -> Destination {
    Destination {
        current: true,
        locked: false,
        focus: Focus::Background,
    }
}

#[test]
fn an_os_denial_keeps_the_unread_marker_and_does_not_block_subsequent_writes() {
    let mut queue = enabled();
    let mut recent = Recent::default();
    let mut unread = false;
    let mut clipboard = Vec::new();
    let mut attempts = 0;
    queue.route(
        background(),
        &mut recent,
        &mut unread,
        [
            Alert::Clipboard("A".into()),
            Alert::Attention("secret".into()),
            Alert::Clipboard(String::new()),
            Alert::Clipboard("B".into()),
            Alert::Attention("again".into()),
        ]
        .into_iter(),
        |event| match event {
            Alert::Clipboard(s) => clipboard.push(s),
            // Simulate the platform dropping delivery after permission denial.
            Alert::Attention(_) => attempts += 1,
        },
    );
    assert!(unread);
    assert_eq!(attempts, 1);
    assert_eq!(clipboard, ["A", "", "B"]);
}

#[test]
fn locked_parked_and_focused_have_separate_side_effect_rules() {
    let alert = || {
        [
            Alert::Clipboard("copy".into()),
            Alert::Attention("body".into()),
        ]
        .into_iter()
    };
    for (target, marked, expected) in [
        (
            Destination {
                locked: true,
                ..background()
            },
            false,
            vec![],
        ),
        (
            Destination {
                current: false,
                ..background()
            },
            true,
            vec!["attention"],
        ),
        (
            Destination {
                focus: Focus::Terminal,
                ..background()
            },
            false,
            vec!["clipboard"],
        ),
        (
            Destination {
                focus: Focus::Other,
                ..background()
            },
            true,
            vec!["clipboard"],
        ),
    ] {
        let mut unread = false;
        let mut received = Vec::new();
        enabled().route(
            target,
            &mut Recent::default(),
            &mut unread,
            alert(),
            |event| {
                received.push(match event {
                    Alert::Clipboard(_) => "clipboard",
                    Alert::Attention(_) => "attention",
                })
            },
        );
        assert_eq!(unread, marked);
        assert_eq!(received, expected);
    }
}

#[test]
fn private_body_and_unsafe_title_characters_are_never_shown() {
    let mut q = enabled();
    let safe = attention_message("Host\u{202e} · Tab\n", "secret", q.preferences.body);
    assert_eq!(safe.title, "Host · Tab");
    assert_eq!(safe.body, "终端程序需要你关注");
    q.preferences.body = true;
    let open = attention_message("", " hello\u{2066} ", q.preferences.body);
    assert_eq!(open.title, "Qterm");
    assert_eq!(open.body, "hello");
}
