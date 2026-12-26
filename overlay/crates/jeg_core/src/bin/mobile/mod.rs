//! Optional, separately supervised network mode of jegd. The foreground listener
//! uses the same private local backend as ja, even if the editor started it first.
mod auth;
mod chat;
mod files;
mod scripts;
mod wire;

use anyhow::{Context, Result, bail, ensure};
use auth::Registry;
use files::Files;
use jeg_core::linux::{
    self,
    mobile::{Admin, DEFAULT_PORT, LOCAL_CONTROL, Listener, Response, can_advertise, control},
};
use qrcode::{QrCode, render::unicode::Dense1x2};
use std::{
    collections::HashMap,
    fs::{self, File},
    io,
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::AsyncReadExt,
    net::{TcpListener, UnixListener, UnixStream},
    sync::{Mutex, Notify, Semaphore},
    time::timeout,
};

struct Service {
    address: SocketAddr,
    fingerprint: String,
    registry: Mutex<Registry>,
    attempts: Mutex<Attempts>,
    projects: Vec<PathBuf>,
    files: Files,
    epoch: String,
    stop: Notify,
}

pub fn run(command: &str, mut args: impl Iterator<Item = String>) -> Result<()> {
    match command {
        "listen" => {
            let mut addr = SocketAddr::from(([127, 0, 0, 1], DEFAULT_PORT));
            let mut folders = Vec::new();
            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "--bind" => {
                        addr = args
                            .next()
                            .context("expected IP:PORT")?
                            .parse()
                            .context("use an IP and port such as 192.168.1.20:7643")?
                    }
                    "--project" => folders.push(PathBuf::from(
                        args.next().context("expected a project directory")?,
                    )),
                    _ => bail!("usage: jegd listen [--bind IP:PORT] [--project DIR]..."),
                }
            }
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()?
                .block_on(listen(addr, folders))
        }
        "pair" => {
            let mut host = None;
            let mut qr = true;
            while let Some(arg) = args.next() {
                match arg.as_str() {
                    "--no-qr" => qr = false,
                    "--host" => {
                        host = Some(args.next().context("expected advertised hostname or IP")?)
                    }
                    _ => bail!("usage: jegd pair [--host HOST] [--no-qr]"),
                }
            }
            let code = control(Admin::Pair(host))?;
            if qr {
                let image = QrCode::new(&code)?.render::<Dense1x2>().build();
                println!(
                    "Scan in Jeg on your phone. Single use, expires in 5 minutes.\n\
                    Only share with your own device. Pairing grants shell and account-wide file access.\n\
                    \x1b[30;107m{}\x1b[0m\nPairing code:",
                    image.replace('\n', "\x1b[0m\n\x1b[30;107m")
                );
            }
            println!("{code}");
            Ok(())
        }
        "devices" if args.next().is_none() => {
            println!("{}", control(Admin::Devices)?);
            Ok(())
        }
        "revoke" => {
            let id = args.next().context("usage: jegd revoke DEVICE_ID")?;
            ensure!(args.next().is_none(), "usage: jegd revoke DEVICE_ID");
            println!("{}", control(Admin::Revoke(id))?);
            Ok(())
        }
        _ => bail!("unknown command; see jegd --help"),
    }
}

