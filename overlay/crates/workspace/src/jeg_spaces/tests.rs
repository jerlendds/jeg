use super::*;
use Action::*;

#[derive(Default)]
struct Fake {
    revision: u64,
    offline: bool,
    dirty: bool,
    cwd: Option<String>,
    removed: BTreeMap<String, bool>,
}
impl Host for Fake {
    fn live_cwd(&self, _: &Tab, _: &str) -> Option<String> {
        self.cwd.clone()
    }
    fn valid_dir(&self, path: &str) -> bool {
        path.starts_with('/') && path != "/gone"
    }
    fn home(&self) -> String {
        "/home".into()
    }
    fn dirty(&self, _: &str, _: &Tab) -> bool {
        self.dirty
    }
    fn commit(
        &mut self,
        expected: u64,
        next: &Tree,
        removed: &BTreeMap<String, bool>,
    ) -> Result<()> {
        if self.offline {
            return Err(Error::Unavailable);
        }
        if expected != self.revision {
            return Err(Error::Conflict);
        }
        self.revision = next.revision;
        self.removed = removed.clone();
        Ok(())
    }
}
fn new(workspace: &str, focus: bool) -> Action {
    New {
        workspace: workspace.into(),
        cwd: Some("/project".into()),
        layout: Layout::pane(0, Content::Editor),
        focus,
    }
}
fn linked() -> Layout {
    Layout::Split {
        vertical: true,
        percent: 35,
        first: Box::new(Layout::pane(
            0,
            Content::Mod {
                owner: "tools".into(),
                view: "log".into(),
                props: serde_json::json!({"path":"a:b","nested":[1,true]}),
            },
        )),
        second: Box::new(Layout::pane(
            1,
            Content::Terminal {
                address: "shell-1".into(),
                label: Some("build".into()),
                keep: true,
            },
        )),
    }
}
#[test]
fn round_trip() {
    for machine in ["local", "ssh:dev"] {
        let mut h = Fake::default();
        let mut s = Session::new(machine.into());
        let space = s.apply("a", new("10", true), &mut h).unwrap();
        let first = s.cursor("a").unwrap().tab.clone();
        s.apply("b", Select(first.clone()), &mut h).unwrap();
        h.cwd = Some("/live/directory".into());
        let layout = linked();
        let Layout::Split { ref second, .. } = layout else {
            unreachable!()
        };
        let pane = second.first_id().to_owned();
        let tab = s
            .apply(
                "a",
                NewTab {
                    space: space.clone(),
                    cwd: None,
                    layout,
                    focus: false,
                },
                &mut h,
            )
            .unwrap();
        assert_eq!(s.cursor("a").unwrap().tab, first);
        assert_eq!(s.tree.lookup(&tab).unwrap().1.title(), "directory");
        s.apply("a", Next(Level::Tab), &mut h).unwrap();
        assert_eq!(
            s.cursor("a").unwrap().recent_tabs,
            [tab.clone(), first.clone()]
        );
        s.apply("a", Focus { pane, zoom: true }, &mut h).unwrap();
        s.apply("a", Settle(true), &mut h).unwrap();
        s.apply("a", AdoptLabel(tab.clone()), &mut h).unwrap();
        s.apply("a", Move(tab.clone(), 0), &mut h).unwrap();
        s.apply("a", Rename(space.clone(), Some("Work".into())), &mut h)
            .unwrap();
        assert_eq!(s.tree.spaces[0].tabs[0].title(), "build");
        assert_eq!(s.tree.spaces[0].title(), "Work");
        assert_eq!(s.cursor("b").unwrap().tab, first);
        assert!(s.cursor("a").unwrap().zoom && s.cursor("a").unwrap().settled);
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(Session::restore("other", &json), Err(Error::Invalid));
        let mut restored = Session::restore(machine, &json).unwrap();
        assert_eq!(restored, s);
        restored
            .apply(
                "a",
                Close {
                    id: tab,
                    confirmed: false,
                },
                &mut h,
            )
            .unwrap();
        assert_eq!(h.removed.get("shell-1"), Some(&true));
        assert_eq!(restored.cursor("a").unwrap().tab, first);
        let close = |confirmed| Close {
            id: first.clone(),
            confirmed,
        };
        assert_eq!(
            restored.apply("a", close(false), &mut h),
            Err(Error::Confirm)
        );
        h.dirty = true;
        assert_eq!(restored.apply("a", close(true), &mut h), Err(Error::Dirty));
        h.dirty = false;
        restored.apply("a", close(true), &mut h).unwrap();
        assert!(restored.tree.spaces.is_empty());
    }
}
#[test]
fn shared_authority() {
    let mut h = Fake::default();
    let mut s = Session::new("remote".into());
    let space = s.apply("a", new("1", true), &mut h).unwrap();
    let mut other = s.clone();
    h.offline = true;
    assert_eq!(
        s.apply(
            "a",
            Close {
                id: space.clone(),
                confirmed: true
            },
            &mut h
        ),
        Err(Error::Unavailable)
    );
    assert_eq!(s.refresh(None), Err(Error::Unavailable));
    assert_eq!(s, other);
    h.offline = false;
    other.apply("b", new("2", true), &mut h).unwrap();
    let before = s.clone();
    assert_eq!(
        s.apply("a", Rename(space, Some("lost".into())), &mut h),
        Err(Error::Conflict)
    );
    assert_eq!(s, before);
    s.refresh(Some(other.tree.clone())).unwrap();
    assert_eq!(s.tree, other.tree);
    assert!(s.cursor("b").is_none());
    assert_eq!(s.refresh(Some(before.tree)), Err(Error::Conflict));
}
#[test]
fn inheritance_and_navigation() {
    let mut h = Fake::default();
    let mut s = Session::new("local".into());
    let first = s.apply("a", new("1", false), &mut h).unwrap();
    assert!(s.cursor("a").is_none());
    s.apply("a", Select(first.clone()), &mut h).unwrap();
    h.cwd = Some("/gone".into());
    let tab = |cwd| NewTab {
        space: first.clone(),
        cwd,
        layout: linked(),
        focus: true,
    };
    assert_eq!(
        s.apply("a", tab(Some("/gone".into())), &mut h),
        Err(Error::Invalid)
    );
    let id = s.apply("a", tab(None), &mut h).unwrap();
    assert_eq!(s.tree.lookup(&id).unwrap().1.title(), "home");
    s.apply(
        "a",
        Update {
            tab: id.clone(),
            cwd: "/work/current".into(),
            layout: linked(),
        },
        &mut h,
    )
    .unwrap();
    assert_eq!(s.tree.lookup(&id).unwrap().1.title(), "current");
    let second = s.apply("a", new("2", false), &mut h).unwrap();
    s.apply("a", Move(second.clone(), 0), &mut h).unwrap();
    s.apply("a", Prev(Level::Space), &mut h).unwrap();
    assert_eq!(
        s.cursor("a").unwrap().recent,
        [second.clone(), first.clone()]
    );
    s.apply("a", Next(Level::Space), &mut h).unwrap();
    assert_eq!(s.cursor("a").unwrap().recent, [first, second]);
}

