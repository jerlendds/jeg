use super::{
    ModView, Mods, ModsPanel,
    catalog::{Definition, Surface},
    config, panes,
    reload::Registry,
    state::LocalKey,
};
use gpui::{App, AppContext as _, Entity, FocusHandle, Focusable as _, Window};
use serde_json::Value;
use std::{collections::BTreeMap, sync::Arc};
use terminal_view::{TerminalView, terminal_panel::TerminalPanel};
use workspace::{
    Workspace,
    item::Item as _,
    jeg_layout::{self, Content, Header, Layout, ModSlot, Resource},
    jeg_panes::BlockFocus,
};

#[derive(Default)]
pub(super) struct Views {
    layout: Option<String>,
    slots: BTreeMap<String, (ModSlot, Entity<ModView>)>,
}

pub(super) fn init(production: bool, cx: &mut App) {
    jeg_layout::init(production.then(|| paths::config_dir().join("layouts")), cx);
    cx.set_global(config::Consumer {
        apply: |path, value, cx| {
            if config::is_layout(path) {
                jeg_layout::apply(path, value, cx)?;
            }
            Ok(())
        },
        active_layout: jeg_layout::active_file,
    });
    cx.set_global(jeg_layout::Providers {
        reconcile,
        resolve,
        visible_panel: super::worktrees::visible_panel,
    });
    panes::init(cx);
    super::worktrees::init(cx);
}

/// Layout options fall back while a mod that a choice shows can't be mounted.
pub(super) fn publish_mods(registry: Entity<Registry>, cx: &mut App) {
    let mods = registry
        .read(cx)
        .mods
        .values()
        .filter(|definition| definition.source.is_some())
        .map(|definition| definition.id.clone())
        .collect();
    jeg_layout::options::set_available_mods(mods, cx);
}

fn reconcile(workspace: &Workspace, active: Option<(&str, &Layout)>, cx: &mut App) {
    let Some(panel) = workspace.panel::<ModsPanel>(cx) else {
        return;
    };
    let layout_name = active.map(|(name, _)| name);
    let views = &panel.read(cx).layout_views;
    if views.layout.as_deref() == layout_name && views.slots.is_empty() {
        return;
    }
    let mut expected = BTreeMap::new();
    if let Some((_, layout)) = active {
        collect_slots(&layout.root, &mut expected);
    }
    // Don't lease or mutate the panel on ordinary frames with stable slots.
    if views.layout.as_deref() == layout_name
        && views
            .slots
            .iter()
            .all(|(id, (slot, _))| expected.get(id) == Some(&slot))
    {
        return;
    }
    panel.update(cx, |panel, _| {
        let views = &mut panel.layout_views;
        if views.layout.as_deref() == layout_name {
            views
                .slots
                .retain(|id, (slot, _)| expected.get(id).copied() == Some(&*slot));
        } else {
            views.slots.clear();
            views.layout = layout_name.map(str::to_owned);
        }
    });
}

fn collect_slots<'a>(node: &'a jeg_layout::Node, slots: &mut BTreeMap<String, &'a ModSlot>) {
    if let Some(Content::Mod(slot)) = &node.content {
        slots.insert(node.id.clone(), slot);
    }
    if let Some(Header::Mod(slot)) = &node.header {
        slots.insert(format!("{}:header", node.id), slot);
    }
    for child in &node.children {
        collect_slots(child, slots);
    }
}

