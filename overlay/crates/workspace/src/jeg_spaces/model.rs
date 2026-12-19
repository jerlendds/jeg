//! One ordered session tree per machine. Window cursors never travel to the authority.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tree {
    pub machine: String,
    pub revision: u64,
    pub spaces: Vec<Space>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Space {
    pub id: String,
    pub workspace: String,
    pub name: Option<String>,
    pub tabs: Vec<Tab>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tab {
    pub id: String,
    pub name: Option<String>,
    pub cwd: String,
    pub layout: Layout,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    Split {
        vertical: bool,
        percent: u8,
        first: Box<Layout>,
        second: Box<Layout>,
    },
    Pane {
        id: String,
        slot: usize,
        content: Content,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Content {
    Editor,
    Mod {
        owner: String,
        view: String,
        #[serde(default)]
        props: serde_json::Value,
    },
    Terminal {
        address: String,
        label: Option<String>,
        keep: bool,
    },
}
impl Layout {
    pub fn pane(slot: usize, content: Content) -> Self {
        Self::Pane {
            id: id(),
            slot,
            content,
        }
    }
    pub fn find(&self, key: &str) -> Option<(usize, &Content)> {
        match self {
            Self::Pane { id, slot, content } => (id == key).then_some((*slot, content)),
            Self::Split { first, second, .. } => first.find(key).or_else(|| second.find(key)),
        }
    }
    pub fn at_slot(&self, index: usize) -> Option<&str> {
        match self {
            Self::Pane { id, slot, .. } => (*slot == index).then_some(id),
            Self::Split { first, second, .. } => {
                first.at_slot(index).or_else(|| second.at_slot(index))
            }
        }
    }
    pub fn first_id(&self) -> &str {
        match self {
            Self::Pane { id, .. } => id,
            Self::Split { first, .. } => first.first_id(),
        }
    }
    fn check<'a>(&'a self, ids: &mut HashSet<&'a str>, slots: &mut usize) -> bool {
        match self {
            Self::Pane { id, slot, content } => {
                if id.is_empty() || !ids.insert(id) || *slot != *slots {
                    return false;
                }
                *slots += 1;
                match content {
                    Content::Editor => true,
                    Content::Mod { owner, view, .. } => !owner.is_empty() && !view.is_empty(),
                    Content::Terminal { address, .. } => !address.is_empty(),
                }
            }
            Self::Split {
                percent,
                first,
                second,
                ..
            } => (1..100).contains(percent) && first.check(ids, slots) && second.check(ids, slots),
        }
    }
    fn terminals(&self, out: &mut BTreeMap<String, bool>) {
        match self {
            Self::Pane {
                content: Content::Terminal { address, keep, .. },
                ..
            } => *out.entry(address.clone()).or_default() |= *keep,
            Self::Split { first, second, .. } => {
                first.terminals(out);
                second.terminals(out);
            }
            _ => {}
        }
    }
}
impl Tab {
    pub fn title(&self) -> &str {
        self.name.as_deref().unwrap_or_else(|| {
            self.cwd
                .rsplit(['/', '\\'])
                .find(|part| !part.is_empty())
                .unwrap_or(&self.cwd)
        })
    }
}
impl Space {
    pub fn title(&self) -> &str {
        self.name.as_deref().unwrap_or_else(|| self.tabs[0].title())
    }
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor {
    pub tab: String,
    pub pane: String,
    pub zoom: bool,
    pub settled: bool,
    pub recent: Vec<String>,
    #[serde(default)]
    pub recent_tabs: Vec<String>,
    #[serde(default)]
    selected: BTreeMap<String, String>,
    #[serde(default)]
    remembered: BTreeMap<String, (String, bool, bool)>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    tree: Tree,
    pub(super) windows: BTreeMap<String, Cursor>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Missing,
    Invalid,
    Confirm,
    Dirty,
    Unavailable,
    Conflict,
}
type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Copy)]
pub enum Level {
    Space,
    Tab,
}
pub enum Action {
    New {
        workspace: String,
        cwd: Option<String>,
        layout: Layout,
        focus: bool,
    },
    NewTab {
        space: String,
        cwd: Option<String>,
        layout: Layout,
        focus: bool,
    },
    Rename(String, Option<String>),
    Move(String, usize),
    Select(String),
    Next(Level),
    Prev(Level),
    Close {
        id: String,
        confirmed: bool,
    },
    Focus {
        pane: String,
        zoom: bool,
    },
    Settle(bool),
    Update {
        tab: String,
        cwd: String,
        layout: Layout,
    },
    AdoptLabel(String),
}
/// The service must compare revisions and apply detach/park effects atomically.
/// A true value means keep and park. Never kill a process from the editor.
pub trait Host {
    fn live_cwd(&self, tab: &Tab, pane: &str) -> Option<String>;
    fn valid_dir(&self, path: &str) -> bool;
    fn home(&self) -> String;
    fn dirty(&self, workspace: &str, tab: &Tab) -> bool;
    fn commit(
        &mut self,
        expected: u64,
        next: &Tree,
        removed: &BTreeMap<String, bool>,
    ) -> Result<()>;
}
fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn reorder<T>(items: &mut Vec<T>, from: usize, to: usize) -> Result<()> {
    if to >= items.len() {
        return Err(Error::Invalid);
    }
    let item = items.remove(from);
    items.insert(to, item);
    Ok(())
}
impl Tree {
    pub(super) fn validate(&self) -> Result<()> {
        let mut ids = HashSet::new();
        let mut projects = HashSet::new();
        if self.machine.is_empty() {
            return Err(Error::Invalid);
        }
        for s in &self.spaces {
            if s.id.is_empty()
                || !ids.insert(s.id.as_str())
                || s.workspace.is_empty()
                || !projects.insert(&s.workspace)
                || s.tabs.is_empty()
            {
                return Err(Error::Invalid);
            }
            for t in &s.tabs {
                if t.id.is_empty()
                    || t.cwd.is_empty()
                    || !ids.insert(&t.id)
                    || !t.layout.check(&mut ids, &mut 0)
                {
                    return Err(Error::Invalid);
                }
            }
        }
        Ok(())
    }
    pub fn lookup(&self, key: &str) -> Option<(&Space, &Tab)> {
        self.spaces.iter().find_map(|s| {
            s.tabs
                .iter()
                .find(|t| s.id == key || t.id == key)
                .map(|t| (s, t))
        })
    }
    fn terminals(&self) -> BTreeMap<String, bool> {
        let mut out = BTreeMap::new();
        for t in self.spaces.iter().flat_map(|s| &s.tabs) {
            t.layout.terminals(&mut out)
        }
        out
    }
}
impl Session {
    pub fn new(machine: String) -> Self {
        Self {
            tree: Tree {
                machine,
                revision: 0,
                spaces: vec![],
            },
            windows: Default::default(),
        }
    }
    pub fn tree(&self) -> &Tree {
        &self.tree
    }
    pub fn cursor(&self, window: &str) -> Option<&Cursor> {
        self.windows.get(window)
    }
    pub fn restore(machine: &str, json: &str) -> Result<Self> {
        let mut session: Self = serde_json::from_str(json).map_err(|_| Error::Invalid)?;
        if session.tree.machine != machine {
            return Err(Error::Invalid);
        }
        session.tree.validate()?;
        session.reconcile();
        Ok(session)
    }
    pub fn refresh(&mut self, snapshot: Option<Tree>) -> Result<()> {
        let next = snapshot.ok_or(Error::Unavailable)?;
        if next.machine != self.tree.machine
            || next.revision < self.tree.revision
            || (next.revision == self.tree.revision && next != self.tree)
        {
            return Err(Error::Conflict);
        }
        next.validate()?;
        self.tree = next;
        self.reconcile();
        Ok(())
    }
    pub(super) fn reconcile(&mut self) {
        for c in self.windows.values_mut() {
            c.recent
                .retain(|id| self.tree.spaces.iter().any(|s| s.id == *id));
            c.selected.retain(|space, tab| {
                self.tree
                    .lookup(tab)
                    .is_some_and(|(s, t)| s.id == *space && t.id == *tab)
            });
            let target = self
                .tree
                .lookup(&c.tab)
                .or_else(|| {
                    c.recent
                        .first()
                        .and_then(|id| self.tree.lookup(c.selected.get(id).unwrap_or(id)))
                })
                .or_else(|| self.tree.spaces.first().map(|s| (s, &s.tabs[0])));
            if let Some((s, t)) = target {
                c.remembered.retain(|id, (pane, _, _)| {
                    self.tree
                        .lookup(id)
                        .is_some_and(|(_, tab)| tab.layout.find(pane).is_some())
                });
                if t.layout.find(&c.pane).is_none()
                    && let Some(saved) = c.remembered.get(&t.id)
                {
                    (c.pane, c.zoom, c.settled) = saved.clone();
                }
                if t.layout.find(&c.pane).is_none() {
                    c.pane = t.layout.first_id().into();
                    c.zoom = false;
                    c.settled = false;
                }
                c.tab = t.id.clone();
                c.selected.insert(s.id.clone(), t.id.clone());
                c.remembered
                    .insert(c.tab.clone(), (c.pane.clone(), c.zoom, c.settled));
                c.recent.retain(|id| id != &s.id);
                c.recent.insert(0, s.id.clone());
                c.recent_tabs
                    .retain(|id| id != &t.id && self.tree.lookup(id).is_some());
                c.recent_tabs.insert(0, t.id.clone());
                c.recent_tabs.truncate(32);
            } else {
                *c = Cursor::default()
            }
        }
    }
    pub fn apply(&mut self, window: &str, action: Action, host: &mut impl Host) -> Result<String> {
        let mut next = self.clone();
        let key = next.edit(window, action, host)?;
        next.tree.validate()?;
        next.reconcile();
        if next.tree != self.tree {
            next.tree.revision = self.tree.revision.checked_add(1).ok_or(Error::Conflict)?;
            let mut removed = self.tree.terminals();
            for key in next.tree.terminals().keys() {
                removed.remove(key);
            }
            host.commit(self.tree.revision, &next.tree, &removed)?;
        }
        *self = next;
        Ok(key)
    }
    fn edit(&mut self, window: &str, action: Action, host: &impl Host) -> Result<String> {
        use Action::*;
        let cursor = self.windows.entry(window.into()).or_default();
        let active = self.tree.lookup(&cursor.tab);
        let mut select = None;
        let navigating = matches!(action, Select(_) | Next(_) | Prev(_));
        let mut key = cursor.tab.clone();
        match action {
            New {
                ref workspace,
                ref cwd,
                ref layout,
                focus,
            }
            | NewTab {
                space: ref workspace,
                ref cwd,
                ref layout,
                focus,
            } => {
                let cwd = if let Some(path) = cwd {
                    if !host.valid_dir(path) {
                        return Err(Error::Invalid);
                    }
                    path.clone()
                } else {
                    active
                        .map(|(_, t)| {
                            host.live_cwd(t, &cursor.pane)
                                .unwrap_or_else(|| t.cwd.clone())
                        })
                        .filter(|p| host.valid_dir(p))
                        .unwrap_or_else(|| host.home())
                };
                let tab = Tab {
                    id: id(),
                    cwd,
                    name: None,
                    layout: layout.clone(),
                };
                if focus {
                    select = Some(tab.id.clone())
                }
                if matches!(action, New { .. }) {
                    key = id();
                    self.tree.spaces.push(Space {
                        id: key.clone(),
                        workspace: workspace.clone(),
                        name: None,
                        tabs: vec![tab],
                    })
                } else {
                    key = tab.id.clone();
                    self.tree
                        .spaces
                        .iter_mut()
                        .find(|s| s.id == *workspace)
                        .ok_or(Error::Missing)?
                        .tabs
                        .push(tab)
                }
                if !focus && cursor.tab.is_empty() {
                    self.windows.remove(window);
                }
            }
            Select(id) => select = Some(id),
            Next(level) | Prev(level) => {
                let (space, tab) = active.ok_or(Error::Missing)?;
                let ids: Vec<_> = match level {
                    Level::Space => self.tree.spaces.iter().map(|s| &s.id).collect(),
                    Level::Tab => space.tabs.iter().map(|t| &t.id).collect(),
                };
                let index = ids
                    .iter()
                    .position(|k| **k == space.id || **k == tab.id)
                    .ok_or(Error::Missing)?;
                let step = if matches!(action, Next(_)) {
                    1
                } else {
                    ids.len() - 1
                };
                select = Some(ids[(index + step) % ids.len()].clone());
            }
            Settle(value) => {
                active.ok_or(Error::Missing)?;
                cursor.settled = value;
            }
            Focus { pane, zoom } => {
                active
                    .ok_or(Error::Missing)?
                    .1
                    .layout
                    .find(&pane)
                    .ok_or(Error::Missing)?;
                cursor.pane = pane;
                cursor.zoom = zoom;
            }
            Rename(ref target, _)
            | Move(ref target, _)
            | Close { id: ref target, .. }
            | Update {
                tab: ref target, ..
            }
            | AdoptLabel(ref target) => {
                key = target.clone();
                let spaces = &mut self.tree.spaces;
                let i = spaces
                    .iter()
                    .position(|s| s.id == key || s.tabs.iter().any(|t| t.id == key))
                    .ok_or(Error::Missing)?;
                let s = &mut spaces[i];
                let j = s.tabs.iter().position(|t| t.id == key);
                match action {
                    Rename(_, name) => {
                        let name = name.filter(|n| !n.trim().is_empty());
                        if let Some(j) = j {
                            s.tabs[j].name = name
                        } else {
                            s.name = name
                        }
                    }
                    Move(_, to) => {
                        if let Some(j) = j {
                            reorder(&mut s.tabs, j, to)?
                        } else {
                            reorder(spaces, i, to)?
                        }
                    }
                    Close { confirmed, .. } => {
                        let whole = j.is_none() || s.tabs.len() == 1;
                        if whole && !confirmed {
                            return Err(Error::Confirm);
                        }
                        if s.tabs
                            .iter()
                            .enumerate()
                            .any(|(k, t)| (whole || Some(k) == j) && host.dirty(&s.workspace, t))
                        {
                            return Err(Error::Dirty);
                        }
                        if whole {
                            spaces.remove(i);
                        } else if let Some(j) = j {
                            s.tabs.remove(j);
                        }
                    }
                    Update { cwd, layout, .. } => {
                        let t = &mut s.tabs[j.ok_or(Error::Invalid)?];
                        t.cwd = cwd;
                        t.layout = layout;
                    }
                    AdoptLabel(_) => {
                        let t = &mut s.tabs[j.ok_or(Error::Invalid)?];
                        let pane = if cursor.tab == t.id {
                            &cursor.pane
                        } else {
                            t.layout.first_id()
                        };
                        let Some((
                            _,
                            Content::Terminal {
                                label: Some(label), ..
                            },
                        )) = t.layout.find(pane)
                        else {
                            return Err(Error::Missing);
                        };
                        if label.trim().is_empty() {
                            return Err(Error::Invalid);
                        }
                        t.name = Some(label.clone());
                    }
                    _ => unreachable!(),
                }
            }
        }
        if let Some(target) = select {
            let cursor = self.windows.entry(window.into()).or_default();
            let (_, tab) = self
                .tree
                .lookup(cursor.selected.get(&target).unwrap_or(&target))
                .ok_or(Error::Missing)?;
            cursor.tab = tab.id.clone();
            if navigating {
                key = target
            }
        }
        Ok(key)
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
