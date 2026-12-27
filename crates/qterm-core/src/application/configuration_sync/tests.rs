use super::*;
use crate::domain::network::ForwardRuleKind;
fn catalog(items: Vec<Item>) -> Manifest {
    Manifest {
        dataset: String::new(),
        items,
    }
}
#[test]
fn profile_only_sync_preserves_target_binding_even_on_first_match() {
    let mut source = profile("a", 22);
    let mut target = profile("b", 22);
    if let Data::Profile { credential, .. } = &mut source.data {
        *credential = Some("source-key".into());
    }
    if let Data::Profile { credential, .. } = &mut target.data {
        *credential = Some("bound".into());
    }
    let options = MergeOptions {
        connections: true,
        ..Default::default()
    };
    let first = plan(
        &catalog(vec![source.clone()]),
        &catalog(vec![target.clone()]),
        &[],
        Direction::Upload,
        options,
        &Selection::default(),
    )
    .unwrap();
    assert!(first.changes.is_empty());
    if let Data::Profile { port, .. } = &mut source.data {
        *port = 2200;
    }
    let change = plan(
        &catalog(vec![source]),
        &catalog(vec![target]),
        &first.links,
        Direction::Upload,
        options,
        &Selection::default(),
    )
    .unwrap();
    assert!(
        matches!(&change.changes[0].item.data,Data::Profile{credential:Some(id),..} if id=="bound")
    );
}
fn profile(id: &str, port: u16) -> Item {
    Item {
        id: id.into(),
        name: "dev".into(),
        data: Data::Profile {
            host: "host.test".into(),
            port,
            username: "me".into(),
            auth: AuthPreference::Password,
            credential: None,
            group: None,
            jumps: vec![],
        },
    }
}
fn compare(local: &[Item], remote: &[Item], links: &[Link], selection: &Selection) -> Plan {
    plan(
        &catalog(local.to_vec()),
        &catalog(remote.to_vec()),
        links,
        Direction::Upload,
        MergeOptions {
            connections: true,
            network: true,
            credentials: true,
        },
        selection,
    )
    .unwrap()
}
#[test]
fn tracks_revisions_in_both_directions_without_propagating_deletions() {
    let selected = Selection::default();
    let a = profile("a", 22);
    let b = profile("b", 22);
    let first = compare(
        std::slice::from_ref(&a),
        std::slice::from_ref(&b),
        &[],
        &selected,
    );
    assert!(first.changes.is_empty());
    let links = first.links;
    assert_eq!(links.len(), 1);
    let changed = compare(
        &[profile("a", 2222)],
        std::slice::from_ref(&b),
        &links,
        &selected,
    );
    assert_eq!(changed.rows[0].action, Action::Update);
    assert_eq!(changed.changes[0].item, profile("b", 2222));
    let kept = compare(
        std::slice::from_ref(&a),
        &[profile("b", 23)],
        &links,
        &selected,
    );
    assert!(kept.changes.is_empty());
    let reverse = plan(
        &catalog(vec![a.clone()]),
        &catalog(vec![profile("b", 23)]),
        &kept.links,
        Direction::Download,
        MergeOptions {
            connections: true,
            ..Default::default()
        },
        &selected,
    )
    .unwrap();
    assert_eq!(reverse.changes[0].item, profile("a", 23));
    assert!(compare(&[], &[b], &links, &selected).changes.is_empty());
    assert_eq!(
        compare(&[a], &[], &links, &selected).rows[0].action,
        Action::Conflict
    );
}
#[test]
fn same_name_and_divergent_changes_require_an_explicit_choice() {
    let mut selected = Selection::default();
    let first = compare(&[profile("a", 22)], &[profile("b", 22)], &[], &selected);
    for links in [&[][..], &first.links[..]] {
        selected.choices.clear();
        let left = [profile("a", 2222)];
        let right = [profile("b", 3333)];
        let conflict = compare(&left, &right, links, &selected);
        assert_eq!(conflict.rows[0].action, Action::Conflict);
        assert!(conflict.changes.is_empty());
        selected.choices.insert(left[0].key(), Choice::Replace);
        let replace = compare(&left, &right, links, &selected);
        assert_eq!(replace.changes[0].item, profile("b", 2222));
        selected.choices.insert(left[0].key(), Choice::Copy);
        let copy = compare(&left, &right, links, &selected);
        let add = copy.changes[0].item.clone();
        assert_ne!(add.id, "b");
        assert_ne!(add.name, "dev");
        assert!(
            compare(&left, &[right[0].clone(), add], &copy.links, &selected)
                .changes
                .is_empty()
        );
    }
}
#[test]
fn network_only_uses_existing_profiles_and_missing_jumps_are_not_silently_removed() {
    let selected = Selection::default();
    let rule = Item {
        id: "r".into(),
        name: "socks".into(),
        data: Data::Network {
            profile: "a".into(),
            rule: ForwardRuleKind::socks5("127.0.0.1", 9999).unwrap(),
        },
    };
    let source = catalog(vec![profile("a", 22), rule]);
    let options = MergeOptions {
        network: true,
        ..Default::default()
    };
    let result = plan(
        &source,
        &catalog(vec![profile("b", 22)]),
        &[],
        Direction::Upload,
        options,
        &selected,
    )
    .unwrap();
    assert_eq!(result.changes.len(), 1);
    assert!(matches!(&result.changes[0].item.data,Data::Network{profile,..} if profile=="b"));
    let missing = plan(
        &source,
        &catalog(vec![]),
        &[],
        Direction::Upload,
        options,
        &selected,
    )
    .unwrap();
    assert_eq!(missing.rows[0].action, Action::Blocked);
    let mut main = profile("main", 22);
    if let Data::Profile { jumps, .. } = &mut main.data {
        jumps.push("a".into());
    }
    let no_credentials = compare(&[main, profile("a", 22)], &[], &[], &selected);
    assert_eq!(no_credentials.rows[1].action, Action::Blocked);
}
