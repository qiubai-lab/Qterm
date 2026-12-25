use super::*;

fn open(id: u16) -> Request {
    Request::CreateIcReply {
        input_method_id: 1,
        input_context_id: id,
    }
}

fn commit(id: u16, sync: bool) -> Request {
    Request::Commit {
        input_method_id: 1,
        input_context_id: id,
        data: CommitData::Chars {
            commited: vec![0x61],
            syncronous: sync,
        },
    }
}

fn caret() -> Request {
    Request::SetIcValues {
        input_method_id: 1,
        input_context_id: 2,
        ic_attributes: Vec::new(),
    }
}

fn reset_reply(id: u16) -> Request {
    Request::ResetIcReply {
        input_method_id: 1,
        input_context_id: id,
        preedit_string: vec![0x61],
    }
}

#[test]
fn in_flight_commit_is_discarded_until_matching_reset_reply() {
    let mut f = Focus::default();
    assert!(!invalidate_focus());
    assert!(f.receive(&open(2)));
    assert!(f.receive(&commit(2, true)));
    assert!(invalidate_focus());
    assert!(!f.receive(&commit(2, true)));
    assert_eq!(
        acknowledge(&commit(2, true)),
        Some(Request::SyncReply {
            input_method_id: 1,
            input_context_id: 2
        })
    );
    assert_eq!(acknowledge(&commit(2, false)), None);
    let req = f.before(&caret()).unwrap();
    f.sent(&req);
    assert!(!f.receive(&reset_reply(3)));
    assert!(!f.receive(&commit(2, false)));
    assert!(!f.receive(&reset_reply(2)));
    assert!(f.receive(&commit(2, true)));
    assert!(f.before(&caret()).is_none());
    drop(f);
    assert!(!invalidate_focus());
}

#[test]
fn multiple_switches_coalesce_but_already_sent_resets_need_separate_replies() {
    let mut f = Focus::default();
    f.receive(&open(2));
    assert!(invalidate_focus());
    assert!(invalidate_focus());
    let first = f.before(&caret()).unwrap();
    assert!(f.before(&first).is_none());
    f.sent(&first);
    assert!(f.before(&caret()).is_none());
    assert!(invalidate_focus());
    let second = f.before(&caret()).unwrap();
    f.sent(&second);
    assert!(!f.receive(&reset_reply(2)));
    assert!(!f.receive(&commit(2, true)));
    assert!(!f.receive(&reset_reply(2)));
    assert!(f.receive(&commit(2, true)));
}

#[test]
fn replaced_input_context_cannot_receive_old_callbacks() {
    let mut f = Focus::default();
    f.receive(&open(2));
    invalidate_focus();
    let reset = f.before(&caret()).unwrap();
    f.sent(&reset);
    f.receive(&open(3));
    assert!(!f.receive(&commit(2, false)));
    assert!(!f.receive(&reset_reply(2)));
    assert!(f.receive(&commit(3, false)));
}

#[test]
fn early_paint_and_focus_cannot_interrupt_the_xim_handshake() {
    let mut f = Focus::default();
    let create = Request::CreateIc {
        input_method_id: 1,
        ic_attributes: Vec::new(),
    };
    let reset = Request::ResetIc {
        input_method_id: 1,
        input_context_id: 2,
    };
    let focus = Request::SetIcFocus {
        input_method_id: 1,
        input_context_id: 2,
    };
    let sync = Request::SyncReply {
        input_method_id: 1,
        input_context_id: 2,
    };
    assert!(f.can_send(&sync));
    assert!(!f.can_send(&create));
    assert!(!f.can_send(&caret()));
    assert!(!f.can_send(&reset));
    assert!(!f.can_send(&focus));
    assert!(f.receive(&Request::EncodingNegotiationReply {
        input_method_id: 1,
        category: 0,
        index: 0,
    }));
    assert!(f.can_send(&create));
    assert!(!f.can_send(&Request::CreateIc {
        input_method_id: 0,
        ic_attributes: Vec::new()
    }));
    assert!(!f.can_send(&caret()));
    assert!(f.receive(&open(2)));
    assert!(f.can_send(&caret()));
    assert!(f.can_send(&reset));
    assert!(f.can_send(&focus));
    assert!(f.receive(&open(3)));
    assert!(!f.can_send(&caret()));
    assert!(!f.can_send(&reset));
    assert!(f.can_send(&sync));
}

#[test]
fn refocus_releases_each_replaced_ic_exactly_once() {
    let mut f = Focus::default();
    assert!(f.replaced_by(&open(1)).is_none());
    f.receive(&open(1));
    for next in 2..=200 {
        let previous = f.replaced_by(&open(next)).unwrap();
        assert_eq!(
            previous,
            Request::DestroyIc {
                input_method_id: 1,
                input_context_id: next - 1
            }
        );
        assert!(f.can_send(&previous));
        assert!(f.receive(&open(next)));
        assert!(!f.can_send(&previous));
        assert!(f.replaced_by(&open(next)).is_none());
        let ack = Request::DestroyIcReply {
            input_method_id: 1,
            input_context_id: next - 1,
        };
        assert!(f.replaced_by(&ack).is_none());
        assert!(f.receive(&ack));
        assert!(f.receive(&commit(next, true)));
        assert!(!f.receive(&commit(next - 1, true)));
    }
}
