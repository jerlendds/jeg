use super::runtime::Sources;
use anyhow::{Context as _, Result, ensure};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{ErrorKind, Read as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) const MAX_DISK_MODS: usize = 64;
pub(super) const MAX_MANIFEST_BYTES: u64 = 16 * 1024;
pub const BUILTIN_ID: &str = "project-health";

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Permission {
    #[serde(rename = "sessions.control")]
    ControlSessions,
    #[serde(rename = "terminal.links")]
    TerminalLinks,
    #[serde(rename = "terminal.read")]
    ReadTerminal,
    #[serde(rename = "terminal.control")]
    ControlTerminal,
    #[serde(rename = "terminal.input")]
    TerminalInput,
    #[serde(rename = "terminal.copy")]
    TerminalCopy,
    #[serde(rename = "files.read")]
    ReadFiles,
    #[serde(rename = "files.remote_read")]
    ReadRemoteFiles,
    #[serde(rename = "files.write")]
    WriteFiles,
    #[serde(rename = "files.pick")]
    PickFiles,
    #[serde(rename = "files.watch")]
    WatchFiles,
    #[serde(rename = "effects.run")]
    Effects,
    #[serde(rename = "diagnostics.read")]
    ReadDiagnostics,
    #[serde(rename = "diagnostics.open")]
    OpenDiagnostics,
    #[serde(rename = "workspace.open_view")]
    OpenView,
    #[serde(rename = "notifications.show")]
    Notify,
    #[serde(rename = "feedback.open")]
    Feedback,
    #[serde(rename = "state.shared")]
    SharedState,
    #[serde(rename = "layout.write")]
    WriteLayout,
    #[serde(rename = "app.control")]
    AppControl,
    #[serde(rename = "window.control")]
    WindowControl,
    #[serde(rename = "focus.control")]
    FocusControl,
    #[serde(rename = "panes.control")]
    ControlPanes,
    #[serde(rename = "terminal.open")]
    OpenTerminal,
    #[serde(rename = "project.read")]
    ReadProject,
    #[serde(rename = "workspace.read")]
    ReadWorkspace,
    #[serde(rename = "panes.read")]
    ReadPanes,
    #[serde(rename = "window.read")]
    ReadWindow,
    #[serde(rename = "settings.read")]
    ReadSettings,
    #[serde(rename = "layouts.read")]
    ReadLayout,
    #[serde(rename = "keys.read")]
    ReadKeys,
    #[serde(rename = "features.read")]
    ReadFeatures,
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
    #[serde(skip)]
    Layout,
    #[serde(skip)]
    Header,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Contribution {
    pub title: String,
    pub surface: Surface,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub permissions: Vec<Permission>,
    #[serde(default)]
    pub links: Vec<super::links::Rule>,
    #[serde(default)]
    pub commands: Vec<Contribution>,
    /// Let `pane.go` give a copy shown by a layout the keyboard.
    #[serde(default)]
    pub focusable: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Definition {
    pub id: String,
    pub manifest: Manifest,
    // An unapproved mod's entry point isn't even read.
    pub source: Option<Arc<Sources>>,
}

impl Definition {
    pub fn allows(&self, permission: Permission) -> bool {
        self.source.is_some() && self.manifest.permissions.contains(&permission)
    }
}

pub const GRANTS_FILE: &str = "ui-mod-permissions.json";
pub type Grants = BTreeMap<String, Vec<Permission>>;

#[derive(Default)]
pub struct Catalog {
    pub mods: BTreeMap<String, Arc<Definition>>,
    pub errors: BTreeMap<PathBuf, String>,
    grants: Grants,
}

impl Catalog {
    pub fn read(config: &Path) -> Self {
        let mut catalog = Self::default();
        let manifest = parse_manifest(include_str!("project-health/mod.json"))
            .expect("invalid bundled mod manifest");
        catalog.insert(
            BUILTIN_ID,
            manifest,
            Some(Arc::new(Sources::single(include_str!(
                "project-health/main.js"
            )))),
        );

        catalog.insert(
            super::chrome::ID,
            parse_manifest(include_str!("chrome/mod.json")).expect("invalid bundled chrome manifest"),
            Some(Arc::new(Sources::single(include_str!("chrome/main.js")))),
        );

        match grants(config) {
            Ok(grants) => catalog.grants = grants,
            Err(error) => {
                catalog
                    .errors
                    .insert(GRANTS_FILE.into(), format!("{error:#}"));
            }
        }

        let entries = match mod_dirs(config) {
            Ok(entries) => entries,
            Err(error) => {
                catalog.errors.insert("mods".into(), format!("{error:#}"));
                return catalog;
            }
        };
        if entries.len() > MAX_DISK_MODS {
            catalog.errors.insert(
                "mods".into(),
                format!("Only the first {MAX_DISK_MODS} mod directories were scanned"),
            );
        }

        for id in entries.into_iter().take(MAX_DISK_MODS) {
            let manifest_path = mod_file(&id, "mod.json");
            let manifest = match read_file(&config.join(&manifest_path), MAX_MANIFEST_BYTES)
                .and_then(|source| parse_manifest(&source))
            {
                Ok(manifest) => manifest,
                Err(error) => {
                    catalog.errors.insert(manifest_path, format!("{error:#}"));
                    continue;
                }
            };
            let mut source = None;
            if approved(&catalog.grants, &id, &manifest) {
                let script_path = mod_file(&id, "main.js");
                let root = config.join("mods").join(&id);
                match Sources::read(&root).and_then(|mut script| {
                    if manifest.links.iter().any(|rule| rule.action.is_none()) {
                        script.load_link(&root)?;
                    }
                    Ok(script)
                }) {
                    Ok(script) => source = Some(Arc::new(script)),
                    Err(error) => {
                        catalog.errors.insert(script_path, format!("{error:#}"));
                    }
                }
            }
            catalog.insert(&id, manifest, source);
        }
        catalog
    }

    pub fn may_retain(&self, config: &Path, definition: &Definition) -> bool {
        approved(&self.grants, &definition.id, &definition.manifest)
            && mod_files_exist(config, &definition.id)
    }

    fn insert(&mut self, id: &str, manifest: Manifest, source: Option<Arc<Sources>>) {
        self.mods.insert(
            id.to_owned(),
            Arc::new(Definition {
                id: id.to_owned(),
                manifest,
                source,
            }),
        );
    }
}

pub fn mod_file(id: &str, file: &str) -> PathBuf {
    Path::new("mods").join(id).join(file)
}

pub fn mod_dirs(config: &Path) -> Result<Vec<String>> {
    let root = config.join("mods");
    match fs::symlink_metadata(&root) {
        Ok(metadata) => ensure!(metadata.is_dir(), "mods must be a real directory"),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    }
    let mut ids = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if let Some(id) = entry.file_name().to_str()
            && id != BUILTIN_ID
            && id != super::chrome::ID
            && valid_id(id)
            && entry.file_type()?.is_dir()
        {
            ids.push(id.to_owned());
        }
    }
    ids.sort_unstable();
    Ok(ids)
}

fn mod_files_exist(config: &Path, id: &str) -> bool {
    let dir = config.join("mods");
    [dir.clone(), dir.join(id)]
        .iter()
        .all(|path| fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir()))
        && ["mod.json", "main.js"].iter().all(|file| {
            fs::symlink_metadata(config.join(mod_file(id, file))).is_ok_and(|meta| meta.is_file())
        })
}

