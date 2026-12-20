//! Explicit sharing. Package metadata never enters the script loader.
use super::{catalog, cli, config};
use anyhow::{Context as _, Result, bail, ensure};
use archive::Files;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

mod archive;
mod github;
mod install;
#[cfg(test)]
mod tests;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    version: u32,
    id: String,
    #[serde(default)]
    mods: Vec<String>,
    #[serde(default)]
    layouts: Vec<String>,
    effects: Vec<String>,
}

type Names = BTreeMap<String, String>;

fn allocate(ids: &[String], dir: &Path, ext: &str, mut used: BTreeSet<String>) -> Result<Names> {
    if dir.try_exists()? {
        ensure!(dir.symlink_metadata()?.is_dir(), "invalid destination");
        for entry in fs::read_dir(dir)? {
            let name = entry?.file_name().to_string_lossy().to_ascii_lowercase();
            if let Some(id) = name.strip_suffix(ext) {
                used.insert(id.into());
            }
        }
    }
    let mut names = Names::new();
    for id in ids {
        archive::component(id)?;
        ensure!(
            catalog::valid_id(id) && !names.contains_key(id),
            "invalid or duplicate ID {id}"
        );
        let mut next = id.clone();
        for n in 2..=9999 {
            if !used.contains(&next) {
                break;
            }
            next = format!("{}-{n}", &id[..id.len().min(59)]);
        }
        ensure!(used.insert(next.clone()), "no available ID");
        names.insert(id.clone(), next);
    }
    Ok(names)
}

