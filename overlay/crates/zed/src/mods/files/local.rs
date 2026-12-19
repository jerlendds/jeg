use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

pub(super) const LIMIT: usize = 4096;
static WRITER: Mutex<()> = Mutex::new(());

pub fn resolve(root: &Path, relative: &str) -> io::Result<PathBuf> {
    if !root.is_absolute() || root.symlink_metadata()?.is_symlink() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut path = root.to_owned();
    if relative.is_empty() {
        return Ok(path);
    }
    for part in relative.split('/') {
        if matches!(part, "" | "." | "..")
            || part.contains(['\\', ':'])
            || part.chars().any(char::is_control)
            || part.ends_with([' ', '.'])
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        path.push(part);
        if path.symlink_metadata()?.is_symlink() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
    }
    if !path.canonicalize()?.starts_with(root.canonicalize()?) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(path)
}

pub fn read(path: &Path) -> io::Result<String> {
    let meta = path.symlink_metadata()?;
    if !meta.is_file() || meta.len() > LIMIT as u64 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut text = String::new();
    fs::File::open(path)?
        .take(LIMIT as u64 + 1)
        .read_to_string(&mut text)?;
    if text.len() > LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(text)
}

pub fn replace(path: &Path, expected: &str, text: &str) -> io::Result<bool> {
    let _lock = WRITER.lock().map_err(|_| io::ErrorKind::Other)?;
    if text.len() > LIMIT {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if read(path)? != expected {
        return Ok(false);
    }
    let mut temp =
        tempfile::NamedTempFile::new_in(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    temp.write_all(text.as_bytes())?;
    temp.as_file()
        .set_permissions(path.metadata()?.permissions())?;
    if read(path)? != expected {
        return Ok(false);
    }
    temp.persist(path).map_err(|e| e.error)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_unicode_and_versions() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::write(root.join("雪"), "one")?;
        let path = resolve(root, "雪")?;
        assert!(replace(&path, "one", "二")?);
        assert!(!replace(&path, "one", "three")?);
        assert_eq!(read(&path)?, "二");
        for bad in ["../雪", "/雪", "C:/雪", r"\\wsl$\Ubuntu", "雪\n"] {
            assert!(resolve(root, bad).is_err());
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&path, root.join("link"))?;
            assert!(resolve(root, "link").is_err());
        }
        fs::write(path, vec![0; LIMIT + 1])?;
        assert!(read(&root.join("雪")).is_err());
        Ok(())
    }
}
