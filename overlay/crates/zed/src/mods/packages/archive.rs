use super::*;
use std::io::Read;

pub(super) type Files = BTreeMap<String, Vec<u8>>;
pub(super) const LIMIT: usize = 16 << 20;

pub(super) fn component(s: &str) -> Result<()> {
    ensure!(
        !s.is_empty()
            && s.len() <= 128
            && !s.starts_with('.')
            && !s.ends_with('.')
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)),
        "unsafe component {s:?}"
    );
    let stem = s.split('.').next().unwrap().to_ascii_uppercase();
    ensure!(
        !matches!(stem.as_str(), "AUX" | "NUL" | "PRN" | "CON")
            && !(stem.len() == 4
                && (stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.as_bytes()[3].is_ascii_digit()),
        "reserved component"
    );
    Ok(())
}

fn read(path: &Path, limit: usize) -> Result<Vec<u8>> {
    ensure!(
        path.symlink_metadata()?.is_file(),
        "expected regular file {path:?}"
    );
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "package too large");
    Ok(bytes)
}

fn walk(
    dir: &Path,
    prefix: &str,
    files: &mut Files,
    budget: &mut usize,
    count: &mut usize,
) -> Result<()> {
    ensure!(
        prefix.matches('/').count() <= 10 && dir.symlink_metadata()?.is_dir(),
        "invalid package directory"
    );
    for entry in fs::read_dir(dir)? {
        ensure!(*count < 512, "too many entries");
        *count += 1;
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("invalid filename"))?;
        component(&name)?;
        let path = format!("{prefix}{name}");
        if entry.file_type()?.is_dir() {
            walk(&entry.path(), &format!("{path}/"), files, budget, count)?;
        } else {
            let data = read(&entry.path(), *budget)?;
            *budget -= data.len();
            files.insert(path, data);
        }
    }
    Ok(())
}

pub(super) fn load(path: &Path) -> Result<Files> {
    let mut files = Files::new();
    if path.symlink_metadata()?.is_dir() {
        let mut budget = LIMIT;
        walk(path, "", &mut files, &mut budget, &mut 0)?;
    } else {
        // A list preserves duplicate names for rejection before any extraction.
        let entries: Vec<(String, Vec<u8>)> = serde_json::from_slice(&read(path, LIMIT)?)?;
        ensure!(entries.len() <= 512, "too many files");
        for (name, data) in entries {
            ensure!(files.insert(name, data).is_none(), "duplicate entry");
        }
    }
    validate(files)
}

pub(super) fn validate(files: Files) -> Result<Files> {
    ensure!(files.len() <= 512, "too many files");
    let mut names = BTreeSet::new();
    for name in files.keys() {
        ensure!(
            name.matches('/').count() <= 10 && names.insert(name.to_ascii_lowercase()),
            "duplicate or deep path"
        );
        for part in name.split('/') {
            component(part)?;
        }
    }
    Ok(files)
}

pub(super) fn export(path: &Path, files: &Files) -> Result<()> {
    let data = serde_json::to_vec(&files.iter().collect::<Vec<_>>())?;
    ensure!(data.len() <= LIMIT, "archive exceeds 16 MiB");
    write_new(path, &data)
}
