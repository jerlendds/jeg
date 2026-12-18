use super::catalog::{self, GRANTS_FILE};
use fs::{Fs, PathEventKind, Watcher};
use futures::StreamExt as _;
use std::{
    collections::BTreeSet,
    fs as disk,
    path::{Component, Path, PathBuf},
    sync::Arc,
    time::Duration,
};

#[derive(Default)]
pub(super) struct Changes {
    pub all: bool,
    pub scan_mods: bool,
    pub scan_layouts: bool,
    pub mods: BTreeSet<String>,
    pub configs: BTreeSet<PathBuf>,
}

impl Changes {
    fn record(&mut self, path: &Path) {
        let mut parts = path.components().map_while(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        });
        match (parts.next(), parts.next()) {
            (None, _) => self.all = true,
            (Some("mods" | GRANTS_FILE), None) => self.scan_mods = true,
            (Some("layouts"), None) => self.scan_layouts = true,
            (Some("mods"), Some(id)) if catalog::valid_id(id) && parts.all(watchable) => {
                self.mods.insert(id.to_owned());
            }
            _ if super::config::is_consumer_file(path) => {
                self.configs.insert(path.to_path_buf());
            }
            _ => {}
        }
    }

    fn is_empty(&self) -> bool {
        !self.all
            && !self.scan_mods
            && !self.scan_layouts
            && self.mods.is_empty()
            && self.configs.is_empty()
    }

    pub(super) fn merge(&mut self, other: Self) {
        self.all |= other.all;
        self.scan_mods |= other.scan_mods;
        self.scan_layouts |= other.scan_layouts;
        self.mods.extend(other.mods);
        self.configs.extend(other.configs);
    }
}

pub(super) async fn watch(
    fs: Arc<dyn Fs>,
    config: PathBuf,
    mut changed: impl FnMut(Changes) -> bool,
) {
    // Canonicalize the root, not its contents. The parent of each source file
    // stays watched when an editor saves by renaming a temporary file over it.
    let root = fs.canonicalize(&config).await.unwrap_or(config);
    let (mut events, watcher) = fs.watch(&root, Duration::from_millis(90)).await;
    let mut dirs = BTreeSet::new();
    sync_dirs(&root, watcher.as_ref(), &mut dirs);
    if !changed(Changes {
        all: true,
        ..Changes::default()
    }) {
        return;
    }

    while let Some(events) = events.next().await {
        let mut changes = Changes::default();
        for event in events {
            if event.kind == Some(PathEventKind::Rescan) {
                changes.all = true;
            } else if let Ok(relative) = event.path.strip_prefix(&root) {
                changes.record(relative);
            }
        }
        if !changes.is_empty() {
            sync_dirs(&root, watcher.as_ref(), &mut dirs);
            if !changed(changes) {
                break;
            }
        }
    }
}

fn sync_dirs(root: &Path, watcher: &dyn Watcher, previous: &mut BTreeSet<PathBuf>) {
    let mut dirs = BTreeSet::new();
    let mods = root.join("mods");
    if mods
        .symlink_metadata()
        .is_ok_and(|metadata| metadata.is_dir())
    {
        dirs.insert(mods.clone());
        for id in catalog::mod_dirs(root)
            .unwrap_or_default()
            .into_iter()
            .take(catalog::MAX_DISK_MODS)
        {
            collect_dirs(mods.join(id), &mut dirs);
        }
    }
    let layouts = root.join("layouts");
    if layouts
        .symlink_metadata()
        .is_ok_and(|metadata| metadata.is_dir())
    {
        dirs.insert(layouts);
    }
    for removed in previous.difference(&dirs) {
        if let Err(error) = watcher.remove(removed) {
            log::warn!("could not unwatch {}: {error:#}", removed.display());
        }
    }
    // Re-adding existing directories also lets Zed repair registrations after
    // an inotify directory move or overflow.
    for dir in &dirs {
        if let Err(error) = watcher.add(dir) {
            log::warn!("could not watch {}: {error:#}", dir.display());
        }
    }
    *previous = dirs;
}

fn collect_dirs(path: PathBuf, dirs: &mut BTreeSet<PathBuf>) {
    if let Ok(entries) = disk::read_dir(&path) {
        dirs.insert(path);
        for entry in entries.flatten() {
            if entry.file_name().to_str().is_some_and(watchable)
                && entry.file_type().is_ok_and(|kind| kind.is_dir())
            {
                collect_dirs(entry.path(), dirs);
            }
        }
    }
}

fn watchable(name: &str) -> bool {
    !name.starts_with(['.', '#'])
        && !name.ends_with(".d.ts")
        && ![".error", ".tmp", ".swp", "~"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
        && !name.contains(".reset-")
        && !matches!(
            name,
            "node_modules"
                | "vendor"
                | "target"
                | "dist"
                | "data"
                | "state"
                | "generated"
                | "jsconfig.json"
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_generated_and_temporary_paths_but_not_renamed_destinations() {
        let mut changes = Changes::default();
        for name in [
            "generated/AGENTS.md",
            "AGENTS.local.md",
            "mods/a/node_modules/pkg/index.js",
            "mods/a/assets/.state/index",
            "mods/a/main.js.error",
            "mods/a/main.js.tmp",
            "mods/a/jeg-ui-mods.d.ts",
            "layouts/custom.json.reset-123",
            "layouts/.swap.json",
        ] {
            changes.record(Path::new(name));
        }
        assert!(changes.is_empty());

        changes.record(Path::new("mods/a/main.js"));
        changes.record(Path::new("mods/b/assets/icon.png"));
        changes.record(Path::new(GRANTS_FILE));
        changes.record(Path::new("layouts/custom.json"));
        assert_eq!(
            changes.mods,
            BTreeSet::from(["a".to_owned(), "b".to_owned()])
        );
        assert_eq!(
            changes.configs,
            BTreeSet::from(["layouts/custom.json".into()])
        );
        assert!(changes.scan_mods);
        assert!(!changes.all);
    }
}
