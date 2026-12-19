//! The caller selects the backend for the authenticated machine. Never route
//! using an address supplied in terminal output.
use super::{Change, Identity, Sessions};
use crate::jeg_service::{Backend, Info, Request};
use anyhow::{Result, ensure};

impl Change {
    pub fn apply(&self, backend: &mut impl Backend, address: &str) -> Result<Info> {
        let request = match self {
            Self::Keep { .. } => Request::Keep(address.into()),
            Self::Pin(pin) => Request::Label(
                address.into(),
                [("agent.pinned".into(), pin.to_string())].into(),
            ),
            Self::Label(label) => Request::Label(
                address.into(),
                [("agent.label".into(), label.clone())].into(),
            ),
        };
        let info = backend.call(request)?.frame()?.info;
        ensure!(
            info.address == address && info.status.live(),
            "stale terminal"
        );
        ensure!(
            match self {
                Self::Keep { .. } => info.keep,
                Self::Pin(pin) => info.labels.get("agent.pinned") == Some(&pin.to_string()),
                Self::Label(label) => info.labels.get("agent.label") == Some(label),
            },
            "terminal change was not acknowledged"
        );
        Ok(info)
    }
}

impl Sessions {
    pub fn sync_machine(&mut self, machine: &str, terminals: &[Info]) {
        let live = |id: &Identity| match id {
            Identity::Terminal {
                machine: m,
                address,
            } if m == machine => terminals
                .iter()
                .any(|info| info.status.live() && &info.address == address),
            _ => true,
        };
        self.entries.retain(|id, _| live(id));
        self.pending.retain(|id, _| live(id));
        self.peek = self.peek.take().filter(live);
        for info in terminals
            .iter()
            .filter(|info| info.status.live() && !info.address.contains('/'))
        {
            let id = Identity::terminal(machine, &info.address);
            let entry = self.entries.entry(id.clone()).or_default();
            entry.parent = info
                .parent
                .as_deref()
                .map(|parent| Identity::terminal(machine, parent));
            if !self.pending.contains_key(&id) {
                entry.state.pinned = info.labels.get("agent.pinned").is_some_and(|v| v == "true");
                entry.label = info.labels.get("agent.label").cloned();
            }
        }
    }
}

#[cfg(test)]
#[test]
fn service_updates_survive_reconnect() {
    use crate::jeg_service::{Memory, Run};
    let mut backend = Memory::default();
    let address = backend
        .call(Request::Run(Run::default()))
        .unwrap()
        .frame()
        .unwrap()
        .info
        .address;
    let mut sessions = Sessions::default();
    let id = Identity::terminal("machine", &address);
    Change::Pin(true).apply(&mut backend, &address).unwrap();
    Change::Keep {
        space: "one".into(),
        tab: "tab".into(),
    }
    .apply(&mut backend, &address)
    .unwrap();
    let info = Change::Label("build".into())
        .apply(&mut backend, &address)
        .unwrap();
    sessions.sync_machine("machine", &[info]);
    assert!(sessions.entries[&id].state.pinned);
    assert_eq!(sessions.entries[&id].label.as_deref(), Some("build"));
    sessions.sync_machine("machine", &[]);
    assert!(!sessions.entries.contains_key(&id));
}
