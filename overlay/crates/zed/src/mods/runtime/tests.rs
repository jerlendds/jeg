use super::*;
fn script(source: &str, props: &Value, snapshot: &str) -> Result<Script> {
    Script::new(
        Arc::new(Sources::single(source)),
        props,
        snapshot,
        Mode::Live,
    )
}
use serde_json::json;

#[test]
fn explicit_cursor_survives_click_dispatch() -> Result<()> {
    let view = script(
        r#"import { div } from "gpui-kit";
        export default class {
            render() {
                return div().id("tool").cursor(this.active ? "crosshair" : "default")
                    .on_click(() => { this.active = true; });
            }
        }"#,
        &Value::Null,
        "{}",
    )?;
    assert!(matches!(
        view.render("{}")?,
        Node::Element {
            cursor: Some(gpui::CursorStyle::Arrow),
            ..
        }
    ));
    view.click(0, "{}")?;
    assert!(matches!(
        view.render("{}")?,
        Node::Element {
            cursor: Some(gpui::CursorStyle::Crosshair),
            ..
        }
    ));
    Ok(())
}

#[test]
fn renders_project_health_and_dispatches_click() -> Result<()> {
    let summary = r#"{"diagnostics":{"errors":2,"warnings":1}}"#;
    let script = script(
        include_str!("../project-health/main.js"),
        &Value::Null,
        summary,
    )?;
    let Node::Element { children, .. } = script.render(summary)? else {
        bail!("expected an element");
    };
    assert!(matches!(&children[1], Node::Text(text) if text == "2 errors · 1 warning"));
    assert_eq!(script.click(0, summary)?[0].command, "diagnostics.open");
    let split = script.click(1, summary)?;
    assert_eq!(split[0].command, "pane.split");
    assert_eq!(
        split[0].args,
        json!({
            "direction": "right",
            "mod": "project-health",
            "props": { "inSplit": true }
        })
    );
    assert!(script.render("{}").is_err());
    Ok(())
}

#[test]
fn reuses_view_state_and_invalidates_after_click() -> Result<()> {
    let script = script(
        r#"
        import { View, div } from "gpui-kit";
        export default class Counter extends View {
          init(props) { this.count = props.start; }
          render() {
            return div().id("counter").on_click((event, cx) => {
              this.count++;
              cx.notify();
            }).child(this.count);
          }
        }"#,
        &json!({ "start": 4 }),
        "{}",
    )?;
    assert!(
        matches!(script.render("{}")?, Node::Element { children, .. }
        if matches!(&children[0], Node::Text(text) if text == "4"))
    );
    script.click(0, "{}")?;
    assert!(script.pending()?.dirty);
    assert!(
        matches!(script.render("{}")?, Node::Element { children, .. }
        if matches!(&children[0], Node::Text(text) if text == "5"))
    );
    Ok(())
}

#[test]
fn denies_unregistered_modules_and_render_time_commands() -> Result<()> {
    for name in ["std", "os", "fs", "@jeg/host", "./other.js"] {
        let source = format!("import '{name}'; export default class {{}}");
        assert!(script(&source, &Value::Null, "{}").is_err(), "{name}");
    }

    let script = script(
        r#"import { run } from "jeg";
            export default class { render() { run("diagnostics.open"); } }"#,
        &Value::Null,
        "{}",
    )?;
    assert!(script.render("{}").is_err());
    Ok(())
}

#[test]
fn large_internal_allocations_can_return_small_results() -> Result<()> {
    let script = script(
        r#"export default class {
            render() {
                this.data = "x".repeat(16 * 1024 * 1024);
                return String(this.data.length);
            }
        }"#,
        &Value::Null,
        "{}",
    )?;
    assert!(matches!(script.render("{}")?, Node::Text(text) if text == "16777216"));
    Ok(())
}

#[test]
fn aborts_unbounded_init_and_render() -> Result<()> {
    assert!(
        script(
            "while (true) {} export default class {}",
            &Value::Null,
            "{}",
        )
        .is_err()
    );

    let script = script(
        "export default class { render() { while (true) {} } }",
        &Value::Null,
        "{}",
    )?;
    assert!(script.render("{}").is_err());
    Ok(())
}

