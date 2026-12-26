//! The paired owner can navigate the host filesystem with this user's rights.
//! Project paths are bookmarks. Saves use the resolved parent directory handle.
use super::auth;
use anyhow::{Context, Result, ensure};
use rustix::fs::{self, AtFlags, Dir, FileType, Mode, OFlags};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{Read, Write},
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::Mutex,
};

const LIMIT: usize = 512 * 1024;
pub(super) const DIR: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::CLOEXEC)
    .union(OFlags::NOFOLLOW);
pub(super) const FILE: OFlags = OFlags::CLOEXEC
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NONBLOCK)
    .union(OFlags::NOCTTY);

pub struct Files {
    private: PathBuf,
    writes: Mutex<()>,
}

fn valid(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && !name.starts_with(".jegd-tmp-")
        && !name.contains('/')
        && !name.chars().any(char::is_control)
}

pub(super) fn child(dir: &File, name: &str, flags: OFlags) -> Result<File> {
    ensure!(valid(name), "invalid path component");
    Ok(fs::openat(dir, name, flags, Mode::empty())?.into())
}

impl Files {
    pub fn new(home: &Path) -> Result<Self> {
        Ok(Self {
            private: home.canonicalize()?,
            writes: Mutex::new(()),
        })
    }

    fn resolve(&self, path: &str) -> Result<PathBuf> {
        ensure!(
            path.len() <= 4096 && Path::new(path).is_absolute(),
            "expected an absolute host path"
        );
        let path = Path::new(path).canonicalize()?;
        ensure!(!path.starts_with(&self.private), "private daemon state");
        Ok(path)
    }

    pub fn directory(&self, path: &str) -> Result<PathBuf> {
        let resolved = self.resolve(path)?;
        ensure!(
            resolved.is_dir() && resolved.to_str().is_some(),
            "expected a directory"
        );
        Ok(resolved)
    }

    pub fn list(&self, path: &str) -> Result<Value> {
        let path = self.directory(path)?;
        let dir: File = fs::open(&path, DIR, Mode::empty())?.into();
        let mut entries = Vec::new();
        for entry in Dir::read_from(&dir)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().to_str() else {
                continue;
            };
            if !valid(name) || path.join(name) == self.private {
                continue;
            }
            let Ok(stat) = fs::statat(&dir, name, AtFlags::empty()) else {
                continue;
            };
            match FileType::from_raw_mode(stat.st_mode) {
                FileType::Directory => entries.push(format!("{name}/")),
                FileType::RegularFile => entries.push(name.to_owned()),
                _ => continue,
            }
            ensure!(
                entries.len() <= 32768,
                "directory exceeds 32768 entries; enter a subdirectory path"
            );
        }
        entries.sort_by_cached_key(|s| (!s.ends_with('/'), s.to_lowercase()));
        let listing = json!({"entries": entries});
        ensure!(
            serde_json::to_vec(&listing)?.len() < super::wire::LIMIT - 64,
            "directory listing too large; enter a subdirectory path"
        );
        Ok(listing)
    }

    pub fn text(&self, path: &str, update: Option<(&str, &str)>) -> Result<Value> {
        let path = self.resolve(path)?;
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .context("expected a UTF-8 file name")?;
        let dir: File = fs::open(
            path.parent().context("expected a file")?,
            DIR,
            Mode::empty(),
        )?
        .into();
        let Some((expected, text)) = update else {
            let (contents, _) = read(&dir, name, false)?;
            return Ok(json!({"revision":auth::hash(contents.as_bytes()),"text":contents}));
        };
        ensure!(
            text.len() <= LIMIT && !text.contains('\0'),
            "choose UTF-8 text up to 512 KiB"
        );
        // Serialize mobile saves. Recheck the file on disk after writing the
        // temporary file as desktop tools need not participate in this lock.
        let _guard = self
            .writes
            .lock()
            .map_err(|_| anyhow::anyhow!("project lock unavailable"))?;
        let (previous, meta) = read(&dir, name, true)?;
        ensure!(auth::hash(previous.as_bytes()) == expected, "conflict");
        let tmp = format!(".jegd-tmp-{}", auth::random::<16>()?);
        let mut file: File = fs::openat(
            &dir,
            tmp.as_str(),
            FILE | OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL,
            Mode::from_raw_mode(0o600),
        )?
        .into();
        let result = (|| -> Result<()> {
            file.write_all(text.as_bytes())?;
            file.set_permissions(std::fs::Permissions::from_mode(meta.mode() & 0o777))?;
            file.sync_all()?;
            let (now, latest) = read(&dir, name, true)?;
            ensure!(
                now == previous
                    && latest.ino() == meta.ino()
                    && latest.dev() == meta.dev()
                    && latest.mode() == meta.mode(),
                "conflict"
            );
            fs::renameat(&dir, tmp.as_str(), &dir, name)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::unlinkat(&dir, tmp.as_str(), AtFlags::empty());
        }
        result?;
        dir.sync_all()?;
        Ok(json!({"revision":auth::hash(text.as_bytes())}))
    }
}