impl Definition {
    /// Check before invoking a callback or committing an already queued host request.
    /// The debounced watcher is not the authority on whether a grant still exists.
    pub fn still_authorized(&self, config: &Path) -> bool {
        self.id == BUILTIN_ID
            || self.id == super::chrome::ID
            || (mod_files_exist(config, &self.id)
                && grants(config).is_ok_and(|grants| approved(&grants, &self.id, &self.manifest))
                && read_file(
                    &config.join(mod_file(&self.id, "mod.json")),
                    MAX_MANIFEST_BYTES,
                )
                .and_then(|source| parse_manifest(&source))
                .map_or(true, |manifest| {
                    self.manifest
                        .permissions
                        .iter()
                        .all(|permission| manifest.permissions.contains(permission))
                }))
    }
}

fn approved(grants: &Grants, id: &str, manifest: &Manifest) -> bool {
    grants.get(id).is_some_and(|permissions| {
        manifest
            .permissions
            .iter()
            .all(|permission| permissions.contains(permission))
    })
}

pub(super) fn grants(config: &Path) -> Result<Grants> {
    let path = config.join(GRANTS_FILE);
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

pub(super) fn read_file(path: &Path, max_bytes: u64) -> Result<String> {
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

pub(super) fn parse_manifest(source: &str) -> Result<Manifest> {
    let manifest: Manifest = serde_json::from_str(source)?;
    ensure!(manifest.links.is_empty() || manifest.permissions.contains(&Permission::TerminalLinks), "links require terminal.links");
    ensure!(manifest.links.len() <= 16, "too many link rules");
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

pub(super) fn valid_id(id: &str) -> bool {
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
    fn callbacks_cannot_use_a_cached_grant_after_revocation_or_deletion() -> Result<()> {
        let config = tempfile::tempdir()?;
        let root = config.path().join("mods/review");
        fs::create_dir_all(&root)?;
        let manifest = root.join("mod.json");
        let source = root.join("main.js");
        let grants = config.path().join(GRANTS_FILE);
        fs::write(
            &manifest,
            r#"{"name":"Review","permissions":["diagnostics.read"]}"#,
        )?;
        fs::write(&source, "export default class {}")?;
        fs::write(&grants, r#"{"review":["diagnostics.read"]}"#)?;
        let definition = Catalog::read(config.path()).mods["review"].clone();
        assert!(definition.still_authorized(config.path()));

        fs::write(&manifest, "{")?;
        assert!(definition.still_authorized(config.path())); // Bad save, still approved.
        fs::write(&grants, "{}")?;
        assert!(!definition.still_authorized(config.path()));

        fs::write(&grants, r#"{"review":["diagnostics.read"]}"#)?;
        fs::write(&manifest, r#"{"name":"Review","permissions":[]}"#)?;
        assert!(!definition.still_authorized(config.path())); // Manifest narrowed its permissions.
        fs::remove_file(&source)?;
        assert!(!definition.still_authorized(config.path()));
        Ok(())
    }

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
