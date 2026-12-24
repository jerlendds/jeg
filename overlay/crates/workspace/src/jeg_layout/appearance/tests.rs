use super::*;
use crate::dock::{DockPosition, test::TestPanel};
use crate::jeg_layout::{Layout, apply, execute, init, render::Plan};
use ::theme::{ActiveTheme as _, ThemeRegistry};
use gpui::{AppContext as _, Focusable as _, TestAppContext, UpdateGlobal as _, VisualTestContext};
use serde_json::{Value, json};
use settings::Settings as _;
use std::path::Path;
use theme_settings::ThemeSettings;

const FILE: &str = "layouts/fixture.json";

/// A layout whose root has these fields, and one editor block.
fn layout(look: Value) -> Value {
    let mut root = json!({ "id": "root", "type": "row", "children": [
        { "id": "editor", "type": "block", "content": { "tab": "active" } }
    ] });
    merge(&mut root, look);
    json!({ "title": "Fixture", "root": root })
}

fn merge(node: &mut Value, fields: Value) {
    let Value::Object(fields) = fields else {
        panic!("expected node fields");
    };
    node.as_object_mut().unwrap().extend(fields);
}

fn palette(background: &str, foreground: &str) -> Vec<u8> {
    let ansi: Vec<_> = (0..16)
        .map(|index| format!("#1010{:02x}", index * 16))
        .collect();
    json!({ "background": background, "foreground": foreground, "selection": "#445566",
            "ansi": ansi, "colors": { "accent": "#abcdef" } })
    .to_string()
    .into_bytes()
}

fn setup(cx: &mut TestAppContext) {
    crate::tests::init_test(cx);
    cx.update(|cx| {
        let registry = ThemeRegistry::global(cx);
        for (name, background, foreground) in [
            ("ink", "#101020", "#e0e0f0"),
            ("moss", "#102010", "#e0f0e0"),
            ("paper", "#f8f8f0", "#202020"),
        ] {
            let path = format!("themes/{name}.json");
            load_theme(
                &registry,
                Path::new(&path),
                &palette(background, foreground),
            )
            .unwrap();
        }
        init(None, cx);
    });
}

fn show(look: Value, cx: &mut App) {
    apply(Path::new(FILE), Some(&layout(look)), cx).unwrap();
    execute("layout.switch", json!({ "name": "fixture" }), cx).unwrap();
}

fn user_settings(settings: Value, cx: &mut App) {
    SettingsStore::update_global(cx, |store, cx| {
        store
            .set_user_settings(&settings.to_string(), cx)
            .result()
            .unwrap()
    });
}

fn hex(value: &str) -> gpui::Hsla {
    theme::hex(value).unwrap().into()
}

fn is_valid(look: Value) -> bool {
    serde_json::from_value::<Layout>(layout(look)).is_ok_and(|layout| layout.validate().is_ok())
}

