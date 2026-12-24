use super::*;
use anyhow::Context as _;
pub mod mobile;
pub mod service;
use std::{
    env,
    fs::{self, DirBuilder, File},
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::{
            fs::{DirBuilderExt, MetadataExt},
            net::{UnixListener, UnixStream},
            process::{CommandExt, ExitStatusExt},
        },
    },
    process::{Child, Command},
    sync::atomic::{AtomicBool, Ordering},
};

pub fn home() -> Result<PathBuf> {
    let dir = match env::var_os("JEG_CORE_HOME") {
        Some(d) => d.into(),
        None => PathBuf::from(env::var_os("HOME").ok_or_else(|| anyhow::anyhow!("no HOME"))?)
            .join(".local/state/jeg/core-v1"),
    };
    ensure!(dir.is_absolute(), "absolute core directory required");
    DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    let m = dir.symlink_metadata()?;
    ensure!(
        m.is_dir() && m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o077 == 0,
        "core directory must be private"
    );
    Ok(dir)
}
fn authenticate(s: &UnixStream) -> Result<libc::pid_t> {
    let timeout = Some(Duration::from_secs(1));
    s.set_read_timeout(timeout)?;
    s.set_write_timeout(timeout)?;
    // Both ends authenticate the kernel-supplied peer identity.
    unsafe {
        let mut peer: libc::ucred = std::mem::zeroed();
        let mut size = std::mem::size_of_val(&peer) as libc::socklen_t;
        ensure!(
            libc::getsockopt(
                s.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                (&mut peer as *mut libc::ucred).cast(),
                &mut size
            ) == 0
                && peer.uid == libc::geteuid(),
            "wrong core peer"
        );
        Ok(peer.pid)
    }
}
fn send(s: &mut UnixStream, v: impl Serialize) -> Result<()> {
    let bytes = serde_json::to_vec(&v)?;
    ensure!(bytes.len() <= 4194304, "oversize frame");
    s.write_all(&(bytes.len() as u32).to_be_bytes())?;
    s.write_all(&bytes)?;
    Ok(())
}
fn receive<T: serde::de::DeserializeOwned>(s: &mut UnixStream) -> Result<T> {
    let mut len = [0; 4];
    s.read_exact(&mut len)?;
    let len = u32::from_be_bytes(len) as usize;
    ensure!(len <= 4194304, "oversize frame");
    let mut bytes = vec![0; len];
    s.read_exact(&mut bytes)?;
    Ok(serde_json::from_slice(&bytes)?)
}