#[test]
fn cursor_memory_and_shared_terminal() {
    let mut h = Fake::default();
    let mut s = Session::new("local".into());
    let space = s.apply("w", new("one", true), &mut h).unwrap();
    let add = |focus| NewTab {
        space: space.clone(),
        cwd: None,
        layout: linked(),
        focus,
    };
    let first = s.apply("w", add(true), &mut h).unwrap();
    let pane = s
        .tree
        .lookup(&first)
        .unwrap()
        .1
        .layout
        .at_slot(1)
        .unwrap()
        .to_owned();
    s.apply(
        "w",
        Focus {
            pane: pane.clone(),
            zoom: true,
        },
        &mut h,
    )
    .unwrap();
    s.apply("w", Settle(true), &mut h).unwrap();
    let second = s.apply("w", add(false), &mut h).unwrap();
    s.apply("w", new("two", true), &mut h).unwrap();
    s.apply("w", Select(space), &mut h).unwrap();
    let cursor = s.cursor("w").unwrap();
    assert_eq!(cursor.tab, first);
    assert_eq!(cursor.pane, pane);
    assert!(cursor.zoom && cursor.settled);
    s.apply("w", Settle(false), &mut h).unwrap();
    s.apply(
        "w",
        Close {
            id: second,
            confirmed: false,
        },
        &mut h,
    )
    .unwrap();
    assert!(!s.cursor("w").unwrap().settled);
    assert!(h.removed.is_empty());
}

#[test]
fn invalid_snapshot_and_failed_park_are_atomic() {
    let mut h = Fake::default();
    let mut s = Session::new("remote".into());
    let space = s.apply("w", new("one", true), &mut h).unwrap();
    let tab = s
        .apply(
            "w",
            NewTab {
                space,
                cwd: None,
                layout: linked(),
                focus: true,
            },
            &mut h,
        )
        .unwrap();
    let before = s.clone();
    let mut corrupt = s.tree.clone();
    corrupt.revision += 1;
    corrupt.spaces[0].tabs[0].id = tab.clone();
    assert_eq!(s.refresh(Some(corrupt)), Err(Error::Invalid));
    h.offline = true;
    assert_eq!(
        s.apply(
            "w",
            Close {
                id: tab,
                confirmed: true
            },
            &mut h
        ),
        Err(Error::Unavailable)
    );
    assert_eq!(s, before);
    assert!(h.removed.is_empty());
}
