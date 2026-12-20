//! What mods can read about panes. The workspace knows its panes; a host that
//! links the terminal and mod crates describes the items inside them.
use super::style::PaneLook;
use crate::{ItemHandle, Pane, Workspace, jeg_layout::ModSlot};
use gpui::{AnyView, App, Entity, Global, Hsla, Rgba, Window};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::PathBuf;
use theme::ActiveTheme as _;

#[derive(Clone, Copy)]
pub struct Host {
    pub describe: fn(&dyn ItemHandle, &App) -> Item,
    /// The solid background of a full-screen program, if one covers the screen.
    pub program_background: fn(&dyn ItemHandle, &App) -> Option<Hsla>,
    /// Mount one copy of the mod for each pane, and drop all other copies. A
    /// pane keeps its native tab bar where the mod can't be mounted.
    pub headers: fn(
        &Workspace,
        Option<&ModSlot>,
        &[HeaderSlot],
        &mut Window,
        &mut App,
    ) -> Vec<Option<AnyView>>,
    /// Whether anything shown in this workspace reads `facts`.
    pub is_watched: fn(&Workspace, &App) -> bool,
    pub changed: fn(&mut App),
}

impl Global for Host {}

pub struct HeaderSlot {
    pub pane: gpui::EntityId,
    pub terminal: Option<String>,
}

/// The item shown in a pane.
#[derive(Default)]
pub struct Item {
    /// The terminal's ID, if the item is one.
    pub terminal: Option<String>,
    /// The mod's ID, if the item is one.
    pub mod_id: Option<String>,
    pub folder: Option<PathBuf>,
    /// None on the alternate screen.
    pub scroll: Option<Scroll>,
    pub agent: Option<Agent>,
    pub program: Option<Value>,
}

/// A terminal's view of its history, in rows.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Scroll {
    pub total: usize,
    pub offset: usize,
    pub len: usize,
    pub from_bottom: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Agent {
    pub app: String,
    pub status: String,
}

pub(super) fn describe(pane: &Pane, cx: &App) -> Item {
    pane.active_item()
        .zip(cx.try_global::<Host>())
        .map(|(item, host)| (host.describe)(item.as_ref(), cx))
        .unwrap_or_default()
}

/// The panes of the editor block, in layout order.
pub fn facts(workspace: &Workspace, window: &Window, cx: &App) -> Value {
    workspace
        .center_panes()
        .into_iter()
        .map(|pane| pane_facts(workspace, pane, window, cx))
        .collect()
}

fn pane_facts(workspace: &Workspace, pane: &Entity<Pane>, window: &Window, cx: &App) -> Value {
    let id = pane.entity_id();
    let panes = &workspace.jeg_panes;
    let state = pane.read(cx);
    let item = describe(state, cx);
    let folder = item.folder.or_else(|| {
        let path = state.active_item()?.project_path(cx)?;
        let path = workspace.project().read(cx).absolute_path(&path, cx)?;
        path.parent().map(ToOwned::to_owned)
    });
    let branch = folder.as_ref().and_then(|folder| {
        let git = workspace.project().read(cx).git_store().read(cx);
        let repository = git
            .repositories()
            .values()
            .map(|repository| repository.read(cx))
            .filter(|repository| folder.starts_with(&repository.work_directory_abs_path))
            .max_by_key(|repository| repository.work_directory_abs_path.as_os_str().len())?;
        Some(repository.branch.as_ref()?.name().to_owned())
    });
    json!({
        "pane": id.to_string(),
        "terminal": item.terminal,
        "mod": item.mod_id,
        "title": state.active_item().map(|item| item.tab_content_text(0, cx)),
        "name": panes.name(id),
        "folder": folder,
        "branch": branch,
        "agent": item.agent.as_ref().map(|agent| json!({"app":agent.app,"status":agent.status,"program":item.program})),
        "program": item.program,
        "focused": super::has_keyboard(workspace, pane, window, cx),
        "zoomed": panes.zoomed == Some(id),
        "movable": panes.can_move(),
        "scroll": item.scroll,
        "program_background": panes
            .program_background(pane, cx)
            .map(hex),
    })
}

/// Facts without the numbers that change with every row of output. Two sets
/// of facts differ here only if a mod should be told.
pub fn settled(mut facts: Value) -> Value {
    for pane in facts.as_array_mut().into_iter().flatten() {
        if let Some(scroll) = pane.get_mut("scroll").filter(|scroll| !scroll.is_null()) {
            *scroll = (scroll["from_bottom"] != 0).into();
        }
    }
    facts
}

/// The color under an opted-in header, before the pane's veil.
pub(super) fn program_color(look: &PaneLook, pane: &Pane, cx: &App) -> Option<Hsla> {
    let is_square = look.radius.is_none_or(|radius| radius == 0.);
    if !look.header.program_background || look.header.content.is_none() || !is_square {
        return None;
    }
    let host = cx.try_global::<Host>()?;
    (host.program_background)(pane.active_item()?.as_ref(), cx)
        .filter(|color| color.is_opaque() && cx.theme().colors().terminal_background.is_opaque())
}

/// The nearest `#rrggbb`. GPUI's own conversion rounds down.
fn hex(color: Hsla) -> String {
    let Rgba { r, g, b, .. } = color.into();
    let [r, g, b] = [r, g, b].map(|part| (part * 255.).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}
