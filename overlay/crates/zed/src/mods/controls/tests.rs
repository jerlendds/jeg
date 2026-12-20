use super::*;

#[test]
fn highlights_are_ordered_utf16_source_ranges() {
    assert_eq!(selection_units("a🦀e\u{301}", 1..8), Some(1..5));
    let spec: Spec = serde_json::from_value(json!({
        "id":1, "kind":"markdown", "callback":0, "source":"a🦀e\u{301}", "highlights":[1..3, 3..5]
    }))
    .unwrap();
    assert_eq!(spec.byte_highlights().unwrap(), vec![1..5, 5..8]);
    let valid = |highlights: Value| {
        let spec: Spec = serde_json::from_value(json!({
            "id":1, "kind":"markdown", "callback":0,
            "source":"**é🦀**", "highlights":highlights
        }))
        .unwrap();
        spec.validate().is_ok()
    };
    assert!(valid(json!([2..3, 3..5])));
    assert!(!valid(json!([3..4])));
    assert!(!valid(json!([2..7])));
    assert!(!valid(json!([3..5, 2..3])));
    assert!(!valid(json!([2..5, 3..5])));
    assert!(!valid(json!([2..11])));
}

#[test]
fn control_events_survive_rerender_and_release_is_terminal() -> Result<()> {
    let script = Script::new(
        Arc::new(runtime::Sources::single(include_str!("fixture.js"))),
        &json!({"text":"from props"}),
        "{}",
        Mode::Live,
    )?;
    let field = |tree| -> Result<Box<Spec>> {
        let Node::Element { children, .. } = tree else {
            bail!("missing tree")
        };
        match children.into_iter().next() {
            Some(Node::Element {
                control: Some(field),
                ..
            }) => Ok(field),
            _ => bail!("missing field"),
        }
    };
    let first = field(script.render("{}")?)?.id;
    script.event(Some(0), "{}", json!({"value":"é🦀","selection":1..3}))?;
    assert_eq!(first, field(script.render("{}")?)?.id);
    script.key("focus", "{}")?;
    assert!(matches!(
        field(script.render("{}")?)?.intent,
        Some(Intent::Focus)
    ));
    script.key("hide", "{}")?;
    assert!(matches!(script.render("{}")?, Node::Text(t) if t == "hidden"));
    script.key("show", "{}")?;
    let remounted = field(script.render("{}")?)?;
    assert_eq!(remounted.source, "é🦀");
    assert!(remounted.intent.is_none());
    script.click(1, "{}")?;
    script.event(Some(0), "{}", json!({"value":"stale","selection":null}))?;
    assert!(matches!(script.render("{}")?, Node::Text(t) if t == "é🦀:1-3:closed"));
    Ok(())
}

#[gpui::test]
fn policy_changes_keep_text_focus_and_selection(cx: &mut gpui::TestAppContext) {
    let _state = cx.update(workspace::AppState::test);
    let handle = cx.add_window(Editor::multi_line);
    handle
        .update(cx, |editor, window, cx| {
            let mut spec: Spec = serde_json::from_value(json!({
                "id":1, "kind":"editor", "source":"é🦀", "callback":0
            }))
            .unwrap();
            editor.set_text(spec.source.clone(), window, cx);
            let focus = editor.focus_handle(cx);
            window.focus(&focus, cx);
            editor.change_selections(editor::SelectionEffects::no_scroll(), window, cx, |s| {
                s.select_ranges([MultiBufferOffset(2)..MultiBufferOffset(6)]);
            });
            for enabled in [true, false] {
                spec.wrap = Some(enabled);
                spec.auto_indent = Some(enabled);
                spec.configure(editor, cx);
                let selection = editor
                    .selections
                    .newest::<MultiBufferOffset>(&editor.display_snapshot(cx));
                assert_eq!(selection.start.0..selection.end.0, 2..6);
                assert_eq!(editor.text(cx), "é🦀");
                assert!(focus.is_focused(window));
            }
        })
        .unwrap();
}

#[test]
fn quickjs_control_bindings_survive_a_second_frame() -> Result<()> {
    let script = Script::new(
        Arc::new(runtime::Sources::single(
            r#"
            import { div, input, editor, markdown } from "gpui-kit";
            import { ScrollHandle } from "gpui-base";
            export default class {
              init(_, cx) {
                this.focus = cx.focus_handle();
                this.focus.focus();
                this.scroll = ScrollHandle.new();
                this.scroll.scroll_to_item(1);
                this.fields = [input("🦀é"), editor("a🦀é"),
                  markdown("a🦀é", { highlights: [{ start: 1, end: 5 }] })];
              }
              render() {
                return div().track_scroll(this.scroll).h(200)
                  .on_window_mouse_move(() => {}).on_window_mouse_up("back", () => {})
                  .child(div().track_focus(this.focus).on_mouse_down("right", () => {})
                    .stop_propagation().on_key_down(() => {}).child("inner"))
                  .child(div().id("source").drag_paths(["/tmp/foo"], { on: "remote-17" })
                    .on_click(() => {}))
                  .children(this.fields.map(field => field.render()));
              }
            }
        "#,
        )),
        &Value::Null,
        "{}",
        Mode::Live,
    )?;
    for _ in 0..2 {
        let Node::Element { children, .. } = script.render("{}")? else {
            bail!("missing control tree")
        };
        assert_eq!(children.len(), 5);
    }
    Ok(())
}