#[gpui::test]
fn a_short_theme_file_derives_a_complete_theme(cx: &mut TestAppContext) {
    setup(cx);
    cx.update(|cx| {
        let registry = ThemeRegistry::global(cx);
        let ink = registry.get("ink").unwrap();
        assert_eq!(ink.appearance(), Appearance::Dark);
        assert_eq!(
            registry.get("paper").unwrap().appearance(),
            Appearance::Light
        );
        assert_eq!(ink.colors().editor_background, hex("#101020"));
        assert_eq!(ink.colors().terminal_ansi_red, hex("#101010"));
        assert_eq!(ink.colors().text_accent, hex("#abcdef"));

        let path = Path::new("themes/bad.json");
        assert!(load_theme(&registry, path, &palette("#10102080", "#e0e0f0")).is_err());
        assert!(load_theme(&registry, path, br##"{"background":"#101020"}"##).is_err());
        assert!(registry.get("bad").is_err());

        // Every name that mods can read has a color.
        let tokens = tokens(cx);
        for name in [
            "background",
            "canvas",
            "chrome",
            "surface",
            "popover",
            "raised",
            "hover",
            "selected",
            "border",
            "input",
            "foreground",
            "muted",
            "dim",
            "accent",
            "accent_foreground",
            "solid",
            "solid_foreground",
            "selection",
            "working",
            "blocked",
            "done",
            "idle",
            "unknown",
            "ansi0",
            "ansi15",
        ] {
            assert!(tokens.contains_key(name), "{name}");
        }
        assert_eq!(tokens.len(), 39);
    });
}

#[test]
fn look_fields_are_checked() {
    for valid in [
        json!({ "theme": "ink", "colors": { "chrome": "#0b102466", "panel.background": "#000000" } }),
        json!({ "theme": { "light": "paper", "dark": "ink" }, "titlebar": "none" }),
        json!({ "font": "A", "font_fallbacks": ["B"], "font_size": 15, "font_weight": 300 }),
        json!({ "background": { "gradient": ["#2a6cbd", "#0b2a57"], "angle": 165 } }),
        json!({ "background": { "image": "backgrounds/sky.jpg", "fit": "contain" } }),
        json!({ "shadow": "lg", "focus": { "border": { "width": 1, "color": "accent" } } }),
        json!({ "corners": { "radii": [11, 11, 11, 11], "outside": "chrome" } }),
        json!({ "traffic_lights": [12, 14], "window_blur": true, "window_drag": true }),
    ] {
        assert!(is_valid(valid.clone()), "{valid}");
    }
    for invalid in [
        json!({ "theme": { "light": "paper" } }),
        json!({ "colors": { "no_such_color": "#000000" } }),
        json!({ "colors": { "accent": "red" } }),
        json!({ "font_size": 2 }),
        json!({ "font_weight": 1000 }),
        json!({ "background": { "image": "../secret.png" } }),
        json!({ "background": { "image": "/etc/secret.png" } }),
        json!({ "background": { "gradient": ["#2a6cbd"] } }),
        json!({ "shadow": "xl" }),
        json!({ "corners": { "radii": [11, 11, 11], "outside": "chrome" } }),
        json!({ "titlebar": "tiny" }),
    ] {
        assert!(!is_valid(invalid.clone()), "{invalid}");
    }
    // Nested nodes may carry a look, but not window fields.
    let nested = |fields| {
        let mut layout = layout(json!({}));
        merge(&mut layout["root"]["children"][0], fields);
        serde_json::from_value::<Layout>(layout).is_ok_and(|layout| layout.validate().is_ok())
    };
    assert!(nested(json!({ "theme": "ink", "font": "A" })));
    assert!(!nested(json!({ "titlebar": "none" })));
    assert!(!nested(json!({ "window_blur": true })));
    assert!(!nested(
        json!({ "corners": { "radii": [1, 1, 1, 1], "outside": "chrome" } })
    ));
}

#[gpui::test]
fn a_layout_look_wins_over_settings_until_it_is_switched_off(cx: &mut TestAppContext) {
    setup(cx);
    let mut user = json!({
        "theme": { "mode": "dark", "light": "paper", "dark": "moss" },
        "theme_overrides": { "ink": { "panel.background": "#111111" } },
        "buffer_font_size": 12, "buffer_font_weight": 400,
    });
    cx.update(|cx| user_settings(user.clone(), cx));
    cx.update(|cx| {
        assert_eq!(cx.theme().name, "moss");
        show(
            json!({ "theme": { "light": "paper", "dark": "ink" }, "font": "Layout Mono",
                    "font_size": 17, "font_weight": 300, "font_weight_bold": 800,
                    "colors": { "chrome": "#222222", "selection": "#333333",
                                "done": "#00ff00" } }),
            cx,
        );
    });
    cx.update(|cx| {
        let settings = ThemeSettings::get_global(cx).clone();
        // The person's light or dark choice picks the half.
        assert_eq!(cx.theme().name, "ink");
        assert_eq!(cx.theme().colors().panel_background, hex("#222222"));
        assert_eq!(cx.theme().players().local().selection, hex("#333333"));
        assert_eq!(tokens(cx)["done"], "#00ff00");
        assert_eq!(settings.buffer_font.family, "Layout Mono");
        assert_eq!(settings.buffer_font.weight, FontWeight(300.));
        assert_eq!(settings.buffer_font_size(cx), px(17.));
        assert_eq!(bold_weight(cx), FontWeight(800.));

        // A settings change underneath must not disturb the layout.
        user["buffer_font_size"] = json!(13);
        user["theme"]["mode"] = json!("light");
        user_settings(user, cx);
    });
    cx.update(|cx| {
        assert_eq!(cx.theme().name, "paper");
        assert_eq!(ThemeSettings::get_global(cx).buffer_font_size(cx), px(17.));
        execute("layout.switch", json!({ "name": "native" }), cx).unwrap();
    });
    cx.update(|cx| {
        assert_eq!(ThemeSettings::get_global(cx).buffer_font_size(cx), px(13.));
        assert_ne!(cx.theme().colors().panel_background, hex("#222222"));
        assert_eq!(bold_weight(cx), FontWeight::BOLD);
        assert!(!sets_font_size(cx));
    });
}

#[gpui::test]
fn a_picked_theme_stays_with_its_layout(cx: &mut TestAppContext) {
    setup(cx);
    cx.update(|cx| {
        user_settings(json!({ "theme": "moss" }), cx);
        show(json!({}), cx);
        // Without a layout theme, the choice belongs in settings.json.
        assert!(!pick_theme("ink", Appearance::Dark, cx));
    });
    // Observers run between updates, as they do between actions.
    let after = |change: &dyn Fn(&mut App), theme: &str| {
        cx.update(|cx| change(cx));
        cx.update(|cx| assert_eq!(cx.theme().name, theme));
    };
    let switch = |name: &'static str| {
        move |cx: &mut App| {
            execute("layout.switch", json!({ "name": name }), cx).unwrap();
        }
    };
    let pick =
        |name: &'static str| move |cx: &mut App| assert!(pick_theme(name, Appearance::Dark, cx));
    let light = |cx: &mut App| assert!(pick_mode(ThemeAppearanceMode::Light, cx));

    after(&|cx| show(json!({ "theme": "paper" }), cx), "paper");
    after(&pick("ink"), "ink");

    // It survives unrelated edits and a visit to the native workspace.
    after(
        &|cx| show(json!({ "theme": "paper", "padding": 4 }), cx),
        "ink",
    );
    after(&switch("native"), "moss");
    after(&switch("fixture"), "ink");

    // A new authored theme, or a reset, clears it.
    after(&|cx| show(json!({ "theme": "moss" }), cx), "moss");
    after(&pick("ink"), "ink");
    after(
        &|cx| {
            execute("layout.reset", json!({}), cx).unwrap();
        },
        "moss",
    );

    // On a pair, a pick replaces the half of its own lightness.
    let pair = json!({ "theme": { "light": "paper", "dark": "ink" } });
    cx.update(|cx| show(pair, cx));
    after(&light, "paper");
    after(&pick("moss"), "moss");
    after(&light, "paper");
}

#[test]
fn a_font_falls_back_to_an_installed_one() {
    let font = Font {
        family: Some("Missing".into()),
        fallbacks: Some(vec!["Also missing".into(), "Present".into()]),
    };
    let installed: [SharedString; 2] = ["Other".into(), "Present".into()];
    assert_eq!(font.family(&installed), Some("Present"));
    assert_eq!(font.family(&installed[..1]), None);
    assert_eq!(font.family(&[]), Some("Missing"));
}

#[gpui::test]
fn the_title_bar_hides_only_with_a_way_to_move_the_window(cx: &mut TestAppContext) {
    setup(cx);
    fn is_hidden(cx: &mut TestAppContext) -> bool {
        cx.update(|cx| {
            let store = cx.global::<SettingsStore>();
            let show = store.merged_settings().title_bar.as_ref().unwrap().show;
            let is_hidden = show == Some(TitleBarVisibility::Never);
            let buttons = is_hidden.then(|| point(px(20.), px(12.)));
            assert_eq!(traffic_lights(cx), buttons);
            is_hidden
        })
    }
    fn show_bar(bar: Value, cx: &mut TestAppContext) -> bool {
        let mut layout = layout(json!({ "titlebar": "none", "traffic_lights": [20, 12] }));
        layout["root"]["children"].as_array_mut().unwrap().push(bar);
        cx.update(|cx| {
            apply(Path::new(FILE), Some(&layout), cx).unwrap();
            execute("layout.switch", json!({ "name": "fixture" }), cx).unwrap();
        });
        is_hidden(cx)
    }
    let mut bar = json!({ "id": "bar", "type": "block", "optional": true, "window_drag": true,
                          "content": { "mod": "bar" } });
    assert!(show_bar(bar.clone(), cx));
    cx.update(|cx| execute("layout.hide", json!({ "id": "bar" }), cx).unwrap());
    assert!(!is_hidden(cx));
    cx.update(|cx| execute("layout.show", json!({ "id": "bar" }), cx).unwrap());
    assert!(is_hidden(cx));

    // The mod isn't installed, so its optional block takes no space.
    cx.update(|cx| crate::jeg_layout::options::set_available_mods(Default::default(), cx));
    assert!(!is_hidden(cx));
    bar["optional"] = json!(false);
    assert!(show_bar(bar.clone(), cx));
    bar["window_drag"] = json!(false);
    assert!(!show_bar(bar, cx));
}

#[gpui::test]
fn without_blur_window_surfaces_lose_their_alpha(cx: &mut TestAppContext) {
    setup(cx);
    let colors = json!({ "chrome": "#0b102466", "accent": "#abcdef80" });
    let colors = serde_json::from_value(colors).unwrap();
    let mut applied = Applied {
        look: Look {
            colors,
            blur: true,
            ..Look::default()
        },
        ..Applied::default()
    };
    let overrides = |applied: &Applied| {
        let mut content = SettingsContent::default();
        applied.apply(&mut content);
        serde_json::to_value(content.theme.experimental_theme_overrides).unwrap()
    };
    let opaque = overrides(&applied);
    assert_eq!(opaque["panel.background"], "#0b1024");
    assert_eq!(opaque["text.accent"], "#abcdef80");
    assert_eq!(opaque.get("background.appearance"), None);
    applied.can_blur = true;
    let blurred = overrides(&applied);
    assert_eq!(blurred["panel.background"], "#0b102466");
    assert_eq!(blurred["background.appearance"], "blurred");
}

#[gpui::test]
fn corners_stay_off_where_they_would_cut_an_outline(cx: &mut TestAppContext) {
    setup(cx);
    cx.update(|cx| {
        let cuts = |root: Value, editor: Value| {
            let mut layout = layout(root);
            merge(&mut layout["root"]["children"][0], editor);
            let mut root = json!({ "corners":
                { "radii": [20, 8, 0, 8], "outside": "#101010" } });
            merge(&mut root, layout["root"].take());
            let root: Node = serde_json::from_value(root).unwrap();
            let corners = root.corners.clone().unwrap();
            corners.cut(&Plan::fixture(root), cx).is_some()
        };
        let pane = |pane: Value| json!({ "content": { "tab": "active", "pane": pane } });
        let line = json!({ "width": 1, "color": "#ffffff" });
        let none = || json!({});

        assert!(cuts(none(), none()));
        assert!(cuts(none(), pane(json!({ "border": line }))));
        assert!(cuts(json!({ "padding": 8 }), json!({ "radius": 6 })));
        assert!(cuts(
            none(),
            json!({ "border": { "width": 0, "color": "#ffffff" } })
        ));
        assert!(cuts(
            none(),
            json!({ "border": { "width": 1, "color": "#ffffff00" } })
        ));

        for root in [
            json!({ "radius": 4 }),
            json!({ "border": line }),
            json!({ "shadow": "sm" }),
            json!({ "focus": { "border": line } }),
            json!({ "corners": { "radii": [8, 8, 8, 8], "outside": "#10101080" } }),
            json!({ "corners": { "radii": [0, 0, 0, 0], "outside": "#101010" } }),
        ] {
            assert!(!cuts(root.clone(), none()), "{root}");
        }
        for editor in [
            json!({ "radius": 6 }),
            json!({ "shadow": "md" }),
            pane(json!({ "radius": 6 })),
            pane(json!({ "gap": 2, "border": line })),
            pane(json!({ "border": { "width": 1, "color": "#ffffff80" } })),
        ] {
            assert!(!cuts(none(), editor.clone()), "{editor}");
        }
    });
}

async fn open(cx: &mut TestAppContext) -> (gpui::Entity<crate::Workspace>, &mut VisualTestContext) {
    let project = project::Project::test(::fs::FakeFs::new(cx.executor()), [], cx).await;
    cx.add_window_view(|window, cx| crate::Workspace::test_new(project, window, cx))
}

#[gpui::test]
async fn a_look_changes_live_without_replacing_items(cx: &mut TestAppContext) {
    setup(cx);
    cx.update(|cx| show(json!({ "theme": "ink", "font_size": 15 }), cx));
    let (workspace, cx) = open(cx).await;
    let item = cx.new(|cx| crate::item::test::TestItem::new(cx));
    workspace.update_in(cx, |workspace, window, cx| {
        workspace.add_item_to_active_pane(Box::new(item.clone()), None, true, window, cx)
    });
    let state = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, cx| {
            let pane = workspace.active_pane();
            let item = pane.read(cx).active_item().unwrap().item_id();
            (pane.entity_id(), item)
        })
    };
    let before = state(cx);
    assert_eq!(before.1, item.entity_id());

    cx.update(|_, cx| {
        show(
            json!({ "theme": "paper", "font": "New Mono", "font_size": 18 }),
            cx,
        )
    });
    cx.update(|_, cx| {
        theme_settings::increase_buffer_font_size(cx);
        let settings = ThemeSettings::get_global(cx);
        assert_eq!(settings.buffer_font_size(cx), px(19.));
        assert_eq!(settings.buffer_font.family, "New Mono");
        assert_eq!(cx.theme().name, "paper");
    });
    // Zoom survives changes to the rest of the look.
    cx.update(|_, cx| {
        show(
            json!({ "theme": "ink", "font": "New Mono", "font_size": 18 }),
            cx,
        )
    });
    cx.update(|_, cx| {
        assert_eq!(cx.theme().name, "ink");
        assert_eq!(ThemeSettings::get_global(cx).buffer_font_size(cx), px(19.));
    });
    cx.run_until_parked();
    assert_eq!(state(cx), before);
}

