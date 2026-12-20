//! Pane frames, navigation and rearrangement on top of the editor's own pane
//! group. Everything here moves or describes existing panes: their items,
//! focus handles and saved state stay with them.
mod chrome;
mod metadata;
mod names;
mod policy;
mod style;
#[cfg(test)]
mod tests;

pub(crate) use chrome::{CenterDecorator, TabBar, hovering, overlay};
pub use metadata::{Agent, HeaderSlot, Host, Item, Scroll, facts, settled};
pub(crate) use names::{label, load, save};
pub(crate) use policy::Zone;
pub use style::{HeaderPosition, PaneLook, Reveal};

use crate::{
    CloseAllItems, Event, Pane, SplitDirection, Workspace,
    jeg_layout::{self, Content, appearance::Cut},
    pane,
};
use gpui::{
    AnyView, App, Bounds, Context, Entity, EntityId, FocusHandle, Focusable as _, IntoElement,
    Pixels, SharedString, Styled as _, TaskExt as _, WeakEntity, Window, canvas,
};
use policy::Region;
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
};

const MAX_RECENT: usize = 128;
const MAX_NAME: usize = 80;

/// Why a pane command did nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// There is no such pane, or nothing in that direction.
    Missing,
    /// The command needs another pane beside this one.
    Alone,
}

/// The active layout's style for the panes of its editor block.
#[derive(Clone, PartialEq)]
struct Style {
    look: PaneLook,
    cut: Option<Cut>,
    movable: bool,
}

/// What a workspace remembers about its panes.
#[derive(Default)]
pub struct Panes {
    /// None in the native workspace.
    style: Option<Style>,
    /// False while native zoom covers the layout.
    is_composed: bool,
    count: usize,
    zoomed: Option<EntityId>,
    selected: Option<EntityId>,
    /// The pane with the keyboard in this frame.
    focused: Option<EntityId>,
    headers: HashMap<EntityId, AnyView>,
    tab_bars: HashMap<EntityId, TabBar>,
    /// Panes to draw again in this frame.
    stale: HashSet<EntityId>,
    all_stale: bool,
    names: HashMap<EntityId, SharedString>,
    saved_names: RefCell<Vec<Option<String>>>,
    /// Panes and reachable mods, most recently focused first.
    recent: Vec<EntityId>,
    dragging: Option<EntityId>,
    drop: Option<(EntityId, Zone)>,
    center: Rc<Cell<Option<Bounds<Pixels>>>>,
    blocks: Blocks,
    /// A composition block had the keyboard when the last frame was drawn.
    block_is_focused: bool,
    snapshot: RefCell<Option<Value>>,
    watched: RefCell<Value>,
}

/// A view in the layout that can hold the keyboard outside any pane.
#[derive(Clone)]
pub struct BlockFocus {
    pub handle: FocusHandle,
    /// Whether `pane.go` can reach it. Mods opt in.
    pub is_reachable: bool,
}

struct Block {
    view: EntityId,
    focus: BlockFocus,
    bounds: Bounds<Pixels>,
}

/// The blocks drawn in the last frame.
#[derive(Clone, Default)]
pub(crate) struct Blocks(Rc<RefCell<Vec<Block>>>);

