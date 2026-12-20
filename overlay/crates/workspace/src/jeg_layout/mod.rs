//! Opt-in composition of existing workspace views. This module never moves
//! editor items between panes or creates terminal sessions.
pub mod appearance;
mod files;
pub mod options;
#[path = "../jeg_overlays/mod.rs"]
pub mod overlays;
mod render;
mod schema;
mod state;

pub(crate) use render::prepare;
pub use schema::{Content, Header, Layout, ModSlot, Node, PanelMode, Size};
pub use state::observe;

use crate::{Toast, Workspace, jeg_panes::BlockFocus, notifications::NotificationId};
use anyhow::Result;
use gpui::{
    Action, AnyView, App, BorrowAppContext as _, Context, EntityId, Global, SharedString, Window,
};
use serde::Deserialize;
use serde_json::Value;
use state::{Layouts, filepath};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

/// An extension can supply a live view for a slot without owning the workspace
/// renderer. Exclusive ownership also reserves a containing native view (e.g.
/// the agent panel when one of its terminals is mounted in a block).
#[derive(Clone)]
pub struct Resource {
    pub view: AnyView,
    pub exclusive: Option<EntityId>,
    /// Set if the view can hold the keyboard outside any pane.
    pub focus: Option<BlockFocus>,
}

pub struct Providers {
    pub window_claims: fn(&Workspace, &mut Window, &mut App) -> std::collections::HashSet<EntityId>,
    pub visible_panel: fn(&Workspace, EntityId, &mut Window, &mut App),
    pub reconcile: fn(&Workspace, Option<(&str, &Layout)>, &mut App),
    pub resolve: fn(&Workspace, &str, &Content, &mut Window, &mut App) -> Option<Resource>,
}

impl Global for Providers {}

type SlotProvider = fn(&Workspace, &mut Window, &mut App) -> Option<Resource>;

