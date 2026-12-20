use super::*;
use anyhow::Result;
use gpui::UpdateGlobal as _;
use serde_json::json;
use std::fs;

const EXAMPLE: &str = r#"{
  "title":"Fixture",
  "root":{"id":"root","type":"row","dividers":true,"children":[
    {"id":"editor","type":"block","content":{"tab":"active"}},
    {"id":"stack","type":"stack","header":"tabs","active":"present","children":[
      {"id":"present","type":"block","content":{"slot":"placeholder"},"size":{"px":250},"min":100,"max":500},
      {"id":"missing","type":"block","optional":true,"hidden":true,"content":{"mod":"absent"}}
    ]}
  ]}
}"#;

fn fixture() -> Layout {
    serde_json::from_str(EXAMPLE).unwrap()
}

#[test]
fn shipped_chrome_layouts_are_valid() -> Result<()> {
    for source in [
        include_str!("jeg-main.json"),
        include_str!("jeg-terminal.json"),
    ] {
        serde_json::from_str::<Layout>(source)?.validate()?;
    }
    Ok(())
}

#[test]
fn validates_tree_and_slot_selectors() -> Result<()> {
    fixture().validate()?;
    let edits: [fn(&mut Value); 4] = [
        |layout: &mut Value| layout["root"]["children"][1]["id"] = json!("editor"),
        |layout: &mut Value| {
            layout["root"]["children"][0]["content"] = json!({"slot":"placeholder"})
        },
        |layout: &mut Value| layout["root"]["children"][1]["active"] = json!("unknown"),
        |layout: &mut Value| layout["root"]["size"] = json!({"px":1,"weight":1}),
    ];
    for alter in edits {
        let mut json: Value = serde_json::from_str(EXAMPLE)?;
        alter(&mut json);
        assert!(serde_json::from_value::<Layout>(json)?.validate().is_err());
    }
    assert!(serde_json::from_value::<Content>(json!({"tab":"active","mod":"other"})).is_err());
    Ok(())
}

#[gpui::test]
fn clicks_keep_unrelated_fields_but_yield_to_authored_changes(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        init(None, cx);
        let path = Path::new("layouts/fixture.json");
        let mut source: Value = serde_json::from_str(EXAMPLE).unwrap();
        apply(path, Some(&source), cx).unwrap();
        execute("layout.switch", json!({"name":"fixture"}), cx).unwrap();
        execute("layout.resize", json!({"id":"present","px":600}), cx).unwrap();
        execute("layout.show", json!({"id":"missing"}), cx).unwrap();
        execute(
            "layout.select",
            json!({"stack":"stack","child":"missing"}),
            cx,
        )
        .unwrap();

        let active = Layouts::active(cx).unwrap();
        assert_eq!(
            active
                .size(active.layout().root.find("present").unwrap())
                .px,
            Some(500.)
        );
        assert!(!active.hidden(active.layout().root.find("missing").unwrap()));
        assert_eq!(
            active.selected(active.layout().root.find("stack").unwrap()),
            Some("missing")
        );

        source["root"]["children"][1]["children"][0]["size"]["px"] = json!(325);
        apply(path, Some(&source), cx).unwrap();
        let active = Layouts::active(cx).unwrap();
        assert_eq!(
            active
                .size(active.layout().root.find("present").unwrap())
                .px,
            Some(325.)
        );
        assert_eq!(
            active.selected(active.layout().root.find("stack").unwrap()),
            Some("missing")
        );

        source["root"]["children"][1]["children"][0]["size"]["px"] = json!(250);
        apply(path, Some(&source), cx).unwrap();
        let active = Layouts::active(cx).unwrap();
        assert_eq!(
            active
                .size(active.layout().root.find("present").unwrap())
                .px,
            Some(250.)
        );
        execute("layout.switch", json!({"name":"native"}), cx).unwrap();
        assert!(Layouts::active(cx).is_none());
    });
}