fn read(dir: &File, name: &str, writing: bool) -> Result<(String, std::fs::Metadata)> {
    ensure!(valid(name), "invalid file name");
    let stat = fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW)?;
    ensure!(
        FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile,
        "only regular files are supported"
    );
    let file = child(
        dir,
        name,
        FILE | if writing {
            OFlags::RDWR
        } else {
            OFlags::RDONLY
        },
    )?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.ino() == stat.st_ino && meta.dev() == stat.st_dev,
        "conflict"
    );
    if writing {
        ensure!(
            meta.nlink() == 1,
            "cannot atomically replace a file with multiple hard links"
        );
        ensure!(
            meta.uid() == rustix::process::geteuid().as_raw()
                && meta.mode() & 0o7000 == 0
                && meta.mode() & 0o200 != 0,
            "the file is read-only or owned by another account"
        );
    }
    let mut contents = String::new();
    file.take((LIMIT + 1) as u64)
        .read_to_string(&mut contents)
        .context("expected UTF-8 text")?;
    ensure!(
        contents.len() <= LIMIT && !contents.contains('\0'),
        "choose UTF-8 text up to 512 KiB"
    );
    Ok((contents, meta))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};

    #[test]
    fn browses_parents_and_siblings_but_excludes_daemon_state() -> Result<()> {
        let folder = tempfile::tempdir()?;
        let root = folder.path();
        fs::create_dir(root.join("core"))?;
        fs::create_dir(root.join("project"))?;
        let files = Files::new(&root.join("core"))?;
        fs::write(root.join("sibling"), "original")?;
        symlink("sibling", root.join("link"))?;
        symlink("core", root.join("private"))?;
        fs::write(root.join("binary"), [0])?;
        fs::write(root.join("large"), vec![1; LIMIT + 1])?;
        let parent = root.join("project/..");
        let listing = files.list(parent.to_str().unwrap())?;
        assert!(
            listing["entries"]
                .as_array()
                .unwrap()
                .contains(&json!("sibling"))
        );
        assert_eq!(
            files.text(root.join("link").to_str().unwrap(), None)?["text"],
            "original"
        );
        for path in ["binary", "large"] {
            assert!(files.text(root.join(path).to_str().unwrap(), None).is_err());
        }
        for path in ["core", "private"] {
            assert!(files.list(root.join(path).to_str().unwrap()).is_err());
        }
        assert!(files.list(".").is_err());
        Ok(())
    }

    #[test]
    fn saves_preserve_permissions_and_reject_stale_edits() -> Result<()> {
        let home = tempfile::tempdir()?;
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("main");
        fs::write(&path, "before")?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o750))?;
        let project = Files::new(home.path())?;
        let old = auth::hash(b"before");
        project.text(path.to_str().unwrap(), Some((&old, "after")))?;
        assert!(
            project
                .text(path.to_str().unwrap(), Some((&old, "stale")))
                .is_err()
        );
        assert_eq!(fs::read_to_string(&path)?, "after");
        assert_eq!(path.metadata()?.mode() & 0o777, 0o750);
        Ok(())
    }
}

