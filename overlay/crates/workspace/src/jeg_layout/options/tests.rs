use super::{
    super::{Layout, Size, apply, authored, execute, init, state::Layouts},
    Locked, card, choose, set_available_mods, values,
};
use crate::{SplitDirection, Workspace, tests::init_test};
use fs::{FakeFs, Fs};
use gpui::{App, AppContext as _, TestAppContext, UpdateGlobal as _};
use project::Project;
use serde_json::{Value, json};
use settings::SettingsStore;
use std::{collections::BTreeSet, path::Path};

fn source() -> Value {
    json!({
        "title": "Fixture",
        "options": {
            "compact": {
                "kind": "switch", "label": "Compact", "default": false,
                "set": {
                    "on": {
                        "files": { "size": { "px": 120 } },
                        "root": { "gap": 2 },
                        "editor": { "content": { "pane": {
                            "border": { "width": 1, "color": "border" },
                            "header": { "position": "bottom" }
                        } } }
                    }
                }
            },
            "detail": {
                "kind": "choice", "label": "Details", "default": "short",
                "choices": [
                    { "value": "short", "label": "Short" },
                    { "value": "wide", "label": "Wide" },
                    { "value": "full", "label": "Full" }
                ],
                "set": {
                    "wide": {
                        "files": { "size": { "px": 400 }, "background": null },
                        "root": { "gap": null }
                    },
                    "full": { "meter": { "hidden": false } }
                }
            }
        },
        "root": {
            "id": "root", "type": "row", "gap": 8, "dividers": true, "children": [
                { "id": "files", "type": "block", "content": { "panel": "ProjectPanel" },
                  "size": { "px": 240 }, "background": "surface" },
                { "id": "editor", "type": "block", "content": { "tab": "active" } },
                { "id": "meter", "type": "block", "content": { "mod": "meter" },
                  "hidden": true, "optional": true }
            ]
        }
    })
}

const PATH: &str = "layouts/fixture.json";

fn start(cx: &mut App) {
    init(None, cx);
    apply(Path::new(PATH), Some(&source()), cx).unwrap();
    execute("layout.switch", json!({ "name": "fixture" }), cx).unwrap();
}

fn size(id: &str, cx: &App) -> Size {
    let active = Layouts::active(cx).unwrap();
    active.size(active.layout().root.find(id).unwrap())
}

fn hidden(id: &str, cx: &App) -> bool {
    let active = Layouts::active(cx).unwrap();
    active.hidden(active.layout().root.find(id).unwrap())
}

#[gpui::test]
fn an_override_locks_the_field_and_leaving_it_restores_the_click(cx: &mut TestAppContext) {
    cx.update(|cx| {
        start(cx);
        execute("layout.resize", json!({ "id": "files", "px": 300 }), cx).unwrap();
        choose("fixture", "compact", json!(true), cx);
        assert_eq!(size("files", cx), Size::fixed(120.));

        let error = execute("layout.resize", json!({ "id": "files", "px": 500 }), cx).unwrap_err();
        assert!(error.is::<Locked>(), "{error:#}");
        // A drag changes both neighbors, so it must not change either one.
        let drag = gpui::BorrowAppContext::update_global::<Layouts, _>(cx, |layouts, _| {
            layouts.resize(
                &[("editor", Size::weighted(3.)), ("files", Size::fixed(1.))],
                false,
            )
        });
        assert!(drag.unwrap_err().is::<Locked>());
        assert_eq!(size("editor", cx), Size::weighted(1.));
        // Fields that the option leaves alone still accept commands.
        execute("layout.hide", json!({ "id": "files" }), cx).unwrap();
        assert!(hidden("files", cx));
        assert_eq!(authored(cx)["root"]["children"][0]["size"]["px"], 240.);

        choose("fixture", "compact", json!(false), cx);
        assert_eq!(size("files", cx), Size::fixed(300.));
        assert!(hidden("files", cx));
    });
}

