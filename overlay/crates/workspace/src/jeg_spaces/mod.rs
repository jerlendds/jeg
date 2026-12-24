//! Session tabs point into native workspaces. Zed retains ownership of items,
//! unsaved buffers, split creation and project restoration.
mod model;
pub use model::*;

use crate::{MultiWorkspace, Pane, Workspace, jeg_panes, pane_group::Member};
use db::kvp::KeyValueStore;
use gpui::{App, Axis, Context, Entity, Focusable, Window};
use std::collections::BTreeMap;

mod document;
use document::Document;

pub struct TerminalReference(pub fn(&dyn crate::item::ItemHandle, &App) -> Option<Content>);
impl gpui::Global for TerminalReference {}

#[derive(Default)]
pub(crate) struct Binding {
    tab: Option<Tab>,
    panes: BTreeMap<String, gpui::EntityId>,
    watching: bool,
    revision: u64,
}

impl Binding {
    fn remember(&mut self, tab: &Tab, ws: &Workspace) {
        self.tab = Some(tab.clone());
        self.panes = ws
            .center_panes()
            .iter()
            .enumerate()
            .filter_map(|(slot, p)| Some((tab.layout.at_slot(slot)?.to_owned(), p.entity_id())))
            .collect();
    }

    fn capture(&self, ws: &Workspace, cx: &App) -> Option<Layout> {
        let tab = self.tab.as_ref()?;
        ws.jeg_session_layout(|slot, p| {
            if let Some((id, _)) = self
                .panes
                .iter()
                .find(|(_, entity)| **entity == p.entity_id())
                && let Some((_, content)) = tab.layout.find(id)
            {
                let content = if matches!(content, Content::Editor) {
                    terminal(p, cx).unwrap_or(Content::Editor)
                } else {
                    content.clone()
                };
                Layout::Pane {
                    id: id.clone(),
                    slot,
                    content,
                }
            } else {
                Layout::pane(slot, terminal(p, cx).unwrap_or(Content::Editor))
            }
        })
    }
}
fn terminal(p: &Entity<Pane>, cx: &App) -> Option<Content> {
    (cx.try_global::<TerminalReference>()?.0)(p.read(cx).active_item()?.as_ref(), cx)
}

impl Session {
    fn load(machine: &str, cx: &App) -> Result<Self, Error> {
        if machine != "local" {
            return Err(Error::Unavailable);
        }
        let store = KeyValueStore::global(cx);
        let legacy = store
            .scoped("jeg_spaces_v1")
            .read(machine)
            .map_err(|_| Error::Unavailable)?;
        Document::local(cx).open(legacy.as_deref())
    }

    fn restore_cursor(&mut self, key: &str, cx: &App) -> Result<(), Error> {
        if let Some(json) = KeyValueStore::global(cx)
            .scoped("jeg_cursors_v2")
            .read(key)
            .map_err(|_| Error::Unavailable)?
        {
            self.windows.insert(
                key.into(),
                serde_json::from_str(&json).map_err(|_| Error::Invalid)?,
            );
            self.reconcile();
        }
        Ok(())
    }

    fn save(&self, key: String, cx: &App) -> impl Future<Output = anyhow::Result<()>> + use<> {
        let store = KeyValueStore::global(cx);
        let json = self.cursor(&key).map(serde_json::to_string);
        async move {
            if let Some(json) = json {
                store.scoped("jeg_cursors_v2").write(key, json?).await?;
            }
            Ok(())
        }
    }
}

impl Layout {
    // Slots are validated in traversal order before any native edits.
    fn bind(&self, panes: &[&Entity<Pane>], used: &mut usize) -> Option<Member> {
        match self {
            Layout::Pane { slot, .. } => {
                if *slot != *used {
                    return None;
                }
                *used += 1;
                Some(Member::Pane((*panes.get(*slot)?).clone()))
            }
            Layout::Split {
                vertical,
                percent,
                first,
                second,
            } => {
                let weight = f32::from(*percent) / 50.0;
                Some(Member::Axis(crate::pane_group::PaneAxis::load(
                    if *vertical {
                        Axis::Vertical
                    } else {
                        Axis::Horizontal
                    },
                    vec![first.bind(panes, used)?, second.bind(panes, used)?],
                    Some(vec![weight, 2.0 - weight]),
                )))
            }
        }
    }
}

impl Workspace {
    pub fn jeg_space_key(&self) -> Option<String> {
        self.database_id().map(|id| i64::from(id).to_string())
    }

    /// Capture the native split tree in center-pane order. A provider supplies
    /// linked view/terminal identities or a previous leaf for a surviving pane.
    pub fn jeg_session_layout(
        &self,
        mut leaf: impl FnMut(usize, &Entity<Pane>) -> Layout,
    ) -> Option<Layout> {
        fn capture(
            member: &Member,
            slot: &mut usize,
            leaf: &mut impl FnMut(usize, &Entity<Pane>) -> Layout,
        ) -> Option<Layout> {
            match member {
                Member::Pane(pane) => {
                    let result = leaf(*slot, pane);
                    *slot += 1;
                    Some(result)
                }
                Member::Axis(axis) => {
                    let weights = axis.flexes.lock().clone();
                    let mut children = vec![];
                    for (index, member) in axis.members.iter().enumerate() {
                        children.push((
                            capture(member, slot, leaf)?,
                            weights.get(index).copied().unwrap_or(1.0),
                        ));
                    }
                    let (mut layout, mut total) = children.pop()?;
                    while let Some((child, weight)) = children.pop() {
                        total += weight;
                        layout = Layout::Split {
                            vertical: axis.axis == Axis::Vertical,
                            percent: (100.0 * weight / total).round().clamp(1.0, 99.0) as u8,
                            first: Box::new(child),
                            second: Box::new(layout),
                        };
                    }
                    Some(layout)
                }
            }
        }
        capture(&self.center.root, &mut 0, &mut leaf)
    }
}

