//! Agent reports are untrusted display metadata. Identity always comes from the host.
mod osc;
mod service;
pub use osc::Scanner;
mod pty;
pub(crate) use pty::Observed;

use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Status {
    #[default]
    Idle,
    Working,
    Done,
    Blocked,
}

impl Status {
    pub fn native(waiting_for_confirmation: bool, generating: bool) -> Self {
        if waiting_for_confirmation {
            Self::Blocked
        } else if generating {
            Self::Working
        } else {
            Self::Idle
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Working => "working",
            Self::Done => "done",
            Self::Blocked => "blocked",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub program: String,
    pub status: Status,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    pub report: Option<Report>,
    pub since_ms: u64,
    pub focused: bool,
    pub pinned: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attention {
    pub previous: Status,
    pub current: Status,
}

impl State {
    pub fn status(&self) -> Status {
        self.report.as_ref().map(|r| r.status).unwrap_or_default()
    }

    pub fn update(&mut self, mut report: Report, now_ms: u64) -> Option<Attention> {
        let previous = self.status();
        if self.focused && report.status == Status::Done {
            report.status = Status::Idle;
        }
        if self.report.as_ref() != Some(&report) {
            self.since_ms = now_ms;
            self.report = Some(report);
        }
        self.transition(previous)
    }

    pub fn focus(&mut self, focused: bool) -> Option<Attention> {
        self.focused = focused;
        let previous = self.status();
        if focused
            && let Some(report) = &mut self.report
            && report.status == Status::Done
        {
            report.status = Status::Idle;
        }
        self.transition(previous)
    }

    fn transition(&self, previous: Status) -> Option<Attention> {
        let current = self.status();
        (previous != current).then_some(Attention { previous, current })
    }
}

#[derive(Default)]
pub struct Order(Vec<String>);

impl Order {
    pub fn publish(&mut self, ids: Vec<String>) {
        self.0 = ids;
    }

    pub fn resolve(&mut self, live: &[String]) -> Vec<String> {
        let mut remaining: HashSet<_> = live.iter().map(String::as_str).collect();
        self.0.retain(|id| remaining.remove(id.as_str()));
        self.0
            .iter()
            .chain(live.iter().filter(|id| remaining.remove(id.as_str())))
            .cloned()
            .collect()
    }
}

#[derive(Debug, Clone)]
pub enum Navigation {
    Focus(String),
    Next,
    Prev,
    Select(usize),
}

impl Navigation {
    pub fn target<'a>(&self, order: &'a [String], focused: Option<&str>) -> Option<&'a str> {
        if order.is_empty() {
            return None;
        }
        let pos = focused.and_then(|id| order.iter().position(|v| v == id));
        let index = match self {
            Self::Focus(id) => order.iter().position(|v| v == id)?,
            Self::Next => pos.map_or(0, |i| (i + 1) % order.len()),
            Self::Prev => pos.unwrap_or(0).checked_sub(1).unwrap_or(order.len() - 1),
            Self::Select(i) => i.checked_sub(1)?,
        };
        order.get(index).map(String::as_str)
    }
}

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub enum Identity {
    Terminal { machine: String, address: String },
    Native(String),
}

impl Identity {
    pub fn terminal(machine: &str, address: &str) -> Self {
        let (machine, address) = address.split_once('/').unwrap_or((machine, address));
        Self::Terminal {
            machine: machine.into(),
            address: address.into(),
        }
    }
}

#[derive(Default)]
pub struct Entry {
    pub state: State,
    pub parent: Option<Identity>,
    pub placement: Option<(String, String)>, // space, tab
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Pin(bool),
    Keep { space: String, tab: String },
    Label(String),
}

#[derive(Default)]
pub struct Sessions {
    pub entries: HashMap<Identity, Entry>,
    pub peek: Option<Identity>,
    pending: HashMap<Identity, (u64, Change)>,
    serial: u64,
}

impl Sessions {
    fn ancestry<'a>(&'a self, id: &'a Identity) -> impl Iterator<Item = (&'a Identity, &'a Entry)> {
        let mut seen = HashSet::new();
        std::iter::successors(Some(id), |key| self.entries.get(*key)?.parent.as_ref())
            .take_while(move |key| seen.insert(*key))
            .map(|key| (key, self.entries.get(key)))
            .map_while(|(key, entry)| Some((key, entry?)))
    }

    pub fn placement<'a>(&'a self, id: &'a Identity) -> Option<&'a (String, String)> {
        self.ancestry(id).find_map(|(_, e)| e.placement.as_ref())
    }

    pub fn aggregate(&self, space: &str, tab: Option<&str>) -> Status {
        self.entries
            .iter()
            .filter(|(id, _)| {
                self.placement(id)
                    .is_some_and(|(s, t)| s == space && tab.is_none_or(|v| v == t))
            })
            .map(|(_, e)| e.state.status())
            .max()
            .unwrap_or_default()
    }

    pub fn keep_space<'a>(
        &self,
        id: &Identity,
        shown: &str,
        spaces: &'a [(String, String)],
    ) -> Option<&'a str> {
        let Identity::Terminal { machine, .. } = id else {
            return None;
        };
        self.entries.get(id)?;
        let local = |name: &str| spaces.iter().find(|(m, s)| m == machine && s == name);
        local(shown)
            .or_else(|| {
                self.ancestry(id)
                    .find_map(|(_, e)| local(&e.placement.as_ref()?.0))
            })
            .or_else(|| spaces.iter().find(|(m, _)| m == machine))
            .map(|(_, s)| s.as_str())
    }

    pub fn peek(&mut self, id: &Identity) -> bool {
        if !matches!(id, Identity::Terminal { .. }) || !self.entries.contains_key(id) {
            return false;
        }
        self.peek = Some(id.clone());
        true
    }

    // Service owner retains this model across mod reloads. Commit only on matching success.
    pub fn begin(&mut self, id: &Identity, change: Change) -> Option<u64> {
        if !self.entries.contains_key(id) || self.pending.contains_key(id) {
            return None;
        }
        self.serial += 1;
        self.pending.insert(id.clone(), (self.serial, change));
        Some(self.serial)
    }

    pub fn pending(&self, id: &Identity, token: u64) -> bool {
        self.pending
            .get(id)
            .is_some_and(|(current, _)| *current == token)
    }

    pub fn finish(&mut self, id: &Identity, token: u64, success: bool) -> Option<()> {
        if self.pending.get(id)?.0 != token {
            return None;
        }
        let (_, change) = self.pending.remove(id)?;
        if !success {
            return None;
        }
        let entry = self.entries.get_mut(id)?;
        match change {
            Change::Pin(pin) => entry.state.pinned = pin,
            Change::Keep { space, tab } => {
                entry.placement = Some((space, tab));
                if self.peek.as_ref() == Some(id) {
                    self.peek = None;
                }
            }
            Change::Label(label) => entry.label = Some(label),
        }
        Some(())
    }

    pub fn disconnect(&mut self, machine: &str) {
        let keep = |id: &Identity| !matches!(id, Identity::Terminal {machine:m,..} if m == machine);
        self.entries.retain(|id, _| keep(id));
        self.pending.retain(|id, _| keep(id));
        self.peek = self.peek.take().filter(keep);
    }
}

#[cfg(test)]
mod tests;
