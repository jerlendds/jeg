use super::*;
use anyhow::Result;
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
            active.size(active.layout.root.find("present").unwrap()).px,
            Some(500.)
        );
        assert!(!active.hidden(active.layout.root.find("missing").unwrap()));
        assert_eq!(
            active.selected(active.layout.root.find("stack").unwrap()),
            Some("missing")
        );

        source["root"]["children"][1]["children"][0]["size"]["px"] = json!(325);
        apply(path, Some(&source), cx).unwrap();
        let active = Layouts::active(cx).unwrap();
        assert_eq!(
            active.size(active.layout.root.find("present").unwrap()).px,
            Some(325.)
        );
        assert_eq!(
            active.selected(active.layout.root.find("stack").unwrap()),
            Some("missing")
        );

        source["root"]["children"][1]["children"][0]["size"]["px"] = json!(250);
        apply(path, Some(&source), cx).unwrap();
        let active = Layouts::active(cx).unwrap();
        assert_eq!(
            active.size(active.layout.root.find("present").unwrap()).px,
            Some(250.)
        );
        execute("layout.switch", json!({"name":"native"}), cx).unwrap();
        assert!(Layouts::active(cx).is_none());
    });
}

#[gpui::test]
fn stock_rescue_clone_and_reset_preserve_files_and_restart_state(cx: &mut gpui::TestAppContext) {
    let root = tempfile::tempdir().unwrap();
    let layouts = root.path().join("layouts");
    let path = Path::new("layouts/stock.json");
    let read_stock =
        || serde_json::from_slice::<Value>(&fs::read(layouts.join("stock.json")).unwrap()).unwrap();
    let options = layouts.join(".state/stock.options.json");
    cx.update(|cx| {
        init(Some(layouts.clone()), cx);
        apply(path, Some(&read_stock()), cx).unwrap();
        execute("layout.switch", json!({"name":"stock"}), cx).unwrap();
        execute("layout.resize", json!({"id":"right","px":410}), cx).unwrap();
        fs::write(&options, r#"{"compact":true}"#).unwrap();
        execute("layout.clone", json!({"name":"stock","as":"personal"}), cx).unwrap();
        assert_eq!(Layouts::active(cx).unwrap().name, "personal");
        assert_eq!(
            fs::read_to_string(layouts.join(".state/personal.options.json")).unwrap(),
            r#"{"compact":true}"#
        );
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
        assert_eq!(
            active.size(active.layout.root.find("right").unwrap()).px,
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
