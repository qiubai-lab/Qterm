use super::{Alert, Grid, Session};
use qterm_terminal::{Role, Size};
use std::time::Duration;

async fn feed(session: &Session, bytes: &[u8]) {
    let updates = session.updates();
    session
        .shared
        .grid
        .send(Grid::Data(bytes.to_vec()))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(3), updates.recv())
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn disabled_notifications_cannot_reappear_after_an_off_on_transition() {
    let (session, _driver) = Session::create(Role::Desktop, Size::new(80, 24)).unwrap();
    feed(&session, b"\x07\x1b]9;old").await;
    session.set_notifications(false);
    session.set_notifications(true);
    feed(&session, b"-body\x07\x1b]9;new\x07").await;
    let mut alerts = session.alerts();
    assert!(matches!(alerts.next(), Some(Alert::Attention(s)) if s == "new"));
    assert!(alerts.next().is_none());
    session.set_notifications(false);
    feed(&session, b"\x07\x1b]9;disabled\x07\x1b]777;notify;partial").await;
    session.set_notifications(true);
    feed(&session, b";body\x1b\\\x07").await;
    let mut alerts = session.alerts();
    assert!(matches!(alerts.next(), Some(Alert::Attention(s)) if s.is_empty()));
    assert!(alerts.next().is_none());
}

#[tokio::test]
async fn disabled_notifications_do_not_consume_protocol_or_clipboard_fragments() {
    let (session, _driver) = Session::create(Role::Desktop, Size::new(80, 24)).unwrap();
    feed(&session, b"\x1b]52;c;YW").await;
    session.set_notifications(false);
    feed(&session, b"Jj\x07\x1b]7;file:///tmp").await;
    session.set_notifications(true);
    feed(&session, b"/dir\x07\x1b]9;ok\x07").await;
    assert_eq!(session.status().cwd.as_deref(), Some("/tmp/dir"));
    let mut alerts = session.alerts();
    assert!(matches!(alerts.next(), Some(Alert::Clipboard(s)) if s == "abc"));
    assert!(matches!(alerts.next(), Some(Alert::Attention(s)) if s == "ok"));
    assert!(alerts.next().is_none());
}
