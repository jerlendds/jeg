//! Installation and lifecycle of the local, per-user Linux terminal service.
//! These operations block and must run on a worker thread in the desktop app.
use super::{probe, startup_lock};
use anyhow::{Context, Result, bail, ensure};
use std::{
    env,
    ffi::OsStr,
    fs::{self, File, Permissions},
    io::{self, Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, PermissionsExt, symlink},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use tempfile::NamedTempFile;

const UNIT: &str = "jegd.service";
const TEMPLATE: &str = include_str!("jegd.service");
const MARKER: &str = "# Managed by Jeg.";
const BINARY: &str = ".local/libexec/jeg/jegd";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Installed,
    Updated,
    Enabled,
    Started,
    Repaired,
}

pub struct Report {
    pub pid: u32,
    pub change: Option<Change>,
    pub pending: bool,
}

struct Install {
    binary: PathBuf,
    link: PathBuf,
    unit: PathBuf,
}

impl Install {
    fn current() -> Result<Self> {
        let user = PathBuf::from(env::var_os("HOME").context("no HOME")?);
        ensure!(user.is_absolute(), "expected an absolute HOME");
        let config = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| user.join(".config"));
        Ok(Self {
            binary: user.join(BINARY),
            link: user.join(".local/bin/jegd"),
            unit: config.join("systemd/user").join(UNIT),
        })
    }

    fn source(&self) -> PathBuf {
        self.binary.with_file_name("source")
    }

    fn check_unit(&self) -> Result<bool> {
        let Some(meta) = metadata(&self.unit)? else {
            return Ok(false);
        };
        ensure!(
            meta.is_file() && fs::read(&self.unit)?.starts_with(MARKER.as_bytes()),
            "Keeping the existing unit at {}",
            self.unit.display()
        );
        Ok(true)
    }

    fn stage(&self, source: &Path) -> Result<Option<Change>> {
        let meta = source
            .metadata()
            .with_context(|| format!("Missing {}", source.display()))?;
        ensure!(
            meta.is_file() && meta.mode() & 0o111 != 0,
            "{} is not executable",
            source.display()
        );
        let owner = self.source();
        let managed = fs::read_link(&owner).is_ok_and(|p| p.is_absolute() && p.ends_with("jegd"));
        ensure!(
            managed || metadata(&owner)?.is_none(),
            "Keeping {}",
            owner.display()
        );
        let installed = metadata(&self.binary)?;
        if let Some(meta) = &installed {
            ensure!(
                managed && meta.is_file(),
                "Keeping the existing {}",
                self.binary.display()
            );
        }

        let changed = !same_binary(source, &self.binary)?;
        if changed {
            let version = output(Command::new(source).arg("core-version"))?;
            ensure!(
                version.trim().parse() == Ok(crate::VERSION),
                "The bundled jegd does not support terminal protocol {}",
                crate::VERSION
            );
        }
        // Remember the source only for uninstall. The user unit always runs a
        // private copy so it survives a bundle replacement or cargo clean.
        if source != self.binary && fs::read_link(&owner).as_deref().ok() != Some(source) {
            let dir = parent(&owner)?;
            let tmp = tempfile::tempdir_in(dir)?;
            let link = tmp.path().join("source");
            symlink(source, &link)?;
            fs::rename(link, &owner)?;
        }
        let mut change = None;
        if changed {
            replace(&self.binary, 0o755, |file| {
                io::copy(&mut File::open(source)?, file)?;
                Ok(())
            })?;
            change = Some(if installed.is_some() {
                Change::Updated
            } else {
                Change::Installed
            });
        }
        parent(&self.link)?;
        if metadata(&self.link)?.is_none() {
            symlink(&self.binary, &self.link)?;
            change.get_or_insert(Change::Repaired);
        }
        Ok(change)
    }

    fn state(&self) -> Result<String> {
        let state = systemctl(&[
            "show",
            "-p",
            "FragmentPath",
            "-p",
            "LoadState",
            "-p",
            "UnitFileState",
            "-p",
            "ActiveState",
            "-p",
            "MainPID",
            UNIT,
        ])?;
        for line in state.lines() {
            if let Some(path) = line.strip_prefix("FragmentPath=") {
                ensure!(
                    path.is_empty() || Path::new(path) == self.unit,
                    "Keeping an existing systemd unit at {path}"
                );
            }
            ensure!(
                !line.starts_with("LoadState=masked") && !line.starts_with("UnitFileState=masked"),
                "The jegd user service is masked"
            );
        }
        Ok(state)
    }

    fn enable(&self, source: &Path) -> Result<Option<Change>> {
        let exists = self.check_unit()?;
        // Check the manager's effective unit too. An override or mask can live
        // outside XDG_CONFIG_HOME. Leave the executable alone in that case.
        let mut state = self.state()?;
        let mut change = self.stage(source)?;
        let changed = !exists || fs::read(&self.unit)? != TEMPLATE.as_bytes();
        if changed {
            replace(&self.unit, 0o644, |file| {
                file.write_all(TEMPLATE.as_bytes())
            })?;
            change.get_or_insert(if exists {
                Change::Updated
            } else {
                Change::Installed
            });
        }
        if changed || state.lines().any(|s| s == "LoadState=not-found") {
            systemctl(&["daemon-reload"])?;
            state = self.state()?;
            ensure!(
                state.lines().any(|line| line == "LoadState=loaded"),
                "systemd did not load {}",
                self.unit.display()
            );
        }
        if !state.lines().any(|s| s == "UnitFileState=enabled") {
            systemctl(&["enable", "--now", UNIT])?;
            change.get_or_insert(Change::Enabled);
        } else if !state.lines().any(|s| s == "ActiveState=active") {
            systemctl(&["start", UNIT])?;
            change.get_or_insert(Change::Started);
        }
        Ok(change)
    }
}

