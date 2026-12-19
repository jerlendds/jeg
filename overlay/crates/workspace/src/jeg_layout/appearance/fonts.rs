//! Local font files: `fonts/` in the config folder, and `fonts/` inside each
//! approved mod, so a layout can travel with its typefaces.
use super::super::state::Layouts;
use gpui::{App, Global};
use std::{
    borrow::Cow,
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};
use theme::FontFamilyCache;

const MAX_FONT: u64 = 32 * 1024 * 1024;
const MAX_FONTS: usize = 128;

/// Size and time identify a version, so an edited font loads again.
type Version = (PathBuf, u64, Option<SystemTime>);

#[derive(Default)]
struct Loaded(BTreeSet<Version>);
impl Global for Loaded {}

/// Load fonts that aren't loaded yet, then run `done` if there were any.
pub(super) fn load(done: fn(&mut App), cx: &mut App) {
    let Some(layouts) = cx.try_global::<Layouts>() else {
        return;
    };
    let Some(home) = layouts.home() else {
        return;
    };
    let mut folders = vec![home.join("fonts")];
    folders.extend(
        layouts
            .mods
            .iter()
            .flatten()
            .map(|name| home.join("mods").join(name).join("fonts")),
    );
    let loaded = cx.default_global::<Loaded>().0.clone();
    cx.spawn(async move |cx| {
        let found = cx
            .background_executor()
            .spawn(async move { scan(&folders, &loaded) })
            .await;
        if found.is_empty() {
            return;
        }
        cx.update(|cx| {
            let mut added = false;
            for (version, bytes) in found {
                // Two scans can overlap.
                if !cx.default_global::<Loaded>().0.insert(version.clone()) {
                    continue;
                }
                match cx.text_system().add_fonts(vec![Cow::Owned(bytes)]) {
                    Ok(()) => added = true,
                    Err(error) => {
                        log::warn!("Could not load font {}: {error:#}", version.0.display())
                    }
                }
            }
            if added {
                FontFamilyCache::global(cx).clear();
                done(cx);
                // `settings.json` can name these fonts without any layout.
                cx.refresh_windows();
            }
        });
    })
    .detach();
}

fn scan(folders: &[PathBuf], loaded: &BTreeSet<Version>) -> Vec<(Version, Vec<u8>)> {
    let mut found = Vec::new();
    for folder in folders {
        // Links could point a mod's folder at files outside it.
        if !folder
            .symlink_metadata()
            .is_ok_and(|metadata| metadata.is_dir())
        {
            continue;
        }
        let Ok(entries) = fs::read_dir(folder) else {
            continue;
        };
        let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
        paths.sort();
        for path in paths {
            if loaded.len() + found.len() >= MAX_FONTS {
                log::warn!("Only the first {MAX_FONTS} local fonts are loaded");
                return found;
            }
            if let Some(font) = read(&path, loaded) {
                found.push(font);
            }
        }
    }
    found
}

fn read(path: &Path, loaded: &BTreeSet<Version>) -> Option<(Version, Vec<u8>)> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(extension.as_str(), "ttf" | "otf") {
        return None;
    }
    let metadata = path.symlink_metadata().ok()?;
    let version = (path.to_owned(), metadata.len(), metadata.modified().ok());
    if !metadata.is_file() || loaded.contains(&version) {
        return None;
    }
    if metadata.len() > MAX_FONT {
        log::warn!("Font {} is too large", path.display());
        return None;
    }
    match fs::read(path) {
        Ok(bytes) => Some((version, bytes)),
        Err(error) => {
            log::warn!("Could not read font {}: {error}", path.display());
            None
        }
    }
}

#[cfg(test)]
#[test]
fn scanning_finds_new_regular_font_files_only() {
    let root = tempfile::tempdir().unwrap();
    let folder = root.path().join("fonts");
    fs::create_dir(&folder).unwrap();
    for name in ["a.ttf", "b.OTF", "notes.txt"] {
        fs::write(folder.join(name), name).unwrap();
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(folder.join("a.ttf"), folder.join("link.ttf")).unwrap();
    let folders = [folder, root.path().join("missing")];
    let found = scan(&folders, &BTreeSet::new());
    let names: Vec<_> = found.iter().map(|(_, bytes)| bytes.as_slice()).collect();
    assert_eq!(names, [b"a.ttf", b"b.OTF"]);
    let loaded = found.into_iter().map(|(version, _)| version).collect();
    assert!(scan(&folders, &loaded).is_empty());
}
