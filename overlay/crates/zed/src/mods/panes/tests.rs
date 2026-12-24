use super::*;
use crate::zed::mods::{
    catalog::{Definition, Manifest, Permission},
    commands::{Caller, CommandError, Request, execute},
    runtime::Sources,
};
use gpui::{TestAppContext, VisualTestContext, px, size};
use serde_json::json;
use std::{path::Path, sync::Arc};
use terminal::{NamedColor, TerminalBuilder, terminal_settings::AlternateScroll};
use workspace::MultiWorkspace;

fn request(command: &str, args: Value) -> Request {
    Request {
        command: command.into(),
        args,
        window_id: None,
        ticket: None,
    }
}

#[test]
fn only_a_color_on_most_of_the_screen_covers_it() {
    let cells = |counts: &[(Option<Color>, usize)]| {
        counts
            .iter()
            .flat_map(|(color, count)| std::iter::repeat_n(*color, *count))
            .collect::<Vec<_>>()
    };
    let (blue, gray) = (Color::Indexed(17), Color::Indexed(240));
    let usual = Color::Named(NamedColor::Background);
    let covers =
        |counts: &[(Option<Color>, usize)], screen| covering(cells(counts).into_iter(), screen);
    assert_eq!(
        covers(&[(Some(blue), 60), (Some(gray), 40)], 100),
        Some(blue)
    );
    assert_eq!(
        covers(&[(Some(gray), 40), (Some(blue), 60)], 100),
        Some(blue)
    );
    assert_eq!(covers(&[(Some(blue), 50), (Some(gray), 50)], 100), None);
    assert_eq!(covers(&[(Some(usual), 60), (Some(blue), 40)], 100), None);
    assert_eq!(covers(&[(None, 60), (Some(blue), 40)], 100), None);
    // Cells the program hasn't written aren't listed.
    assert_eq!(covers(&[(Some(blue), 40)], 100), None);
    assert_eq!(covers(&[], 0), None);
}

#[test]
fn a_header_gets_its_target_beside_authored_props() {
    let pane = EntityId::from(7);
    let props = header_props(&json!({ "compact": true }), pane, Some("9".into()));
    assert_eq!(
        props,
        json!({ "compact": true, "pane": id(pane), "terminal": "9" })
    );
    let props = header_props(&Value::Null, pane, None);
    assert_eq!(props, json!({ "pane": id(pane), "terminal": null }));
}

#[test]
fn programs_run_with_their_exact_arguments() {
    assert!(spawn(Vec::new(), None).is_none());
    let task = spawn(vec!["echo".into(), "$HOME; ls".into()], None).unwrap();
    assert_eq!(task.command.as_deref(), Some("echo"));
    assert_eq!(task.args, ["$HOME; ls"]);
}

/// Whether a mod with these grants gets past the command schema, or why not.
fn check(grants: &[Permission], command: &str, args: Value) -> Result<(), CommandError> {
    let definition = Arc::new(Definition {
        id: "tools".into(),
        manifest: Manifest {
            name: "Tools".into(),
            description: String::new(),
            permissions: grants.to_vec(),
            links: Vec::new(),
            file_handlers: Vec::new(),
            commands: Vec::new(),
            focusable: false,
            place: Default::default(),
            size: 320,
        },
        source: Some(Arc::new(Sources::single(""))),
    });
    crate::zed::mods::commands::check(Caller::Mod(&definition), &request(command, args))
}

#[test]
fn terminal_grants_are_independent() {
    use Permission::{ControlTerminal, ReadTerminal, TerminalCopy, TerminalInput};
    let grants = [ControlTerminal, ReadTerminal, TerminalCopy, TerminalInput];
    for (permission, command, args) in [
        (
            ControlTerminal,
            "terminal.scroll",
            json!({"terminal":"1","lines":-4}),
        ),
        (
            ReadTerminal,
            "terminal.rows",
            json!({"terminal":"1","from":0,"count":129}),
        ),
        (
            ControlTerminal,
            "terminal.right_click",
            json!({"to":"menu"}),
        ),
        (ReadTerminal, "terminal.snapshot", json!({"terminal":"1"})),
        (TerminalCopy, "terminal.copy", json!({"terminal":"1"})),
        (
            TerminalInput,
            "terminal.key",
            json!({"terminal":"1","key":"enter"}),
        ),
    ] {
        for grant in grants {
            let expected = if grant == permission {
                Ok(())
            } else {
                Err(CommandError::denied())
            };
            assert_eq!(check(&[grant], command, args.clone()), expected);
        }
        assert_eq!(
            check(&grants, command, json!({"terminal":false})),
            Err(CommandError::arguments())
        );
    }
}