struct Guard<'a, H> {
    host: &'a mut H,
    multi: &'a MultiWorkspace,
    cx: &'a App,
}
impl<H: Host> Host for Guard<'_, H> {
    fn live_cwd(&self, t: &Tab, p: &str) -> Option<String> {
        self.host.live_cwd(t, p)
    }
    fn valid_dir(&self, path: &str) -> bool {
        self.host.valid_dir(path)
    }
    fn home(&self) -> String {
        self.host.home()
    }
    fn dirty(&self, key: &str, tab: &Tab) -> bool {
        self.host.dirty(key, tab)
            || self
                .multi
                .workspaces()
                .chain(std::iter::once(self.multi.workspace()))
                .any(|entity| {
                    let workspace = entity.read(self.cx);
                    workspace.jeg_space_key().as_deref() == Some(key)
                        && workspace.items(self.cx).any(|item| item.is_dirty(self.cx))
                })
    }
    fn commit(
        &mut self,
        revision: u64,
        next: &Tree,
        removed: &BTreeMap<String, bool>,
    ) -> Result<(), Error> {
        self.host.commit(revision, next, removed)
    }
}

impl MultiWorkspace {
    /// Window keys are supplied by the restore owner, never a transient GPUI entity ID.
    pub fn apply_jeg_session(
        &self,
        session: &mut Session,
        window_key: &str,
        action: Action,
        host: &mut impl Host,
        cx: &App,
    ) -> Result<String, Error> {
        session.apply(
            window_key,
            action,
            &mut Guard {
                host,
                multi: self,
                cx,
            },
        )
    }

    /// Reuse surviving panes by identity and move surplus items before removing splits.
    pub fn focus_jeg_session(
        &mut self,
        session: &Session,
        window_key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Error> {
        let cursor = session.cursor(window_key).ok_or(Error::Missing)?;
        let (space, tab) = session.tree().lookup(&cursor.tab).ok_or(Error::Missing)?;
        let (slot, _) = tab.layout.find(&cursor.pane).ok_or(Error::Missing)?;
        let workspace = self
            .workspaces()
            .chain(std::iter::once(self.workspace()))
            .find(|w| w.read(cx).jeg_space_key().as_ref() == Some(&space.workspace))
            .cloned()
            .ok_or(Error::Unavailable)?;
        if self.workspace() != &workspace {
            if !self.multi_workspace_enabled(cx) {
                return Err(Error::Unavailable);
            }
            self.activate(workspace.clone(), None, window, cx);
        }
        workspace.update(cx, |ws, cx| {
            let mut unused: Vec<_> = ws.center_panes().into_iter().cloned().collect();
            let ids: Vec<_> = (0..).map_while(|slot| tab.layout.at_slot(slot)).collect();
            let mut panes: Vec<_> = ids
                .iter()
                .map(|id| {
                    let entity = self.jeg_binding.panes.get(*id)?;
                    let index = unused.iter().position(|p| p.entity_id() == *entity)?;
                    Some(unused.remove(index))
                })
                .collect();
            for pane in &mut panes {
                if pane.is_none() {
                    *pane = Some(if unused.is_empty() {
                        ws.add_pane(window, cx)
                    } else {
                        unused.remove(0)
                    });
                }
            }
            let panes: Vec<_> = panes.iter().flatten().collect();
            let pane = panes[slot].clone();
            let root = tab.layout.bind(&panes, &mut 0).ok_or(Error::Invalid)?;
            for extra in unused {
                // Suppress the implicit empty-pane removal event. The adapter
                // explicitly removes this split before replacing the root.
                let items: Vec<_> = extra.read(cx).items().cloned().collect();
                for item in items {
                    extra.update(cx, |source, cx| {
                        source.remove_item(item.item_id(), false, false, window, cx)
                    });
                    pane.update(cx, |destination, cx| {
                        destination.add_item_inner(
                            item,
                            false,
                            false,
                            false,
                            Some(destination.items_len()),
                            window,
                            cx,
                        );
                    });
                }
                ws.remove_pane(extra, None, window, cx);
            }
            ws.center.root = root;
            self.jeg_binding.remember(tab, ws);
            cx.notify();
            let zoomed = ws
                .maximized_pane
                .as_ref()
                .and_then(|p| p.upgrade())
                .or_else(|| {
                    ws.center_panes()
                        .into_iter()
                        .find(|p| p.read(cx).is_zoomed())
                        .cloned()
                });
            if ws.center_panes().len() > 1 {
                if cursor.zoom && zoomed.as_ref() != Some(&pane) {
                    jeg_panes::zoom(ws, &pane, window, cx).map_err(|_| Error::Unavailable)?;
                } else if !cursor.zoom
                    && let Some(previous) = zoomed
                {
                    jeg_panes::zoom(ws, &previous, window, cx).map_err(|_| Error::Unavailable)?;
                }
            }
            window.focus(&pane.focus_handle(cx), cx);
            Ok(())
        })
    }
}

impl Space {
    fn chrome(&self, machine: &str) -> serde_json::Value {
        use serde_json::json;
        let tabs = self
            .tabs
            .iter()
            .map(|tab| {
                json!({
                    "id": tab.id, "title": tab.title(), "named": tab.name.is_some(),
                })
            })
            .collect::<Vec<_>>();
        json!({
            "id": self.id, "machine": machine, "title": self.title(),
            "named": self.name.is_some(), "tabs": tabs,
        })
    }
}

mod local;
pub use local::{Command as SessionAction, SessionCommand, TerminalInfo};
mod machine;
pub(crate) use machine::RemoteSession;
