use super::*;

fn distribution() -> Files {
    let mut files = Files::new();
    for (name, value) in [
        (
            "package.json",
            json!({"version":1,"id":"demo","mods":["notes"],"layouts":["stock"],"effects":["HTTP GET","process: git","read files"]}),
        ),
        (
            "mods/notes/mod.json",
            json!({"name":"Notes","permissions":["files.read","effects.run"],
                "link_handlers":[{"kind":"url","pattern":"example","action":"pass"}]}),
        ),
        (
            "layouts/stock.json",
            json!({"title":"Demo","root":{"id":"stack","type":"stack","children":[{"id":"editor","type":"block","content":{"tab":"active"}}],"header":{"mod":"notes","props":{"asset":"mods/notes/icon.txt","selfOverlay":"notes","layout":"stock"}}}}),
        ),
        (
            "keys.json",
            json!({"f8":{"mod":"notes","command":"jump"},"f9":{"mod":"notes","command":"show"}}),
        ),
    ] {
        files.insert(name.into(), serde_json::to_vec(&value).unwrap());
    }
    files.insert("mods/notes/main.js".into(), b"// fixture".to_vec());
    files.insert("mods/notes/icon.txt".into(), b"icon".to_vec());
    files.insert("RECIPE.md".into(), b"throw new Error()".to_vec());
    files
}

fn check(path: &Path) -> Result<Value> {
    ensure!(
        fs::read(path.join("main.js"))? == b"// fixture" && !path.join("RECIPE.md").exists(),
        "unexpected code"
    );
    Ok(Value::Null)
}

#[test]
fn folder_and_download_round_trip() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let folder = temp.path().join("author");
    for (name, data) in distribution() {
        let path = folder.join(name);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, data)?;
    }
    let download = temp.path().join("demo.jeg");
    archive::export(&download, &archive::load(&folder)?)?;
    let root = temp.path().join("profile");
    fs::create_dir_all(root.join("mods/notes"))?;
    fs::create_dir_all(root.join("layouts"))?;
    fs::write(root.join("layouts/stock.json"), "original")?;
    fs::write(
        root.join(catalog::GRANTS_FILE),
        r#"{"notes-2":["files.read","effects.run"]}"#,
    )?;
    fs::write(root.join("keys.json"), r#"{"global":{"f8":"app.palette"}}"#)?;
    let plan = plan(&root, archive::load(&download)?)?;
    assert_eq!(
        plan.review["requests"]["notes-3"]["permissions"][0],
        "files.read"
    );
    assert_eq!(
        plan.review["requests"]["notes-3"]["permissions"][2],
        "terminal.links"
    );
    assert_eq!(plan.review["authorDeclaredEffects"][0], "HTTP GET");
    install::apply(&root, plan, |q| Ok(!q.starts_with("Replace")), check)?;
    let layout: Value = serde_json::from_slice(&fs::read(root.join("layouts/stock-2.json"))?)?;
    assert_eq!(
        layout["root"]["header"],
        json!({"mod":"notes-3","props":{"asset":"mods/notes-3/icon.txt","selfOverlay":"notes-3","layout":"stock-2"}})
    );
    assert!(
        catalog::Catalog::read(&root).mods["notes-3"]
            .source
            .is_none()
    );
    let keys = config::read(&root, Path::new("keys.json"))?.unwrap();
    assert_eq!(keys["global"]["f8"], "app.palette");
    assert_eq!(keys["global"]["f9"]["mod"], "notes-3");
    fs::write(root.join("mods/notes-3/user.txt"), "keep")?;
    install::remove(&root, "demo")?;
    assert!(root.join("mods/notes-3/user.txt").exists());
    assert!(!root.join("layouts/stock-2.json").exists());
    assert_eq!(fs::read(root.join("layouts/stock.json"))?, b"original");
    assert_eq!(
        config::read(&root, Path::new("keys.json"))?,
        Some(json!({"global":{"f8":"app.palette"}}))
    );
    Ok(())
}

#[test]
fn failed_check_leaves_no_staging_or_install() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let p = plan(root, distribution())?;
    assert!(install::apply(root, p, |_| Ok(true), |_| bail!("invalid script")).is_err());
    assert_eq!(fs::read_dir(root.join(".packages"))?.count(), 0);
    for name in ["mods", "layouts", "keys.json"] {
        assert!(!root.join(name).exists());
    }
    Ok(())
}

#[test]
fn reject_unsafe_downloads() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("download");
    for name in [
        "../escape",
        "/absolute",
        "mods/a/../../b",
        "C:/outside",
        "a\\b",
        "mods/aux.txt",
        "mods//a",
        "mods/.hidden",
    ] {
        fs::write(&path, serde_json::to_vec(&json!([[name, []]]))?)?;
        assert!(archive::load(&path).is_err(), "{name}");
    }
    Ok(())
}

#[test]
fn clone_is_new_and_unapproved() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let original = root.join("mods/notes");
    fs::create_dir_all(&original)?;
    fs::write(original.join("main.js"), "source")?;
    fs::write(original.join("mod.json"), "{}")?;
    clone_mod(root, "notes", "notes-copy")?;
    assert_eq!(
        fs::read_to_string(root.join("mods/notes-copy/main.js"))?,
        "source"
    );
    assert!(!catalog::grants(root)?.contains_key("notes-copy"));
    assert!(clone_mod(root, "notes", "notes-copy").is_err());
    assert!(clone_mod(root, "notes", "../other").is_err());
    Ok(())
}

#[test]
fn github_tree_is_scoped_and_fails_closed() -> Result<()> {
    let url = "https://github.com/user/repo/tree/main/kits/demo";
    let blob = "a".repeat(40);
    let tree = serde_json::to_vec(&json!({"truncated":false,"tree":[
        {"path":"kits/demo-other/link","mode":"120000","sha":blob},
        {"path":"kits/demo/RECIPE.md","mode":"100644","size":4,"sha":blob}
    ]}))?;
    let files = github::load(url, |path, limit| {
        if path == "user/repo/git/trees/main?recursive=1" {
            return Ok(tree.clone());
        }
        assert_eq!(path, format!("user/repo/git/blobs/{blob}"));
        assert_eq!(limit, 4);
        Ok(b"demo".to_vec())
    })?;
    assert_eq!(files["RECIPE.md"], b"demo");
    assert_eq!(files.len(), 2);
    assert!(
        github::load(url, |path, _| {
            if path.contains("/blobs/") {
                bail!("disconnected")
            }
            Ok(tree.clone())
        })
        .is_err()
    );
    for bad in [
        "https://github.com.evil/user/repo",
        "https://github.com/user/repo/tree/main/../demo",
    ] {
        assert!(github::load(bad, |_, _| panic!("unexpected request")).is_err());
    }
    Ok(())
}
