//! Whether a blurred window would really be blurred. GPUI doesn't say, and a
//! window that is only see-through is hard to read.
use gpui::App;

pub(super) fn is_supported(cx: &App) -> bool {
    match cx.compositor_name() {
        // X11 has transparency without blur.
        "X11" | "headless" => false,
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        "Wayland" => wayland::is_supported(),
        _ => true,
    }
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod wayland {
    use std::sync::LazyLock;
    use wayland_client::{
        Connection, Dispatch, QueueHandle,
        globals::{GlobalListContents, registry_queue_init},
        protocol::wl_registry::{Event, WlRegistry},
    };

    /// The protocols that GPUI uses to ask for blur.
    const PROTOCOLS: [&str; 2] = [
        "ext_background_effect_manager_v1",
        "org_kde_kwin_blur_manager",
    ];

    struct Probe;

    impl Dispatch<WlRegistry, GlobalListContents> for Probe {
        fn event(
            _: &mut Self,
            _: &WlRegistry,
            _: Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    pub(super) fn is_supported() -> bool {
        // A compositor keeps its protocols, so ask it once.
        static SUPPORTED: LazyLock<bool> = LazyLock::new(|| {
            probe().unwrap_or_else(|error| {
                log::warn!("Could not ask the compositor about blur: {error:#}");
                false
            })
        });
        *SUPPORTED
    }

    fn probe() -> anyhow::Result<bool> {
        let connection = Connection::connect_to_env()?;
        let (globals, _queue) = registry_queue_init::<Probe>(&connection)?;
        Ok(globals.contents().with_list(|globals| {
            globals
                .iter()
                .any(|global| PROTOCOLS.contains(&global.interface.as_str()))
        }))
    }
}