impl Blocks {
    /// An invisible child that reports where its parent, a block, is.
    pub(crate) fn probe(&self, view: EntityId, focus: BlockFocus) -> impl IntoElement + use<> {
        let blocks = self.0.clone();
        canvas(
            move |bounds, _, _| {
                blocks.borrow_mut().push(Block {
                    view,
                    focus: focus.clone(),
                    bounds,
                })
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
        .size_full()
    }
}

impl Panes {
    /// Whether panes have frames. A pane alone has one only if the layout asks.
    fn is_framed(&self) -> bool {
        self.style
            .as_ref()
            .is_some_and(|style| style.look.lone || self.count > 1)
    }

    /// Whether the layout draws panes itself when one fills the editor block.
    pub(crate) fn is_styled(&self) -> bool {
        self.style.as_ref().is_some_and(|style| {
            style.cut.is_some() || (self.is_framed() && style.look != PaneLook::default())
        })
    }

    pub(crate) fn has_gap(&self) -> bool {
        self.style
            .as_ref()
            .is_some_and(|style| style.look.gap.is_some_and(|gap| gap > 0.))
    }

    fn can_move(&self) -> bool {
        self.count > 1
            && self.zoomed.is_none()
            && self.style.as_ref().is_some_and(|style| style.movable)
    }

    pub(crate) fn tab_bar(&self, pane: EntityId) -> TabBar {
        self.tab_bars.get(&pane).copied().unwrap_or_default()
    }

    /// Draw every pane again, because blocks show different items now.
    pub(crate) fn invalidate(&mut self) {
        self.all_stale = true;
    }

    /// Whether the pane's cached view is out of date. Notifying it while the
    /// workspace is being drawn would only reach the next frame.
    pub(crate) fn is_stale(&self, pane: EntityId) -> bool {
        self.stale.contains(&pane)
    }

    fn name(&self, pane: EntityId) -> Option<&SharedString> {
        self.names.get(&pane)
    }

    pub(crate) fn blocks(&self) -> &Blocks {
        &self.blocks
    }

    /// Whether a mod with this view is drawn as a pane's header.
    fn shows(&self, view: EntityId) -> bool {
        self.headers
            .values()
            .any(|header| header.entity_id() == view)
    }

    fn veil(&self, pane: &Entity<Pane>, cx: &App) -> Option<gpui::Hsla> {
        use theme::ActiveTheme as _;
        let strength = self.style.as_ref()?.look.veil.filter(|veil| *veil > 0.)?;
        let is_faded =
            self.count > 1 && self.zoomed.is_none() && self.selected != Some(pane.entity_id());
        is_faded.then(|| cx.theme().colors().editor_background.alpha(strength))
    }

    /// The color that a mod header sits on, if it is a program's.
    fn program_background(&self, pane: &Entity<Pane>, cx: &App) -> Option<gpui::Hsla> {
        self.headers.get(&pane.entity_id())?;
        let look = &self.style.as_ref()?.look;
        let color = metadata::program_color(look, pane.read(cx), cx)?;
        Some(self.veil(pane, cx).map_or(color, |veil| color.blend(veil)))
    }

    pub(crate) fn visited(&mut self, id: EntityId) {
        self.recent.retain(|recent| *recent != id);
        self.recent.insert(0, id);
        self.recent.truncate(MAX_RECENT);
    }

    fn hover(&mut self, pane: EntityId, zone: Option<Zone>, cx: &mut Context<Workspace>) {
        let drop = match zone {
            Some(zone) => Some((pane, zone)),
            None => self.drop.filter(|(target, _)| *target != pane),
        };
        if self.drop != drop {
            self.drop = drop;
            cx.notify();
        }
    }

    /// An invisible child that reports where the pane group is.
    pub(crate) fn probe(&self) -> impl IntoElement + use<> {
        let center = self.center.clone();
        canvas(
            move |bounds, _, _| center.set(Some(bounds)),
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
        .size_full()
    }
}

/// Whether a pane has the keyboard. An item of it shown in a block doesn't
/// count. An item that was just added isn't in the last frame's focus tree yet,
/// so ask it too.
fn has_keyboard(workspace: &Workspace, pane: &Entity<Pane>, window: &Window, cx: &App) -> bool {
    pane.focus_handle(cx).contains_focused(window, cx)
        || pane.read(cx).active_item().is_some_and(|item| {
            !jeg_layout::contains_view(workspace, item.item_id())
                && item.item_focus_handle(cx).contains_focused(window, cx)
        })
}

/// Settle how this frame draws each pane. `is_composed` is false while the
/// workspace is drawn without its layout.
pub(crate) fn prepare(
    workspace: &mut Workspace,
    is_composed: bool,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let center: Vec<_> = workspace.center_panes().into_iter().cloned().collect();
    let style = jeg_layout::with_editor_path(cx, |path| {
        let look = match path.last()?.content.as_ref()? {
            Content::Editor { pane, .. } => pane.clone().unwrap_or_default(),
            _ => return None,
        };
        Some(Style {
            cut: look.cut(path, cx),
            movable: path
                .iter()
                .rev()
                .find_map(|node| node.movable)
                .unwrap_or(true),
            look,
        })
    })
    .flatten();
    let zoomed = zoomed(workspace, cx);
    let selected = selected(workspace).map(|pane| pane.entity_id());
    let focused = center
        .iter()
        .find(|pane| has_keyboard(workspace, pane, window, cx))
        .map(|pane| pane.entity_id());
    let is_dragging = cx.has_active_drag();

    let panes = &mut workspace.jeg_panes;
    panes.style = style;
    panes.is_composed = is_composed;
    panes.count = center.len();
    panes.zoomed = zoomed;
    panes.selected = selected;
    panes.focused = focused;
    if !is_dragging {
        panes.dragging = None;
        panes.drop = None;
    }
    panes.block_is_focused = std::mem::take(&mut *panes.blocks.0.borrow_mut())
        .iter()
        .any(|block| block.focus.handle.contains_focused(window, cx));

    let header = workspace
        .jeg_panes
        .style
        .as_ref()
        .filter(|_| workspace.jeg_panes.is_framed())
        .map(|style| style.look.header.clone())
        .unwrap_or_default();
    let mut headers = HashMap::new();
    if let Some(host) = cx.try_global::<Host>().copied() {
        let slot = header.content.as_ref().filter(|_| !header.hidden);
        let slots: Vec<_> = center
            .iter()
            .filter(|_| slot.is_some())
            .map(|pane| HeaderSlot {
                pane: pane.entity_id(),
                terminal: metadata::describe(pane.read(cx), cx).terminal,
            })
            .collect();
        let views = (host.headers)(workspace, slot, &slots, window, cx);
        headers = slots
            .iter()
            .map(|slot| slot.pane)
            .zip(views)
            // Copies behind a zoomed pane keep running, but aren't drawn.
            .filter(|(pane, _)| zoomed.is_none_or(|zoomed| zoomed == *pane))
            .filter_map(|(pane, view)| Some((pane, view?)))
            .collect();
    }

    let panes = &mut workspace.jeg_panes;
    panes.headers = headers;
    let look = panes
        .style
        .as_ref()
        .map(|style| style.look.header.clone())
        .unwrap_or_default();
    let tab_bars = center
        .iter()
        .map(|pane| {
            let id = pane.entity_id();
            let bar = TabBar {
                hidden: look.hidden || panes.headers.contains_key(&id),
                bottom: look.position == style::HeaderPosition::Bottom,
                on_hover: look.reveal == style::Reveal::Hover,
            };
            (id, bar)
        })
        .collect();
    let before = std::mem::replace(&mut panes.tab_bars, tab_bars);
    let is_invalid = std::mem::take(&mut panes.all_stale);
    panes.stale = center
        .iter()
        .map(|pane| pane.entity_id())
        .filter(|id| {
            is_invalid || before.get(id).copied().unwrap_or_default() != panes.tab_bar(*id)
        })
        .collect();
}

/// Mod callbacks can hold exclusive access to an active pane item. Only
/// read the last published frame here, never traverse the live items.
pub fn snapshot(workspace: &Workspace) -> Value {
    workspace
        .jeg_panes
        .snapshot
        .borrow()
        .clone()
        .unwrap_or_else(|| Value::Array(Vec::new()))
}

/// Tell mods when a pane's facts change. Terminals redraw the workspace as they
/// print, so this runs after each frame and compares what mods would see.
pub(crate) fn watch(workspace: WeakEntity<Workspace>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |_, _, window, cx| {
            let Some(host) = cx.try_global::<Host>().copied() else {
                return;
            };
            let Some(workspace) = workspace.upgrade() else {
                return;
            };
            let state = workspace.read(cx);
            let panes = &state.jeg_panes;
            let has_colors = !panes.headers.is_empty()
                && panes
                    .style
                    .as_ref()
                    .is_some_and(|style| style.look.header.program_background);
            if !has_colors && !(host.is_watched)(state, cx) {
                panes.snapshot.take();
                panes.watched.take();
                return;
            }
            let current = facts(state, window, cx);
            if panes.snapshot.borrow().as_ref() == Some(&current) {
                return;
            }
            // Publish exact scroll counts even when no notification is due.
            let facts = settled(current.clone());
            panes.snapshot.replace(Some(current));
            if *panes.watched.borrow() == facts {
                return;
            }
            panes.watched.replace(facts);
            cx.defer(move |cx| {
                (host.changed)(cx);
                if has_colors {
                    workspace.update(cx, |_, cx| cx.notify());
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// Whether this view is on screen as a pane's header.
pub fn shows_header(workspace: &Workspace, view: EntityId, cx: &App) -> bool {
    jeg_layout::editor_is_visible(workspace, cx) && workspace.jeg_panes.shows(view)
}

/// The pane that this view is the header of.
pub fn header_pane(workspace: &Workspace, view: EntityId) -> Option<Entity<Pane>> {
    workspace
        .center_panes()
        .into_iter()
        .find(|pane| {
            let header = workspace.jeg_panes.headers.get(&pane.entity_id());
            header.is_some_and(|header| header.entity_id() == view)
        })
        .cloned()
}

/// Whether a composition block holds the keyboard. Commands without a pane
/// must not reach the pane that its view came from.
pub fn block_is_focused(workspace: &Workspace) -> bool {
    workspace.jeg_panes.block_is_focused
}

fn zoomed(workspace: &Workspace, cx: &App) -> Option<EntityId> {
    workspace
        .maximized_pane
        .as_ref()
        .and_then(|pane| pane.upgrade())
        .filter(|pane| workspace.center_panes().contains(&pane))
        .map(|pane| pane.entity_id())
        .or_else(|| {
            let is_zoomed = |pane: &&&Entity<Pane>| {
                pane.read(cx).is_zoomed()
                    && workspace.zoomed.as_ref() == Some(&pane.downgrade().into())
            };
            let panes = workspace.center_panes();
            panes.iter().find(is_zoomed).map(|pane| pane.entity_id())
        })
}

/// The pane that has, or would get back, the keyboard.
fn selected(workspace: &Workspace) -> Option<Entity<Pane>> {
    let center = workspace.center_panes();
    [
        Some(workspace.active_pane().clone()),
        workspace.last_center_pane(),
    ]
    .into_iter()
    .flatten()
    .find(|pane| center.contains(&pane))
    .or_else(|| center.first().map(|pane| (*pane).clone()))
}

fn regions(workspace: &Workspace) -> Vec<Region<Entity<Pane>>> {
    let mut regions = Vec::new();
    policy::collect_bounds(&workspace.center.root, &mut regions);
    if let ([pane], Some(bounds)) = (
        workspace.center_panes().as_slice(),
        workspace.jeg_panes.center.get(),
    ) {
        regions.push(Region {
            id: (*pane).clone(),
            bounds,
        });
    }
    regions
}

fn changed(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    workspace.serialize_workspace(window, cx);
    cx.notify();
}

fn ensure_pane(workspace: &Workspace, pane: &Entity<Pane>) -> Result<(), Refusal> {
    if workspace.center_panes().contains(&pane) {
        Ok(())
    } else {
        Err(Refusal::Missing)
    }
}

fn ensure_split(workspace: &Workspace, pane: &Entity<Pane>) -> Result<(), Refusal> {
    ensure_pane(workspace, pane)?;
    if workspace.center_panes().len() > 1 {
        Ok(())
    } else {
        Err(Refusal::Alone)
    }
}

#[derive(Clone)]
enum Stop {
    Pane(Entity<Pane>),
    Block(EntityId, FocusHandle),
}

impl Stop {
    fn id(&self) -> EntityId {
        match self {
            Self::Pane(pane) => pane.entity_id(),
            Self::Block(view, _) => *view,
        }
    }
}

/// Move the keyboard to the next pane or reachable mod in a direction.
pub fn go(
    workspace: &mut Workspace,
    direction: SplitDirection,
    window: &mut Window,
    cx: &mut App,
) -> Result<(), Refusal> {
    step(workspace, direction, false, window, cx)
}

/// `from_any_block` also starts from blocks that can't be reached, for keys
/// that only move focus.
pub(crate) fn step(
    workspace: &mut Workspace,
    direction: SplitDirection,
    from_any_block: bool,
    window: &mut Window,
    cx: &mut App,
) -> Result<(), Refusal> {
    let mut stops: Vec<_> = Vec::new();
    if jeg_layout::editor_is_visible(workspace, cx) {
        stops.extend(regions(workspace).into_iter().map(|region| Region {
            id: Stop::Pane(region.id),
            bounds: region.bounds,
        }));
    }
    let mut from = stops
        .iter()
        .find(|stop| matches!(&stop.id, Stop::Pane(pane) if has_keyboard(workspace, pane, window, cx)))
        .cloned();
    for block in workspace.jeg_panes.blocks.0.borrow().iter() {
        let stop = Region {
            id: Stop::Block(block.view, block.focus.handle.clone()),
            bounds: block.bounds,
        };
        if block.focus.handle.contains_focused(window, cx)
            && (block.focus.is_reachable || from_any_block)
        {
            from = Some(stop.clone());
        }
        if block.focus.is_reachable {
            stops.push(stop);
        }
    }
    let from = from.ok_or(Refusal::Missing)?;
    stops.retain(|stop| stop.id.id() != from.id.id());
    let recent = &workspace.jeg_panes.recent;
    let next = policy::neighbor(from.bounds, &stops, direction, |stop| {
        recent.iter().position(|recent| *recent == stop.id())
    })
    .ok_or(Refusal::Missing)?
    .clone();
    workspace.jeg_panes.visited(from.id.id());
    workspace.jeg_panes.visited(next.id());
    match next {
        Stop::Pane(pane) => window.focus(&pane.focus_handle(cx), cx),
        Stop::Block(_, handle) => window.focus(&handle, cx),
    }
    Ok(())
}

/// Let two panes trade places. The focused one keeps the keyboard.
pub fn swap(
    workspace: &mut Workspace,
    pane: &Entity<Pane>,
    target: &Entity<Pane>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(), Refusal> {
    ensure_split(workspace, pane)?;
    ensure_pane(workspace, target)?;
    if pane == target {
        return Err(Refusal::Missing);
    }
    workspace.center.swap(pane, target);
    changed(workspace, window, cx);
    Ok(())
}

/// Swap with the neighbor in a direction, whatever was focused before.
pub fn swap_toward(
    workspace: &mut Workspace,
    pane: &Entity<Pane>,
    direction: SplitDirection,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(), Refusal> {
    ensure_split(workspace, pane)?;
    let mut regions = regions(workspace);
    let index = regions
        .iter()
        .position(|region| region.id == *pane)
        .ok_or(Refusal::Missing)?;
    let from = regions.swap_remove(index);
    let target = policy::neighbor(from.bounds, &regions, direction, |_| None)
        .ok_or(Refusal::Missing)?
        .clone();
    swap(workspace, pane, &target, window, cx)
}

/// Finish a drag: trade places, or put the pane beside the target.
fn place(
    workspace: &mut Workspace,
    pane: &Entity<Pane>,
    target: &Entity<Pane>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let drop = workspace.jeg_panes.drop.take();
    let Some((_, zone)) = drop.filter(|(id, _)| *id == target.entity_id()) else {
        return;
    };
    let can_move = workspace.jeg_panes.can_move()
        && pane != target
        && ensure_split(workspace, pane).is_ok()
        && ensure_pane(workspace, target).is_ok();
    if !can_move {
        return;
    }
    match zone {
        Zone::Swap => workspace.center.swap(pane, target),
        Zone::Beside(side) => {
            if !workspace.center.remove(pane).unwrap_or(false) {
                return;
            }
            workspace.center.split(target, pane, side);
        }
    }
    changed(workspace, window, cx);
}

/// Move the pane's nearest border along the direction's axis.
pub fn resize(
    workspace: &mut Workspace,
    pane: &Entity<Pane>,
    direction: SplitDirection,
    amount: Pixels,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(), Refusal> {
    ensure_split(workspace, pane)?;
    let axis = direction.axis();
    let is_after =
        policy::has_border_after(&workspace.center.root, pane, axis).ok_or(Refusal::Missing)?;
    // `PaneGroup::resize` grows the pane, whichever side its border is on.
    let growth = if direction.increasing() == is_after {
        amount
    } else {
        -amount
    };
    let bounds = workspace.jeg_panes.center.get().unwrap_or(workspace.bounds);
    workspace.center.resize(pane, axis, growth, &bounds);
    changed(workspace, window, cx);
    Ok(())
}

/// Fill the editor block with one pane, or go back to the split.
pub fn zoom(
    workspace: &mut Workspace,
    pane: &Entity<Pane>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(), Refusal> {
    ensure_split(workspace, pane)?;
    let was_zoomed = zoomed(workspace, cx);
    for pane in workspace
        .center_panes()
        .into_iter()
        .cloned()
        .collect::<Vec<_>>()
    {
        if pane.read(cx).is_zoomed() {
            pane.update(cx, |pane, cx| pane.set_zoomed(false, cx));
            workspace.zoomed = None;
            workspace.zoomed_position = None;
        }
    }
    workspace.maximized_pane = (was_zoomed != Some(pane.entity_id())).then(|| pane.downgrade());
    window.focus(&pane.focus_handle(cx), cx);
    cx.emit(Event::ZoomChanged);
    cx.notify();
    Ok(())
}

/// Close a pane and everything in it, asking about unsaved changes.
pub fn close(
    workspace: &mut Workspace,
    pane: &Entity<Pane>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(), Refusal> {
    ensure_pane(workspace, pane)?;
    if pane.read(cx).items_len() == 0 {
        ensure_split(workspace, pane)?;
        pane.update(cx, |_, cx| {
            cx.emit(pane::Event::Remove {
                focus_on_pane: None,
            })
        });
        return Ok(());
    }
    let action = CloseAllItems {
        save_intent: None,
        close_pinned: true,
    };
    pane.update(cx, |pane, cx| pane.close_all_items(&action, window, cx))
        .detach_and_log_err(cx);
    Ok(())
}

/// Name a pane. An empty name clears it.
pub fn rename(
    workspace: &mut Workspace,
    pane: &Entity<Pane>,
    name: &str,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(), Refusal> {
    ensure_pane(workspace, pane)?;
    workspace.jeg_panes.set_name(pane.entity_id(), name);
    changed(workspace, window, cx);
    Ok(())
}

impl Panes {
    pub(crate) fn set_name(&mut self, pane: EntityId, name: &str) {
        let name: String = name.trim().chars().take(MAX_NAME).collect();
        if name.is_empty() {
            self.names.remove(&pane);
        } else {
            self.names.insert(pane, name.into());
        }
    }
}

/// Forget a closed pane. A split back to one pane is no longer zoomed.
pub(crate) fn removed(workspace: &mut Workspace, pane: EntityId) {
    workspace.jeg_panes.names.remove(&pane);
    workspace.jeg_panes.recent.retain(|recent| *recent != pane);
    if workspace.center_panes().len() < 2 {
        workspace.maximized_pane = None;
    }
}
