//! Session tabs point into native workspaces. Zed retains ownership of items,
//! unsaved buffers, split creation and project restoration.
mod model;
pub use model::*;

use crate::{MultiWorkspace, Pane, Workspace, jeg_panes, pane_group::Member};
use db::kvp::KeyValueStore;
use gpui::{App, Axis, Context, Entity, Focusable, Window};
use std::collections::BTreeMap;

const NAMESPACE: &str = "jeg_spaces_v1";

impl Session {
    pub fn load(machine: &str, cx: &App) -> Result<Self, Error> {
        match KeyValueStore::global(cx)
            .scoped(NAMESPACE)
            .read(machine)
            .map_err(|_| Error::Unavailable)?
        {
            Some(json) => Self::restore(machine, &json),
            None => Ok(Self::new(machine.to_owned())),
        }
    }

    /// Await each write before scheduling another for this machine.
    pub fn save(&self, cx: &App) -> impl Future<Output = anyhow::Result<()>> + use<> {
        let store = KeyValueStore::global(cx);
        let key = self.tree().machine.clone();
        let json = serde_json::to_string(self);
        async move { store.scoped(NAMESPACE).write(key, json?).await }
    }
}

impl Layout {
    // Restore split ratios only when every native pane can be reused exactly once.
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

    /// Rebind only after native workspace restore. Missing slots are stale,
    /// never a reason to create or discard an editor item.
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
        let pane = workspace
            .read(cx)
            .center_panes()
            .get(slot)
            .copied()
            .cloned()
            .ok_or(Error::Unavailable)?;
        let panes = workspace.read(cx).center_panes();
        let mut used = 0;
        let root = tab
            .layout
            .bind(&panes, &mut used)
            .filter(|_| used == panes.len())
            .ok_or(Error::Unavailable)?;
        if self.workspace() != &workspace {
            if !self.multi_workspace_enabled(cx) {
                return Err(Error::Unavailable);
            }
            self.activate(workspace.clone(), None, window, cx);
        }
        workspace.update(cx, |ws, cx| {
            ws.center.root = root;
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

mod local;
pub use local::{Command as SessionAction, SessionCommand, TerminalInfo};