#[derive(Default)]
struct Slots(BTreeMap<&'static str, SlotProvider>);
impl Global for Slots {}

/// Register an extension slot for pane framing, floating or chrome providers.
pub fn register_slot(name: &'static str, provider: SlotProvider, cx: &mut App) {
    cx.update_default_global::<Slots, _>(|slots, _| {
        slots.0.insert(name, provider);
    });
}

fn slot(name: &str, workspace: &Workspace, window: &mut Window, cx: &mut App) -> Option<Resource> {
    let provider = *cx.try_global::<Slots>()?.0.get(name)?;
    provider(workspace, window, cx)
}

pub fn is_composed(workspace: &Workspace, cx: &App) -> bool {
    workspace.zoomed_item().is_none()
        && cx.try_global::<Layouts>().is_some_and(|layouts| {
            layouts
                .saved
                .active
                .as_ref()
                .is_some_and(|id| layouts.entries.contains_key(id))
        })
}

pub fn editor_is_visible(workspace: &Workspace, cx: &App) -> bool {
    !is_composed(workspace, cx) || workspace.jeg_layout_editor_visible
}

gpui::actions!(jeg_layout, [Cycle, Native]);

macro_rules! action {
    ($name:ident { $($field:ident: $ty:ty),* $(,)? }) => {
        #[derive(Action, Clone, Debug, Deserialize, PartialEq, schemars::JsonSchema)]
        #[action(namespace = jeg_layout)]
        pub struct $name { $(pub $field: $ty),* }
    };
}

action!(Switch { name: Option<String> });
action!(Set { name: Option<String>, layout: Value });
action!(Show { id: String });
action!(Hide { id: String });
action!(Toggle { id: String });
action!(Select {
    stack: String,
    child: String
});
action!(Resize { id: String, px: Option<f32>, weight: Option<f32> });
#[derive(Action, Clone, Debug, Deserialize, PartialEq, schemars::JsonSchema)]
#[action(namespace = jeg_layout)]
pub struct CloneLayout {
    pub name: Option<String>,
    #[serde(rename = "as")]
    pub as_name: Option<String>,
}
action!(Reset { name: Option<String> });

pub fn init(root: Option<PathBuf>, cx: &mut App) {
    Layouts::init(root, cx);
    appearance::init(cx);
}

pub fn apply(path: &Path, json: Option<&Value>, cx: &mut App) -> Result<()> {
    let Some(name) = path.file_stem().and_then(|name| name.to_str()) else {
        return Ok(());
    };
    let layout: Option<Layout> = json
        .cloned()
        .map(|value| Layout::parse(value, name))
        .transpose()?;
    let unsupported = layout
        .as_ref()
        .map(Layout::unsupported_options)
        .unwrap_or_default();
    cx.update_global::<Layouts, _>(|layouts, _| layouts.ingest(name, layout))?;
    // The layout is live; this only reports the declarations it skipped.
    anyhow::ensure!(
        unsupported.is_empty(),
        "Loaded without {}",
        unsupported.join("; ")
    );
    Ok(())
}

/// Authored content, before any remembered clicks or option overrides.
pub fn authored(cx: &App) -> Value {
    Layouts::active(cx)
        .map(|active| serde_json::json!(active.authored.as_ref()))
        .unwrap_or(Value::Null)
}

/// Read just the active name while building the workspace dispatch context.
pub(crate) fn active_key_context(cx: &App) -> Option<String> {
    let layouts = cx.try_global::<Layouts>()?;
    let name = layouts.saved.active.as_ref()?;
    layouts
        .entries
        .contains_key(name)
        .then(|| key_context_id(name))
}

/// Encode arbitrary layout names as a single GPUI context identifier.
pub fn key_context_id(name: &str) -> String {
    use std::fmt::Write as _;
    let mut key = String::from("JegLayout_");
    for byte in name.bytes() {
        write!(key, "{byte:02x}").unwrap();
    }
    key
}

pub fn active_file(cx: &App) -> Option<PathBuf> {
    Layouts::active(cx).map(|layout| filepath(&layout.name))
}

pub fn commands(cx: &App) -> Vec<(SharedString, Box<dyn Action>)> {
    let Some(layouts) = cx.try_global::<Layouts>() else {
        return Vec::new();
    };
    let mut commands: Vec<_> = layouts
        .entries
        .iter()
        .map(|(name, layout)| {
            (
                format!("Layout: {} ({name}) — {}", layout.title, layout.describe()).into(),
                Switch {
                    name: Some(name.clone()),
                }
                .boxed_clone(),
            )
        })
        .collect();
    commands.extend([
        ("Layout: Native Workspace".into(), Native.boxed_clone()),
        (
            "Layout: Duplicate Current".into(),
            CloneLayout {
                name: None,
                as_name: None,
            }
            .boxed_clone(),
        ),
        (
            "Layout: Reset Current Clicks".into(),
            Reset { name: None }.boxed_clone(),
        ),
    ]);
    if let Some(composition) = Layouts::active(cx) {
        composition.layout().root.visit(&mut |node| {
            if composition.is_locked(node, options::Field::Hidden) {
                return;
            }
            let (label, action) = if composition.hidden(node) {
                (
                    "Show",
                    Show {
                        id: node.id.clone(),
                    }
                    .boxed_clone(),
                )
            } else {
                (
                    "Hide",
                    Hide {
                        id: node.id.clone(),
                    }
                    .boxed_clone(),
                )
            };
            commands.push((
                format!("Layout: {label} {} ({})", node.label(), node.id).into(),
                action,
            ));
        });
    }
    commands
}

pub fn register(workspace: &mut Workspace, cx: &mut Context<Workspace>) {
    observe(cx, |_, cx| cx.notify());
    workspace.register_action(|workspace, _: &Cycle, _, cx| {
        edit(workspace, cx, |layouts| layouts.switch(None));
    });
    workspace.register_action(|workspace, _: &Native, _, cx| {
        edit(workspace, cx, |layouts| layouts.switch(Some("native")));
    });
    workspace.register_action(|workspace, action: &Switch, _, cx| {
        edit(workspace, cx, |layouts| {
            layouts.switch(action.name.as_deref())
        });
    });
    workspace.register_action(|workspace, action: &Set, _, cx| {
        edit(workspace, cx, |layouts| {
            layouts.set(
                action.name.as_deref(),
                Layout::parse(
                    action.layout.clone(),
                    action.name.as_deref().unwrap_or("Layout"),
                )?,
            )
        });
    });
    workspace.register_action(|workspace, action: &Show, _, cx| {
        edit(workspace, cx, |layouts| {
            layouts.hidden(&action.id, Some(false))
        });
    });
    workspace.register_action(|workspace, action: &Hide, _, cx| {
        edit(workspace, cx, |layouts| {
            layouts.hidden(&action.id, Some(true))
        });
    });
    workspace.register_action(|workspace, action: &Toggle, _, cx| {
        edit(workspace, cx, |layouts| layouts.hidden(&action.id, None));
    });
    workspace.register_action(|workspace, action: &Select, _, cx| {
        edit(workspace, cx, |layouts| {
            layouts.select(&action.stack, &action.child)
        });
    });
    workspace.register_action(|workspace, action: &Resize, _, cx| {
        edit(workspace, cx, |layouts| {
            layouts.resize(
                &[(
                    &action.id,
                    schema::Size {
                        px: action.px,
                        weight: action.weight,
                    },
                )],
                true,
            )
        });
    });
    workspace.register_action(|workspace, action: &CloneLayout, _, cx| {
        edit(workspace, cx, |layouts| {
            layouts.duplicate(action.name.as_deref(), action.as_name.as_deref())
        });
    });
    workspace.register_action(|workspace, action: &Reset, _, cx| {
        edit(workspace, cx, |layouts| {
            layouts.reset(action.name.as_deref())
        });
    });
}

fn edit(
    workspace: &mut Workspace,
    cx: &mut Context<Workspace>,
    edit: impl FnOnce(&mut Layouts) -> Result<()>,
) {
    if let Err(error) = Layouts::change(cx, edit) {
        workspace.show_toast(
            Toast::new(
                NotificationId::unique::<Layouts>(),
                format!("Layout: {error:#}"),
            )
            .autohide(),
            cx,
        );
    }
}

pub fn contains_view(workspace: &Workspace, view: EntityId) -> bool {
    workspace.jeg_layout_claims.contains(&view) && workspace.zoomed_item().is_none()
}

/// Read the active layout's nodes from its root down to the editor block, with
/// options applied. Zoom doesn't hide them.
pub(crate) fn with_editor_path<R>(cx: &App, read: impl FnOnce(&[&Node]) -> R) -> Option<R> {
    let composition = Layouts::active(cx)?;
    let mut path = Vec::new();
    composition
        .layout()
        .root
        .editor_path(&mut path)
        .then(|| read(&path))
}

#[cfg(test)]
mod tests;

pub fn names(cx: &App) -> Vec<String> {
    cx.try_global::<Layouts>()
        .map(|layouts| layouts.entries.keys().cloned().collect())
        .unwrap_or_default()
}

/// Invoke a layout operation from an already-authorized host dispatcher.
pub fn execute(command: &str, args: Value, cx: &mut App) -> Result<Value> {
    if command == "layout.list" {
        let layouts = cx.global::<Layouts>();
        return Ok(serde_json::json!({
            "active": Layouts::active(cx).map(|active| active.name),
            "layouts": layouts.entries.iter().map(|(id, layout)| serde_json::json!({
                "id": id, "title": layout.title, "preview": layout.describe()
            })).collect::<Vec<_>>()
        }));
    }
    let args = if args.is_null() {
        serde_json::json!({})
    } else {
        args
    };
    // The same typed actions back both the keymap and allowlisted host APIs.
    Layouts::change(cx, |layouts| -> Result<()> {
        match command {
            "layout.switch" => {
                layouts.switch(serde_json::from_value::<Switch>(args)?.name.as_deref())
            }
            "layout.set" => {
                let action: Set = serde_json::from_value(args)?;
                layouts.set(
                    action.name.as_deref(),
                    Layout::parse(action.layout, action.name.as_deref().unwrap_or("Layout"))?,
                )
            }
            "layout.show" => layouts.hidden(&serde_json::from_value::<Show>(args)?.id, Some(false)),
            "layout.hide" => layouts.hidden(&serde_json::from_value::<Hide>(args)?.id, Some(true)),
            "layout.toggle" => layouts.hidden(&serde_json::from_value::<Toggle>(args)?.id, None),
            "layout.select" => {
                let action: Select = serde_json::from_value(args)?;
                layouts.select(&action.stack, &action.child)
            }
            "layout.resize" => {
                let action: Resize = serde_json::from_value(args)?;
                layouts.resize(
                    &[(
                        &action.id,
                        Size {
                            px: action.px,
                            weight: action.weight,
                        },
                    )],
                    true,
                )
            }
            "layout.clone" => {
                let action: CloneLayout = serde_json::from_value(args)?;
                layouts.duplicate(action.name.as_deref(), action.as_name.as_deref())
            }
            "layout.reset" => layouts.reset(serde_json::from_value::<Reset>(args)?.name.as_deref()),
            _ => anyhow::bail!("unknown layout command"),
        }
    })?;
    Ok(serde_json::json!({ "accepted": true }))
}

impl Workspace {
    pub fn jeg_panel_mode(&self, panel: EntityId) -> Option<PanelMode> {
        self.jeg_panel_modes.get(&panel).copied()
    }
}