#[test]
fn pane_commands_check_grants_and_arguments() {
    use Permission::{ControlPanes, FocusControl, OpenTerminal, OpenView};
    let denied = Err(CommandError::denied());
    let invalid = Err(CommandError::arguments());

    for (grant, command, args) in [
        (FocusControl, "pane.go", json!({ "direction": "left" })),
        (FocusControl, "pane.focus", json!({ "terminal": "1" })),
        (ControlPanes, "pane.close", Value::Null),
        (ControlPanes, "pane.zoom", json!({ "pane": "1" })),
        (ControlPanes, "pane.swap", json!({ "target": "2" })),
        (ControlPanes, "pane.rename", json!({ "name": "" })),
        (
            ControlPanes,
            "pane.resize",
            json!({ "direction": "up", "px": 8 }),
        ),
        (
            OpenTerminal,
            "pane.split",
            json!({ "pane": "1", "direction": "right" }),
        ),
        (OpenTerminal, "pane.split", json!({ "argv": ["htop"] })),
        (OpenView, "pane.split", json!({ "mod": "tools" })),
        (OpenView, "pane.split", json!({ "props": { "file": "a" } })),
    ] {
        assert_eq!(
            check(&[grant], command, args.clone()),
            Ok(()),
            "{command} {args}"
        );
        assert_eq!(
            check(&[], command, args.clone()),
            denied,
            "{command} {args}"
        );
    }
    // One kind of split doesn't grant the other.
    assert_eq!(check(&[OpenView], "pane.split", json!({})), denied);
    let copy = json!({ "mod": "tools" });
    assert_eq!(check(&[OpenTerminal], "pane.split", copy), denied);

    let all = [FocusControl, ControlPanes, OpenTerminal, OpenView];
    for (command, args) in [
        ("pane.go", json!({})),
        ("pane.go", json!({ "direction": "forward" })),
        ("pane.focus", json!({ "pane": "1", "terminal": "1" })),
        ("pane.close", json!({ "pane": 1 })),
        ("pane.close", json!({ "pane": "1", "paneId": "2" })),
        ("pane.zoom", json!({ "target": "1" })),
        ("pane.swap", json!({})),
        ("pane.swap", json!({ "direction": "up", "target": "2" })),
        ("pane.rename", json!({ "name": "a".repeat(81) })),
        ("pane.resize", json!({ "direction": "up", "px": 0 })),
        ("pane.split", json!({ "mod": "tools", "argv": ["ls"] })),
        ("pane.split", json!({ "argv": "ls" })),
        ("pane.split", json!({ "argv": [1] })),
        ("pane.split", json!({ "argv": [""] })),
    ] {
        assert_eq!(
            check(&all, command, args.clone()),
            invalid,
            "{command} {args}"
        );
    }
    // Both spellings may agree, and null targets are omitted ones.
    let both = json!({ "pane": "1", "paneId": "1" });
    assert_eq!(check(&all, "pane.close", both), Ok(()));
    let swap = json!({ "pane": null, "target": null, "direction": "up" });
    assert_eq!(check(&all, "pane.swap", swap), Ok(()));
}

fn add_item(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) -> (Entity<Pane>, Entity<TerminalView>) {
    let terminal = cx.new(|cx| {
        TerminalBuilder::new_display_only(
            Default::default(),
            AlternateScroll::On,
            None,
            0,
            cx.background_executor(),
            util::paths::PathStyle::local(),
        )
        .subscribe(cx)
    });
    workspace.update_in(cx, |workspace, window, cx| {
        let project = workspace.project().downgrade();
        let owner = workspace.weak_handle();
        let view = cx.new(|cx| TerminalView::new(terminal, owner, None, project, window, cx));
        workspace.add_item_to_active_pane(Box::new(view.clone()), None, true, window, cx);
        (workspace.active_pane().clone(), view)
    })
}

async fn open_workspace(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let app_state = crate::zed::tests::init_test(cx);
    cx.update(|cx| crate::zed::mods::init(app_state.fs.clone(), cx));
    let project = project::Project::test(app_state.fs.clone(), [], cx).await;
    let (root, cx) = cx.add_window_view(|window, cx| MultiWorkspace::test_new(project, window, cx));
    let workspace = root.read_with(cx, |root, _| root.workspace().clone());
    workspace.update_in(cx, |workspace, window, cx| {
        crate::zed::mods::register(workspace, window, cx)
    });
    cx.simulate_resize(size(px(1200.), px(800.)));
    cx.run_until_parked();

    (workspace, cx)
}

