use super::*;
use provider::{Snapshot, builtin};

fn palette() -> Value {
    serde_json::from_slice(BUILTINS[0].1).unwrap()
}

#[test]
fn builtins_expose_the_same_unique_public_roles() {
    for appearance in [Appearance::Light, Appearance::Dark] {
        let resolved = builtin(appearance);
        let snapshot = &resolved.snapshot;
        assert_eq!(snapshot.appearance, appearance);
        assert_eq!(snapshot.colors.len(), TOKENS.len() + DERIVED.len());
        assert!(snapshot.colors.values().all(|color| is_hex(color)));
        for index in 0..16 {
            assert!(snapshot.colors.contains_key(&format!("ansi{index}")));
        }
        // JNI forwards the resolved object. Only a Snapshot reaches QuickJS.
        let payload = serde_json::to_value(&resolved).unwrap();
        let public: Snapshot = serde_json::from_value(payload).unwrap();
        assert_eq!(snapshot, &public);
        assert_eq!(
            serde_json::to_value(public)
                .unwrap()
                .as_object()
                .unwrap()
                .len(),
            3
        );
    }
}

#[test]
fn compact_roles_and_explicit_native_fields_have_deterministic_precedence() {
    let mut input = palette();
    input["colors"] = json!({
        "background":"#101112", "editor.background":"#111213",
        "terminal_background":"#131415", "foreground":"#FFFFFF",
        "accent":"#BBDDEE", "text.accent":"#887766",
        "selection":"#00224499", "input":"#30313280", "done":"#001122",
        "ansi15":"#557799", "chrome":"#222222", "panel.background":"#123456"
    });
    let theme = expand("Tide", input).unwrap();
    let resolved = theme.resolve().unwrap();
    let colors = &resolved.snapshot.colors;
    assert_eq!(resolved.terminal_background, "#131415");
    assert_eq!(resolved.gutter, "#101112");
    assert_eq!(colors["background"], "#111213");
    assert_eq!(colors["accent_foreground"], colors["background"]);
    assert_eq!(colors["accent"], "#887766");
    assert_eq!(colors["solid"], colors["accent"]);
    assert_eq!(colors["selection"], "#00224499");
    assert_eq!(colors["input"], "#30313280");
    assert_eq!(colors["done"], "#001122");
    assert_eq!(colors["ansi15"], "#557799");
    assert_eq!(colors["chrome"], "#123456");
    assert_eq!(colors["foreground"], "#ffffff");
}

#[test]
fn native_jsonc_family_preserves_distinct_editor_and_terminal_fields() {
    let family = br##"{
        // A light and a dark variant
        "name":"Tide", "author":"Test",
        "themes":[
            {"name":"Calm", "appearance":"light", "style":{}},
            {"name":"Storm", "appearance":"dark", "style":{
                "players":[{"selection":"#369A","cursor":"#ABC"}],
                "text":"#eeeeeeFF", "editor.foreground":"#CCC",
                "terminal.foreground":"#ABCDEF", "terminal.ansi.red":"#901",
                "syntax":{"comment":{"color":"#88A"}}, "warning":"#FF7711",
            }},
        ],
    }"##;
    let members = parse("not the theme name", family).unwrap();
    let day = members[0].resolve().unwrap();
    let night = members[1].resolve().unwrap();
    assert_eq!(day.snapshot.name, "Calm");
    assert_eq!(night.snapshot.name, "Storm");
    assert_ne!(
        day.snapshot.colors["background"],
        night.snapshot.colors["background"]
    );
    assert_eq!(night.snapshot.colors["foreground"], "#eeeeee");
    assert_eq!(night.editor_foreground, "#cccccc");
    assert_eq!(night.terminal_foreground, "#abcdef");
    assert_eq!(night.snapshot.colors["selection"], "#336699aa");
    assert_eq!(night.cursor, "#aabbcc");
    assert_eq!(night.snapshot.colors["ansi1"], "#990011");
    assert_eq!(night.syntax["comment"], "#8888aa");
    assert_eq!(night.snapshot.colors["blocked"], "#ff7711");
}

#[test]
fn invalid_files_report_the_field_that_failed() {
    for (field, bad) in [
        ("ansi", json!(["#111111"])),
        ("background", json!("#123")),
        ("selection", json!("#abcdé")),
        ("cursor", json!("#001122ff")),
        ("colors", json!({"typo":"#ff0000"})),
        ("colors", json!({"accent":"#gg0000"})),
    ] {
        let mut input = palette();
        input[field] = bad;
        assert!(expand("Invalid", input).is_err(), "{field}");
    }
    assert!(parse("x", br#"{"themes":[]}"#).is_err());
    assert!(
        parse(
            "x",
            br#"{"themes":[{"name":"","appearance":"light","style":{}}]}"#
        )
        .is_err()
    );
    let invalid = parse(
        "x",
        br#"{"themes":[{"name":"Bad","appearance":"dark","style":{"terminal.ansi.red":123}}]}"#,
    )
    .unwrap();
    assert!(
        invalid[0]
            .resolve()
            .unwrap_err()
            .to_string()
            .contains("terminal.ansi.red")
    );
}
