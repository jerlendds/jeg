use super::{Caller, CommandError, id};
use crate::zed::mods::{Permission, Topic};
use gpui::{App, BorrowAppContext as _, Focusable as _, Global, Window};
use project::Project;
use serde_json::{Map, Value, json};
use settings::Settings as _;
use std::collections::BTreeMap;
use theme::ActiveTheme as _;
use workspace::{Pane, Workspace};

type Provider = fn(&Workspace, &Window, &App) -> Value;

/// Feature owners register their read model, then call `changed` after publishing
/// new data. Providers are never evaluated on behalf of an ungranted caller.
#[derive(Default)]
pub(in crate::zed::mods) struct Providers {
    features: BTreeMap<&'static str, Provider>,
    key_revision: u64,
}

impl Global for Providers {}

impl Providers {
    pub(in crate::zed::mods) fn init(cx: &mut App) {
        cx.default_global::<Self>();
        cx.observe_global::<keymap_editor::KeymapEventChannel>(|cx| {
            cx.update_global::<Self, _>(|providers, _| providers.key_revision += 1);
        })
        .detach();
    }

    #[allow(dead_code, reason = "registration seam for feature owners")]
    pub(in crate::zed::mods) fn register(name: &'static str, provider: Provider, cx: &mut App) {
        cx.update_default_global::<Self, _>(|providers, _| {
            providers.features.insert(name, provider);
        });
    }

    #[allow(dead_code, reason = "invalidation seam for feature owners")]
    pub(in crate::zed::mods) fn changed(cx: &mut App) {
        cx.update_default_global::<Self, _>(|_, _| {});
    }
}

pub(super) fn focused_center<'a>(
    workspace: &'a Workspace,
    window: &Window,
    cx: &App,
) -> Option<&'a gpui::Entity<Pane>> {
    if !workspace::jeg_layout::editor_is_visible(workspace, cx) {
        return None;
    }
    workspace
        .center_panes()
        .into_iter()
        .find(|pane| pane.read(cx).focus_handle(cx).contains_focused(window, cx))
}