#[test]
fn imports_use_a_bounded_snapshot_with_per_copy_module_state() -> Result<()> {
    let root = tempfile::tempdir()?;
    let path = root.path();
    std::fs::create_dir(path.join("lib"))?;
    std::fs::write(
        path.join("main.js"),
        r#"
        import { next } from "./lib/counter.js";
        export default class { init(props) { this.label = props; } render() { return this.label + next(); } }
    "#,
    )?;
    std::fs::write(
        path.join("lib/counter.js"),
        r#"export { next } from "../shared.js";"#,
    )?;
    std::fs::write(
        path.join("shared.js"),
        "let n = 0; export function next() { return ++n; }",
    )?;
    let sources = Arc::new(Sources::read(path)?);
    std::fs::write(
        path.join("shared.js"),
        "throw new Error('not part of the snapshot')",
    )?;
    let first = Script::new(sources.clone(), &json!("first:"), "{}", Mode::Live)?;
    let second = Script::new(sources, &json!("second:"), "{}", Mode::Live)?;
    assert_text(&first, "first:1")?;
    assert_text(&first, "first:2")?;
    assert_text(&second, "second:1")?;
    Ok(())
}

#[test]
fn denies_private_and_out_of_root_imports_and_large_graphs() -> Result<()> {
    let parent = tempfile::tempdir()?;
    let root = parent.path().join("mod");
    std::fs::create_dir(&root)?;
    std::fs::write(parent.path().join("outside.js"), "")?;

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(parent.path().join("outside.js"), root.join("escape.js"))?;
        std::fs::write(root.join("main.js"), "import './escape.js';")?;
        assert!(
            Sources::read(&root)
                .unwrap_err()
                .to_string()
                .contains("escapes the mod root")
        );
    }

    for specifier in [
        "../outside.js",
        "@jeg/host",
        "@jeg/scope",
        "@jeg/main",
        "local/main.js",
    ] {
        std::fs::write(root.join("main.js"), format!("import '{specifier}';"))?;
        assert!(Sources::read(&root).is_err(), "{specifier}");
    }
    let mut imports = String::new();
    for n in 0..32 {
        std::fs::write(root.join(format!("dep{n}.js")), "")?;
        imports.push_str(&format!("import './dep{n}.js';\n"));
    }
    std::fs::write(root.join("main.js"), imports)?;
    assert!(
        Sources::read(&root)
            .unwrap_err()
            .to_string()
            .contains("at most 32")
    );
    Ok(())
}

#[test]
fn disallows_top_level_await_dynamic_imports_and_unbounded_microtasks() -> Result<()> {
    for source in ["await 0;", "if (false) await 0;"] {
        let awaited = script(
            &format!("{source} export default class {{}}"),
            &Value::Null,
            "{}",
        );
        assert!(
            awaited
                .err()
                .unwrap()
                .to_string()
                .contains("top-level await")
        );
    }
    let dynamic = script(
        r#"
        import "jeg";
        export default class {
          async init() { try { await import("jeg"); } catch { this.denied = true; } }
          render() { return String(this.denied); }
        }
    "#,
        &Value::Null,
        "{}",
    )?;
    assert_text(&dynamic, "true")?;
    let looping = script(
        r#"
        const loop = () => Promise.resolve().then(loop);
        export default class { init() { loop(); } }
    "#,
        &Value::Null,
        "{}",
    );
    assert!(
        looping
            .err()
            .unwrap()
            .to_string()
            .contains("microtask limit")
    );
    Ok(())
}

fn assert_text(script: &Script, expected: &str) -> Result<()> {
    assert!(matches!(script.render("{}")?, Node::Text(text) if text == expected));
    Ok(())
}