#[gpui::test]
async fn a_focus_border_follows_the_keyboard(cx: &mut TestAppContext) {
    setup(cx);
    cx.update(|cx| {
        let layout = json!({ "title": "Fixture", "root": {
            "id": "root", "type": "row", "children": [
                { "id": "editor", "type": "block", "content": { "tab": "active" }, "padding": 30,
                  "border": { "width": 1, "color": "#040506" },
                  "focus": { "border": { "width": 1, "color": "#070809" } } },
                { "id": "right", "type": "block", "content": { "dock": "right" } }
            ]
        } });
        apply(Path::new(FILE), Some(&layout), cx).unwrap();
        execute("layout.switch", json!({ "name": "fixture" }), cx).unwrap();
    });
    let (workspace, cx) = open(cx).await;
    let assert_border = |shown: &str, other: &str, cx: &mut VisualTestContext| {
        cx.run_until_parked();
        cx.update(|window, _| {
            let quads = window.painted_quads();
            let has = |color: &str| quads.iter().any(|quad| quad.border_color == hex(color));
            assert!(has(shown) && !has(other));
        });
    };
    let panel = workspace.update_in(cx, |workspace, window, cx| {
        let panel = cx.new(|cx| TestPanel::new(DockPosition::Right, 100, cx));
        workspace.add_panel(panel.clone(), window, cx);
        workspace.toggle_dock(DockPosition::Right, window, cx);
        window.focus(&panel.focus_handle(cx), cx);
        panel
    });
    assert_border("#040506", "#070809", cx);

    // A press on the node's own padding leaves the keyboard alone.
    let padding = point(px(15.), px(300.));
    cx.simulate_click(padding, gpui::Modifiers::none());
    cx.update(|window, cx| assert!(panel.focus_handle(cx).is_focused(window)));

    workspace.update_in(cx, |workspace, window, cx| {
        let handle = workspace.active_pane().read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    });
    assert_border("#070809", "#040506", cx);
}

