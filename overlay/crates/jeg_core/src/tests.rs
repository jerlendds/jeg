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
fn shell_restart_preserves_identity_and_resets_the_stream() {
    let mut core = Memory::default();
    let mut run = |parent: Option<&str>, independent| {
        core.call(Request::Run(Run {
            parent: parent.map(String::from),
            outlive_parent: independent,
            cwd: "/tmp/project".into(),
            keep: true,
            labels: [("task".into(), "review".into())].into(),
            ..Default::default()
        }))
        .unwrap()
        .frame()
        .unwrap()
        .info
    };
    let parent = run(None, false);
    let dependent = run(Some(&parent.address), false);
    let independent = run(Some(&parent.address), true);
    let id = parent.address.clone();
    let old = b"old output\x1b]7501;codex;done\x07";
    core.output(&id, old);
    core.call(Request::Restart(id.clone())).unwrap();
    let frame = core
        .call(Request::Read(id.clone(), old.len() as u64))
        .unwrap()
        .frame()
        .unwrap();
    assert_eq!(frame.info.address, id);
    assert_eq!(frame.info.cwd, parent.cwd);
    assert_eq!(frame.info.labels, parent.labels);
    assert!(frame.info.keep && frame.info.agent.is_none());
    assert_eq!(frame.bytes, b"\x1bc");
    assert!(!frame.truncated);
    assert_eq!(frame.next, old.len() as u64 + 2);
    let fresh = core.call(Request::Attach(id)).unwrap().frame().unwrap();
    assert_eq!(fresh.bytes, frame.bytes);
    assert_eq!(core.entries[&dependent.address].status, Status::Killed);
    assert_eq!(core.entries[&independent.address].status, Status::Running);
    assert!(core.call(Request::Restart(dependent.address)).is_err());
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
