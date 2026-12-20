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

// Decode only bounded, mod-local files on the background executor. The VM
// gets colors, never a native path, URL, or an unrestricted image decoder.
pub fn image(path: &Path, renderer: &gpui::SvgRenderer) -> io::Result<serde_json::Value> {
    let invalid = io::ErrorKind::InvalidData;
    let mut pixels = Vec::new();
    let (width, height) = if path.extension().is_some_and(|ext| ext == "svg") {
        let source = read(path)?;
        // Reject external references, embedded images and entity declarations.
        if ["href", "image", "<!", "&", "filter"]
            .iter()
            .any(|s| source.contains(*s))
        {
            return Err(invalid.into());
        }
        let tree = renderer.parse_svg(source.as_bytes()).map_err(|_| invalid)?;
        let size = gpui::size(gpui::DevicePixels(32), gpui::DevicePixels(32));
        let frame = renderer
            .render_parsed(&tree, gpui::SvgSize::ExactSize(size))
            .map_err(|_| invalid)?;
        for p in frame.as_bytes(0).ok_or(invalid)?.chunks_exact(4) {
            pixels.push(format!("#{:02x}{:02x}{:02x}{:02x}", p[2], p[1], p[0], p[3]));
        }
        (32, 32)
    } else {
        let meta = path.symlink_metadata()?;
        if !meta.is_file() || meta.len() > 65536 {
            return Err(invalid.into());
        }
        let mut data = Vec::new();
        fs::File::open(path)?.take(65537).read_to_end(&mut data)?;
        if data.len() > 65536 {
            return Err(invalid.into());
        }
        let mut reader =
            image::ImageReader::with_format(io::Cursor::new(data), image::ImageFormat::Png);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(32);
        limits.max_image_height = Some(32);
        limits.max_alloc = Some(1024 * 1024);
        reader.limits(limits);
        let bitmap = reader.decode().map_err(|_| invalid)?.into_rgba8();
        for p in bitmap.pixels() {
            pixels.push(format!("#{:08x}", u32::from_be_bytes(p.0)));
        }
        bitmap.dimensions()
    };
    Ok(serde_json::json!({"width":width,"height":height,"pixels":pixels}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_image_decoding() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let renderer = gpui::SvgRenderer::new(std::sync::Arc::new(()));
        let path = dir.path().join("icon.svg");
        fs::write(
            &path,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="#ff0000"/></svg>"##,
        )?;
        let decoded = image(&path, &renderer)?;
        assert_eq!(decoded["pixels"][0], "#ff0000ff");
        fs::write(&path, "<svg><image href='outside.png'/></svg>")?;
        assert!(image(&path, &renderer).is_err());
        fs::write(&path, "not svg")?;
        assert!(image(&path, &renderer).is_err());
        let png = dir.path().join("pixel.png");
        image::RgbaImage::from_pixel(1, 1, image::Rgba([1, 2, 3, 4])).save(&png)?;
        assert_eq!(image(&png, &renderer)?["pixels"][0], "#01020304");
        image::RgbaImage::new(33, 1).save(&png)?;
        assert!(image(&png, &renderer).is_err());
        Ok(())
    }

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
