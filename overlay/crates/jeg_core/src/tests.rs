use super::*;

#[test]
fn lifecycle() {
    let mut core = Memory::default();
    let mut run = |parent: Option<&str>, independent| {
        core.call(Request::Run(Run {
            parent: parent.map(String::from),
            outlive_parent: independent,
            keep: true,
            ..Default::default()
        }))
        .unwrap()
        .frame()
        .unwrap()
        .info
        .address
    };
    let root = run(None, false);
    let child = run(Some(&root), false);
    let leaf = run(Some(&child), false);
    let other = run(Some(&root), true);
    core.output(&root, &vec![1; HISTORY + 1]);
    for _ in 0..2 {
        let f = core
            .call(Request::Attach(root.clone()))
            .unwrap()
            .frame()
            .unwrap();
        assert!(f.truncated);
        assert_eq!(f.next, 16385);
        for op in [
            Request::Park(root.clone()),
            Request::Park(root.clone()),
            Request::Keep(root.clone()),
            Request::Keep(root.clone()),
        ] {
            core.call(op).unwrap();
        }
    }
    core.finish(&root, Status::Exited(1));
    core.lost();
    assert_eq!(core.entries[&root].status, Status::Exited(1));
    assert_eq!(core.entries[&child].status, Status::Killed);
    assert_eq!(core.entries[&leaf].status, Status::Killed);
    assert_eq!(core.entries[&other].status, Status::Recovered);
    assert!(core.wait(&other, Duration::ZERO).is_err());
    assert!(core.call(Request::Keep(root)).is_err());
}

#[test]
fn completion_is_shared_without_sharing_focus() {
    let mut core = Memory::default();
    let id = core
        .call(Request::Run(Run::default()))
        .unwrap()
        .frame()
        .unwrap()
        .info
        .address;
    let read = |core: &mut Memory| {
        core.call(Request::Read(id.clone(), u64::MAX))
            .unwrap()
            .frame()
            .unwrap()
            .info
            .agent
            .unwrap()
    };
    core.output(&id, b"\x1b]7501;codex;do");
    core.output(&id, b"ne\x07");
    let done = read(&mut core);
    assert_eq!(done.report.status, agents::Status::Done);
    core.call(Request::Viewed(id.clone(), done.revision))
        .unwrap();
    let Reply::List(list) = core.call(Request::List).unwrap() else {
        panic!()
    };
    let idle = list[0].agent.as_ref().unwrap();
    assert_eq!(idle.report.status, agents::Status::Idle);
    assert_eq!(idle.since_ms, done.since_ms);
    core.output(&id, b"\x1b]7501;codex;done\x07");
    core.call(Request::Viewed(id.clone(), done.revision))
        .unwrap();
    assert_eq!(read(&mut core).report.status, agents::Status::Done);
}