#[gpui::test]
async fn floating_selection_uses_keyboard_focus(cx: &mut TestAppContext) {
    let (workspace, cx) = open_workspace(cx).await;
    let (_, floating) = add_item(&workspace, cx);
    floating.update(cx, |view, cx| {
        view.set_custom_title(Some("drawer".into()), cx)
    });
    let (_, active) = add_item(&workspace, cx);
    let address = id(floating.entity_id());
    let execute_user = |command: &str, args: Value, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            execute(
                Caller::User,
                request(command, args),
                &workspace,
                window,
                cx,
                None,
            )
        })
        .unwrap()
    };
    cx.update(|_, cx| {
        let layout = json!({"title":"Fixture","root":{"type":"row","id":"root","children":[
            {"id":"editor","type":"block","content":{"tab":"active"}},
            {"id":"drawer","type":"block","content":{"terminal":"drawer"},
             "floating":{"width":320,"height":180,"edge":"bottom","peek":12}}
        ]}});
        jeg_layout::apply(Path::new("layouts/float.json"), Some(&layout), cx).unwrap();
        jeg_layout::execute("layout.switch", json!({"name":"float"}), cx).unwrap();
    });
    cx.run_until_parked();
    execute_user("pane.focus", json!({"terminal":address}), cx);
    cx.run_until_parked();
    execute_user(
        "terminal.select",
        json!({"at":{"row":0,"col":0},"to":{"row":0,"col":2}}),
        cx,
    );
    cx.run_until_parked();
    cx.update(|window, cx| {
        for (view, selected) in [(&floating, true), (&active, false)] {
            let terminal = view.read(cx).terminal().clone();
            terminal.update(cx, |t, cx| {
                t.sync(terminal::MouseInputMode::ReportToTerminal, window, cx);
                assert_eq!(t.last_content().selection.is_some(), selected);
            });
        }
    });
    assert_eq!(
        execute_user(
            "terminal.rows",
            json!({"terminal":"local/gone","from":0,"count":1}),
            cx
        ),
        Value::Null
    );
}

