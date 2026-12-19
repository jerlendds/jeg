use super::{Layout, schema::valid_id, state::Saved};
use anyhow::{Context as _, Result, ensure};
use std::{
    fs,
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub(super) const STOCK: &str = "stock";
pub(super) const STOCK_SOURCE: &str = include_str!("stock.json");
const MAX_FILE: u64 = 1024 * 1024;

pub(super) struct Files {
    root: PathBuf,
}

impl Files {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn dir(&self) -> Result<()> {
        real_dir(&self.root)?;
        real_dir(&self.root.join(".state"))
    }

    pub fn layout(&self, name: &str) -> Result<PathBuf> {
        ensure!(valid_id(name), "invalid layout name");
        Ok(self.root.join(format!("{name}.json")))
    }

    fn state(&self) -> PathBuf {
        self.root.join(".state/clicks.json")
    }

    fn options(&self, name: &str) -> PathBuf {
        self.root
            .join(".state")
            .join(format!("{name}.options.json"))
    }

    pub fn load_state(&self) -> Result<Saved> {
        self.dir()?;
        let Some(bytes) = read(&self.state())? else {
            return Ok(Saved::default());
        };
        match serde_json::from_slice(&bytes) {
            Ok(saved) => Ok(saved),
            Err(error) => {
                backup(&self.state(), &bytes)?;
                log::warn!("Invalid workspace layout state: {error}");
                Ok(Saved::default())
            }
        }
    }

    pub fn save_state(&self, saved: &Saved) -> Result<()> {
        self.dir()?;
        atomic(&self.state(), &serde_json::to_vec(saved)?, true)
    }

    pub fn write_layout(&self, name: &str, layout: &Layout, replace: bool) -> Result<()> {
        self.dir()?;
        atomic(
            &self.layout(name)?,
            &serde_json::to_vec_pretty(layout)?,
            replace,
        )
    }

    pub fn free_name(&self, stem: &str, saved: &Saved) -> Result<String> {
        ensure!(valid_id(stem), "invalid layout name");
        let stem = &stem[..stem.len().min(59)];
        for index in 1..=999 {
            let name = if index == 1 {
                stem.to_owned()
            } else {
                format!("{stem}-{index}")
            };
            if self.available(&name, saved)? {
                return Ok(name);
            }
        }
        anyhow::bail!("no free layout name")
    }

    pub fn available(&self, name: &str, saved: &Saved) -> Result<bool> {
        let path = self.layout(name)?;
        Ok(!self.exists(&path)?
            && !self.exists(&self.options(name))?
            && !saved.clicks.contains_key(name))
    }

    fn exists(&self, path: &Path) -> Result<bool> {
        match path.symlink_metadata() {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    pub fn clone_layout(&self, from: &str, to: &str, layout: &Layout) -> Result<()> {
        self.dir()?;
        let options = read(&self.options(from))?;
        self.write_layout(to, layout, false)?;
        if let Some(options) = options {
            if let Err(error) = atomic(&self.options(to), &options, false) {
                // This file was just created with persist_noclobber.
                let _ = fs::remove_file(self.layout(to)?);
                return Err(error);
            }
        }
        Ok(())
    }

    pub fn stock(&self, saved: &mut Saved) -> Result<()> {
        self.dir()?;
        let source = STOCK_SOURCE.as_bytes();
        let stock = self.layout(STOCK)?;
        let baseline = self.root.join(".state/stock-baseline.json");
        let previous = read(&baseline)?;
        if let Some(user_file) = read(&stock)?
            && !equivalent(&user_file, source)
            && !previous
                .as_ref()
                .is_some_and(|previous| equivalent(&user_file, previous))
        {
            let name = self.free_name("stock-edited", saved)?;
            let rescue = self.layout(&name)?;
            atomic(&rescue, &user_file, false)?;
            if let Some(options) = read(&self.options(STOCK))? {
                atomic(&self.options(&name), &options, false)?;
            }
            if let Some(clicks) = saved.clicks.remove(STOCK) {
                saved.clicks.insert(name.clone(), clicks);
            }
            if saved.active.as_deref() == Some(STOCK)
                && serde_json::from_slice::<Layout>(&user_file)
                    .is_ok_and(|layout| layout.validate().is_ok())
            {
                saved.active = Some(name.clone());
            }
            self.save_state(saved)?;
            log::warn!("Preserved edits to the shipped layout as {name}");
        }
        if previous.as_deref() != Some(source) || read(&stock)?.as_deref() != Some(source) {
            atomic(&stock, source, true)?;
            atomic(&baseline, source, true)?;
        }
        Ok(())
    }

    pub fn reset(&self, name: &str, clicks: Option<&super::state::Clicks>) -> Result<()> {
        self.dir()?;
        let path = self.layout(name)?;
        let backup_path = if let Some(bytes) = read(&path)? {
            Some(backup(&path, &bytes)?)
        } else if let Some(clicks) = clicks {
            Some(backup(&path, &serde_json::to_vec(clicks)?)?)
        } else {
            None
        };
        if let (Some(clicks), Some(backup_path)) = (clicks, backup_path) {
            let mut path = backup_path.into_os_string();
            path.push(".clicks");
            atomic(Path::new(&path), &serde_json::to_vec(clicks)?, false)?;
        }
        if name == STOCK {
            atomic(&path, STOCK_SOURCE.as_bytes(), true)?;
        }
        Ok(())
    }
}

fn equivalent(left: &[u8], right: &[u8]) -> bool {
    left == right
        || serde_json::from_slice::<serde_json::Value>(left)
            .ok()
            .zip(serde_json::from_slice::<serde_json::Value>(right).ok())
            .is_some_and(|(left, right)| left == right)
}

fn real_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path)?;
    ensure!(
        path.symlink_metadata()?.is_dir(),
        "{} must be a real directory",
        path.display()
    );
    Ok(())
}

fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    match path.symlink_metadata() {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        metadata => ensure!(
            metadata?.is_file(),
            "{} must be a regular file",
            path.display()
        ),
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_FILE,
        "{} is too large",
        path.display()
    );
    Ok(Some(bytes))
}

fn backup(path: &Path, bytes: &[u8]) -> Result<PathBuf> {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let mut backup = path.as_os_str().to_os_string();
    backup.push(format!(".old-{stamp}"));
    let backup = PathBuf::from(backup);
    atomic(&backup, bytes, false)?;
    Ok(backup)
}

fn atomic(path: &Path, bytes: &[u8], replace: bool) -> Result<()> {
    ensure!(bytes.len() as u64 <= MAX_FILE, "layout data is too large");
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().context("no layout directory")?)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_data()?;
    if replace {
        temp.persist(path)?;
    } else {
        temp.persist_noclobber(path)?;
    }
    Ok(())
}
