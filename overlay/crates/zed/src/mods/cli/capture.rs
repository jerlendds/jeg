use super::*;

// A desktop crop can leak pixels from another application. Accept only a
// window-owned drawable, even if a screen capture provider is available.
pub(super) async fn save(
    id: Option<String>,
    path: PathBuf,
    cx: &mut gpui::AsyncApp,
) -> Result<Value> {
    use futures::{
        channel::oneshot,
        future::{Either, select},
    };
    ensure!(path.is_absolute(), "absolute output path required");
    let (sender, receiver) = oneshot::channel();
    let (handle, _drawable) = cx.update(|cx| -> Result<_> {
        let handle = match id {
            Some(id) => cx
                .windows()
                .into_iter()
                .find(|w| w.window_id().as_u64().to_string() == id),
            None => cx.active_window(),
        }
        .context("window unavailable")?;
        let guard = handle.update(cx, |_, window, _| -> Result<_> {
            ensure!(window.is_visible(), "no frame for hidden window");
            #[cfg(target_os = "linux")]
            let guard = redirect(window)?;
            #[cfg(not(target_os = "linux"))]
            let guard = ();
            // Next-frame callbacks run before paint. Wait through one whole
            // draw and present before sampling the same window handle.
            window.on_next_frame(move |window, _| {
                window.refresh();
                window.on_next_frame(move |_, _| {
                    let _ = sender.send(());
                });
            });
            window.refresh();
            Ok(guard)
        })??;
        Ok((handle, guard))
    })?;
    let deadline = cx
        .background_executor()
        .timer(std::time::Duration::from_secs(3));
    match select(receiver, deadline).await {
        Either::Left((Ok(()), _)) => {}
        _ => bail!("no frame available; retry after GPU recovery"),
    }
    let frame = cx
        .update(|cx| handle.update(cx, |_, window, _| read(window)))?
        .context("window readback failed; retry after GPU recovery")?;
    ensure!(!frame.is_empty(), "no frame available");
    cx.background_executor()
        .spawn(async move {
            let mut output = std::fs::File::create_new(&path).context("create new screenshot")?;
            frame.write_to(&mut output, image::ImageFormat::Png)?;
            Ok(json!({"path":path,"width":frame.width(),"height":frame.height()}))
        })
        .await
}

// An automatic redirection preserves normal presentation with or without
// a compositor. The server releases it when this private connection drops.
#[cfg(target_os = "linux")]
fn redirect(window: &Window) -> Result<x11rb::rust_connection::RustConnection> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::protocol::composite::{ConnectionExt as _, Redirect};
    let RawWindowHandle::Xcb(handle) = HasWindowHandle::window_handle(window)?.as_raw() else {
        bail!("native Wayland window readback unavailable");
    };
    let (conn, _) = x11rb::connect(None)?;
    conn.composite_query_version(0, 4)?.reply()?;
    conn.composite_redirect_window(handle.window.get(), Redirect::AUTOMATIC)?
        .check()?;
    Ok(conn)
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn read(window: &Window) -> Result<image::RgbaImage> {
    window.render_to_image()
}

#[cfg(target_os = "linux")]
fn read(window: &Window) -> Result<image::RgbaImage> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use x11rb::{
        connection::Connection,
        protocol::{
            composite::ConnectionExt as _,
            xproto::{ConnectionExt as _, ImageFormat, ImageOrder},
        },
    };
    let RawWindowHandle::Xcb(handle) = HasWindowHandle::window_handle(window)?.as_raw() else {
        bail!("native Wayland window readback unavailable");
    };
    let (conn, _) = x11rb::connect(None)?;
    conn.composite_query_version(0, 4)?.reply()?;
    let pixmap = conn.generate_id()?;
    conn.composite_name_window_pixmap(handle.window.get(), pixmap)?
        .check()
        .context("no frame; a mapped X11 window is required")?;
    let geometry = conn.get_geometry(pixmap)?.reply()?;
    let (w, h) = (geometry.width, geometry.height);
    ensure!(
        u64::from(w) * u64::from(h) <= 64 * 1024 * 1024,
        "frame too large"
    );
    let visual_id = conn
        .get_window_attributes(handle.window.get())?
        .reply()?
        .visual;
    let setup = conn.setup();
    let visual = setup
        .roots
        .iter()
        .flat_map(|s| &s.allowed_depths)
        .flat_map(|d| &d.visuals)
        .find(|v| v.visual_id == visual_id)
        .context("unknown X11 visual")?;
    ensure!(
        setup.image_byte_order == ImageOrder::LSB_FIRST
            && (visual.red_mask, visual.green_mask, visual.blue_mask) == (0xff0000, 0xff00, 0xff)
            && setup
                .pixmap_formats
                .iter()
                .any(|f| f.depth == geometry.depth && f.bits_per_pixel == 32),
        "unsupported window format"
    );
    let mut bytes = conn
        .get_image(ImageFormat::Z_PIXMAP, pixmap, 0, 0, w, h, u32::MAX)?
        .reply()?
        .data;
    for pixel in bytes.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    image::RgbaImage::from_raw(w.into(), h.into(), bytes).context("incomplete frame")
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn read(_: &Window) -> Result<image::RgbaImage> {
    bail!("window readback unavailable")
}
