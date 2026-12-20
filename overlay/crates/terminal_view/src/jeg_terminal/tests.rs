use super::*;

#[test]
fn bounds_and_history_coordinates() {
    let mut content = Content::default();
    content.screen_lines = 10;
    content.columns = 20;
    content.display_offset = 3;
    assert_eq!(
        viewport_point(&content, &json!([0, 19])),
        Some(Point::new(-3, 19))
    );
    assert_eq!(
        viewport_point(&content, &json!([9, 0])),
        Some(Point::new(6, 0))
    );
    for point in [json!([10, 0]), json!([0, 20]), json!([-1, 0]), json!([0])] {
        assert!(viewport_point(&content, &point).is_none());
    }
}

#[test]
fn search_wraps_in_both_directions() {
    let ranges = [0, 4].map(|col| Range::new(Point::new(0, col), Point::new(0, col + 2)));
    assert_eq!(next_match(&ranges, None, false), Some(0));
    assert_eq!(next_match(&ranges, Some(ranges[0].end()), false), Some(1));
    assert_eq!(next_match(&ranges, Some(ranges[1].end()), false), Some(0));
    assert_eq!(next_match(&ranges, Some(ranges[0].end()), true), Some(1));
    assert_eq!(next_match(&[], None, true), None);
}

#[test]
fn application_background_has_hysteresis() {
    let bg = Color::Indexed(2);
    let sample = |n, previous| dominant(std::iter::repeat_n(bg, n), 100, previous);
    assert_eq!(sample(54, None), None);
    assert_eq!(sample(55, None), Some(bg));
    assert_eq!(sample(45, Some(bg)), Some(bg));
    assert_eq!(sample(44, Some(bg)), None);
    assert_eq!(
        dominant(
            [Color::Named(terminal::NamedColor::Background)].into_iter(),
            1,
            None
        ),
        None
    );
}

#[test]
fn strong_rtl_cells_can_be_shaped_separately() {
    assert!(is_rtl('א'));
    assert!(is_rtl('ب'));
    assert!(!is_rtl('7'));
    assert!(!is_rtl('界'));
}

#[test]
fn reject_invalid_geometry() {
    assert!(Style::default().valid());
    for style in [
        json!({"scale":0}),
        json!({"padding":-1}),
        json!({"contrast":30}),
        json!({"opacity":2}),
    ] {
        assert!(!serde_json::from_value::<Style>(style).unwrap().valid());
    }
}