fn metadata(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match path.symlink_metadata() {
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn parent(path: &Path) -> Result<&Path> {
    let parent = path.parent().context("missing installation directory")?;
    fs::create_dir_all(parent)?;
    Ok(parent)
}

fn replace(path: &Path, mode: u32, write: impl FnOnce(&mut File) -> io::Result<()>) -> Result<()> {
    let mut tmp = NamedTempFile::new_in(parent(path)?)?;
    write(tmp.as_file_mut())?;
    tmp.as_file()
        .set_permissions(Permissions::from_mode(mode))?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

fn same_binary(source: &Path, installed: &Path) -> Result<bool> {
    let Some(other) = metadata(installed)? else {
        return Ok(false);
    };
    let meta = source.metadata()?;
    if other.len() != meta.len() || other.mode() & 0o111 == 0 {
        return Ok(false);
    }
    if (meta.dev(), meta.ino()) == (other.dev(), other.ino()) {
        return Ok(true);
    }
    let mut a = File::open(source)?;
    let mut b = File::open(installed)?;
    let mut left = [0; 32 * 1024];
    let mut right = [0; 32 * 1024];
    loop {
        let n = a.read(&mut left)?;
        if n == 0 {
            return Ok(true);
        }
        b.read_exact(&mut right[..n])?;
        if left[..n] != right[..n] {
            return Ok(false);
        }
    }
}

fn systemctl(args: &[&str]) -> Result<String> {
    output(
        Command::new("systemctl")
            .args(["--user", "--no-ask-password", "--no-pager"])
            .args(args),
    )
}

#[expect(
    clippy::disallowed_methods,
    reason = "Bounded blocking call on the startup worker"
)]
fn output(command: &mut Command) -> Result<String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("Could not start {command:?}"))?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while child.try_wait()?.is_none() {
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            bail!("{command:?} timed out");
        }
        thread::sleep(Duration::from_millis(15));
    }
    let output = child.wait_with_output()?;
    ensure!(
        output.status.success(),
        "{command:?} failed ({}) — {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(String::from_utf8(output.stdout)?)
}

