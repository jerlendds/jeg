use super::super::{
    catalog::parse_manifest,
    runtime::{Mode, Script, Sources},
};
use super::*;

#[test]
fn repeat_and_acknowledgement_are_scoped_to_the_event() {
    let mut history = History::default();
    let event = Alert::decode(
        json!({"eventId":"job1","event":"done","title":"Build","body":"OK","icon":"check"}),
    )
    .unwrap();
    assert_eq!(event.render("CI", true), "CI: ✓ Build — OK");
    assert_eq!(event.render("CI", false), "CI: ✓ Build\nOK");
    assert!(matches!(history.accept(&event), Decision::Display));
    assert!(matches!(history.accept(&event), Decision::Skip));
    let ack = |id| Alert::decode(json!({"acknowledged":true,"eventId":id})).unwrap();
    assert!(matches!(history.accept(&ack("other")), Decision::Skip));
    assert!(matches!(history.accept(&ack("job1")), Decision::Clear));
    assert!(matches!(history.accept(&event), Decision::Skip));
    assert!(event.background_event(true).is_none());
    assert!(event.background_event(false).is_some());
    assert!(ack("job1").background_event(false).is_none());
}

#[test]
fn preferences_and_legacy_fallback() {
    let prefs: Preferences = serde_json::from_value(json!({"done":true})).unwrap();
    assert!(prefs.sound(Event::Done).is_some());
    assert!(prefs.sound(Event::Blocked).is_none());
    assert!(!prefs.system && !prefs.badge && !prefs.attention);
    assert_eq!(
        Alert::decode(json!({"message":"Hello"}))
            .unwrap()
            .render("CI", false),
        "CI: Hello"
    );
    for bad in [
        json!({}),
        json!({"message":"a","body":"b"}),
        json!({"title":"x","event":"done"}),
        json!({"body":"x","timeoutMs":0}),
        json!({"body":"x","action":"window.close"}),
    ] {
        assert!(Alert::decode(bad).is_err());
    }
    assert_eq!(
        privacy(),
        json!({"usageMetrics":false,"diagnosticUploads":false})
    );
}

#[test]
fn actions_need_both_grants_and_check_mode_is_quiet() -> anyhow::Result<()> {
    let source = Arc::new(Sources::single(
        r#"
        import { div } from "gpui-kit";
        import { run } from "jeg";
        export default class {
          render() {
            return div().id("alert").on_click(() => {
              run("notification.show", {body:"Result",action:"diagnostics.open"});
              run("feedback.open");
            });
          }
        }
    "#,
    ));
    let check = Script::new(source.clone(), &Value::Null, "{}", Mode::Check)?;
    check.render("{}")?;
    assert!(check.click(0, "{}")?.is_empty());
    let live = Script::new(source.clone(), &Value::Null, "{}", Mode::Live)?;
    live.render("{}")?;
    let requests = live.click(0, "{}")?;
    assert_eq!(requests.len(), 2);
    let action = Alert::decode(requests[0].args.clone())?.action.unwrap();
    let click = action.request();
    assert_eq!(click.command, "diagnostics.open");
    assert!(click.args.is_null());
    let fake = |permissions: Value| {
        Arc::new(Definition {
            id: "test".into(),
            manifest: parse_manifest(
                "test",
                &json!({"name":"Fake","permissions":permissions}).to_string(),
            )
            .unwrap(),
            source: Some(source.clone()),
        })
    };
    let limited = fake(json!(["notifications.show"]));
    let approved = fake(json!([
        "notifications.show",
        "diagnostics.open",
        "feedback.open"
    ]));
    for request in requests.into_iter().chain([click]) {
        assert!(commands::check(Caller::Mod(&limited), &request).is_err());
        commands::check(Caller::Mod(&approved), &request)?;
    }
    Ok(())
}
