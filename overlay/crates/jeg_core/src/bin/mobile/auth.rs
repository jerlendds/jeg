//! The private core directory holds the server identity and device verifiers.
//! Pairing tickets live only in the running listener. Issuing another cancels the last.
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use jeg_core::linux::mobile::{Device as DeviceInfo, Progress};
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use subtle::ConstantTimeEq;
use tokio::sync::watch;
use tokio_rustls::{
    TlsAcceptor,
    rustls::{ServerConfig, crypto::ring as provider, pki_types::PrivatePkcs8KeyDer},
};

pub const PAIR_TTL: Duration = Duration::from_secs(300);
const MAX_DEVICES: usize = 64;

pub fn random<const N: usize>() -> Result<String> {
    let mut bytes = [0u8; N];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| anyhow::anyhow!("OS randomness unavailable"))?;
    Ok(B64.encode(bytes))
}

pub fn hash(bytes: &[u8]) -> String {
    B64.encode(digest::digest(&digest::SHA256, bytes))
}

fn persist(path: &Path, value: &impl Serialize) -> Result<()> {
    let parent = path.parent().context("missing state directory")?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer(&mut tmp, value)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    File::open(parent)?.sync_all()?;
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct Identity {
    cert: String,
    key: String,
}

pub fn tls(home: &Path) -> Result<(TlsAcceptor, String)> {
    let path = home.join("mobile-identity.json");
    let identity: Identity = match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            // Never silently rotate a lost server identity under existing device grants.
            ensure!(
                !home.join("mobile-devices.json").exists(),
                "missing mobile identity; restore it or archive mobile-devices.json and pair again"
            );
            let generated = rcgen::generate_simple_self_signed(vec!["jegd.local".to_owned()])?;
            let value = Identity {
                cert: B64.encode(generated.cert.der()),
                key: B64.encode(generated.signing_key.serialize_der()),
            };
            persist(&path, &value)?;
            value
        }
        Err(e) => return Err(e.into()),
    };
    let cert = B64.decode(identity.cert)?;
    let fingerprint = hash(&cert);
    let key = PrivatePkcs8KeyDer::from(B64.decode(identity.key)?);
    let config = ServerConfig::builder_with_provider(Arc::new(provider::default_provider()))
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(vec![cert.into()], key.into())?;
    Ok((TlsAcceptor::from(Arc::new(config)), fingerprint))
}

#[derive(Clone, Serialize, Deserialize)]
struct Device {
    name: String,
    verifier: String,
    since: u64,
}

struct Ticket {
    tag: String,
    until: Instant,
    paired: Option<String>,
}

pub struct Registry {
    path: PathBuf,
    devices: BTreeMap<String, Device>,
    ticket: Option<Ticket>,
    // Removing the sender ends every open channel for this device.
    active: BTreeMap<String, watch::Sender<()>>,
}