#[gpui::test]
async fn grid_selection_and_focused_input(cx: &mut gpui::TestAppContext) {
    use crate::tests::{add_display_only_terminal, init_test_with_window};
    let (project, _workspace, handle) = init_test_with_window(cx).await;
    let (_, terminal, view) = add_display_only_terminal(&project, handle, true, false, cx);
    let mut cx = gpui::VisualTestContext::from_window(handle.into(), cx);
    let send = |command: &str, args: Value, cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            view.update(cx, |view, cx| view.jeg_command(command, &args, window, cx))
        })
    };
    let write = |text: &str, cx: &mut gpui::VisualTestContext| {
        cx.update(|window, cx| {
            terminal.update(cx, |t, cx| {
                t.write_output(text.as_bytes(), cx);
                t.sync(MouseInputMode::ReportToTerminal, window, cx);
            })
        });
    };
    cx.simulate_resize(gpui::size(px(900.), px(600.)));
    cx.run_until_parked();
    let initial = send("terminal.snapshot", json!({}), &mut cx).unwrap();
    assert!(
        send(
            "terminal.style",
            json!({"style":{"padding":8,"scale":1.5,"scrollbar":false}}),
            &mut cx
        )
        .is_some()
    );
    cx.run_until_parked();
    write("\x1b[2J\x1b[HA界B", &mut cx);
    let grid = send("terminal.snapshot", json!({}), &mut cx).unwrap();
    // Resizing can push blank lines into history before the first write.
    let first = grid["history"].as_u64().unwrap();
    let rows = send("terminal.rows", json!({"from":first,"count":1}), &mut cx).unwrap();
    assert_eq!(rows[0]["line"], first);
    assert_eq!(rows[0]["cells"], grid["rows"][0]["cells"]);
    assert_eq!(grid["focused"], true);
    assert_eq!(grid["alternate"], false);
    assert!(grid["cellWidth"].as_f64().unwrap() > initial["cellWidth"].as_f64().unwrap());
    assert_eq!(grid["rows"][0]["cells"][1], json!([1, 2, "界"]));
    assert_eq!(grid["rows"][0]["cells"][2], json!([3, 1, "B"]));
    send(
        "terminal.select",
        json!({"anchor":[0,3],"head":[0,0]}),
        &mut cx,
    )
    .unwrap();
    write("", &mut cx);
    terminal.read_with(&cx, |t, _| assert_eq!(t.selection_text(), Some("A界B")));
    send("terminal.copy", json!({}), &mut cx).unwrap();
    write("", &mut cx);
    cx.update(|_, cx| {
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().as_deref(),
            Some("A界B")
        )
    });
    send("terminal.key", json!({"key":"a"}), &mut cx).unwrap();
    terminal.update(&mut cx, |t, _| {
        assert_eq!(t.take_input_log().last().unwrap(), b"a")
    });
    send("terminal.right_click", json!({"to":"program"}), &mut cx).unwrap();
    terminal.read_with(&cx, |t, _| assert!(t.program_right_click));
    send("terminal.right_click", json!({"to":"menu"}), &mut cx).unwrap();
    terminal.read_with(&cx, |t, _| assert!(!t.program_right_click));
    cx.update(|_, cx| {
        let image = gpui::Image::from_bytes(gpui::ImageFormat::Png, vec![1]);
        cx.write_to_clipboard(gpui::ClipboardItem::new_image(&image));
    });
    send("terminal.paste_image", json!({}), &mut cx).unwrap();
    terminal.update(&mut cx, |t, _| {
        assert_eq!(t.take_input_log().last().unwrap(), b"\x16")
    });
    let cols = grid["columns"].as_u64().unwrap() as usize;
    write(&format!("\x1b[H{}b", "a".repeat(cols)), &mut cx);
    let wrapped = send("terminal.snapshot", json!({}), &mut cx).unwrap();
    assert_eq!(wrapped["rows"][0]["wrap"], true);
    let rows = send(
        "terminal.rows",
        json!({"from":wrapped["history"],"count":1}),
        &mut cx,
    )
    .unwrap();
    assert_eq!(rows[0]["wrap"], true);
    send(
        "terminal.select",
        json!({"anchor":[1,0],"head":[0,cols-1]}),
        &mut cx,
    )
    .unwrap();
    write("", &mut cx);
    terminal.read_with(&cx, |t, _| assert_eq!(t.selection_text(), Some("ab")));
    write("\x1b[2J\x1b[Htest test", &mut cx);
    let mut hits = Vec::new();
    for args in [json!({"query":"test"}), json!({}), json!({"reverse":true})] {
        send("terminal.search", args, &mut cx).unwrap();
        cx.run_until_parked();
        write("", &mut cx);
        terminal.read_with(&cx, |t, _| {
            assert_eq!(t.selection_text(), Some("test"));
            hits.push(t.selection_head.unwrap());
        });
    }
    assert_ne!(hits[0], hits[1]);
    assert_eq!(hits[0], hits[2]);
    write("\x1b[H界e\u{301}\r\n", &mut cx);
    let marker = send("terminal.snapshot", json!({}), &mut cx).unwrap()["history"].clone();
    write(&"history\r\n".repeat(150), &mut cx);
    let rows = send("terminal.rows", json!({"from":marker,"count":999}), &mut cx).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 128);
    assert_eq!(rows[0]["cells"][0], json!([0, 2, "界"]));
    assert_eq!(rows[0]["cells"][1], json!([2, 1, "e\u{301}"]));
    send("terminal.scroll", json!({"lines":-3}), &mut cx).unwrap();
    write("", &mut cx);
    assert_eq!(
        send("terminal.snapshot", json!({}), &mut cx).unwrap()["offset"],
        3
    );
    send("terminal.scroll", json!({"lines":3}), &mut cx).unwrap();
    write("", &mut cx);
    write("\x1b[?1049h\x1b[?2004h", &mut cx);
    let alt = send("terminal.snapshot", json!({}), &mut cx).unwrap();
    assert_eq!(alt["alternate"], true);
    assert_eq!(alt["history"], 0);
    assert!(send("terminal.scroll", json!({"lines":-1}), &mut cx).is_none());
    assert!(send("terminal.paste", json!({"text":"\x1b"}), &mut cx).is_none());
    send("terminal.paste", json!({"text":"hello"}), &mut cx).unwrap();
    terminal.update(&mut cx, |t, _| {
        assert_eq!(
            t.take_input_log().last().unwrap(),
            b"\x1b[200~hello\x1b[201~"
        )
    });
    write("\x1b[?1049l", &mut cx);
    assert_eq!(
        send("terminal.snapshot", json!({}), &mut cx).unwrap()["alternate"],
        false
    );
}