pub(super) fn mobile_mods(root: &Path, previous: &str) -> Result<Value> {
    let mut paths = std::collections::BTreeMap::new();
    let mut screens = std::collections::BTreeMap::new();
    let mut total = 0;
    if root.try_exists()? {
        let dir: File = fs::open(root, DIR, Mode::empty())?.into();
        let mut candidates = std::collections::BTreeMap::new();
        for entry in Dir::read_from(&dir)? {
            let entry = entry?;
            let Ok(filename) = entry.file_name().to_str() else {
                continue;
            };
            let standalone = filename.ends_with(".js");
            let name = filename.strip_suffix(".js").unwrap_or(filename);
            if name.is_empty()
                || name.len() > 64
                || !name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            {
                continue;
            }
            let kind = FileType::from_raw_mode(
                fs::statat(&dir, entry.file_name(), AtFlags::SYMLINK_NOFOLLOW)?.st_mode,
            );
            if standalone && kind == FileType::RegularFile {
                candidates.insert(name.to_owned(), true);
            } else if !standalone && kind == FileType::Directory {
                candidates.entry(name.to_owned()).or_insert(false);
            }
        }
        for (name, standalone) in candidates {
            // Open each component separately with NOFOLLOW. A standalone
            // script takes precedence over its development directory.
            let (file, relative): (File, String) = if standalone {
                let path = format!("{name}.js");
                (child(&dir, &path, FILE | OFlags::RDONLY)?, path)
            } else {
                let folder = fs::openat(&dir, name.as_str(), DIR, Mode::empty())?;
                let mut entry = "View.js";
                let open =
                    |path: &str| fs::openat(&folder, path, FILE | OFlags::RDONLY, Mode::empty());
                match open(entry).or_else(|error| {
                    if error != rustix::io::Errno::NOENT {
                        return Err(error);
                    }
                    entry = "main.js";
                    open(entry)
                }) {
                    Ok(file) => (file.into(), format!("{name}/{entry}")),
                    Err(rustix::io::Errno::NOENT | rustix::io::Errno::LOOP) => continue,
                    Err(error) => return Err(error.into()),
                }
            };
            ensure!(file.metadata()?.is_file(), "expected a regular screen file");
            let mut source = String::new();
            file.take(65537).read_to_string(&mut source)?;
            total += source.len();
            ensure!(
                source.len() <= 65536 && screens.len() < 64 && total <= LIMIT,
                "mobile mods exceed size limit"
            );
            paths.insert(name.clone(), relative);
            screens.insert(name.to_owned(), source);
        }
    }
    let revision = auth::hash(&serde_json::to_vec(&(root, &paths, &screens))?);
    if revision == previous {
        Ok(json!({"revision":revision}))
    } else {
        Ok(json!({"revision":revision,"screens":screens,"paths":paths,"root":root}))
    }
}

#[test]
fn mobile_snapshot_tracks_deletion_and_skips_unchanged_sources() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("todo.js");
    std::fs::write(&path, "test")?;
    std::fs::create_dir(dir.path().join("todo"))?;
    let main = dir.path().join("todo/main.js");
    std::fs::write(&main, "package")?;
    let first = mobile_mods(dir.path(), "")?;
    assert_eq!(first["screens"]["todo"], "test");
    let revision = first["revision"].as_str().unwrap();
    assert!(mobile_mods(dir.path(), revision)?.get("screens").is_none());
    std::fs::remove_file(path)?;
    assert_eq!(
        mobile_mods(dir.path(), revision)?["screens"]["todo"],
        "package"
    );
    let view = dir.path().join("todo/View.js");
    std::fs::write(&view, "package")?;
    let snapshot = mobile_mods(dir.path(), "")?;
    assert_eq!(snapshot["paths"]["todo"], "todo/View.js");
    assert_eq!(snapshot["root"], json!(dir.path()));
    std::fs::remove_file(view)?;
    assert_eq!(
        mobile_mods(dir.path(), snapshot["revision"].as_str().unwrap())?["paths"]["todo"],
        "todo/main.js"
    );
    std::fs::remove_file(main)?;
    assert_eq!(mobile_mods(dir.path(), revision)?["screens"], json!({}));
    Ok(())
}