impl Registry {
    pub fn open(home: &Path) -> Result<Self> {
        let path = home.join("mobile-devices.json");
        let devices = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
            Err(e) => return Err(e.into()),
        };
        Ok(Self {
            path,
            devices,
            ticket: None,
            active: BTreeMap::new(),
        })
    }

    pub fn issue(&mut self) -> Result<String> {
        ensure!(
            self.devices.len() < MAX_DEVICES,
            "All {MAX_DEVICES} device slots are in use. Revoke a device to pair another."
        );
        let secret = random::<24>()?;
        self.ticket = Some(Ticket {
            tag: hash(secret.as_bytes()),
            until: Instant::now() + PAIR_TTL,
            paired: None,
        });
        Ok(secret)
    }

    pub fn cancel(&mut self, tag: &str) {
        if self
            .ticket
            .as_ref()
            .is_some_and(|ticket| ticket.tag == tag && ticket.paired.is_none())
        {
            self.ticket = None;
        }
    }

    pub fn progress(&self) -> Option<(String, Progress)> {
        let ticket = self.ticket.as_ref()?;
        let progress = if let Some(id) = &ticket.paired {
            self.devices.get(id)?;
            Progress::Paired(id.clone())
        } else {
            let remaining = ticket.until.checked_duration_since(Instant::now())?;
            Progress::Waiting(remaining.as_secs() + u64::from(remaining.subsec_nanos() != 0))
        };
        Some((ticket.tag.clone(), progress))
    }

    pub fn pair(&mut self, code: &str, name: &str) -> Result<(String, String)> {
        let name = name.trim();
        ensure!(
            !name.is_empty() && name.len() <= 96 && !name.chars().any(char::is_control),
            "invalid device name"
        );
        let ticket = self
            .ticket
            .as_mut()
            .context("invalid or expired pairing code")?;
        ensure!(
            ticket.paired.is_none()
                && ticket.until > Instant::now()
                && bool::from(
                    ticket
                        .tag
                        .as_bytes()
                        .ct_eq(hash(code.as_bytes()).as_bytes())
                ),
            "invalid or expired pairing code"
        );
        let id = random::<9>()?;
        let token = random::<32>()?;
        let device = Device {
            name: name.to_string(),
            verifier: hash(token.as_bytes()),
            since: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
        };
        let mut devices = self.devices.clone();
        devices.insert(id.clone(), device);
        persist(&self.path, &devices)?;
        self.devices = devices;
        ticket.paired = Some(id.clone());
        Ok((id, token))
    }

    pub fn authenticate(&mut self, id: &str, token: &str) -> Option<watch::Receiver<()>> {
        let device = self.devices.get(id)?;
        if !bool::from(
            device
                .verifier
                .as_bytes()
                .ct_eq(hash(token.as_bytes()).as_bytes()),
        ) {
            return None;
        }
        Some(
            self.active
                .entry(id.to_owned())
                .or_insert_with(|| watch::channel(()).0)
                .subscribe(),
        )
    }

    pub fn revoke(&mut self, id: &str) -> Result<()> {
        let mut devices = self.devices.clone();
        if devices.remove(id).is_none() {
            bail!("unknown device; run jegd devices");
        }
        persist(&self.path, &devices)?;
        self.active.remove(id);
        self.devices = devices;
        Ok(())
    }

    pub fn devices(&self) -> Vec<DeviceInfo> {
        self.devices
            .iter()
            .map(|(id, device)| DeviceInfo {
                id: id.clone(),
                name: device.name.clone(),
                connected: self
                    .active
                    .get(id)
                    .is_some_and(|tx| tx.receiver_count() != 0),
            })
            .collect()
    }

    pub fn list(&self) -> String {
        use std::fmt::Write;
        let mut output = String::from("DEVICE ID     CONNECTED   NAME");
        for device in self.devices() {
            let status = if device.connected { "yes" } else { "no" };
            let _ = write!(
                output,
                "\n{:<12}  {status:<10}  {:?}",
                device.id, device.name
            );
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tickets_are_expiring_single_use_and_replaceable() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut auth = Registry::open(tmp.path())?;
        let (old, current) = (auth.issue()?, auth.issue()?);
        assert!(auth.pair(&old, "phone").is_err());
        auth.ticket.as_mut().unwrap().until = Instant::now() - Duration::from_secs(1);
        assert!(auth.progress().is_none());
        assert!(auth.pair(&current, "phone").is_err());
        let current = auth.issue()?;
        auth.pair(&current, "phone")?;
        assert!(auth.pair(&current, "second").is_err());
        Ok(())
    }

    #[test]
    fn desktop_only_cancels_its_own_pending_code() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut auth = Registry::open(tmp.path())?;
        let closed = auth.issue()?;
        auth.cancel(&hash(closed.as_bytes()));
        assert!(auth.progress().is_none());
        assert!(auth.pair(&closed, "canceled").is_err());

        let old = auth.issue()?;
        let current = auth.issue()?;
        auth.cancel(&hash(old.as_bytes()));
        let tag = hash(current.as_bytes());
        assert!(matches!(auth.progress(), Some((id, Progress::Waiting(1..=300))) if id == tag));
        let (device, _) = auth.pair(&current, "phone")?;
        auth.cancel(&tag);
        assert!(
            matches!(auth.progress(), Some((id, Progress::Paired(paired))) if id == tag && paired == device)
        );
        assert!(auth.pair(&current, "replay").is_err());
        auth.revoke(&device)?;
        assert!(auth.progress().is_none());
        Ok(())
    }

    #[test]
    fn grants_persist_and_revocation_closes_all_channels() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut auth = Registry::open(tmp.path())?;
        let ticket = auth.issue()?;
        let (id, token) = auth.pair(&ticket, "phone")?;
        assert!(!fs::read_to_string(&auth.path)?.contains(&token));
        let mut auth = Registry::open(tmp.path())?;
        assert!(auth.authenticate(&id, "bogus").is_none());
        let a = auth.authenticate(&id, &token).unwrap();
        let b = auth.authenticate(&id, &token).unwrap();
        auth.revoke(&id)?;
        assert!(a.has_changed().is_err() && b.has_changed().is_err());
        assert!(
            Registry::open(tmp.path())?
                .authenticate(&id, &token)
                .is_none()
        );
        Ok(())
    }
}