pub(in crate::zed::mods) fn collect(
    caller: Caller<'_>,
    project: Option<&Project>,
    live: Option<(&Workspace, &Window)>,
    cx: &App,
    mut include: impl FnMut(Topic) -> bool,
) -> Map<String, Value> {
    let mut data = Map::new();
    let mut insert = |name: &str, topic, permission, read: &dyn Fn() -> Value| {
        if caller.allows(permission) && include(topic) {
            data.insert(name.to_owned(), read());
        }
    };
    insert(
        "diagnostics",
        Topic::Diagnostics,
        Permission::ReadDiagnostics,
        &|| {
            let summary = project
                .map(|project| project.diagnostic_summary(false, cx))
                .unwrap_or_default();
            json!({ "errors": summary.error_count, "warnings": summary.warning_count })
        },
    );
    insert("project", Topic::Project, Permission::ReadProject, &|| {
        project
            .map(|project| {
                let roots = project
                    .visible_worktrees(cx)
                    .map(|root| {
                        let root = root.read(cx);
                        json!({ "name": root.root_name_str() })
                    })
                    .collect::<Vec<_>>();
                json!({ "remote": project.is_remote(), "roots": roots })
            })
            .unwrap_or_default()
    });
    insert(
        "workspace",
        Topic::Workspace,
        Permission::ReadWorkspace,
        &|| {
            live.map(|(workspace, _)| {
        json!({ "projectId": id(workspace.project().entity_id()), "paneCount": workspace.center_panes().len() })
    }).unwrap_or_default()
        },
    );
    insert("focus", Topic::Focus, Permission::ReadWorkspace, &|| {
        live.map(|(workspace, window)| {
            json!({
                "paneId": focused_center(workspace, window, cx).map(|pane| id(pane.entity_id())),
                "active": window.is_window_active(),
            })
        })
        .unwrap_or_default()
    });
    insert("panes", Topic::Panes, Permission::ReadPanes, &|| {
        live.map_or_else(
            || json!([]),
            |(workspace, window)| match caller {
                Caller::Mod(_) => {
                    // Item metadata is published after paint. Focus can change before
                    // the next paint, so sample it alongside the terminal handles.
                    let mut panes = workspace::jeg_panes::snapshot(workspace);
                    let focused = focused_center(workspace, window, cx).map(|p| id(p.entity_id()));
                    for pane in panes.as_array_mut().into_iter().flatten() {
                        pane["focused"] = json!(focused.as_deref() == pane["pane"].as_str());
                    }
                    panes
                }
                Caller::User => workspace::jeg_panes::facts(workspace, window, cx),
            },
        )
    });
    insert(
        "terminals",
        Topic::Terminals,
        Permission::ReadPanes,
        &|| {
            live.map_or_else(
                || json!([]),
                |(workspace, window)| super::super::panes::terminals(workspace, window, cx),
            )
        },
    );
    insert("window", Topic::Window, Permission::ReadWindow, &|| {
        live.map(|(_, window)| {
            json!({
                "id": window.window_handle().window_id().as_u64().to_string(),
                "visible": window.is_visible(),
                "maximized": window.is_maximized(),
                "fullscreen": window.is_fullscreen(),
            })
        })
        .unwrap_or_default()
    });
    insert(
        "settings",
        Topic::Settings,
        Permission::ReadSettings,
        &|| {
            let settings = theme_settings::ThemeSettings::get_global(cx);
            json!({
                "dark": cx.theme().appearance() == theme::Appearance::Dark,
                "uiFontSize": f32::from(settings.ui_font_size_settings()),
                "bufferFontSize": f32::from(settings.buffer_font_size_settings()),
            })
        },
    );
    insert("theme", Topic::Theme, Permission::ReadSettings, &|| {
        let theme = cx.theme();
        json!({
            "name": &*theme.name,
            "appearance": format!("{:?}", theme.appearance()).to_lowercase(),
            "colors": workspace::jeg_layout::appearance::tokens(cx),
        })
    });
    insert("layouts", Topic::Layouts, Permission::ReadLayout, &|| {
        live.map(|(workspace, _)| {
            let panes = workspace
                .center_panes()
                .into_iter()
                .map(|pane| id(pane.entity_id()))
                .collect::<Vec<_>>();
            let active = cx
                .try_global::<crate::zed::mods::config::Consumer>()
                .and_then(|consumer| (consumer.active_layout)(cx))
                .and_then(|path| {
                    path.file_stem()
                        .map(|name| name.to_string_lossy().into_owned())
                });
            json!({
                "paneIds": panes,
                "names": workspace::jeg_layout::names(cx),
                "activeLayout": active,
                "authored": workspace::jeg_layout::authored(cx),
                "options": workspace::jeg_layout::options::values(cx),
            })
        })
        .unwrap_or_default()
    });
    insert("keys", Topic::Keys, Permission::ReadKeys, &|| {
        let revision = cx
            .try_global::<Providers>()
            .map_or(0, |providers| providers.key_revision);
        json!({ "bindingCount": cx.key_bindings().borrow().bindings().len(), "revision": revision })
    });
    insert(
        "features",
        Topic::Features,
        Permission::ReadFeatures,
        &|| {
            let mut snapshots = Map::new();
            if let (Some((workspace, window)), Some(providers)) =
                (live, cx.try_global::<Providers>())
            {
                for (name, provider) in &providers.features {
                    snapshots.insert((*name).into(), provider(workspace, window, cx));
                }
            }
            Value::Object(snapshots)
        },
    );
    data
}

pub(super) fn select(
    mut snapshots: Map<String, Value>,
    topic: Option<&str>,
) -> Result<Value, CommandError> {
    match topic {
        None => Ok(Value::Object(snapshots)),
        Some(topic) => snapshots.remove(topic).ok_or(CommandError::new(
            "snapshot_unavailable",
            "Snapshot is unavailable to this caller",
        )),
    }
}