#[gpui::test]
fn the_last_declaration_wins_and_null_clears_a_field(cx: &mut TestAppContext) {
    cx.update(|cx| {
        start(cx);
        choose("fixture", "detail", json!("wide"), cx);
        choose("fixture", "compact", json!(true), cx);
        assert_eq!(size("files", cx), Size::fixed(400.));
        let active = Layouts::active(cx).unwrap();
        let root = &active.layout().root;
        assert_eq!(root.gap, None);
        assert_eq!(root.find("files").unwrap().background, None);
        let editor = serde_json::to_value(root.find("editor").unwrap()).unwrap();
        assert_eq!(editor["content"]["pane"]["header"]["position"], "bottom");
        assert_eq!(editor["content"]["pane"]["border"]["color"], "border");
        assert_eq!(
            active.authored.root.find("editor").unwrap().size,
            Size::weighted(1.)
        );

        // The values themselves are ordered by declaration, not by choice time.
        assert_eq!(
            values(cx).to_string(),
            r#"{"compact":true,"detail":"wide"}"#
        );
    });
}

#[gpui::test]
fn a_missing_mod_forces_a_fallback_but_keeps_the_choice(cx: &mut TestAppContext) {
    cx.update(|cx| {
        start(cx);
        set_available_mods(BTreeSet::from(["meter".into()]), cx);
        choose("fixture", "detail", json!("full"), cx);
        assert!(!hidden("meter", cx));
        assert!(execute("layout.hide", json!({ "id": "meter" }), cx).is_err());

        set_available_mods(BTreeSet::new(), cx);
        assert!(hidden("meter", cx));
        assert_eq!(values(cx)["detail"], "full");
        let detail = &card(cx).unwrap().options[1];
        assert!(detail.positions[0].applied);
        assert_eq!(detail.positions[2].missing_mods, ["meter"]);
        assert!(detail.fallback.as_ref().unwrap().contains("Using Short"));

        // A missing position can't be newly selected.
        choose("fixture", "detail", json!("wide"), cx);
        choose("fixture", "detail", json!("full"), cx);
        assert_eq!(values(cx)["detail"], "wide");
        assert!(card(cx).unwrap().problems[0].contains("meter"));
        choose("fixture", "detail", json!("short"), cx);
        assert!(card(cx).unwrap().problems.is_empty());
    });
}

#[gpui::test]
fn unsupported_kinds_are_reported_without_rejecting_the_layout(cx: &mut TestAppContext) {
    cx.update(|cx| {
        init(None, cx);
        let mut layout = source();
        let dial = json!({ "kind": "slider", "range": [0, 9] });
        layout["options"]["dial"] = dial.clone();
        // Unknown fields of a known kind are ignored.
        layout["options"]["compact"]["since"] = json!("2.0");
        let error = apply(Path::new(PATH), Some(&layout), cx).unwrap_err();
        assert!(error.to_string().contains("slider"), "{error}");

        execute("layout.switch", json!({ "name": "fixture" }), cx).unwrap();
        let card = card(cx).unwrap();
        assert_eq!(card.options.len(), 2);
        assert!(card.problems[0].contains("dial"));
        let options = &authored(cx)["options"];
        assert_eq!(options["dial"], dial);
        assert_eq!(options["compact"]["since"], "2.0");
        assert_eq!(
            options.as_object().unwrap().keys().collect::<Vec<_>>(),
            ["compact", "detail", "dial"]
        );
    });
}

#[test]
fn invalid_declarations_of_supported_kinds_reject_the_layout() {
    let check = |layout: Value| -> anyhow::Result<()> {
        serde_json::from_value::<Layout>(layout)?.validate()
    };
    check(source()).unwrap();

    let choices = |count: usize| -> Value {
        (0..count)
            .map(|index| json!({ "value": index.to_string(), "label": "Choice" }))
            .collect()
    };
    for count in [1, 7] {
        let mut layout = source();
        layout["options"]["detail"]["choices"] = choices(count);
        layout["options"]["detail"]["default"] = json!("0");
        layout["options"]["detail"]["set"] = json!({});
        assert!(check(layout).is_err(), "{count} choices");
    }

    for (pointer, value) in [
        ("/options", json!([source()["options"]["compact"]])),
        ("/options/compact/kind", json!(null)),
        ("/options/compact/label", json!(" ")),
        ("/options/compact/default", json!("on")),
        ("/options/detail/default", json!("none")),
        ("/options/detail/choices/1/value", json!("short")),
        ("/options/compact/set", json!({ "yes": {} })),
        (
            "/options/compact/set/on",
            json!({ "nowhere": { "hidden": true } }),
        ),
    ] {
        let mut layout = source();
        *layout.pointer_mut(pointer).unwrap() = value.clone();
        assert!(check(layout).is_err(), "{pointer}: {value}");
    }

    for id in ["Compact", "4th", "__proto__"] {
        let mut layout = source();
        let option = layout["options"]["compact"].clone();
        layout["options"]
            .as_object_mut()
            .unwrap()
            .insert(id.into(), option);
        assert!(check(layout).is_err(), "{id}");
    }

    for patch in [
        json!({ "theme": "graphite" }),
        json!({ "children": [] }),
        json!({ "content": { "mod": "other" } }),
        json!({ "content": { "pane": { "gap": 4 } } }),
        json!({ "hidden": null }),
        json!({ "size": { "px": -1 } }),
        json!({ "min": 20, "max": 10 }),
        json!({ "gap": 4 }),
        json!({ "background": "not-a-color" }),
    ] {
        let mut layout = source();
        layout["options"]["compact"]["set"]["on"] = json!({ "files": patch });
        assert!(check(layout).is_err(), "{patch}");
    }
}

