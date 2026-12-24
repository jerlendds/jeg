use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

pub(super) const LIMIT: usize = 4096;
static WRITER: Mutex<()> = Mutex::new(());

fn validate_part(part: &str) -> io::Result<()> {
    if matches!(part, "" | "." | "..")
        || part.contains(['\\', ':'])
        || part.chars().any(char::is_control)
        || part.ends_with([' ', '.'])
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(())
}

pub fn resolve(root: &Path, relative: &str) -> io::Result<PathBuf> {
    if !root.is_absolute() || root.symlink_metadata()?.is_symlink() {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut path = root.to_owned();
    if relative.is_empty() {
        return Ok(path);
    }
    for part in relative.split('/') {
        validate_part(part)?;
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
    read_snapshot(path)?.ok_or_else(|| io::ErrorKind::InvalidData.into())
}

/// A readable regular file can still be opened by a viewer without a text snapshot.
pub fn read_snapshot(path: &Path) -> io::Result<Option<String>> {
    if !path.symlink_metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let file = fs::File::open(path)?;
    if file.metadata()?.len() > LIMIT as u64 {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    file.take(LIMIT as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > LIMIT {
        return Ok(None);
    }
    Ok(String::from_utf8(bytes).ok())
}

pub fn create(root: &Path, relative: &str, text: &str) -> io::Result<()> {
    if text.len() > LIMIT || relative.starts_with('/') {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let (parent, name) = relative.rsplit_once('/').unwrap_or(("", relative));
    validate_part(name)?;
    let dir = resolve(root, parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(&dir)?;
    temp.write_all(text.as_bytes())?;
    temp.persist_noclobber(dir.join(name))
        .map_err(|e| e.error)?;
    Ok(())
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

// Decode off the UI thread. GPUI expects straight-alpha BGRA frames.
pub fn load_image(path: &Path) -> io::Result<std::sync::Arc<gpui::RenderImage>> {
    let invalid = io::ErrorKind::InvalidData;
    if !path.symlink_metadata()?.is_file() {
        return Err(invalid.into());
    }
    let mut bitmap = if path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg") || ext.eq_ignore_ascii_case("svgz"))
    {
        use resvg::{tiny_skia, usvg};
        static FONTS: std::sync::LazyLock<std::sync::Arc<usvg::fontdb::Database>> =
            std::sync::LazyLock::new(|| {
                let mut fonts = usvg::fontdb::Database::new();
                fonts.load_system_fonts();
                std::sync::Arc::new(fonts)
            });
        let mut options = usvg::Options::default();
        options.fontdb = FONTS.clone();
        // Never resolve file paths supplied by an SVG, even inside a mod.
        options.image_href_resolver.resolve_string = Box::new(|_, _| None);
        let tree = usvg::Tree::from_data(&fs::read(path)?, &options).map_err(|_| invalid)?;
        let size = tree.size().to_int_size();
        let mut pixmap = tiny_skia::Pixmap::new(size.width(), size.height()).ok_or(invalid)?;
        resvg::render(
            &tree,
            tiny_skia::Transform::identity(),
            &mut pixmap.as_mut(),
        );
        let mut buffer = image::RgbaImage::new(size.width(), size.height());
        for (out, pixel) in buffer.pixels_mut().zip(pixmap.pixels()) {
            let color = pixel.demultiply();
            *out = image::Rgba([color.red(), color.green(), color.blue(), color.alpha()]);
        }
        buffer
    } else {
        let mut reader = image::ImageReader::open(path)?.with_guessed_format()?;
        reader.no_limits();
        reader.decode().map_err(|_| invalid)?.into_rgba8()
    };
    for pixel in bitmap.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Ok(std::sync::Arc::new(gpui::RenderImage::new([
        image::Frame::new(bitmap),
    ])))
}

// Decode only bounded, mod-local files on the background executor. The VM
// gets colors, never a native path, URL, or an unrestricted image decoder.
pub fn program_icon(path: &Path, renderer: &gpui::SvgRenderer) -> io::Result<serde_json::Value> {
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
    fn binary_and_large_files_can_open_without_text() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("report.pdf");
        for bytes in [b"%PDF-1.7\n%\xff".to_vec(), vec![b'x'; LIMIT + 1]] {
            fs::write(&path, bytes)?;
            assert_eq!(read_snapshot(&path)?, None);
            assert_eq!(read(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        }
        assert!(read_snapshot(dir.path()).is_err());
        Ok(())
    }

    #[test]
    fn native_images_preserve_dimensions() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let bitmap = image::RgbImage::from_pixel(513, 129, image::Rgb([20, 30, 40]));
        for ext in ["png", "jpg", "jpeg", "webp", "bmp"] {
            let path = dir.path().join(format!("page.{ext}"));
            bitmap.save(&path)?;
            let frame = load_image(&path)?;
            assert_eq!(
                frame.size(0),
                gpui::size(gpui::DevicePixels(513), gpui::DevicePixels(129))
            );
            if ext == "png" {
                assert_eq!(&frame.as_bytes(0).unwrap()[..4], &[40, 30, 20, 255]);
            }
        }
        let path = dir.path().join("page.SVG");
        fs::write(
            &path,
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 12000 50">{}<rect width="10" height="10" fill="red"/></svg>"#,
                " ".repeat(70000)
            ),
        )?;
        let frame = load_image(&path)?;
        assert_eq!(frame.size(0).width.0, 12000);
        assert_eq!(&frame.as_bytes(0).unwrap()[..4], &[0, 0, 255, 255]);
        fs::write(&path, "invalid")?;
        assert!(load_image(&path).is_err());
        Ok(())
    }

    #[test]
    fn bounded_program_icons() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let renderer = gpui::SvgRenderer::new(std::sync::Arc::new(()));
        let path = dir.path().join("icon.svg");
        fs::write(
            &path,
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="#ff0000"/></svg>"##,
        )?;
        let decoded = program_icon(&path, &renderer)?;
        assert_eq!(decoded["pixels"][0], "#ff0000ff");
        fs::write(&path, "<svg><image href='outside.png'/></svg>")?;
        assert!(program_icon(&path, &renderer).is_err());
        fs::write(&path, "not svg")?;
        assert!(program_icon(&path, &renderer).is_err());
        let png = dir.path().join("pixel.png");
        image::RgbaImage::from_pixel(1, 1, image::Rgba([1, 2, 3, 4])).save(&png)?;
        assert_eq!(program_icon(&png, &renderer)?["pixels"][0], "#01020304");
        image::RgbaImage::new(33, 1).save(&png)?;
        assert!(program_icon(&png, &renderer).is_err());
        Ok(())
    }

    #[test]
    fn create_only_publishes_new_scoped_files() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        fs::create_dir(root.join("src"))?;
        let path = root.join("src/雪");
        assert!(replace(&path, "", "new").is_err());
        create(root, "src/雪", "one")?;
        assert_eq!(
            create(root, "src/雪", "two").unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(read(&path)?, "one");
        create(root, "empty", "")?;
        assert_eq!(read(&root.join("empty"))?, "");
        for bad in [
            "",
            "/file",
            "src/../file",
            "src//file",
            "missing/file",
            "src/",
        ] {
            assert!(create(root, bad, "").is_err());
        }
        assert!(create(root, "large", &"é".repeat(LIMIT)).is_err());
        assert!(!root.join("large").exists());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("src"), root.join("link"))?;
            assert!(create(root, "link/file", "").is_err());
        }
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