#[test]
fn fake_effects_only_run_live_jobs_with_a_fresh_visibility_snapshot() -> Result<()> {
    let source = Arc::new(Sources::single(
        r#"
        import { diagnostics } from "jeg";
        export default class {
          init(_, cx) {
            this.label = cx.checking ? "checking" : "live";
            cx.cancel(cx.task(() => { throw new Error("cancelled job ran"); }));
            cx.after(50, fresh => {
              this.label += fresh.visible ? ":visible" : ":hidden";
              this.label += ":" + diagnostics.summary().errors;
              fresh.notify();
              fresh.task(next => {
                this.label += next.visible ? ":visible" : ":hidden";
                next.notify();
              });
            });
          }
          render() { return this.label; }
        }
    "#,
    ));
    let check = Script::new(source.clone(), &Value::Null, "{}", Mode::Check)?;
    assert_text(&check, "checking")?;
    assert!(check.pending()?.jobs.is_empty());
    assert!(check.fire(2, "{}").is_err());

    let live = Script::new(source, &Value::Null, "{}", Mode::Live)?;
    let mut queue = Queue::new();
    queue.reconcile(live.pending()?.jobs, |job| job.delay());
    assert!(queue.take(1).is_none());
    assert_eq!(queue.take(2), Some(Duration::from_millis(50)));
    live.fire(2, r#"{"visible":false,"diagnostics":{"errors":3}}"#)?;
    let pending = live.pending()?;
    assert!(pending.dirty);
    queue.reconcile(pending.jobs, |job| job.delay());
    assert_text(&live, "live:hidden:3")?;
    assert_eq!(queue.take(3), Some(Duration::from_millis(16)));
    live.fire(3, r#"{"visible":true}"#)?;
    assert_text(&live, "live:hidden:3:visible")?;
    Ok(())
}

#[test]
fn deferred_continuations_cannot_reuse_a_context_and_close_is_bounded() -> Result<()> {
    let script = script(
        r#"
        export default class {
          init(_, cx) {
            this.ready = new Promise(resolve => { this.resolve = resolve; });
            this.stale = this.ready.then(() => cx.task(() => {})).then(
              () => false, error => error.message.includes("expired")
            );
            cx.after(60000, () => { throw new Error("old timer ran during close"); });
          }
          render() { return "mounted"; }
          async close(cx) {
            this.resolve();
            const [expired] = await Promise.all([this.stale, cx.sleep(25)]);
            if (!expired) throw new Error("stale context accepted a job");
            try { await cx.sleep(1); } catch (error) {
              if (error.message.includes("expired")) return;
              throw error;
            }
            throw new Error("close context survived its turn");
          }
        }
    "#,
        &Value::Null,
        "{}",
    )?;
    let now = std::cell::Cell::new(Instant::now());
    let waits = std::cell::Cell::new(0);
    futures::executor::block_on(script.finish(
        || now.get(),
        |delay| {
            assert_eq!(delay, Duration::from_millis(25));
            now.set(now.get() + delay);
            waits.set(waits.get() + 1);
            std::future::ready(())
        },
        || true,
    ))?;
    assert_eq!(waits.get(), 1);
    Ok(())
}

#[test]
fn host_commands_complete_after_the_turn_and_read_only_granted_topics() -> Result<()> {
    let script = script(
        r#"
        import { div } from "gpui-kit";
        import { commands, snapshot } from "jeg";
        export default class {
          render(cx) {
            const count = snapshot("diagnostics").errors;
            for (const topic of ["project", "not_a_topic"]) {
              let read = false;
              let subscribed = false;
              try { snapshot(topic); read = true; } catch {}
              try { cx.subscribe(topic); subscribed = true; } catch {}
              if (read || subscribed) throw new Error("ungranted topic");
            }
            return div().id("probe").on_click(async () => {
              const result = await commands.call("pane.focus", { paneId: "missing" });
              this.code = result.error.code;
            }).child(count + ":" + (this.code ?? "waiting") + ":" + commands().length);
          }
        }
        "#,
        &Value::Null,
        r#"{"host":{"diagnostics":{"errors":2,"warnings":1}},"commands":[{"id":"host.snapshot"}]}"#,
    )?;
    let snapshot =
        r#"{"host":{"diagnostics":{"errors":2,"warnings":1}},"commands":[{"id":"host.snapshot"}]}"#;
    let render = |expected| -> Result<()> {
        let Node::Element { children, .. } = script.render(snapshot)? else {
            bail!("expected an element");
        };
        assert!(matches!(&children[0], Node::Text(text) if text == expected));
        Ok(())
    };
    render("2:waiting:1")?;
    let requests = script.click(0, snapshot)?;
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].command, "pane.focus");
    assert_eq!(requests[0].args, json!({"paneId": "missing"}));
    render("2:waiting:1")?;
    script.complete(
        requests[0].ticket.unwrap(),
        &json!({"ok": false, "error": {"code": "invalid_target", "message": "Unavailable"}}),
    )?;
    render("2:invalid_target:1")?;
    Ok(())
}