fn probe() -> Result<Option<u32>> {
    match Client.call(Request::Ready) {
        Ok(Reply::Ready(pid)) => Ok(Some(pid)),
        Ok(_) => bail!("unexpected jegd readiness response"),
        Err(e)
            if e.downcast_ref::<io::Error>().is_some_and(|e| {
                matches!(
                    e.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                )
            }) =>
        {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

/// Serialize installation and spawn independently of the daemon's lifetime lock.
fn startup_lock() -> Result<File> {
    let dir = home()?;
    let lock = File::create(dir.join("startup.lock"))?;
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(lock),
            Err(fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10))
            }
            Err(e) => return Err(e.into()),
        }
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "Standalone startup runs synchronously on the CLI or a background worker"
)]
pub fn ready() -> Result<u32> {
    use std::process::Stdio;
    let _lock = startup_lock()?;
    if let Some(pid) = probe()? {
        return Ok(pid);
    }
    if service::start_enabled() {
        return service::wait_ready();
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut child = Command::new(env::current_exe()?.with_file_name("jegd"))
        .arg("serve")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .context("starting sibling jegd")?;
    let result = loop {
        match probe() {
            Ok(Some(pid)) => break Ok(pid),
            Err(e) => break Err(e),
            Ok(None) => {}
        }
        if let Some(status) = child.try_wait()? {
            bail!("jegd exited before readiness: {status}");
        }
        if Instant::now() >= deadline {
            break Err(anyhow::anyhow!("jegd readiness timed out"));
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    // Long-running editors must also reap a daemon that exits later.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    result
}

pub fn shell(restore: Option<String>, mut run: Run) -> Result<Frame> {
    ready()?;
    run.keep = true;
    let req = match restore {
        Some(id) => Request::Attach(id),
        None => Request::Run(run),
    };
    let frame = Client.call(req)?.frame()?;
    ensure!(
        frame.info.status.live() && frame.info.keep,
        "terminal {} is closed or parked",
        frame.info.address
    );
    Ok(frame)
}

pub struct Client;
impl Client {
    pub fn disconnected(error: &anyhow::Error) -> bool {
        error.downcast_ref::<io::Error>().is_some_and(|e| {
            matches!(
                e.kind(),
                io::ErrorKind::NotFound
                    | io::ErrorKind::ConnectionRefused
                    | io::ErrorKind::ConnectionReset
                    | io::ErrorKind::UnexpectedEof
                    | io::ErrorKind::BrokenPipe
            )
        })
    }

    /// A recovered terminal can keep its address but have a new, unrelated
    /// output history. Stream consumers distinguish those by the daemon PID.
    pub fn call_with_pid(&self, req: Request) -> Result<(libc::pid_t, Reply)> {
        self.exchange(None, req)
    }

    pub fn call_for_pid(&self, owner: libc::pid_t, req: Request) -> Result<Reply> {
        self.exchange(Some(owner), req).map(|(_, reply)| reply)
    }

    fn exchange(
        &self,
        expected: Option<libc::pid_t>,
        req: Request,
    ) -> Result<(libc::pid_t, Reply)> {
        let mut socket = UnixStream::connect(home()?.join("core.sock"))?;
        let pid = authenticate(&socket)?;
        if expected.is_some_and(|previous| previous != pid) {
            return Err(io::Error::new(io::ErrorKind::ConnectionReset, "jegd restarted").into());
        }
        send(&mut socket, (VERSION, req))?;
        let (version, result): (u8, Result<Reply, String>) = receive(&mut socket)?;
        ensure!(version == VERSION, "incompatible jegd");
        Ok((pid, result.map_err(anyhow::Error::msg)?))
    }
}
impl Backend for Client {
    fn call(&mut self, req: Request) -> Result<Reply> {
        self.call_with_pid(req).map(|(_, reply)| reply)
    }
}

struct Pty {
    master: File,
    child: Child,
    input: VecDeque<u8>,
}
impl Pty {
    #[expect(
        clippy::disallowed_methods,
        reason = "The synchronous PTY owner sets the controlling terminal before exec"
    )]
    fn open(id: &str, run: &Run) -> Result<Self> {
        let mut m = -1;
        let mut s = -1;
        let size = libc::winsize {
            ws_row: 24,
            ws_col: 80,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // Single-threaded server. Take ownership immediately and keep masters out of children.
        let (master, slave) = unsafe {
            if libc::openpty(
                &mut m,
                &mut s,
                std::ptr::null_mut(),
                std::ptr::null(),
                &size,
            ) < 0
            {
                return Err(io::Error::last_os_error().into());
            }
            let files = (File::from_raw_fd(m), File::from_raw_fd(s));
            for fd in [m, s] {
                ensure!(
                    libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) == 0,
                    "pty cloexec"
                )
            }
            ensure!(
                libc::fcntl(m, libc::F_SETFL, libc::O_NONBLOCK) == 0,
                "nonblocking pty"
            );
            files
        };
        let shell = env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
        let mut cmd = Command::new(run.argv.first().unwrap_or(&shell));
        cmd.args(run.argv.iter().skip(1))
            .current_dir(&run.cwd)
            .envs(&run.env)
            .env("JEG_TERMINAL", id)
            .env("JEG_CORE_HOME", home()?)
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor")
            .stdin(slave.try_clone()?)
            .stdout(slave.try_clone()?)
            .stderr(slave);
        // Only async-signal-safe syscalls between fork and exec.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Ok(Self {
            master,
            child: cmd.spawn()?,
            input: VecDeque::new(),
        })
    }
    fn stop(&mut self) {
        // setsid made this child the leader of its own process group.
        // The child stays unreaped until tick(), so its id cannot be reused.
        unsafe {
            libc::killpg(self.child.id() as i32, libc::SIGKILL);
        }
        let _ = self.child.kill();
    }

    fn pump(&mut self, history: &mut History) -> Result<()> {
        if !self.input.is_empty() {
            match self.master.write(self.input.as_slices().0) {
                Ok(n) => {
                    self.input.drain(..n);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) if e.raw_os_error() == Some(libc::EIO) => self.input.clear(),
                Err(e) => return Err(e.into()),
            }
        }
        let mut buf = [0; 8192];
        for _ in 0..32 {
            match self.master.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => history.push(&buf[..n]),
                Err(e)
                    if e.kind() == io::ErrorKind::WouldBlock
                        || e.raw_os_error() == Some(libc::EIO) =>
                {
                    break;
                }
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }
    fn refresh(&self, info: &mut Info) {
        let fg = unsafe { libc::tcgetpgrp(self.master.as_raw_fd()) };
        let pid = if fg > 0 { fg as u32 } else { self.child.id() };
        info.pid = Some(pid);
        if let Ok(cwd) = fs::read_link(format!("/proc/{pid}/cwd"))
            && cwd.to_str().is_some()
            && cwd.is_dir()
        {
            info.cwd = cwd
        }
        if let Ok(name) = fs::read_to_string(format!("/proc/{pid}/comm")) {
            info.process = name.trim().into()
        }
    }
}
struct Server {
    state: Memory,
    ptys: BTreeMap<String, Pty>,
    retiring: Vec<Child>,
    dir: PathBuf,
}
impl Server {
    fn save(&self) -> Result<()> {
        let tmp = self.dir.join("sessions.tmp");
        let mut file = File::create(&tmp)?;
        // Process metadata belongs to the live PTY, never to a recovery launch.
        let mut journal = self.state.entries.clone();
        for info in journal.values_mut() {
            info.pid = None;
            info.process.clear();
        }
        file.write_all(&serde_json::to_vec(&journal)?)?;
        file.sync_all()?;
        fs::rename(tmp, self.dir.join("sessions.json"))?;
        File::open(&self.dir)?.sync_all()?;
        Ok(())
    }
    fn start(dir: PathBuf) -> Result<Self> {
        let mut state = Memory::default();
        match fs::read(dir.join("sessions.json")) {
            Ok(data) => state.entries = serde_json::from_slice(&data)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        state.lost();
        let mut server = Self {
            state,
            ptys: BTreeMap::new(),
            retiring: Vec::new(),
            dir,
        };
        for id in server.state.entries.keys().cloned().collect::<Vec<_>>() {
            let info = &server.state.entries[&id];
            if !info.status.live() {
                continue;
            }
            let run = Run {
                cwd: info.cwd.clone(),
                ..Default::default()
            };
            match Pty::open(&id, &run) {
                Ok(pty) => {
                    pty.refresh(server.state.entries.get_mut(&id).unwrap());
                    server.ptys.insert(id, pty);
                }
                Err(_) => server.state.finish(&id, Status::Lost),
            }
        }
        server.commit()?;
        Ok(server)
    }
    fn commit(&mut self) -> Result<()> {
        self.save()?;
        for (id, pty) in &mut self.ptys {
            if !self.state.entries[id].status.live() {
                pty.stop();
            }
        }
        Ok(())
    }
    fn tick(&mut self, refresh: bool) -> Result<()> {
        self.retiring
            .retain_mut(|child| matches!(child.try_wait(), Ok(None)));
        let mut dirty = false;
        for id in self.ptys.keys().cloned().collect::<Vec<_>>() {
            let pty = self.ptys.get_mut(&id).unwrap();
            let history = self.state.history.entry(id.clone()).or_default();
            pty.pump(history)?;
            if let Some(exit) = pty.child.try_wait()? {
                pty.pump(history)?;
                self.ptys.remove(&id);
                self.state.finish(
                    &id,
                    Status::Exited(
                        exit.code()
                            .unwrap_or_else(|| 128 + exit.signal().unwrap_or(0)),
                    ),
                );
                dirty = true;
            } else if refresh {
                let info = self.state.entries.get_mut(&id).unwrap();
                let cwd = info.cwd.clone();
                pty.refresh(info);
                dirty |= cwd != info.cwd;
            }
        }
        if dirty {
            self.commit()?
        }
        Ok(())
    }
    fn handle(&mut self, req: Request) -> Result<Reply> {
        use Request::*;
        match req {
            Run(run) => {
                ensure!(run.cwd.is_absolute(), "expected an absolute cwd");
                let id = format!("t{}", self.state.entries.len() + 1);
                if let Some(p) = &run.parent {
                    ensure!(
                        self.state.entries.get(p).is_some_and(|e| e.status.live()),
                        "parent unavailable"
                    )
                }
                let pty = Pty::open(&id, &run)?;
                self.state.call(Run(run))?;
                pty.refresh(self.state.entries.get_mut(&id).unwrap());
                self.ptys.insert(id.clone(), pty);
                self.commit()?;
                self.state.call(Attach(id))
            }
            Send(id, b) => {
                let pty = self
                    .ptys
                    .get_mut(&id)
                    .ok_or_else(|| anyhow::anyhow!("terminal closed"))?;
                ensure!(
                    self.state.entries[&id].status.live() && pty.input.len() + b.len() <= 65536,
                    "input unavailable"
                );
                pty.input.extend(b);
                self.state.call(Read(id, u64::MAX))
            }
            Restart(id) => {
                let pty = self.ptys.get_mut(&id).context("terminal closed")?;
                let info = self
                    .state
                    .entries
                    .get_mut(&id)
                    .context("unknown terminal")?;
                ensure!(info.status.live(), "terminal closed");
                pty.refresh(info);
                let mut size = libc::winsize {
                    ws_row: 24,
                    ws_col: 80,
                    ws_xpixel: 0,
                    ws_ypixel: 0,
                };
                // SAFETY: Both PTY descriptors stay open for their respective ioctls.
                let sized =
                    unsafe { libc::ioctl(pty.master.as_raw_fd(), libc::TIOCGWINSZ, &mut size) }
                        == 0;
                // Only start a fresh shell. Never replay the original command.
                let next = Pty::open(
                    &id,
                    &crate::Run {
                        cwd: info.cwd.clone(),
                        ..Default::default()
                    },
                )?;
                if sized {
                    unsafe { libc::ioctl(next.master.as_raw_fd(), libc::TIOCSWINSZ, &size) };
                }
                let mut old = std::mem::replace(pty, next);
                old.stop();
                self.retiring.push(old.child);
                self.state.call(Restart(id.clone()))?;
                pty.refresh(
                    self.state
                        .entries
                        .get_mut(&id)
                        .context("unknown terminal")?,
                );
                self.commit()?;
                self.state.call(Read(id, u64::MAX))
            }
            Resize(id, rows, cols) => {
                let pty = self
                    .ptys
                    .get(&id)
                    .ok_or_else(|| anyhow::anyhow!("terminal closed"))?;
                let size = libc::winsize {
                    ws_row: rows,
                    ws_col: cols,
                    ws_xpixel: 0,
                    ws_ypixel: 0,
                };
                ensure!(
                    unsafe { libc::ioctl(pty.master.as_raw_fd(), libc::TIOCSWINSZ, &size) } == 0,
                    "resize failed"
                );
                self.state.call(Read(id, u64::MAX))
            }
            Ready | List | Attach(_) | Read(..) | Viewed(..) => self.state.call(req),
            _ => {
                let reply = self.state.call(req)?;
                self.commit()?;
                Ok(reply)
            }
        }
    }
}
static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn request_shutdown(_: libc::c_int) {
    STOP.store(true, Ordering::Relaxed);
}

pub fn serve() -> Result<()> {
    serve_inner(false)
}

fn serve_inner(managed: bool) -> Result<()> {
    let dir = home()?;
    let lock = File::create(dir.join("lock"))?;
    if managed {
        // A pre-systemd daemon may still own live terminals. Take over when
        // it exits without ever replacing its socket or restarting the PTYs.
        lock.lock()?;
        if service::binary_replaced() {
            return Ok(());
        }
    } else {
        lock.try_lock()?;
    }
    let path = dir.join("core.sock");
    if path.exists() {
        fs::remove_file(&path)?
    }
    let listener = UnixListener::bind(path)?;
    listener.set_nonblocking(true)?;
    // Only the single-threaded daemon installs signal handlers. Exec resets
    // these caught signals for terminal children.
    unsafe {
        for sig in [libc::SIGINT, libc::SIGTERM] {
            libc::signal(sig, request_shutdown as *const () as libc::sighandler_t);
        }
    }
    let mut server = Server::start(dir)?;
    let mut last = Instant::now();
    let mut update_check = Instant::now();
    while !STOP.load(Ordering::Relaxed) {
        let refresh = last.elapsed() >= Duration::from_millis(250);
        if refresh {
            last = Instant::now()
        }
        server.tick(refresh)?;
        if managed && server.ptys.is_empty() && update_check.elapsed() >= Duration::from_secs(1) {
            update_check = Instant::now();
            if service::binary_replaced() {
                // systemd restarts the service from the new binary. No live
                // master descriptors are dropped during an editor update.
                return Ok(());
            }
        }
        let mut socket = match listener.accept() {
            Ok((s, _)) => s,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                if server.ptys.is_empty() && server.retiring.is_empty() {
                    // An enabled service may sit idle all day. Wake immediately
                    // on a client, or once a second to check for an update.
                    let mut poll = libc::pollfd {
                        fd: listener.as_raw_fd(),
                        events: libc::POLLIN,
                        revents: 0,
                    };
                    // SAFETY: The listener outlives the initialized descriptor.
                    if unsafe { libc::poll(&mut poll, 1, 1000) } < 0 {
                        let error = io::Error::last_os_error();
                        if error.kind() != io::ErrorKind::Interrupted {
                            return Err(error.into());
                        }
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(5));
                }
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        if authenticate(&socket).is_err() {
            continue;
        }
        let Ok((version, req)) = receive::<(u8, Request)>(&mut socket) else {
            continue;
        };
        let result = if version == VERSION {
            server.handle(req).map_err(|e| e.to_string())
        } else {
            Err("unsupported protocol".to_owned())
        };
        let _ = send(&mut socket, (VERSION, result));
    }

    drop(listener);
    server.tick(true)?;
    // Keep the journal's live addresses for shell-only recovery. Never
    // block daemon exit waiting on a child that cannot currently be reaped.
    for pty in server.ptys.values_mut() {
        pty.stop();
    }
    let deadline = Instant::now() + Duration::from_millis(250);
    while !server.ptys.is_empty() && Instant::now() < deadline {
        server
            .ptys
            .retain(|_, pty| matches!(pty.child.try_wait(), Ok(None)));
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}