fn resolve(
    workspace: &Workspace,
    id: &str,
    content: &Content,
    window: &mut Window,
    cx: &mut App,
) -> Option<Resource> {
    let mut exclusive = None;
    let block = |handle: FocusHandle| BlockFocus {
        handle,
        is_reachable: false,
    };
    let mut focus = None;
    let view = match content {
        Content::Mod(slot) => {
            let view = mod_view(workspace, id, slot, window, cx)?;
            let state = view.read(cx);
            if state.definition.manifest.focusable {
                focus = Some(BlockFocus {
                    handle: state.focus.clone(),
                    is_reachable: true,
                });
            }
            view.into()
        }
        Content::Terminal { terminal } => {
            let named = |view: &Entity<TerminalView>| {
                view.read(cx).tab_content_text(0, cx).as_ref() == terminal
            };
            let panel = workspace.panel::<TerminalPanel>(cx);
            let panel_panes = panel
                .as_ref()
                .map(|panel| panel.read(cx).panes())
                .unwrap_or_default();
            let view = if terminal == "active" {
                workspace.active_item_as::<TerminalView>(cx).or_else(|| {
                    panel_panes
                        .iter()
                        .filter_map(|pane| pane.read(cx).active_item()?.downcast::<TerminalView>())
                        .next()
                })
            } else {
                workspace
                    .items_of_type::<TerminalView>(cx)
                    .chain(
                        panel_panes
                            .iter()
                            .flat_map(|pane| pane.read(cx).items_of_type::<TerminalView>()),
                    )
                    .find(named)
            };
            let view = view?;
            focus = Some(block(view.focus_handle(cx)));
            view.into()
        }
        Content::Agent { agent } => {
            let handle = workspace.panel::<agent_ui::AgentPanel>(cx)?;
            let panel = handle.read(cx);
            if let Some(view) = panel.visible_terminal_view()
                && (agent == "focused" || view.read(cx).tab_content_text(0, cx).as_ref() == agent)
            {
                exclusive = Some(handle.entity_id());
                focus = Some(block(view.focus_handle(cx)));
                view.clone().into()
            } else {
                let view = if agent == "focused" {
                    panel.active_conversation_view()
                } else {
                    panel
                        .retained_threads()
                        .iter()
                        .find_map(|(id, view)| (id.to_key_string() == *agent).then_some(view))
                }?;
                exclusive = Some(handle.entity_id());
                focus = Some(block(view.focus_handle(cx)));
                view.clone().into()
            }
        }
        _ => return None,
    };
    Some(Resource {
        view,
        exclusive,
        focus,
    })
}

fn mod_view(
    workspace: &Workspace,
    id: &str,
    slot: &ModSlot,
    window: &Window,
    cx: &mut App,
) -> Option<Entity<ModView>> {
    let panel = workspace.panel::<ModsPanel>(cx)?;
    let registry = cx.global::<Mods>().0.clone();
    let definition = registry.read(cx).mods.get(&slot.name)?.clone();
    if definition.source.is_none() {
        return None;
    }
    if let Some((_, view)) = panel.read(cx).layout_views.slots.get(id) {
        return Some(view.clone());
    }
    let props = slot.props.clone();
    let key = LocalKey::new(&definition.id, &props).ok()?;
    let view = mount(
        workspace,
        definition,
        props,
        key,
        Surface::Layout,
        window,
        cx,
    )?;
    panel.update(cx, |panel, _| {
        panel
            .layout_views
            .slots
            .insert(id.to_owned(), (slot.clone(), view.clone()));
    });
    Some(view)
}

/// Start a copy of an approved mod for the host to draw.
pub(super) fn mount(
    workspace: &Workspace,
    definition: Arc<Definition>,
    props: Value,
    key: LocalKey,
    surface: Surface,
    window: &Window,
    cx: &mut App,
) -> Option<Entity<ModView>> {
    if !definition.still_authorized(paths::config_dir()) {
        return None;
    }
    let registry = cx.global::<Mods>().0.clone();
    let owner = workspace.weak_handle();
    let project = workspace.project().downgrade();
    let window_handle = window.window_handle();
    let view = registry.update(cx, |registry, cx| {
        if !registry.has_room(surface, cx) {
            return None;
        }
        let view = cx.new(|cx| {
            ModView::new(
                definition,
                props,
                key,
                owner,
                project,
                surface,
                window_handle,
                cx,
            )
        });
        registry.views.push(view.downgrade());
        Some(view)
    })?;
    let mounted = view.downgrade();
    window.defer(cx, move |window, cx| {
        let _ = mounted.update(cx, |view, cx| view.observe_visibility(window, cx));
    });
    Some(view)
}
