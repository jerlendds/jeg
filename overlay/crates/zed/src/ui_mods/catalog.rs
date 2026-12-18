use anyhow::{Context as _, Result, ensure};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{ErrorKind, Read as _};
use std::path::Path;
use std::sync::Arc;

const MAX_DISK_MODS: usize = 64;
const MAX_MANIFEST_BYTES: u64 = 16 * 1024;
const MAX_SCRIPT_BYTES: u64 = 128 * 1024;
pub const BUILTIN_ID: &str = "project-health";

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Permission {
    #[serde(rename = "diagnostics.read")]
    ReadDiagnostics,
    #[serde(rename = "diagnostics.open")]
    OpenDiagnostics,
    #[serde(rename = "workspace.open_view")]
    OpenView,
    #[serde(rename = "notifications.show")]
    Notify,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    #[default]
    Dock,
    Tab,
    Split,
    Modal,
    Overlay,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contribution {
    pub title: String,
    pub surface: Surface,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub permissions: Vec<Permission>,
    #[serde(default)]
    pub commands: Vec<Contribution>,
}

#[derive(Debug)]
pub struct Definition {
    pub id: String,
    pub manifest: Manifest,
    // An unapproved mod's entry point isn't even read.
    pub source: Option<Arc<str>>,
}

impl Definition {
    pub fn allows(&self, permission: Permission) -> bool {
        self.source.is_some() && self.manifest.permissions.contains(&permission)
    }
}

#[derive(Default)]
pub struct Catalog {
    pub mods: BTreeMap<String, Arc<Definition>>,
    pub errors: Vec<String>,
}

impl Catalog {
    pub fn read(config: &Path) -> Self {
        let mut catalog = Self::default();
        match parse_manifest(include_str!("project-health/mod.json")) {
            Ok(manifest) => catalog.insert(
                BUILTIN_ID.to_string(),
                manifest,
                Some(include_str!("project-health/main.js").into()),
            ),
            Err(error) => catalog.errors.push(format!("{BUILTIN_ID}: {error:#}")),
        }

        let grants = match grants(config) {
            Ok(grants) => grants,
            Err(error) => {
                catalog
                    .errors
                    .push(format!("ui-mod-permissions.json: {error:#}"));
                BTreeMap::new()
            }
        };
        let mods_dir = config.join("mods");
        let entries = match fs::read_dir(&mods_dir) {
            Ok(entries) => entries,
            Err(error) => {
                if error.kind() != ErrorKind::NotFound {
                    catalog.errors.push(format!("mods directory: {error}"));
                }
                return catalog;
            }
        };

        for (index, entry) in entries.enumerate() {
            if index == MAX_DISK_MODS {
                catalog.errors.push(format!(
                    "Only the first {MAX_DISK_MODS} entries in mods/ were scanned"
                ));
                break;
            }
            let result = entry.map_err(anyhow::Error::from).and_then(|entry| {
                let id = entry.file_name();
                let Some(id) = id.to_str().filter(|id| valid_id(id)) else {
                    return Ok(());
                };
                if !entry.file_type()?.is_dir() {
                    return Ok(());
                }
                let load = || -> Result<_> {
                    ensure!(id != BUILTIN_ID, "reserved first-party mod ID");
                    let path = entry.path();
                    let manifest =
                        parse_manifest(&read_file(&path.join("mod.json"), MAX_MANIFEST_BYTES)?)?;
                    let source = if grants.get(id).is_some_and(|permissions| {
                        manifest
                            .permissions
                            .iter()
                            .all(|permission| permissions.contains(permission))
                    }) {
                        Some(read_file(&path.join("main.js"), MAX_SCRIPT_BYTES)?.into())
                    } else {
                        None
                    };
                    Ok((manifest, source))
                };
                let (manifest, source) = load().with_context(|| format!("Mod {id}"))?;
                catalog.insert(id.to_string(), manifest, source);
                Ok(())
            });

            if let Err(error) = result {
                catalog.errors.push(format!("{error:#}"));
            }
        }
        catalog
    }

    fn insert(&mut self, id: String, manifest: Manifest, source: Option<Arc<str>>) {
        self.mods.insert(
            id.clone(),
            Arc::new(Definition {
                id,
                manifest,
                source,
            }),
        );
    }
}

fn grants(config: &Path) -> Result<BTreeMap<String, Vec<Permission>>> {
    let path = config.join("ui-mod-permissions.json");
    match fs::symlink_metadata(&path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(BTreeMap::new()),
        result => {
            result?;
            Ok(serde_json::from_str(&read_file(
                &path,
                MAX_MANIFEST_BYTES,
            )?)?)
        }
    }
}

fn read_file(path: &Path, max_bytes: u64) -> Result<String> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let metadata = fs::symlink_metadata(path).with_context(|| format!("reading {name}"))?;
    ensure!(metadata.is_file(), "{name} must be a regular file");
    ensure!(metadata.len() <= max_bytes, "{name} is too large");
    let mut bytes = Vec::new();
    File::open(path)?
        .take(max_bytes + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= max_bytes, "{name} is too large");
    Ok(String::from_utf8(bytes).with_context(|| format!("{name} is not UTF-8"))?)
}

fn parse_manifest(source: &str) -> Result<Manifest> {
    let manifest: Manifest = serde_json::from_str(source)?;
    ensure!(
        !manifest.name.trim().is_empty() && manifest.name.len() <= 80,
        "invalid mod name"
    );
    ensure!(manifest.description.len() <= 400, "description is too long");
    ensure!(manifest.commands.len() <= 8, "too many palette commands");
    for command in &manifest.commands {
        ensure!(
            !command.title.trim().is_empty() && command.title.len() <= 80,
            "invalid command title"
        );
    }
    Ok(manifest)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_mods_require_separate_grants_and_all_requested_permissions() -> Result<()> {
        let config = tempfile::tempdir()?;
        let root = config.path().join("mods").join("review");
        fs::create_dir_all(&root)?;
        fs::write(
            root.join("mod.json"),
            r#"{"name":"Review","permissions":["diagnostics.read"]}"#,
        )?;

        let catalog = Catalog::read(config.path());
        assert!(catalog.mods[BUILTIN_ID].allows(Permission::ReadDiagnostics));
        assert!(catalog.mods["review"].source.is_none());
        assert!(catalog.errors.is_empty()); // No script read until explicitly approved.

        fs::write(root.join("main.js"), "export default class {}")?;
        let grants = config.path().join("ui-mod-permissions.json");
        fs::write(&grants, r#"{"review":[]}"#)?;
        assert!(Catalog::read(config.path()).mods["review"].source.is_none());

        fs::write(
            &grants,
            r#"{"review":["diagnostics.read","diagnostics.open"]}"#,
        )?;
        let catalog = Catalog::read(config.path());
        assert!(catalog.mods["review"].allows(Permission::ReadDiagnostics));
        assert!(!catalog.mods["review"].allows(Permission::OpenDiagnostics));

        fs::write(&grants, r#"{"review":["unknown"]}"#)?;
        let catalog = Catalog::read(config.path());
        assert!(catalog.mods["review"].source.is_none());
        assert_eq!(catalog.errors.len(), 1);
        Ok(())
    }
}