impl Service {
    async fn admin(&self, request: Admin) -> Result<Response> {
        let mut registry = self.registry.lock().await;
        match request {
            Admin::Status => Ok(Response::Status(Listener {
                address: self.address,
                epoch: self.epoch.clone(),
                devices: registry.devices(),
                ticket: registry.progress(),
            })),
            Admin::Stop { epoch } => {
                ensure!(
                    epoch == self.epoch,
                    "The mobile listener changed. Refresh and try again."
                );
                Ok(Response::Text("Mobile access stopped".into()))
            }
            Admin::Present { epoch, ip } => {
                ensure!(
                    epoch == self.epoch,
                    "The mobile listener changed. Refresh and try again."
                );
                ensure!(
                    can_advertise(self.address.ip(), ip),
                    "Choose an address served by the current listener."
                );
                let secret = registry.issue()?;
                Ok(Response::Code {
                    tag: auth::hash(secret.as_bytes()),
                    code: self.code(&ip.to_string(), &secret),
                })
            }
            Admin::Devices => Ok(Response::Text(registry.list())),
            Admin::Revoke(id) => {
                registry.revoke(&id)?;
                Ok(Response::Text(format!("Revoked {id}")))
            }
            Admin::Pair(host) => {
                let host = host.unwrap_or_else(|| self.address.ip().to_string());
                ensure!(
                    !host.is_empty()
                        && host.len() <= 253
                        && host
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b".:-".contains(&b))
                        && !host.parse::<IpAddr>().is_ok_and(|ip| ip.is_unspecified()),
                    "use jegd pair --host <reachable IP or hostname> for a wildcard listener"
                );
                let secret = registry.issue()?;
                Ok(Response::Text(self.code(&host, &secret)))
            }
        }
    }

    fn code(&self, host: &str, secret: &str) -> String {
        format!(
            "JEG1|{host}|{}|{}|{secret}",
            self.address.port(),
            self.fingerprint
        )
    }

    async fn local(&self, mut socket: UnixStream) -> Result<()> {
        ensure!(
            socket.peer_cred()?.uid() == rustix::process::geteuid().as_raw(),
            "wrong local owner"
        );
        let request = timeout(Duration::from_secs(3), wire::read(&mut socket, 1024)).await??;
        let stop = matches!(request, Admin::Stop { .. });
        let reply = self.admin(request).await.map_err(|e| e.to_string());
        let sent = wire::write(&mut socket, &reply).await;
        if let Ok(Response::Code { tag, .. }) = reply {
            // Only desktop tickets are scoped to a live local connection.
            // Never cancel a replacement issued from another window or CLI.
            if sent.is_ok() {
                let _ = timeout(auth::PAIR_TTL, socket.read_u8()).await;
            }
            self.registry.lock().await.cancel(&tag);
        } else if stop && reply.is_ok() && sent.is_ok() {
            self.stop.notify_one();
        }
        sent
    }
}

#[derive(Default)]
struct Attempts(HashMap<IpAddr, (Instant, u8)>);

impl Attempts {
    // Limit unauthenticated handshakes. Switching screens frequently on a
    // paired phone should not consume the budget for failed attempts.
    fn begin(&mut self, ip: IpAddr) -> Option<Instant> {
        self.0
            .retain(|_, (start, _)| start.elapsed() < Duration::from_secs(60));
        if self.0.len() >= 1024 && !self.0.contains_key(&ip) {
            return None;
        }
        let (start, count) = self.0.entry(ip).or_insert_with(|| (Instant::now(), 0));
        if *count >= 30 {
            return None;
        }
        *count += 1;
        Some(*start)
    }

    fn authenticated(&mut self, ip: IpAddr, window: Instant) {
        if let Some((start, count)) = self.0.get_mut(&ip)
            && *start == window
        {
            *count -= 1;
            if *count == 0 {
                self.0.remove(&ip);
            }
        }
    }
}