#[gpui::test]
async fn terminal_blocks_and_headers_target_the_right_pane(cx: &mut TestAppContext) {
    let (workspace, cx) = open_workspace(cx).await;
    let (left, shell) = add_item(&workspace, cx);
    workspace.update_in(cx, |workspace, window, cx| {
        let right = workspace.split_pane(left.clone(), SplitDirection::Right, window, cx);
        window.focus(&right.focus_handle(cx), cx);
    });
    cx.run_until_parked();
    let (right, other) = add_item(&workspace, cx);
    assert_ne!(left, right);

    let show = |block: Value, cx: &mut VisualTestContext| {
        let layout = json!({ "title": "Fixture", "root": {
            "id": "root", "type": "row", "children": [
                { "id": "side", "type": "block", "content": block, "size": { "px": 200 } },
                { "id": "editor", "type": "block", "content": { "tab": "active", "pane": {
                    "header": { "content": { "mod": "project-health" }, "height": 40 } } } }
            ] } });
        cx.update(|_, cx| {
            jeg_layout::apply(Path::new("layouts/fixture.json"), Some(&layout), cx).unwrap();
            let name = json!({ "name": "fixture" });
            jeg_layout::execute("layout.switch", name, cx).unwrap();
        });
        cx.run_until_parked();
    };
    let run = |command: &str, args: Value, cx: &mut VisualTestContext| {
        let result = cx.update(|window, cx| {
            let request = request(command, args);
            execute(Caller::User, request, &workspace, window, cx, None)
        });
        cx.run_until_parked();
        result
    };
    let panes = |cx: &mut VisualTestContext| {
        workspace.update_in(cx, |workspace, window, cx| {
            workspace::jeg_panes::facts(workspace, window, cx)
        })
    };
    show(json!({ "mod": "project-health" }), cx);

    // Each pane has its own copy of the header, with its own target.
    let panel = workspace.read_with(cx, |workspace, cx| workspace.panel::<ModsPanel>(cx));
    let panel = panel.unwrap();
    let copies = |cx: &mut VisualTestContext| {
        panel.read_with(cx, |panel, cx| {
            let props = |pane: &Entity<Pane>| {
                let view = panel.headers.get(&pane.entity_id())?.view.read(cx);
                assert!(view.error.is_none(), "{:?}", view.error);
                assert!(view.script.is_some() && view.tree.is_some());
                Some((view.props["pane"].clone(), view.props["terminal"].clone()))
            };
            [props(&left), props(&right)]
        })
    };
    let ids = |pane: &Entity<Pane>, view: &Entity<TerminalView>| {
        Some((json!(id(pane.entity_id())), json!(id(view.entity_id()))))
    };
    assert_eq!(copies(cx), [ids(&left, &shell), ids(&right, &other)]);
    let facts = panes(cx);
    assert_eq!(facts[0]["terminal"], id(shell.entity_id()));
    assert_eq!(facts[1]["focused"], true);
    assert_eq!(facts[0]["scroll"]["from_bottom"], 0);
    run("pane.zoom", Value::Null, cx).unwrap();
    assert_eq!(panes(cx)[1]["zoomed"], true);
    run("pane.zoom", Value::Null, cx).unwrap();
    assert_eq!(copies(cx), [ids(&left, &shell), ids(&right, &other)]);

    // A block takes over the right pane's terminal.
    other.update(cx, |view, cx| {
        view.set_custom_title(Some("pinned".into()), cx)
    });
    show(json!({ "terminal": "pinned" }), cx);
    let terminal = json!({ "terminal": id(other.entity_id()) });
    run("pane.focus", terminal, cx).unwrap();
    cx.update(|window, cx| {
        assert!(other.focus_handle(cx).contains_focused(window, cx));
        let rows = terminals(workspace.read(cx), window, cx);
        let focused = rows
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["focused"] == true)
            .unwrap();
        assert_eq!(focused["address"], id(other.entity_id()));
        assert_eq!(focused["block"], true);
        assert_eq!(
            focused["cwd"],
            json!(other.read(cx).terminal().read(cx).working_directory())
        );
    });
    let facts = panes(cx);
    assert_eq!([&facts[0]["focused"], &facts[1]["focused"]], [false, false]);

    // Nothing acts on the pane that the block's terminal came from.
    for (command, args) in [
        ("pane.close", Value::Null),
        ("pane.zoom", Value::Null),
        ("pane.go", json!({ "direction": "right" })),
        ("pane.swap", json!({ "direction": "left" })),
        ("pane.split", json!({ "argv": ["never-started"] })),
    ] {
        assert_eq!(
            run(command, args, cx),
            Err(CommandError::target()),
            "{command}"
        );
    }
    assert_eq!(panes(cx).as_array().unwrap().len(), 2);
    // Unless it is named.
    let pane = json!({ "pane": id(right.entity_id()), "name": "named" });
    run("pane.rename", pane, cx).unwrap();
    assert_eq!(panes(cx)[1]["name"], "named");
    let gone = json!({ "pane": "0" });
    assert_eq!(run("pane.close", gone, cx), Err(CommandError::target()));

    // A terminal that no block shows gets the keyboard in its pane.
    let terminal = json!({ "terminal": id(shell.entity_id()) });
    run("pane.focus", terminal, cx).unwrap();
    assert_eq!(panes(cx)[0]["focused"], true);
    cx.update(|window, cx| {
        let rows = terminals(workspace.read(cx), window, cx);
        assert_eq!(rows[0]["address"], id(shell.entity_id()));
        assert_eq!(rows[0]["focused"], true);
        assert_eq!(rows[0]["block"], false);
        assert_eq!(rows[1]["focused"], false);
    });
}

#[test]
fn launcher_commands_require_terminal_access() {
    use Permission::{OpenTerminal, OpenView};
    for (command, args) in [
        ("programs.check", Value::Null),
        ("pane.split", json!({"launcher":"codex"})),
    ] {
        assert_eq!(
            check(&[OpenView], command, args.clone()),
            Err(CommandError::denied())
        );
        assert_eq!(check(&[OpenTerminal], command, args), Ok(()));
    }
    for args in [
        json!({"launcher":"codex","argv":["echo"]}),
        json!({"launcher":"codex","mod":"tools"}),
    ] {
        assert_eq!(
            check(&[OpenView, OpenTerminal], "pane.split", args),
            Err(CommandError::arguments())
        );
    }
}

