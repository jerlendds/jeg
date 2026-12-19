use super::*;

#[test]
fn highlights_are_ordered_utf8_source_ranges() {
    let valid = |highlights: Value| {
        let spec: Spec = serde_json::from_value(json!({
            "id":1, "kind":"markdown", "callback":0,
            "source":"**é🦀**", "highlights":highlights
        }))
        .unwrap();
        spec.validate().is_ok()
    };
    assert!(valid(json!([2..4, 4..8])));
    assert!(!valid(json!([3..4])));
    assert!(!valid(json!([2..7])));
    assert!(!valid(json!([4..8, 2..4])));
    assert!(!valid(json!([2..8, 4..8])));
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
    let id = |tree| -> Result<usize> {
        let Node::Element { children, .. } = tree else {
            bail!("missing tree")
        };
        let Node::Element {
            control: Some(field),
            ..
        } = &children[0]
        else {
            bail!("missing field")
        };
        Ok(field.id)
    };
    let first = id(script.render("{}")?)?;
    script.event(Some(0), "{}", json!({"value":"é🦀","selection":2..6}))?;
    assert_eq!(first, id(script.render("{}")?)?);
    script.click(1, "{}")?;
    script.event(Some(0), "{}", json!({"value":"stale","selection":null}))?;
    assert!(matches!(script.render("{}")?, Node::Text(t) if t == "é🦀:2-6:closed"));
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
