use std::path::Path;
const MAX_UPLOAD: u64 = 1024 * 1024;

pub fn load(path: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let meta = path.symlink_metadata()?;
    if path
        .to_str()
        .is_none_or(|s| s.chars().any(char::is_control))
        || !meta.is_file()
        || meta.len() > MAX_UPLOAD
    {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_UPLOAD + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_UPLOAD {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transfer_only_accepts_bounded_regular_files() -> std::io::Result<()> {
        let folder = std::env::temp_dir().join(format!("jeg-transfer-{}", std::process::id()));
        std::fs::create_dir(&folder)?;
        assert!(load(&folder).is_err());
        let file = folder.join("雪.txt");
        std::fs::write(&file, b"hello")?;
        assert_eq!(load(&file)?, b"hello");
        #[cfg(unix)]
        {
            let link = folder.join("alias");
            std::os::unix::fs::symlink(&file, &link)?;
            assert!(load(&link).is_err());
            std::fs::remove_file(link)?;
        }
        std::fs::File::create(&file)?.set_len(MAX_UPLOAD + 1)?;
        assert!(load(&file).is_err());
        std::fs::remove_file(file)?;
        std::fs::remove_dir(folder)
    }
}