#[test]
fn mobile_and_desktop_accept_the_same_native_color_overrides() {
    let schema = schemars::schema_for!(settings::ThemeColorsContent);
    let expected = schema.get("properties").unwrap().as_object().unwrap();
    let mut fields: Vec<_> = expected.keys().map(String::as_str).collect();
    fields.sort_unstable();
    assert_eq!(fields, jeg_theme::NATIVE_FIELDS.lines().collect::<Vec<_>>());
}

#[gpui::test]
fn zed_theme_families_have_the_same_colors_on_mobile(cx: &mut TestAppContext) {
    setup(cx);
    cx.update(|cx| {
        let registry = ThemeRegistry::global(cx);
        for family in ["ayu", "gruvbox", "one"] {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../assets/themes/{family}/{family}.json"));
            let bytes = std::fs::read(&path).unwrap();
            load_theme(&registry, &path, &bytes).unwrap();
            for member in jeg_theme::parse(family, &bytes).unwrap() {
                user_settings(json!({"theme": member.name}), cx);
                theme_settings::reload_theme(cx);
                let portable = member.resolve().unwrap();
                assert_eq!(cx.theme().name.as_ref(), member.name.as_str());
                for (role, color) in tokens(cx) {
                    assert_eq!(
                        color, portable.snapshot.colors[&role],
                        "{} {role}",
                        member.name
                    );
                }
            }
        }
    });
}

