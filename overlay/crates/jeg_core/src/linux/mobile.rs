//! Same-user control channel for the optional mobile listener. All calls block
//! and belong on a worker thread. No administrative requests go over TCP.
use super::{authenticate, home, receive, send};
use anyhow::{Context, Result, bail, ensure};
use nix::{ifaddrs::getifaddrs, net::if_::InterfaceFlags};
use serde::{Deserialize, Serialize};
use std::{
    env, io,
    net::{IpAddr, SocketAddr},
    os::unix::{net::UnixStream, process::CommandExt},
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

pub const LOCAL_CONTROL: &str = "mobile.sock";
const RECENT: &str = "mobile-recent.json";

pub fn publish_recent(roots: Vec<PathBuf>) -> Result<()> {
    let mut recent = Vec::new();
    for root in roots {
        if root.is_absolute() && root.to_str().is_some() && !recent.contains(&root) && root.is_dir() {
            recent.push(root);
            if recent.len() == 24 {
                break;
            }
        }
    }
    let dir = home()?;
    let path = dir.join(RECENT);
    let data = serde_json::to_vec(&recent)?;
    if std::fs::read(&path).ok().as_ref() != Some(&data) {
        let file = tempfile::NamedTempFile::new_in(dir)?;
        io::Write::write_all(&mut file.as_file(), &data)?;
        file.persist(path)?;
    }
    Ok(())
}

pub fn recent_folders() -> Result<Vec<PathBuf>> {
    Ok(serde_json::from_slice(&std::fs::read(home()?.join(RECENT))?)?)
}

pub const DEFAULT_PORT: u16 = 7643;

#[derive(Serialize, Deserialize)]
pub enum Admin {
    Pair(Option<String>),
    Devices,
    Revoke(String),
    Status,
    Present { epoch: String, ip: IpAddr },
    Stop { epoch: String },
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub enum Response {
    // Preserve the wire format of the original CLI commands.
    Text(String),
    Status(Listener),
    Code { tag: String, code: String },
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub connected: bool,
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
pub enum Progress {
    Waiting(u64),
    Paired(String),
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
pub struct Listener {
    pub address: SocketAddr,
    pub epoch: String,
    pub devices: Vec<Device>,
    pub ticket: Option<(String, Progress)>,
}

/// The listener cancels this specific unused code when the dialog drops its
/// socket, including if the editor crashes or is closed during issuance.
pub struct Ticket {
    pub code: String,
    pub tag: String,
    _lease: UnixStream,
}

impl Ticket {
    pub fn qr(&self) -> Result<qrcode::QrCode> {
        Ok(qrcode::QrCode::new(&self.code)?)
    }
}

fn connect() -> Result<Option<UnixStream>> {
    let socket = match UnixStream::connect(home()?.join(LOCAL_CONTROL)) {
        Ok(socket) => socket,
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(error.into()),
    };
    authenticate(&socket)?;
    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
    Ok(Some(socket))
}

fn request(socket: &mut UnixStream, command: Admin) -> Result<Response> {
    send(socket, command)?;
    let response: Result<Response, String> = match receive(socket) {
        Ok(reply) => reply,
        Err(error)
            if error.downcast_ref::<io::Error>().is_some_and(|e| {
                matches!(
                    e.kind(),
                    io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset
                )
            }) =>
        {
            bail!(
                "The listener closed the connection. If an older jegd listen is running, press Ctrl+C in its terminal, then select Refresh. Your desktop shells stay open."
            )
        }
        Err(error) => return Err(error.context("Cannot read the mobile listener's reply")),
    };
    response.map_err(anyhow::Error::msg)
}

pub fn control(command: Admin) -> Result<String> {
    let mut socket = connect()?.context("no active mobile listener; start jegd listen first")?;
    let Response::Text(text) = request(&mut socket, command)? else {
        bail!("unexpected listener reply");
    };
    Ok(text)
}

pub fn status() -> Result<Option<Listener>> {
    let Some(mut socket) = connect()? else {
        return Ok(None);
    };
    let Response::Status(listener) = request(&mut socket, Admin::Status)? else {
        bail!("unexpected listener status");
    };
    Ok(Some(listener))
}

pub fn present(epoch: String, ip: IpAddr) -> Result<Ticket> {
    let mut socket = connect()?.context("Mobile access stopped. Refresh and try again.")?;
    let Response::Code { tag, code } = request(&mut socket, Admin::Present { epoch, ip })? else {
        bail!("unexpected pairing reply");
    };
    Ok(Ticket {
        code,
        tag,
        _lease: socket,
    })
}

/// Prefer Wi-Fi and Ethernet over VPNs, container bridges and public addresses.
/// Never suggest loopback, a wildcard, or an IPv6 address requiring a zone ID.
pub fn interfaces() -> Result<Vec<(String, IpAddr)>> {
    let mut addresses = Vec::new();
    for interface in getifaddrs()? {
        if !interface
            .flags
            .contains(InterfaceFlags::IFF_UP | InterfaceFlags::IFF_RUNNING)
            || interface.flags.contains(InterfaceFlags::IFF_LOOPBACK)
        {
            continue;
        }
        let Some(address) = interface.address else {
            continue;
        };
        let ip = if let Some(v4) = address.as_sockaddr_in() {
            IpAddr::V4(v4.ip())
        } else if let Some(v6) = address.as_sockaddr_in6() {
            IpAddr::V6(v6.ip())
        } else {
            continue;
        };
        if reachable(ip) {
            addresses.push((interface.interface_name, ip));
        }
    }
    addresses.sort_by_key(|(name, ip)| {
        let physical = name.starts_with("wl") || name.starts_with("en") || name.starts_with("eth");
        match ip {
            IpAddr::V4(v4) if v4.is_private() && physical => 0,
            IpAddr::V4(v4) if v4.octets()[0] == 100 && (64..128).contains(&v4.octets()[1]) => 1,
            IpAddr::V4(v4) if v4.is_private() => 2,
            IpAddr::V6(v6) if v6.is_unique_local() => 3,
            _ => 4,
        }
    });
    Ok(addresses)
}

pub fn can_advertise(bound: IpAddr, ip: IpAddr) -> bool {
    reachable(ip) && (bound == ip || bound.is_unspecified() && bound.is_ipv4() == ip.is_ipv4())
}

fn reachable(ip: IpAddr) -> bool {
    let ip = ip.to_canonical();
    !ip.is_unspecified()
        && !ip.is_loopback()
        && !ip.is_multicast()
        && match ip {
            IpAddr::V4(ip) => !ip.is_link_local() && !ip.is_broadcast(),
            IpAddr::V6(ip) => !ip.is_unicast_link_local(),
        }
}

#[expect(
    clippy::disallowed_methods,
    reason = "Synchronous daemon startup runs on the background executor, like linux::ready"
)]
pub fn start(address: SocketAddr, projects: Vec<PathBuf>) -> Result<Listener> {
    ensure!(
        reachable(address.ip()) && address.port() != 0,
        "Choose this computer's Wi-Fi or VPN address and a port from 1 to 65535."
    );
    ensure!(
        status()?.is_none(),
        "A listener is already running. Refresh and try again."
    );
    let binary = env::current_exe()?.with_file_name("jegd");
    let mut command = Command::new(&binary);
    command.args(["listen", "--bind", &address.to_string()]);
    for project in projects {
        if project.is_absolute() && project.to_str().is_some() && project.is_dir() {
            command.arg("--project").arg(project);
        }
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .with_context(|| {
            format!(
                "Could not start {}. Install jegd beside Jeg.",
                binary.display()
            )
        })?;
    let deadline = Instant::now() + Duration::from_secs(6);
    let result = loop {
        if let Some(exit) = child.try_wait()? {
            let output = child.wait_with_output()?;
            let detail = String::from_utf8_lossy(&output.stderr);
            let detail = detail.trim().trim_start_matches("Error: ");
            ensure!(
                !detail.is_empty(),
                "jegd stopped before listening on {address} ({exit})."
            );
            bail!("Could not start mobile access. {detail}");
        }
        match status() {
            Ok(Some(listener)) if listener.address == address => break Ok(listener),
            Ok(Some(_)) => {
                break Err(anyhow::anyhow!(
                    "Another listener started. Refresh and try again."
                ));
            }
            Ok(None) => {}
            Err(error) => break Err(error),
        }
        if Instant::now() >= deadline {
            break Err(anyhow::anyhow!(
                "Timed out starting mobile access on {address}."
            ));
        }
        thread::sleep(Duration::from_millis(35));
    };
    if result.is_err() {
        // Only clean up the child we just spawned, never an existing listener.
        let _ = child.kill();
    }
    thread::spawn(move || {
        let _ = child.wait();
    });
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_suggestions_exclude_local_only_and_unroutable_addresses() {
        for ip in [
            "127.0.0.1",
            "127.0.0.2",
            "0.0.0.0",
            "169.254.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "::ffff:127.0.0.1",
            "fe80::1",
            "ff02::1",
        ] {
            assert!(!reachable(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["192.168.2.45", "10.0.0.77", "100.64.12.34", "fd01::2"] {
            assert!(reachable(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn old_cli_control_frames_remain_compatible() -> Result<()> {
        assert_eq!(serde_json::to_string(&Admin::Devices)?, r#""Devices""#);
        assert_eq!(
            serde_json::to_string(&Admin::Pair(None))?,
            r#"{"Pair":null}"#
        );
        let result: Result<Response, String> = Ok(Response::Text("existing".into()));
        assert_eq!(serde_json::to_string(&result)?, r#"{"Ok":"existing"}"#);
        Ok(())
    }
}