async fn settings_file(fs: &FakeFs) -> Value {
    let text = fs.load(paths::settings_file()).await.unwrap();
    settings::parse_json_with_comments(&text).unwrap()
}

#[gpui::test]
async fn choices_live_in_settings_and_survive_declaration_changes(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.executor());
    fs.create_dir(paths::config_dir()).await.unwrap();
    let text = r#"{ // mine
  "layouts": { "fixture": { "detail": "full", "compact": false, "extra": 7 } },
  "tab_size": 3, "layout_options": { "fixture": { "gone": "old" }, "taken": {} } }"#;
    fs.insert_file(paths::settings_file(), text.into()).await;
    let root = tempfile::tempdir().unwrap();
    let path = Path::new(PATH);
    cx.update(|cx| {
        <dyn Fs>::set_global(fs.clone(), cx);
        SettingsStore::update_global(cx, |store, cx| {
            store.set_user_settings(text, cx).result().unwrap()
        });
        init(Some(root.path().join("layouts")), cx);
        let set = json!({ "name": "fixture", "layout": source() });
        execute("layout.set", set, cx).unwrap();
        assert_eq!(values(cx), json!({ "compact": false, "detail": "full" }));
        assert!(
            cx.global::<SettingsStore>()
                .raw_default_settings()
                .telemetry
                .is_none()
        );
    });
    let notifications = cx.update(|cx| {
        cx.new(|cx| {
            super::super::observe(cx, |count, _| *count += 1);
            0usize
        })
    });
    cx.update(|cx| choose("fixture", "compact", json!(true), cx));
    cx.run_until_parked();
    let first = settings_file(&fs).await;
    assert_eq!(
        first["layout_options"]["fixture"],
        json!({"gone":"old", "compact":true})
    );
    assert_eq!(first["layouts"]["fixture"]["compact"], false);
    cx.update(|cx| {
        assert_eq!(*notifications.read(cx), 1);
        assert_eq!(values(cx), json!({"compact":true, "detail":"full"}));
        // Quick clicks apply at once, before the file is written.
        choose("fixture", "compact", json!(true), cx);
        choose("fixture", "detail", json!("full"), cx);
        choose("fixture", "detail", json!("wide"), cx);
        assert_eq!(values(cx), json!({ "compact": true, "detail": "wide" }));
        execute("layout.reset", json!({}), cx).unwrap();
        // A name with saved choices is in use, even without a layout file.
        assert!(execute("layout.clone", json!({ "as": "taken" }), cx).is_err());
        execute("layout.clone", json!({ "as": "copy" }), cx).unwrap();
        assert_eq!(values(cx), json!({ "compact": true, "detail": "wide" }));
    });
    cx.run_until_parked();
    let saved = json!({ "compact": true, "detail": "wide", "gone": "old" });
    let file = settings_file(&fs).await;
    assert_eq!(
        file["layout_options"],
        json!({ "fixture": saved, "copy": {
            "compact": true, "detail": "wide", "gone": "old", "extra": 7
        }, "taken": {} })
    );
    assert_eq!(
        file["layouts"],
        json!({"fixture":{"detail":"full","compact":false,"extra":7}})
    );
    assert!(file.get("telemetry").is_none());
    assert_eq!(file["tab_size"], 3);
    assert!(
        fs.load(paths::settings_file())
            .await
            .unwrap()
            .contains("// mine")
    );

    cx.update(|cx| {
        assert_eq!(values(cx), json!({ "compact": true, "detail": "wide" }));
        assert!(card(cx).unwrap().problems.is_empty());

        // An option that is gone, or a value that is no longer offered, falls
        // back but stays in the file.
        let mut changed = source();
        changed["options"]
            .as_object_mut()
            .unwrap()
            .remove("compact");
        changed["options"]["detail"]["choices"][1]["value"] = json!("broad");
        changed["options"]["detail"]["set"] = json!({});
        apply(path, Some(&changed), cx).unwrap();
        execute("layout.switch", json!({ "name": "fixture" }), cx).unwrap();
        assert_eq!(values(cx), json!({ "detail": "short" }));
        apply(path, Some(&source()), cx).unwrap();
        assert_eq!(values(cx), json!({ "compact": true, "detail": "wide" }));

        // Editing the file by hand works like a click.
        let text = r#"{ "layout_options": { "fixture": { "detail": "full" } } }"#;
        SettingsStore::update_global(cx, |store, cx| {
            store.set_user_settings(text, cx).result().unwrap()
        });
    });
    cx.update(|cx| assert_eq!(values(cx), json!({ "compact": false, "detail": "full" })));
}