#[gpui::test]
async fn split_mod_can_read_its_own_pane(cx: &mut TestAppContext) {
    use crate::zed::mods::{layout::mount, state::LocalKey};
    let (workspace, cx) = open_workspace(cx).await;
    let (left, _shell) = add_item(&workspace, cx);
    // Use the bundled identity so the fixture needs no user grants on disk.
    let id = crate::zed::mods::catalog::BUILTIN_ID;
    let definition = Arc::new(Definition {
        id: id.into(),
        manifest: Manifest {
            name: "Board".into(),
            description: String::new(),
            permissions: vec![Permission::ReadPanes],
            links: Vec::new(),
            file_handlers: Vec::new(),
            commands: Vec::new(),
            focusable: false,
            place: Default::default(),
            size: 320,
        },
        source: Some(Arc::new(Sources::single(
            r#"
            import { View, div } from "gpui-kit";
            import { panes } from "jeg";
            export default class Board extends View {
                render() { return div().child(String(panes().length)); }
            }
        "#,
        ))),
    });
    let view = workspace.update_in(cx, |workspace, window, cx| {
        let view = mount(
            workspace,
            definition,
            Value::Null,
            LocalKey::new(id, &Value::Null).unwrap(),
            Surface::Split,
            window,
            cx,
        )
        .unwrap();
        let pane = workspace.split_pane(left, SplitDirection::Right, window, cx);
        workspace.add_item(pane, Box::new(view.clone()), None, true, true, window, cx);
        view
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        cx.run_until_parked();
        if view.read_with(cx, |view, _| {
            assert!(view.error.is_none(), "{:?}", view.error);
            view.host_snapshots
                .get("panes")
                .is_some_and(|panes| panes[1]["mod"] == id)
        }) {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "split pane snapshot");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    cx.update(|_, cx| Providers::changed(cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        let host = view.host_data(Some(window), cx, |_| true);
        assert_eq!(host["panes"][1]["title"], "Board");
    });
}

#[test]
fn guide_aliases_respect_grants() {
    use Permission::*;
    for (grant, id, args) in [
        (ControlSessions, "space.next", json!({})),
        (ControlSessions, "tab.move", json!({"by":-1})),
        (TerminalInput, "terminal.send_key", json!({"keys":"enter"})),
        (WindowControl, "app.restart", json!({})),
        (AppControl, "app.settings", json!({"section":"updates"})),
        (OpenView, "overlay.close", json!({})),
    ] {
        assert_eq!(
            check(&[], id, args.clone()),
            Err(CommandError::denied()),
            "{id}"
        );
        assert_eq!(check(&[grant], id, args), Ok(()), "{id}");
    }
    for id in ["app.reset", "mod.clone", "terminal.paste_image"] {
        assert_eq!(
            check(&[AppControl, OpenView, TerminalInput], id, json!({})),
            Err(CommandError::denied())
        );
    }
    assert_eq!(
        check(&[TerminalInput], "terminal.paste", json!({})),
        Err(CommandError::arguments())
    );
}

#[gpui::test]
async fn slow_link_handler_resumes_default_navigation(cx: &mut TestAppContext) {
    use crate::zed::mods::{catalog::BUILTIN_ID, links};
    use terminal::MaybeNavigationTarget;

    let (workspace, cx) = open_workspace(cx).await;
    let (_, view) = add_item(&workspace, cx);
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("link.js"),
        "export function handleLink() { while (true) {} }",
    )
    .unwrap();
    let mut sources = Sources::single(include_str!("../project-health/main.js"));
    sources.load_link(dir.path()).unwrap();
    let url = "https://example.org/slow";
    cx.update(|window, cx| {
        let layout = json!({"title":"Links","root":{"type":"row","id":"root","children":[
            {"id":"side","type":"block","content":{"mod":BUILTIN_ID},"size":{"px":200}},
            {"id":"editor","type":"block","content":{"tab":"active"}}
        ]}});
        jeg_layout::apply(Path::new("layouts/links.json"), Some(&layout), cx).unwrap();
        jeg_layout::execute("layout.switch", json!({"name":"links"}), cx).unwrap();
        let registry = cx.global::<Mods>().0.clone();
        registry.update(cx, |registry, _| {
            let mut manifest = crate::zed::mods::catalog::parse_manifest(
                BUILTIN_ID,
                include_str!("../project-health/mod.json"),
            )
            .unwrap();
            manifest.permissions.push(Permission::TerminalLinks);
            manifest.links =
                serde_json::from_value(json!([{"kind":"url","pattern":"slow"}])).unwrap();
            registry.mods.insert(
                BUILTIN_ID.into(),
                Arc::new(Definition {
                    id: BUILTIN_ID.into(),
                    manifest,
                    source: Some(Arc::new(sources)),
                }),
            );
        });
        view.update(cx, |view, cx| {
            assert!(links::open(
                &MaybeNavigationTarget::Url(url.into()),
                url,
                view.terminal(),
                &workspace.downgrade(),
                window,
                cx,
            ));
        });
    });
    assert_eq!(cx.opened_url(), None);
    cx.run_until_parked();
    assert_eq!(cx.opened_url().as_deref(), Some(url));
}