#[gpui::test]
fn stock_rescue_clone_and_reset_preserve_files_and_restart_state(cx: &mut gpui::TestAppContext) {
    crate::tests::init_test(cx);
    let choices = r#"{ "layout_options": { "stock": { "compact": true } } }"#;
    let compact = |name: &str, cx: &App| {
        let layouts = cx.global::<Layouts>();
        layouts.preferences(name).get("compact").cloned()
    };
    let root = tempfile::tempdir().unwrap();
    let layouts = root.path().join("layouts");
    let path = Path::new("layouts/stock.json");
    let read_stock =
        || serde_json::from_slice::<Value>(&fs::read(layouts.join("stock.json")).unwrap()).unwrap();
    cx.update(|cx| {
        <dyn ::fs::Fs>::set_global(::fs::FakeFs::new(cx.background_executor().clone()), cx);
        settings::SettingsStore::update_global(cx, |store, cx| {
            store.set_user_settings(choices, cx).result().unwrap()
        });
        init(Some(layouts.clone()), cx);
        apply(path, Some(&read_stock()), cx).unwrap();
        execute("layout.switch", json!({"name":"stock"}), cx).unwrap();
        execute("layout.resize", json!({"id":"right","px":410}), cx).unwrap();
        execute("layout.clone", json!({"name":"stock","as":"personal"}), cx).unwrap();
        assert_eq!(Layouts::active(cx).unwrap().name, "personal");
        assert_eq!(compact("personal", cx), Some(json!(true)));
        execute("layout.switch", json!({"name":"stock"}), cx).unwrap();
        let mut edited = read_stock();
        edited["title"] = json!("My local edits");
        fs::write(
            layouts.join("stock.json"),
            serde_json::to_vec(&edited).unwrap(),
        )
        .unwrap();

        init(Some(layouts.clone()), cx);
        let rescue = layouts.join("stock-edited.json");
        assert!(rescue.exists());
        let rescued: Value = serde_json::from_slice(&fs::read(rescue).unwrap()).unwrap();
        assert_eq!(rescued["title"], "My local edits");
        apply(Path::new("layouts/stock-edited.json"), Some(&rescued), cx).unwrap();
        let active = Layouts::active(cx).unwrap();
        assert_eq!(active.name, "stock-edited");
        assert_eq!(compact("stock-edited", cx), Some(json!(true)));
        assert_eq!(
            active.size(active.layout().root.find("right").unwrap()).px,
            Some(410.)
        );
        assert!(layouts.join("personal.json").exists());

        apply(path, Some(&read_stock()), cx).unwrap();
        execute("layout.reset", json!({"name":"stock"}), cx).unwrap();
        assert!(fs::read_dir(&layouts).unwrap().flatten().any(|file| {
            file.file_name()
                .to_string_lossy()
                .starts_with("stock.json.old-")
        }));
    });
}

#[gpui::test]
async fn a_short_dock_panel_still_fills_and_paints_its_block(cx: &mut gpui::TestAppContext) {
    use crate::dock::{DockPosition, test::TestPanel};
    use gpui::{AppContext as _, px};

    crate::tests::init_test(cx);
    let project = project::Project::test(::fs::FakeFs::new(cx.executor()), [], cx).await;
    cx.update(|cx| {
        init(None, cx);
        let layout = json!({ "title": "Fixture", "root": {
            "id": "root", "type": "row", "children": [
                { "id": "editor", "type": "block", "content": { "tab": "active" } },
                { "id": "right", "type": "block", "content": { "dock": "right" },
                  "size": { "px": 317 } }
            ]
        } });
        apply(Path::new("layouts/fixture.json"), Some(&layout), cx).unwrap();
        execute("layout.switch", json!({ "name": "fixture" }), cx).unwrap();
    });
    let (workspace, cx) = cx.add_window_view(|window, cx| Workspace::test_new(project, window, cx));
    workspace.update_in(cx, |workspace, window, cx| {
        let panel = cx.new(|cx| TestPanel::new(DockPosition::Right, 100, cx));
        workspace.add_panel(panel, window, cx);
        workspace.toggle_dock(DockPosition::Right, window, cx);
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        use theme::ActiveTheme as _;
        let background: gpui::Background = cx.theme().colors().panel_background.into();
        let scale = window.scale_factor();
        let (width, window_height) = (317. * scale, window.viewport_size().height);
        let painted = window.painted_quads().into_iter().any(|quad| {
            quad.background == background
                && (quad.bounds.size.width.as_f32() - width).abs() < 1.
                && quad.bounds.size.height.as_f32() > f32::from(window_height - px(120.)) * scale
        });
        assert!(painted, "the panel's background doesn't reach the bottom");
    });
}

#[gpui::test]
fn floating_blocks_and_saved_windows_follow_the_layout(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        init(None, cx);
        let mut source: Value = serde_json::from_str(EXAMPLE).unwrap();
        let float = json!({"width":320,"height":180,"edge":"bottom","peek":12});
        source["root"]["children"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "id":"drawer","type":"block","content":{"terminal":"active"},"floating":float
            }));
        for path in ["layouts/first.json", "layouts/second.json"] {
            apply(Path::new(path), Some(&source), cx).unwrap();
        }
        source["root"]["children"][0]["floating"] = float;
        assert!(apply(Path::new("layouts/invalid.json"), Some(&source), cx).is_err());

        execute("layout.switch", json!({"name":"first"}), cx).unwrap();
        let window = overlays::Placement {
            owner: "fixture".into(),
            key: "tools".into(),
            position: Some([100., 200.]),
            reopen: true,
            content: None,
        };
        overlays::remember("first", window.clone(), cx).unwrap();
        execute("layout.switch", json!({"name":"second"}), cx).unwrap();
        assert!(overlays::placements(cx).is_empty());
        assert!(overlays::remember("first", window.clone(), cx).is_err());
        execute("layout.switch", json!({"name":"first"}), cx).unwrap();
        assert_eq!(overlays::placements(cx), &[window]);
        execute("layout.reset", json!({"name":"first"}), cx).unwrap();
        assert!(overlays::placements(cx).is_empty());
    });
}