async fn listen(address: SocketAddr, folders: Vec<PathBuf>) -> Result<()> {
    let home = linux::home()?;
    let lock = File::create(home.join("mobile.lock"))?;
    lock.try_lock()
        .context("another jegd listener is already running for this account")?;
    let files = Files::new(&home)?;
    let mut projects = Vec::new();
    for folder in folders {
        let path = folder
            .canonicalize()
            .with_context(|| format!("project {}", folder.display()))?;
        ensure!(
            path.is_dir() && path.to_str().is_some(),
            "expected a project directory"
        );
        if !projects.contains(&path) {
            projects.push(path);
        }
    }
    if let Some(path) = std::env::var_os("HOME").map(PathBuf::from)
        && !projects.contains(&path)
        && path.is_absolute()
        && path.to_str().is_some()
    {
        projects.push(path);
    }
    let root = PathBuf::from("/");
    if !projects.contains(&root) {
        projects.push(root);
    }
    let listener = TcpListener::bind(address).await.map_err(|error| match error.kind() {
        io::ErrorKind::AddrInUse => anyhow::anyhow!("{address} is already in use. Choose a different port."),
        io::ErrorKind::AddrNotAvailable => anyhow::anyhow!("{} is no longer available. Refresh and choose an active network.", address.ip()),
        io::ErrorKind::PermissionDenied => anyhow::anyhow!("Linux denied access to {address}. Try a port above 1023 and check network permissions."),
        _ => anyhow::anyhow!("Cannot listen on {address}. {error}"),
    })?;
    let address = listener.local_addr()?;
    let (acceptor, fingerprint) = auth::tls(&home)?;
    let service = Arc::new(Service {
        address,
        fingerprint,
        projects,
        files,
        registry: Mutex::new(Registry::open(&home)?),
        attempts: Mutex::new(Attempts::default()),
        epoch: auth::random::<16>()?,
        stop: Notify::new(),
    });
    linux::ready().context("starting the local terminal service")?;
    let path = home.join(LOCAL_CONTROL);
    match fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    let admin = UnixListener::bind(path)?;
    eprintln!("jegd listening with TLS on {address}.");
    if address.ip().is_loopback() {
        eprintln!(
            "Local connections only. For a phone on Wi-Fi, restart with jegd listen --bind <LAN-IP>:{}.",
            address.port()
        );
    }
    eprintln!(
        "Run jegd pair in another local terminal to grant access to live shells and this account’s files."
    );
    let limit = Arc::new(Semaphore::new(32));
    loop {
        tokio::select! {
            _ = service.stop.notified() => return Ok(()),
            socket = admin.accept() => {
                let (socket, _) = socket?;
                let service = service.clone();
                tokio::spawn(async move { let _ = service.local(socket).await; });
            }
            incoming = listener.accept() => {
                let (tcp, peer) = incoming?;
                let Ok(slot) = limit.clone().try_acquire_owned() else { continue };
                let Some(window) = service.attempts.lock().await.begin(peer.ip()) else { continue };
                let _ = tcp.set_nodelay(true);
                let service = service.clone();
                let acceptor = acceptor.clone();
                tokio::spawn(async move {
                    let _slot = slot;
                    if let Ok(Ok(tls))=timeout(Duration::from_secs(6),acceptor.accept(tcp)).await {
                        // No network request, pairing secret, or PTY content is logged.
                        let _ = wire::serve(tls, service, peer.ip(), window).await;
                    }
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn desktop_ticket_is_scoped_to_its_listener_and_dialog() -> Result<()> {
        let home = tempfile::tempdir()?;
        let service = Service {
            address: "192.168.1.42:8765".parse()?,
            fingerprint: "test-pin".into(),
            registry: Mutex::new(Registry::open(home.path())?),
            attempts: Mutex::default(),
            projects: vec![],
            files: Files::new(home.path())?,
            epoch: "current".into(),
            stop: Notify::new(),
        };
        let present = |epoch: &str, ip| Admin::Present {
            epoch: epoch.to_owned(),
            ip,
        };
        assert!(
            service
                .admin(present("stale", service.address.ip()))
                .await
                .is_err()
        );
        assert!(
            service
                .admin(present("current", "192.168.1.8".parse()?))
                .await
                .is_err()
        );
        assert!(
            service
                .admin(Admin::Stop {
                    epoch: "stale".into()
                })
                .await
                .is_err()
        );
        assert!(service.registry.lock().await.progress().is_none());

        let (mut app, daemon) = UnixStream::pair()?;
        let dialog = async {
            wire::write(&mut app, &present("current", service.address.ip())).await?;
            let reply: Result<Response, String> = wire::read(&mut app, 2048).await?;
            let Ok(Response::Code { code, tag }) = reply else {
                bail!("expected a pairing code");
            };
            let secret = code
                .strip_prefix("JEG1|192.168.1.42|8765|test-pin|")
                .context("wrong endpoint")?;
            assert_eq!(tag, auth::hash(secret.as_bytes()));
            let status = serde_json::to_string(&service.admin(Admin::Status).await?)?;
            assert!(status.contains(&tag) && !status.contains(secret));
            drop(app);
            Ok::<_, anyhow::Error>(secret.to_owned())
        };
        let (done, secret) = tokio::join!(service.local(daemon), dialog);
        done?;
        let mut registry = service.registry.lock().await;
        assert!(registry.progress().is_none());
        assert!(registry.pair(&secret?, "too late").is_err());
        Ok(())
    }

    #[test]
    fn paired_connections_do_not_exhaust_the_failed_handshake_limit() {
        let mut attempts = Attempts::default();
        let ip = IpAddr::from([127, 0, 0, 1]);
        for _ in 0..80 {
            let window = attempts.begin(ip).unwrap();
            attempts.authenticated(ip, window);
        }
        for _ in 0..30 {
            assert!(attempts.begin(ip).is_some());
        }
        assert!(attempts.begin(ip).is_none());
        assert!(attempts.begin(IpAddr::from([127, 0, 0, 2])).is_some());
    }
}