#[test]
fn describes_styles_drawings_and_keys() -> Result<()> {
    let script = script(
        r##"
        import { View, canvas, icon, v_flex } from "gpui-kit";
        import { run } from "jeg";
        export default class extends View {
          render(cx) {
            return v_flex().w("50%").px(4).bg("#26272b").text_color("#ffffff80").border(1).truncate()
              .child(canvas(10, 10).line([0, 0, 10, 10], "#ffffff", { dash: [4, 3] }).rect(0, 0, 1, 1, "#5b8def").dot(1, 1, 2, "#5b8def").area([0, 0, 1, 1, 1, 0], "#5b8def"))
              .child(icon("rotate_cw")).child(cx.now);
          }
          onKey({ key }) { if (key === "x") run("view.close"); }
        }"##,
        &Value::Null,
        "{}",
    )?;
    let Node::Element { children, .. } = script.render(r#"{"now":42}"#)? else {
        bail!("expected an element");
    };
    assert!(matches!(
        &children[0],
        Node::Element {
            drawing: Some(_),
            ..
        }
    ));
    assert!(matches!(&children[1], Node::Element { glyph: Some(name), .. } if name == "rotate_cw"));
    assert!(matches!(&children[2], Node::Text(text) if text == "42"));
    assert_eq!(
        script.key("x", "{}")?.context("unhandled")?[0].command,
        "view.close"
    );
    assert!(script.key("y", "{}")?.context("unhandled")?.is_empty());
    Ok(())
}

#[test]
fn rejects_invalid_styles_and_leaves_keys_without_a_handler() -> Result<()> {
    for body in [
        r#"div().bg("red")"#,
        r##"div().bg("#12345g")"##,
        r#"div().w("wide")"#,
        r#"div().text_size(0 / 0)"#,
        r#"div().tooltip("needs an id")"#,
        r#"icon("not_an_icon")"#,
        r#"canvas(0, 10)"#,
        r##"canvas(1, 1).line([0, 0, 1], "#ffffff")"##,
    ] {
        let source = format!(
            r#"import {{ canvas, div, icon }} from "gpui-kit";
            export default class {{ render() {{ return {body}; }} }}"#
        );
        let script = script(&source, &Value::Null, "{}")?;
        assert!(script.render("{}").is_err(), "{body}");
        assert!(script.key("x", "{}")?.is_none());
    }
    Ok(())
}

#[test]
fn next_command_is_bounded_typed_and_per_copy() -> Result<()> {
    let source = r#"
        import { nextCommand } from 'jeg';
        export default class {
            render() { return JSON.stringify(nextCommand()); }
        }
    "#;
    let first = script(source, &Value::Null, "{}")?;
    let other = script(source, &Value::Null, "{}")?;
    for i in 0..33 {
        first.enqueue(&json!({"command":"jump","args":[i,false,null]}).to_string(), "{}")?;
    }
    assert_text(&other, "null")?;
    for i in 1..33 {
        assert_text(&first, &json!({"command":"jump","args":[i,false,null]}).to_string())?;
    }
    assert_text(&first, "null")
}

#[test]
fn describes_native_motion_without_frame_callbacks() -> Result<()> {
    let script = script(
        r#"
        import { View, div, icon } from "gpui-kit";
        export default class extends View {
          render() {
            return div().transition("opacity", 0, 1, 200)
              .child(icon("rotate_cw").spin(2))
              .child(div().textFrames(["a", "b"], 100))
              .child(div().loop("left", -5, 5, 500));
          }
        }"#,
        &Value::Null,
        "{}",
    )?;
    let Node::Element { motion: Some(_), children, .. } = script.render("{}")? else {
        bail!("missing transition");
    };
    assert_eq!(children.len(), 3);
    assert!(children.iter().all(|child| matches!(child, Node::Element {
        motion: Some(_), callback: None, ..
    })));
    Ok(())
}

#[test]
fn text_frames_validate_utf8_and_snapshot_input() -> Result<()> {
    let script = script(
        r#"
        import { View, div } from "gpui-kit";
        export default class extends View {
          render() {
            const limit = "😀".repeat(1024);
            for (const invalid of [[, "b"], ["a", limit + "!"], ["a", "\ud800"]]) {
              let rejected = false;
              try { div().textFrames(invalid, 16); } catch { rejected = true; }
              if (!rejected) throw new Error("Accepted invalid frame");
            }
            const frames = ["a", limit];
            const element = div().textFrames(frames, 16);
            frames.length = 0;
            return element;
          }
        }"#,
        &Value::Null,
        "{}",
    )?;
    script.render("{}")?;
    Ok(())
}

#[test]
fn color_picker_popup_renders_in_quickjs() -> Result<()> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/mods/color-picker");
    let sources = Arc::new(Sources::read(&root)?);
    let props = json!({"editor":"1","version":1,
        "match":{"raw":"#fff","color":[1,1,1,1],"start":0,"end":4}});
    let picker = Script::new(sources, &props, "{}", Mode::Live)?;
    picker.render("{}")?;
    assert_eq!(picker.click(3, "{}")?[0].command, "overlay.close");
    Ok(())
}