#[test]
fn project_blocks_share_panel_modes_with_space_slots() -> Result<()> {
    for content in [
        json!({"panel":"ProjectPanel"}),
        json!({"panel":"GitPanel"}),
        json!({"slot":"space-files"}),
        json!({"slot":"space-changes"}),
    ] {
        for mode in ["compact", "bare", "normal"] {
            let mut value: Value = serde_json::from_str(EXAMPLE)?;
            let block = &mut value["root"]["children"][1]["children"][0];
            block["content"] = content.clone();
            block["panel_mode"] = json!(mode);
            serde_json::from_value::<Layout>(value)?.validate()?;
        }
    }
    let mut invalid = fixture();
    invalid.root.children[0].panel_mode = Some(PanelMode::Bare);
    assert!(invalid.validate().is_err());
    Ok(())
}

#[gpui::test]
fn portable_layouts_keep_their_clicks_and_reject_bad_reloads(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        init(None, cx);
        let tree = json!({
            "id":"root","type":"row","divider":{"width":1,"color":"border","hover":"accent"},
            "children":[
                {"id":"sidebar","type":"column","size":{"px":240},"min":40,"max":480,
                 "resizable":false,"children":[
                    {"id":"spaces","type":"block","content":{"mod":"spaces"}},
                    {"id":"agents","type":"block","content":{"mod":"agents"}}
                 ]},
                {"id":"work","type":"column","size":{"weight":2},"padding":[4,8],
                 "background":{"gradient":["#2a6cbd","#0b2a57"],"angle":165},
                 "children":[
                    {"id":"tabs","type":"block","size":{"px":30},"content":{"mod":"tabs"}},
                    {"id":"main","type":"block","content":{"tab":"active","pane":{
                        "gap":6,"radius":6,"background":"surface","lone":false,
                        "border":{"width":1,"color":"border"},"focus":{"width":1,"color":"accent"},
                        "header":{"content":{"mod":"pane"},"height":30,"position":"top","reveal":"always"}
                    }}}
                 ]}
            ]
        });
        let mut drawer = tree.clone();
        drawer["children"][1]["floating"] = json!([
            {"id":"board","content":{"mod":"board"},"edge":"left","align":"center","peek":52}
        ]);
        drawer["options"] = json!({"compact":{"kind":"switch","label":"Compact","default":false,
            "set":{"on":{"main":{"content":{"pane":{"gap":4}}},"sidebar":{"hidden":true},
                "root":{"divider":{"width":2,"color":"accent"}}}}}});
        for (name, source, weight) in [("guide",&tree,3),("drawer",&drawer,5)] {
            apply(&PathBuf::from(format!("layouts/{name}.json")), Some(source), cx).unwrap();
            execute("layout.switch", json!({"name":name}), cx).unwrap();
            execute("layout.resize", json!({"id":"work","weight":weight}), cx).unwrap();
        }
        options::choose("drawer", "compact", json!(true), cx);
        for (name, weight, compact) in [("guide",3.,false),("drawer",5.,true)] {
            execute("layout.switch", json!({"name":name}), cx).unwrap();
            let active = Layouts::active(cx).unwrap();
            let root = &active.layout().root;
            assert_eq!(active.size(root.find("work").unwrap()), Size::weighted(weight));
            assert_eq!(active.hidden(root.find("sidebar").unwrap()), compact);
            assert_eq!(root.divider.as_ref().unwrap().width, if compact {2.} else {1.});
            let Some(Content::Editor { pane: Some(pane), .. }) = &root.find("main").unwrap().content else { panic!("missing pane frame") };
            assert_eq!(pane.gap, Some(if compact {4.} else {6.}));
            assert_eq!(root.find("board").is_some(), compact);
            let saved: Layout = serde_json::from_value(authored(cx)).unwrap();
            saved.validate().unwrap();
            assert_eq!(saved.root.find("board").is_some(), compact);
        }
        let prior = authored(cx);
        let mut broken = prior.clone();
        broken["root"]["children"][1]["children"][0]["type"] = json!("unknown");
        let error = apply(Path::new("layouts/drawer.json"), Some(&broken), cx).unwrap_err();
        assert!(error.to_string().contains("$.root.children[1].children[0]"), "{error}");
        assert_eq!(authored(cx), prior);
        assert_eq!(options::values(cx)["compact"], true);
    });
}