pub(super) fn wait_ready() -> Result<u32> {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match probe() {
            Ok(Some(pid)) => return Ok(pid),
            Ok(None) => {}
            // The previous daemon may exit between connect and Ready while
            // changing builds. Wait for its successor on the same socket.
            Err(error) if super::Client::disconnected(&error) => {}
            Err(error) => return Err(error),
        }
        ensure!(
            Instant::now() < deadline,
            "jegd did not become ready. Check systemctl --user status jegd.service"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

// One user unit belongs to the default account profile. Tests, standalone
// profiles and SSH deployments with a private core directory remain isolated.
fn default_profile() -> bool {
    env::var_os("JEG_CORE_HOME").is_none_or(|core| {
        env::var_os("HOME").is_some_and(|user| {
            PathBuf::from(user).join(".local/state/jeg/core-v1") == Path::new(&core)
        })
    })
}

pub fn enabled() -> bool {
    env::var_os("JEG_TERMINAL_SERVICE").as_deref() != Some(OsStr::new("0"))
}

pub(super) fn start_enabled() -> bool {
    default_profile()
        && enabled()
        && Install::current().is_ok_and(|install| {
            install.check_unit().is_ok_and(|exists| exists)
                && install
                    .state()
                    .is_ok_and(|state| state.lines().any(|s| s == "UnitFileState=enabled"))
                && systemctl(&["start", UNIT]).is_ok()
        })
}

pub(super) fn binary_replaced() -> bool {
    let Some(user) = env::var_os("HOME") else {
        return false;
    };
    let (Ok(old), Ok(new)) = (
        fs::metadata("/proc/self/exe"),
        fs::metadata(PathBuf::from(user).join(BINARY)),
    ) else {
        return false;
    };
    new.is_file() && new.mode() & 0o111 != 0 && (old.dev(), old.ino()) != (new.dev(), new.ino())
}

pub fn run_managed() -> Result<()> {
    super::serve_inner(true)
}

pub fn install() -> Result<Report> {
    ensure!(
        default_profile(),
        "A custom JEG_CORE_HOME cannot replace the account's user service"
    );
    let _lock = startup_lock()?;
    let source = env::current_exe()?.with_file_name("jegd");
    let install = Install::current()?;
    let change = install.enable(&source)?;
    let pid = wait_ready()?;
    let pending = change.is_some()
        && fs::metadata(format!("/proc/{pid}/exe")).is_ok_and(|live| {
            fs::metadata(&install.binary)
                .is_ok_and(|new| (live.dev(), live.ino()) != (new.dev(), new.ino()))
        });
    Ok(Report {
        pid,
        change,
        pending,
    })
}

pub fn desktop_start() -> Result<Report> {
    if !default_profile() {
        return Ok(Report {
            pid: super::ready()?,
            change: None,
            pending: false,
        });
    }
    install()
}

/// Restart only the daemon that owned the local socket when the user confirmed.
pub fn restart(expected: u32) -> Result<u32> {
    use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};
    let lock = startup_lock()?;
    let (peer, reply) = super::Client.call_with_pid(super::Request::Ready)?;
    ensure!(
        peer > 1
            && peer as u32 == expected
            && matches!(reply, super::Reply::Ready(pid) if pid == expected),
        "The terminal service changed. Check the running sessions and try again."
    );
    if default_profile() {
        let install = Install::current()?;
        let main_pid = format!("MainPID={peer}");
        if install.check_unit()?
            && install
                .state()
                .is_ok_and(|state| state.lines().any(|line| line == main_pid))
        {
            systemctl(&["restart", UNIT])?;
            return wait_ready();
        }
    }

    // A standalone instance may predate the installed service. Pin the kernel
    // peer before rechecking its identity, so a reused PID is never signalled.
    let handle = pidfd_open(
        Pid::from_raw(peer).context("invalid service PID")?,
        PidfdFlags::empty(),
    )?;
    let exe = fs::read_link(format!("/proc/{peer}/exe"))?;
    ensure!(
        exe.ends_with("jegd") || exe.ends_with("jegd (deleted)"),
        "Unexpected terminal service executable"
    );
    ensure!(
        super::Client.call_with_pid(super::Request::Ready)?.0 == peer,
        "The terminal service changed"
    );
    pidfd_send_signal(&handle, Signal::TERM)?;
    let mut poll = libc::pollfd {
        fd: handle.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: poll borrows one initialized descriptor. The pidfd remains open.
    ensure!(
        unsafe { libc::poll(&mut poll, 1, 4000) } > 0,
        "The old terminal service did not exit"
    );
    drop(lock);
    super::ready()
}

pub fn uninstall() -> Result<()> {
    ensure!(
        default_profile(),
        "Unset JEG_CORE_HOME to remove the account's user service"
    );
    let _lock = startup_lock()?;
    let install = Install::current()?;
    ensure!(
        install.check_unit()?,
        "No Jeg-managed user unit at {}",
        install.unit.display()
    );
    install.state()?;
    systemctl(&["disable", "--now", UNIT])?;
    fs::remove_file(&install.unit)?;
    systemctl(&["daemon-reload"])?;
    if fs::read_link(&install.link).ok().as_ref() == Some(&install.binary) {
        fs::remove_file(&install.link)?;
    }
    if fs::read_link(install.source()).is_ok_and(|p| p.is_absolute() && p.ends_with("jegd")) {
        if install.binary.try_exists()? {
            fs::remove_file(&install.binary)?;
        }
        fs::remove_file(install.source())?;
    }
    Ok(())
}
