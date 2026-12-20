use super::*;

#[test]
fn split_and_invalid_osc() {
    let mut scanner = Scanner::default();
    let mut reports = vec![];
    for byte in b"\x1b]7501;codex;blocked\x1b\\\x1b]7501;done\x07\x1b]7501;bad;status\x07\x1b]7501;ssh/id;done\x07\x1b]7501;done;idle;blocked\x07" {
        scanner.feed(&[*byte],|r| reports.push(r));
    }
    scanner.feed(b"\x1b]7501;", |_| panic!());
    scanner.feed(&[b'x'; 1024], |_| panic!());
    scanner.feed(b";done\x07", |_| panic!());
    assert_eq!(reports.len(), 2);
    assert_eq!(reports[0].program, "codex");
    assert_eq!(reports[0].status, Status::Blocked);
    assert_eq!(reports[1].status, Status::Done);
}

fn report(status: Status) -> Report {
    Report {
        program: "agent".into(),
        status,
    }
}

#[test]
fn attention_and_age() {
    let mut state = State::default();
    assert_eq!(
        state.update(report(Status::Done), 42).unwrap().current,
        Status::Done
    );
    assert_eq!(state.update(report(Status::Done), 50), None);
    assert_eq!(state.focus(true).unwrap().current, Status::Idle);
    assert_eq!(state.since_ms, 42);
    assert_eq!(state.update(report(Status::Done), 52), None);
    assert_eq!(state.since_ms, 42);
    state.update(report(Status::Blocked), 60);
    state.focus(true);
    assert_eq!(state.status(), Status::Blocked);
}

#[test]
fn navigation() {
    let mut order = Order::default();
    order.publish(["b", "missing", "b"].map(String::from).to_vec());
    let ids = order.resolve(&["a", "b", "c"].map(String::from));
    assert_eq!(ids, ["b", "a", "c"]);
    assert_eq!(Navigation::Prev.target(&ids, Some("b")), Some("c"));
    assert_eq!(Navigation::Next.target(&ids, Some("gone")), Some("b"));
    assert_eq!(Navigation::Select(1).target(&ids, None), Some("b"));
    assert_eq!(Navigation::Select(0).target(&ids, None), None);
    assert_eq!(Navigation::Focus("gone".into()).target(&ids, None), None);
    assert_eq!(Navigation::Prev.target(&[], None), None);
    order.resolve(&["a".into()]);
    assert_eq!(order.resolve(&["a", "b"].map(String::from)), ["a", "b"]);
}

#[test]
fn cross_machine_ancestry_and_native_identity() {
    let mut s = Sessions::default();
    let root = Identity::terminal("local", "remote/x");
    let child = Identity::terminal("remote", "y");
    let grandchild = Identity::terminal("remote", "z");
    let native = Identity::Native("x".into());
    assert_eq!(root, Identity::terminal("remote", "x"));
    for (id, parent, status) in [
        (root.clone(), None, Status::Working),
        (child.clone(), Some(root.clone()), Status::Done),
        (grandchild.clone(), Some(child.clone()), Status::Blocked),
        (native.clone(), None, Status::Idle),
    ] {
        let e = s.entries.entry(id).or_default();
        e.parent = parent;
        e.state.update(report(status), 1);
    }
    s.entries.get_mut(&root).unwrap().placement = Some(("work".into(), "tab".into()));
    assert_eq!(s.aggregate("work", Some("tab")), Status::Blocked);
    let spaces = [
        ("remote".into(), "first".into()),
        ("remote".into(), "work".into()),
    ];
    assert_eq!(s.keep_space(&grandchild, "local", &spaces), Some("work"));
    assert_eq!(s.keep_space(&grandchild, "local", &[]), None);
    s.entries.remove(&grandchild);
    assert_eq!(s.aggregate("work", None), Status::Done);
    s.entries.get_mut(&child).unwrap().state.focus(true);
    assert_eq!(s.aggregate("work", None), Status::Working);
    s.entries.get_mut(&root).unwrap().placement = None;
    s.entries.get_mut(&root).unwrap().parent = Some(child.clone());
    assert!(s.placement(&child).is_none());
    assert_eq!(s.keep_space(&child, "local", &spaces), Some("first"));
    s.disconnect("remote");
    assert_eq!(s.entries.len(), 1);
    assert!(s.entries.contains_key(&native));
}

#[test]
fn failed_and_superseded_operations() {
    let mut s = Sessions::default();
    let id = Identity::terminal("host", "a");
    s.entries.insert(id.clone(), Entry::default());
    assert!(s.peek(&id));
    let change = Change::Keep {
        space: "s".into(),
        tab: "t".into(),
    };
    let token = s.begin(&id, change.clone()).unwrap();
    assert!(s.begin(&id, Change::Pin(true)).is_none());
    s.finish(&id, token, false);
    assert!(s.peek.is_some() && s.placement(&id).is_none());
    let token = s.begin(&id, change).unwrap();
    s.finish(&id, token, true);
    assert!(s.peek.is_none() && s.placement(&id).is_some());
    let old = s.begin(&id, Change::Pin(true)).unwrap();
    s.disconnect("host");
    s.entries.insert(id.clone(), Entry::default());
    let new = s.begin(&id, Change::Pin(true)).unwrap();
    assert!(s.finish(&id, old, true).is_none());
    assert!(!s.entries[&id].state.pinned);
    s.finish(&id, new, false);
    assert!(!s.entries[&id].state.pinned);
    let new = s.begin(&id, Change::Pin(true)).unwrap();
    s.finish(&id, new, true);
    assert!(s.entries[&id].state.pinned);
}

#[test]
fn native_confirmation_takes_priority_and_does_not_change_terminal() {
    let mut sessions = Sessions::default();
    let terminal = Identity::terminal("", "same");
    let native = Identity::Native("same".into());
    for key in [terminal.clone(), native.clone()] {
        let entry = sessions.entries.entry(key).or_default();
        entry.placement = Some(("workspace".into(), "tab".into()));
        entry.state.update(report(Status::Done), 1);
    }
    for (waiting, generating, expected) in [
        (false, true, Status::Working),
        (true, true, Status::Blocked),
        (false, false, Status::Idle),
    ] {
        let state = &mut sessions.entries.get_mut(&native).unwrap().state;
        let change = state
            .update(report(Status::native(waiting, generating)), 2)
            .unwrap();
        assert_eq!(change.current, expected);
        assert_eq!(
            sessions.aggregate("workspace", None),
            expected.max(Status::Done)
        );
        assert_eq!(sessions.entries[&terminal].state.status(), Status::Done);
    }
}