// Only structured references are portable. Never search/replace executable source.
fn rewrite(value: &mut Value, mods: &Names, layouts: &Names, source: &Files) -> Result<()> {
    match value {
        Value::Array(items) => {
            for item in items {
                rewrite(item, mods, layouts, source)?
            }
        }
        Value::Object(fields) => {
            for (key, item) in fields {
                if let Some(id) = item.as_str() {
                    let names = match key.as_str() {
                        "mod" | "selfOverlay" => mods,
                        "layout" => layouts,
                        "asset" if id.starts_with("mods/") => {
                            ensure!(source.contains_key(id), "missing asset {id}");
                            let (owner, path) = id[5..].split_once('/').context("invalid asset")?;
                            for part in path.split('/') {
                                archive::component(part)?;
                            }
                            *item = json!(format!(
                                "mods/{}/{path}",
                                mods.get(owner).context("missing asset owner")?
                            ));
                            continue;
                        }
                        _ => continue,
                    };
                    *item = json!(
                        names
                            .get(id)
                            .with_context(|| format!("missing {key} dependency {id}"))?
                    );
                } else {
                    rewrite(item, mods, layouts, source)?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

// Freeze inferred IDs before export so moving an archive cannot change its identity.
fn normalize(files: &mut Files, id: &str) -> Result<()> {
    archive::component(id)?;
    if let Some(layout) = files.remove("layout.json") {
        ensure!(
            !files.keys().any(|p| p.starts_with("layouts/")),
            "ambiguous layout"
        );
        files.insert(format!("layouts/{id}.json"), layout);
    }
    let mods: Vec<_> = files
        .keys()
        .filter_map(|p| p.strip_prefix("mods/")?.strip_suffix("/mod.json"))
        .collect();
    let layouts: Vec<_> = files
        .keys()
        .filter_map(|p| p.strip_prefix("layouts/")?.strip_suffix(".json"))
        .collect();
    let manifest = json!({"version":1,"id":id,"mods":mods,"layouts":layouts,
        "effects":["Undeclared. Inspect the recipe and scripts before installing."]});
    files.insert("package.json".into(), serde_json::to_vec(&manifest)?);
    ensure!(files.len() <= 512, "too many files");
    Ok(())
}

struct Plan {
    files: Files,
    review: Value,
    keys: Value,
    id: String,
}

fn plan(root: &Path, mut source: Files) -> Result<Plan> {
    let mut take = |name: &str| {
        source
            .remove(name)
            .with_context(|| format!("missing {name}"))
    };
    let package: Package = serde_json::from_slice(&take("package.json")?)?;
    archive::component(&package.id)?;
    ensure!(
        package.version == 1
            && catalog::valid_id(&package.id)
            && !(package.mods.is_empty() && package.layouts.is_empty()),
        "invalid package"
    );
    let recipe = String::from_utf8(take("RECIPE.md")?)?;
    ensure!(!recipe.trim().is_empty(), "empty recipe");
    let mut grants: BTreeSet<_> = catalog::grants(root)?.into_keys().collect();
    grants.insert(catalog::BUILTIN_ID.into());
    grants.insert(super::chrome::ID.into());
    grants.extend(
        super::chrome::SLOTS
            .iter()
            .map(|&(name, _)| name.to_owned()),
    );
    ensure!(
        catalog::mod_dirs(root)?.len() + package.mods.len() <= catalog::MAX_DISK_MODS,
        "mod catalog capacity exceeded"
    );
    let mods = allocate(&package.mods, &root.join("mods"), "", grants)?;
    let layouts = allocate(
        &package.layouts,
        &root.join("layouts"),
        ".json",
        ["stock", "jeg-main", "jeg-terminal"]
            .map(String::from)
            .into(),
    )?;
    let mut files = Files::new();
    let mut requests = BTreeMap::new();
    let mut effects = BTreeMap::new();
    for (old, new) in &mods {
        let manifest = source
            .get(&format!("mods/{old}/mod.json"))
            .context("missing mod.json")?;
        ensure!(
            manifest.len() <= catalog::MAX_MANIFEST_BYTES as usize
                && source.contains_key(&format!("mods/{old}/main.js")),
            "missing main.js or oversized manifest"
        );
        let parsed = catalog::parse_manifest(old, std::str::from_utf8(manifest)?)?;
        if parsed.permissions.contains(&catalog::Permission::Effects) {
            effects.insert(
                new,
                "Network GET or process execution via separately configured local profiles",
            );
        }
        let mut request = serde_json::from_slice::<Value>(manifest)?;
        request["permissions"] = json!(parsed.permissions);
        requests.insert(new, request);
    }
    let mut slots = mods.clone();
    for builtin in [catalog::BUILTIN_ID, super::chrome::ID]
        .into_iter()
        .chain(super::chrome::SLOTS.iter().map(|&(name, _)| name))
    {
        slots
            .entry(builtin.into())
            .or_insert_with(|| builtin.into());
    }
    for (old, new) in &layouts {
        let mut layout: Value = serde_json::from_slice(
            &source
                .remove(&format!("layouts/{old}.json"))
                .context("missing layout")?,
        )?;
        rewrite(&mut layout, &slots, &layouts, &source)?;
        workspace::jeg_layout::Layout::parse(layout.clone(), new)?.validate()?;
        let data = serde_json::to_vec_pretty(&layout)?;
        ensure!(data.len() <= 1 << 20, "oversized layout");
        files.insert(format!("layouts/{new}.json"), data);
    }
    let keys: Value =
        serde_json::from_slice(&source.remove("keys.json").unwrap_or_else(|| b"{}".to_vec()))?;
    let keys = install::suggestions(keys, &mods, &layouts, &source)?;
    let preview = source.remove("preview.png");
    if let Some(png) = &preview {
        ensure!(
            png.starts_with(b"\x89PNG\r\n\x1a\n"),
            "expected PNG preview"
        );
    }
    for (name, data) in source {
        let (id, path) = name
            .strip_prefix("mods/")
            .and_then(|p| p.split_once('/'))
            .context("unexpected package file")?;
        let new = mods.get(id).context("undeclared mod")?;
        files.insert(format!("mods/{new}/{path}"), data);
    }
    let review = json!({"package":package.id,"mods":mods,"layouts":layouts,"requests":requests,
        "hostEffects":effects,"authorDeclaredEffects":package.effects,"recipe":recipe,"previewBytes":preview.as_ref().map(Vec::len),
        "suggestions":keys.get("global").cloned().unwrap_or_else(|| json!({})),"suggestedSections":keys,"files":files.keys().collect::<Vec<_>>(),
        "warning":"Checks execute untrusted JavaScript in QuickJS. No OS sandbox. No grants or layout activation. Keys may override native shortcuts."});
    Ok(Plan {
        files,
        review,
        keys,
        id: package.id,
    })
}

fn confirm(prompt: &str) -> Result<bool> {
    eprintln!("{prompt} Type yes to approve.");
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    Ok(line.trim() == "yes")
}

pub(super) fn run(args: impl Iterator<Item = OsString>, root: &Path) -> Result<Value> {
    let mut args = args.peekable();
    let profile;
    let root = if args.peek().is_some_and(|v| v == "--profile") {
        args.next();
        profile = PathBuf::from(args.next().context("expected profile")?).join("config");
        profile.as_path()
    } else {
        root
    };
    let action = args
        .next()
        .context("expected review, preview, install, export or uninstall")?;
    let input = PathBuf::from(
        args.next()
            .context("expected package path or installed ID")?,
    );
    let output = if action == "export" || action == "preview" {
        Some(PathBuf::from(args.next().context("expected output path")?))
    } else {
        None
    };
    ensure!(args.next().is_none(), "unexpected argument");
    if action == "uninstall" {
        return install::remove(root, input.to_str().context("invalid ID")?);
    }
    let source = if let Some(url) = input.to_str().filter(|s| s.starts_with("https://")) {
        github::load(url, github::get)?
    } else {
        let mut files = archive::load(&input)?;
        if input.is_dir() && !files.contains_key("package.json") {
            let path = input.canonicalize()?;
            normalize(
                &mut files,
                path.file_name()
                    .and_then(|s| s.to_str())
                    .context("missing folder ID")?,
            )?;
        }
        files
    };
    let plan = plan(root, source.clone())?;
    match action.to_str() {
        Some("review") => Ok(plan.review),
        Some("preview") => {
            let output = output.unwrap();
            ensure!(
                output.extension().is_some_and(|e| e == "png"),
                "expected .png output"
            );
            write_new(&output, source.get("preview.png").context("no preview")?)?;
            Ok(json!({"preview":output}))
        }
        Some("export") => {
            archive::export(&output.unwrap(), &source)?;
            Ok(plan.review)
        }
        Some("install") => {
            eprintln!("{}", serde_json::to_string_pretty(&plan.review)?);
            ensure!(
                confirm("Trust this package, run checks and install if valid?")?,
                "cancelled"
            );
            install::apply(root, plan, confirm, cli::check)
        }
        _ => bail!("unknown package operation"),
    }
}

fn write_new(path: &Path, data: &[u8]) -> Result<()> {
    let mut file = fs::File::create_new(path)?;
    if let Err(error) = file.write_all(data) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(error.into());
    }
    Ok(())
}

/// A local duplicate gets its own identity and must go through grant review.
pub(super) fn clone_mod(root: &Path, name: &str, dest: &str) -> Result<()> {
    ensure!(
        catalog::valid_id(name) && catalog::valid_id(dest),
        "invalid mod id"
    );
    ensure!(
        dest != catalog::BUILTIN_ID && dest != super::chrome::ID,
        "reserved mod id"
    );
    ensure!(
        catalog::mod_dirs(root)?.iter().any(|id| id == name),
        "unknown local mod"
    );
    let mods = root.join("mods");
    let files = archive::load(&mods.join(name))?;
    ensure!(
        files.contains_key("mod.json") && files.contains_key("main.js"),
        "incomplete mod"
    );
    ensure!(
        !catalog::grants(root)?.contains_key(dest),
        "destination already has grants"
    );
    let target = mods.join(dest);
    fs::create_dir(&target)?;
    let result = (|| {
        for (relative, data) in files {
            let path = target.join(relative);
            fs::create_dir_all(path.parent().unwrap())?;
            write_new(&path, &data)?;
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(target);
    }
    result
}
