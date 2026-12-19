use super::*;

fn stroke(key: &str) -> Result<gpui::Keystroke> {
    let os = if cfg!(target_os = "macos") {
        gpui::OperatingSystem::Mac
    } else if cfg!(windows) {
        gpui::OperatingSystem::Windows
    } else {
        gpui::OperatingSystem::Linux
    };
    ensure!(
        key.split_whitespace().count() == 1 && key.trim() == key,
        "expected one keystroke"
    );
    gpui::Keystroke::parse_with_os(key, os).map_err(|_| anyhow::anyhow!("invalid key {key}"))
}

pub(super) fn validate_keys(keys: &Value) -> Result<()> {
    let entries = keys.as_object().context("expected keystroke map")?;
    ensure!(entries.len() <= 128, "too many suggestions");
    let mut seen = std::collections::HashSet::new();
    for (key, target) in entries {
        ensure!(seen.insert(stroke(key)?), "duplicate shortcut {key}");
        let object = target.as_object().context("expected mod command")?;
        ensure!(
            object
                .keys()
                .all(|k| matches!(k.as_str(), "mod" | "command" | "args"))
                && target["mod"].as_str().is_some_and(catalog::valid_id)
                && target["command"]
                    .as_str()
                    .is_some_and(|c| !c.trim().is_empty() && c.len() <= 256)
                && target["args"].to_string().len() <= 16384,
            "invalid mod command"
        );
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct Receipt {
    mods: Vec<String>,
    layouts: Vec<String>,
    before: Option<Value>,
    after: Option<Value>,
}

fn directory(path: &Path) -> Result<()> {
    fs::create_dir_all(path)?;
    ensure!(
        path.symlink_metadata()?.is_dir(),
        "expected real directory {path:?}"
    );
    Ok(())
}

fn merge(
    before: &Option<Value>,
    keys: &Value,
    ask: fn(&str) -> Result<bool>,
) -> Result<Option<Value>> {
    if keys == &json!({}) || !ask("Apply suggested global bindings?")? {
        return Ok(None);
    }
    let mut result = before.clone().unwrap_or_else(|| json!({"defaults":1}));
    if result == json!({"defaults":1}) || result == json!({"defaults":1,"global":{}}) {
        result["global"] = json!({"secondary-shift-f12":"app.palette"});
    }
    let global = result
        .as_object_mut()
        .context("invalid keys")?
        .entry("global")
        .or_insert(json!({}))
        .as_object_mut()
        .context("invalid global keys")?;
    for (key, target) in keys.as_object().unwrap() {
        let incoming = stroke(key)?;
        let mut matching = Vec::new();
        for current in global.keys() {
            if stroke(current)? == incoming {
                matching.push(current.clone());
            }
        }
        ensure!(matching.len() <= 1, "ambiguous existing shortcut {key}");
        let binding = matching.pop().unwrap_or_else(|| key.clone());
        if let Some(old) = global.get(&binding) {
            if !ask(&format!("Replace {binding} ({old}) with {target}?"))? {
                continue;
            }
        }
        global.insert(binding, target.clone());
    }
    ensure!(
        serde_json::to_vec(&result)?.len() <= 1 << 20,
        "keys too large"
    );
    Ok(Some(result))
}

fn set_keys(
    root: &Path,
    stage: &Path,
    expected: &Option<Value>,
    new: &Option<Value>,
) -> Result<()> {
    ensure!(
        &config::read(root, Path::new(config::KEYS_FILE))? == expected,
        "keys changed during install"
    );
    let path = root.join(config::KEYS_FILE);
    if let Some(value) = new {
        let temp = stage.join("new-keys");
        write_new(&temp, &serde_json::to_vec(value)?)?;
        fs::rename(temp, path)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}

pub(super) fn apply(
    root: &Path,
    plan: Plan,
    ask: fn(&str) -> Result<bool>,
    check: fn(&Path) -> Result<Value>,
) -> Result<Value> {
    let packages = root.join(".packages");
    directory(&packages)?;
    let receipt = packages.join(&plan.id);
    ensure!(!receipt.try_exists()?, "package already installed");
    let stage = packages.join(format!(".stage-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&stage)?;
    let mut created = Vec::new();
    let result = (|| -> Result<Value> {
        let mut mods = BTreeSet::new();
        let mut layouts = Vec::new();
        for (name, data) in &plan.files {
            let path = stage.join(name);
            fs::create_dir_all(path.parent().unwrap())?;
            write_new(&path, data)?;
            if name.starts_with("mods/") {
                mods.insert(name.split('/').nth(1).unwrap().to_owned());
            } else {
                layouts.push(name.clone());
            }
        }
        for id in &mods {
            check(&stage.join("mods").join(id))?;
        }
        let before = config::read(root, Path::new(config::KEYS_FILE))?;
        let after = merge(&before, &plan.keys, ask)?;
        let record = Receipt {
            mods: mods.into_iter().collect(),
            layouts,
            before,
            after,
        };
        write_new(&stage.join("receipt.json"), &serde_json::to_vec(&record)?)?;
        let grants = catalog::grants(root)?;
        for id in &record.mods {
            ensure!(!grants.contains_key(id), "grant changed during review");
            directory(&root.join("mods"))?;
            let dest = root.join("mods").join(id);
            fs::create_dir(&dest)?;
            created.push(dest);
        }
        directory(&root.join("layouts"))?;
        // Keep independent originals for conservative uninstall.
        for (name, data) in &plan.files {
            let dest = root.join(name);
            fs::create_dir_all(dest.parent().unwrap())?;
            write_new(&dest, data)?;
            if name.starts_with("layouts/") {
                created.push(dest);
            }
        }
        fs::rename(&stage, &receipt)?;
        if record.after.is_some() {
            if let Err(error) = set_keys(root, &receipt, &record.before, &record.after) {
                let _ = fs::remove_dir_all(&receipt);
                return Err(error);
            }
        }
        Ok(json!({"installed":plan.id,"review":plan.review}))
    })();
    if result.is_err() {
        for path in created {
            if path.is_dir() {
                let _ = fs::remove_dir_all(path);
            } else {
                let _ = fs::remove_file(path);
            }
        }
        let _ = fs::remove_dir_all(stage);
    }
    result
}

pub(super) fn remove(root: &Path, id: &str) -> Result<Value> {
    archive::component(id)?;
    ensure!(catalog::valid_id(id), "invalid ID");
    let packages = root.join(".packages");
    let receipt = packages.join(id);
    for dir in [&packages, &receipt] {
        ensure!(
            dir.symlink_metadata()?.is_dir(),
            "invalid receipt directory"
        );
    }
    let record: Receipt =
        serde_json::from_str(&catalog::read_file(&receipt.join("receipt.json"), 4 << 20)?)?;
    let mut kept = Vec::new();
    for name in record.layouts {
        let file = name.strip_prefix("layouts/").context("invalid layout")?;
        archive::component(file)?;
        let stem = file.strip_suffix(".json").context("invalid layout")?;
        ensure!(
            catalog::valid_id(stem) && !matches!(stem, "stock" | "jeg-main" | "jeg-terminal"),
            "protected layout"
        );
        let dest = root.join(&name);
        if root
            .join("layouts")
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir())
            && dest.symlink_metadata().is_ok_and(|m| m.is_file())
            && fs::read(&dest)? == fs::read(receipt.join(&name))?
        {
            fs::remove_file(dest)?;
        } else {
            kept.push(name);
        }
    }
    for id in record.mods {
        archive::component(&id)?;
        ensure!(
            catalog::valid_id(&id) && id != catalog::BUILTIN_ID && id != super::super::chrome::ID,
            "protected mod"
        );
        let name = format!("mods/{id}");
        let dest = root.join(&name);
        let original = archive::load(&receipt.join(&name))?;
        if root
            .join("mods")
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir())
            && dest.symlink_metadata().is_ok_and(|m| m.is_dir())
            && archive::load(&dest).is_ok_and(|files| files == original)
        {
            fs::remove_dir_all(dest)?;
        } else {
            kept.push(name);
        }
    }
    if record.after.is_some() {
        if config::read(root, Path::new(config::KEYS_FILE))? == record.after {
            set_keys(root, &receipt, &record.after, &record.before)?;
        } else {
            kept.push(config::KEYS_FILE.into());
        }
    }
    fs::remove_dir_all(receipt)?;
    Ok(json!({"uninstalled":id,"preserved":kept}))
}