#[gpui::test]
async fn a_failed_save_reverts_the_choice_and_reports_it(cx: &mut TestAppContext) {
    init_test(cx);
    let fs = FakeFs::new(cx.executor());
    fs.create_dir(paths::config_dir()).await.unwrap();
    // The settings path is a directory, so it can't be read or replaced.
    fs.create_dir(paths::settings_file()).await.unwrap();
    let root = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        <dyn Fs>::set_global(fs.clone(), cx);
        init(Some(root.path().join("layouts")), cx);
        let set = json!({ "name": "fixture", "layout": source() });
        execute("layout.set", set, cx).unwrap();
        choose("fixture", "compact", json!(true), cx);
        assert_eq!(values(cx)["compact"], true);
    });
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(values(cx)["compact"], false);
        assert!(card(cx).unwrap().problems[0].contains("settings.json"));
    });
}

#[gpui::test]
async fn pane_overrides_render_without_replacing_editor_panes(cx: &mut TestAppContext) {
    init_test(cx);
    let project = Project::test(FakeFs::new(cx.executor()), [], cx).await;
    cx.update(start);
    let (workspace, cx) = cx.add_window_view(|window, cx| Workspace::test_new(project, window, cx));
    // Workspace::test_new doesn't run the host's registration.
    workspace.update_in(cx, |workspace, window, cx| {
        super::super::observe(cx, |_, cx| cx.notify());
        // Only split panes record their bounds.
        let pane = workspace.active_pane().clone();
        workspace.split_pane(pane, SplitDirection::Down, window, cx);
    });
    let before = workspace.read_with(cx, |workspace, _| workspace.panes().to_vec());
    let width = |cx: &mut gpui::VisualTestContext| {
        cx.run_until_parked();
        workspace.read_with(cx, |workspace, _| {
            let bounds = workspace.bounding_box_for_pane(&before[0]).unwrap();
            bounds.size.width.as_f32()
        })
    };
    let wide = width(cx);
    workspace.read_with(cx, |workspace, _| assert!(!workspace.jeg_panes.is_styled()));

    cx.update(|_, cx| choose("fixture", "compact", json!(true), cx));
    // The files block shrinks by 120px and the gaps around the 5px divider
    // shrink from 8px to 2px each.
    assert_eq!(width(cx), wide + 120. + 12.);
    workspace.read_with(cx, |workspace, _| {
        assert!(workspace.jeg_panes.is_styled());
        assert!(workspace.jeg_panes.tab_bar(before[0].entity_id()).bottom);
        assert_eq!(workspace.panes(), before);
    });

    cx.update(|_, cx| choose("fixture", "compact", json!(false), cx));
    assert_eq!(width(cx), wide);
    workspace.read_with(cx, |workspace, _| {
        assert!(!workspace.jeg_panes.is_styled());
        assert_eq!(workspace.panes(), before);
    });
}