#[gpui::test]
fn desktop_and_mobile_share_the_complete_live_palette(cx: &mut TestAppContext) {
    setup(cx);
    cx.update(|cx| {
        let registry = ThemeRegistry::global(cx);
        for (name, bytes) in jeg_theme::BUILTINS {
            theme_settings::load_jeg_theme(&registry, name, bytes).unwrap();
            user_settings(json!({ "theme": name }), cx);
            theme_settings::reload_theme(cx);
            let portable = jeg_theme::parse(name, bytes)
                .unwrap()
                .remove(0)
                .resolve()
                .unwrap();
            assert_eq!(cx.theme().name.as_ref(), *name);
            assert_eq!(theme_snapshot(Some(cx)), portable.snapshot);
            if *name == jeg_theme::DARK {
                assert_eq!(theme_snapshot(None), portable.snapshot);
            }
        }

        // Editing a file must replace extra roles alongside its native colors.
        let mut file: Value = serde_json::from_slice(jeg_theme::BUILTINS[0].1).unwrap();
        file["colors"]["working"] = json!("#fab123");
        file["colors"]["input"] = json!("#abcdef80");
        file["colors"]["panel.background"] = json!("#123456");
        let bytes = serde_json::to_vec(&file).unwrap();
        load_theme(&registry, Path::new("themes/live.json"), &bytes).unwrap();
        user_settings(json!({"theme": "live"}), cx);
        theme_settings::reload_theme(cx);
        let palette = jeg_theme::parse("live", &bytes)
            .unwrap()
            .remove(0)
            .resolve()
            .unwrap();
        assert_eq!(
            serde_json::to_value(tokens(cx)).unwrap(),
            json!(palette.snapshot.colors)
        );
        assert_eq!(tokens(cx)["input"], "#abcdef80");
        assert_eq!(tokens(cx)["chrome"], "#123456");
        load_theme(
            &registry,
            Path::new("themes/live.json"),
            jeg_theme::BUILTINS[1].1,
        )
        .unwrap();
        theme_settings::reload_theme(cx);
        assert_eq!(tokens(cx)["input"], tokens(cx)["border"]);
        assert_eq!(tokens(cx)["working"], tokens(cx)["ansi4"]);
    });
}
