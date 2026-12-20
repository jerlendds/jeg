use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Address {
    Local,
    Ssh {
        alias: String,
        user: Option<String>,
        port: Option<u16>,
    },
    Wsl {
        distro: String,
        user: Option<String>,
    },
}

impl Address {
    /// Only emit portable literal arguments. Never serialize passwords or custom SSH arguments.
    pub fn login(&self) -> Option<String> {
        let Self::Ssh { alias, user, port } = self else {
            return None;
        };
        let literal = |s: &str| {
            !s.is_empty()
                && !s.starts_with('-')
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-:".contains(&b))
        };
        if !literal(alias) || user.as_deref().is_some_and(|u| !literal(u)) || *port == Some(0) {
            return None;
        }
        let mut command = String::from("ssh");
        if let Some(port) = port {
            command.push_str(&format!(" -p {port}"));
        }
        if let Some(user) = user {
            command.push_str(&format!(" -l {user}"));
        }
        Some(format!("{command} {alias}"))
    }

    /// Translate only UNC paths belonging to this guest. Drive mounts are configurable.
    pub fn guest_path(&self, path: &str) -> Option<String> {
        let Self::Wsl { distro, .. } = self else {
            return None;
        };
        let normalized = path.replace('\\', "/");
        let mut parts = normalized.strip_prefix("//")?.split('/');
        if !matches!(
            parts.next()?.to_ascii_lowercase().as_str(),
            "wsl$" | "wsl.localhost"
        ) || distro.is_empty()
            || !parts.next()?.eq_ignore_ascii_case(distro)
        {
            return None;
        }
        let mut guest = String::new();
        for component in parts.filter(|s| !s.is_empty()) {
            if matches!(component, "." | "..") || component.contains('\0') {
                return None;
            }
            guest.push('/');
            guest.push_str(component);
        }
        Some(if guest.is_empty() { "/".into() } else { guest })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Disconnected,
    Authentication,
    HostKey,
    Unsupported,
    VersionMismatch,
    Provisioning,
    Document,
    UnknownMachine,
    InvalidAction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Service {
    pub identity: String,
    /// None means the peer cannot report this capability.
    pub update_available: Option<bool>,
    pub linux_linger_disabled: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Loading,
    Ready(Service),
    Unavailable(Failure),
    Replaced { candidate: String },
}

#[derive(Debug)]
pub struct Machine {
    pub name: String,
    pub temporary: bool,
    pub status: Status,
    trusted: Option<String>,
}

impl Machine {
    pub fn linger_guidance(&self) -> Option<&'static str> {
        matches!(&self.status, Status::Ready(service) if service.linux_linger_disabled == Some(true))
            .then_some("loginctl enable-linger")
    }

    pub fn identity(&self) -> Option<&str> {
        self.trusted.as_deref()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Probe,
    Onboard,
    Login,
    Reconnect,
    AcceptReplacement(String),
    UpdateJegService,
}

/// Implementations must verify the transport before returning an identity.
/// Probe is noninteractive. Mutations must check the expected identity before acting.
/// Update targets only the Jeg terminal service. No workspace or guest shutdown is implied.
pub trait Transport {
    fn request(
        &mut self,
        address: &Address,
        action: &Action,
        expected: Option<&str>,
    ) -> Result<Service, Failure>;
}

pub struct Machines(BTreeMap<Address, Machine>);

impl Machines {
    pub fn new(local_identity: String) -> Self {
        let mut machines = Self(BTreeMap::new());
        machines.register(Address::Local, "Local".into(), false, Some(local_identity));
        machines
    }

    /// Hydrate a saved record or stage an explicit onboarding attempt.
    pub fn register(
        &mut self,
        address: Address,
        name: String,
        temporary: bool,
        trusted: Option<String>,
    ) {
        self.0.entry(address).or_insert(Machine {
            name,
            temporary,
            trusted,
            status: Status::Loading,
        });
    }

    pub fn list(&self, persistent_only: bool) -> impl Iterator<Item = (&Address, &Machine)> {
        self.0
            .iter()
            .filter(move |(_, m)| !persistent_only || !m.temporary)
    }

    pub fn get(&self, address: &Address) -> Result<&Machine, Failure> {
        self.0.get(address).ok_or(Failure::UnknownMachine)
    }

    pub fn rename(&mut self, address: &Address, name: String) -> Result<(), Failure> {
        if name.trim().is_empty() {
            return Err(Failure::InvalidAction);
        }
        self.0.get_mut(address).ok_or(Failure::UnknownMachine)?.name = name;
        Ok(())
    }

    pub fn remove(&mut self, address: &Address) -> Result<(), Failure> {
        if address == &Address::Local {
            return Err(Failure::InvalidAction);
        }
        self.0.remove(address).ok_or(Failure::UnknownMachine)?;
        Ok(())
    }

    pub fn perform(
        &mut self,
        address: &Address,
        action: Action,
        transport: &mut impl Transport,
    ) -> Result<&Status, Failure> {
        let m = self.0.get_mut(address).ok_or(Failure::UnknownMachine)?;
        let expected = match &action {
            Action::AcceptReplacement(id) if matches!(&m.status, Status::Replaced{candidate} if candidate == id) => {
                Some(id.as_str())
            }
            Action::AcceptReplacement(_) => return Err(Failure::InvalidAction),
            Action::UpdateJegService if !matches!(&m.status, Status::Ready(s) if s.update_available == Some(true)) =>
            {
                return Err(Failure::InvalidAction);
            }
            Action::Login if !matches!(address, Address::Ssh { .. }) => {
                return Err(Failure::InvalidAction);
            }
            Action::Onboard if m.trusted.is_some() => return Err(Failure::InvalidAction),
            _ => m.trusted.as_deref(),
        };
        m.status = match transport.request(address, &action, expected) {
            Err(error) => Status::Unavailable(error),
            Ok(s) if s.identity.trim().is_empty() => Status::Unavailable(Failure::Authentication),
            Ok(s) if expected.map_or(action != Action::Onboard, |id| id != s.identity) => {
                Status::Replaced {
                    candidate: s.identity,
                }
            }
            Ok(s) => {
                m.trusted = Some(s.identity.clone());
                Status::Ready(s)
            }
        };
        Ok(&m.status)
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
