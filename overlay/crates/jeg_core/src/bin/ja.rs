#[cfg(target_os = "linux")]
#[path = "../machines_cli.rs"]
#[allow(dead_code)]
mod jeg_machines;

#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    cli::run()
}
#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("ja terminal commands require Linux");
    std::process::exit(1)
}

#[cfg(target_os = "linux")]
mod cli {
    use anyhow::{Context, Result, bail, ensure};
    use jeg_core::{linux::Client, *};
    use std::{
        env,
        io::{self, IsTerminal, Read, Write},
        time::Duration,
    };

    struct Raw(libc::termios);
    impl Raw {
        fn enter() -> Result<Self> {
            // Save the invoking tty, including its signal and echo settings.
            unsafe {
                let mut old = std::mem::zeroed();
                ensure!(libc::tcgetattr(0, &mut old) == 0, "attach requires a tty");
                let mut new = old;
                libc::cfmakeraw(&mut new);
                ensure!(
                    libc::tcsetattr(0, libc::TCSANOW, &new) == 0,
                    "raw mode failed"
                );
                Ok(Self(old))
            }
        }
    }
    impl Drop for Raw {
        fn drop(&mut self) {
            unsafe {
                libc::tcsetattr(0, libc::TCSANOW, &self.0);
            }
        }
    }

    fn reconnect(id: &str) -> Result<(libc::pid_t, Frame)> {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            match Client.call_with_pid(Request::Attach(id.to_owned())) {
                Ok((pid, reply)) => return Ok((pid, reply.frame()?)),
                Err(error)
                    if Client::disconnected(&error) && std::time::Instant::now() < deadline =>
                {
                    std::thread::sleep(Duration::from_millis(80));
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn attach(id: String) -> Result<()> {
        let (mut owner, first) = Client.call_with_pid(Request::Attach(id.clone()))?;
        let mut frame = first.frame()?;
        let _tty = Raw::enter()?;
        let mut last = (0, 0);
        let mut out = io::stdout().lock();
        loop {
            out.write_all(&frame.bytes)?;
            out.flush()?;
            if frame.bytes.is_empty() && !frame.info.status.live() {
                return Ok(());
            }
            match relay(&id, &frame, owner, &mut last) {
                Ok(Some(next)) => frame = next,
                Ok(None) => return Ok(()),
                Err(error) if frame.info.keep && Client::disconnected(&error) => {
                    let previous = owner;
                    (owner, frame) = reconnect(&id)?;
                    if owner == previous {
                        return Err(error);
                    }
                    // Discard keys buffered during the outage. Never replay a
                    // command intended for a previous process in a fresh shell.
                    unsafe {
                        libc::tcflush(0, libc::TCIFLUSH);
                    }
                    out.write_all(b"\x1bc")?;
                    last = (0, 0);
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn relay(
        id: &str,
        frame: &Frame,
        owner: libc::pid_t,
        last: &mut (u16, u16),
    ) -> Result<Option<Frame>> {
        let mut size: libc::winsize = unsafe { std::mem::zeroed() };
        if unsafe { libc::ioctl(0, libc::TIOCGWINSZ, &mut size) } == 0
            && *last != (size.ws_row, size.ws_col)
            && frame.info.status.live()
        {
            *last = (size.ws_row, size.ws_col);
            Client.call_for_pid(owner, Request::Resize(id.to_owned(), last.0, last.1))?;
        }
        let mut fd = libc::pollfd {
            fd: 0,
            events: libc::POLLIN,
            revents: 0,
        };
        let delay = if frame.bytes.is_empty() { 20 } else { 0 };
        if unsafe { libc::poll(&mut fd, 1, delay) } > 0 {
            let mut b = [0; 4096];
            let n = io::stdin().read(&mut b)?;
            if n == 0 {
                return Ok(None);
            }
            Client.call_for_pid(owner, Request::Send(id.to_owned(), b[..n].to_vec()))?;
        }
        Ok(Some(
            Client
                .call_for_pid(owner, Request::Read(id.to_owned(), frame.next))?
                .frame()?,
        ))
    }

    fn label(labels: &mut Labels, s: String) -> Result<()> {
        let (k, v) = s.split_once('=').context("expected key=value")?;
        ensure!(!k.is_empty(), "empty label");
        labels.insert(k.into(), v.into());
        Ok(())
    }
    pub fn run() -> Result<()> {
        let mut args = env::args().skip(1);
        let op = args.next().unwrap_or_default();
        let mut json = false;
        let req = match op.as_str() {
            "commands" | "do" | "check" | "shot" | "status" => {
                use std::os::unix::process::CommandExt;
                let mut editor = std::process::Command::new("jeg");
                match op.as_str() {
                    "check" => editor.args(["mod", "check"]),
                    "do" | "status" => editor.args(["app", &op]),
                    "shot" => editor.arg("screenshot"),
                    _ => editor.arg("commands"),
                };
                return Err(editor.args(args).exec()).context("install the jeg CLI on PATH");
            }
            "machine" | "exec" => {
                return super::jeg_machines::dispatch(&op, &args.collect::<Vec<_>>());
            }
            "run" if env::args().nth(2).as_deref() == Some("--on") => {
                return super::jeg_machines::dispatch(&op, &args.collect::<Vec<_>>());
            }
            "--help" | "-h" | "--skill" | "" => {
                println!(
                    "ja ls [--json]
ja ready | shell [ID]
ja run [--json] [--cwd DIR] [--keep] [--outlive-parent] [--label KEY=VALUE]... [-- PROGRAM ARG...]
ja attach ID | read ID [--lines N] | send ID TEXT | wait ID
ja label ID KEY=VALUE | keep ID | park ID | restart ID | kill ID
ja machine ls | machine login HOST
ja run --on HOST [RUN OPTIONS] -- PROGRAM ARG...
ja exec --on HOST PROGRAM ARG...

Use an SSH alias for HOST. Login verifies the host and installs a missing Linux core.
Run returns HOST/ID. Use ja exec --on HOST .local/share/jeg/core/ja read ID
to read that terminal. Exec passes arguments literally and returns the SSH exit code.

Editor aliases require jeg on PATH. See jeg --skill.
ja commands [ID] | check DIR | status | do ID [JSON] | shot FILE.png"
                );
                return Ok(());
            }
            "core-probe" => {
                Client.call(Request::Ready)?;
                return Ok(());
            }
            "core-version" => {
                println!("{VERSION}");
                return Ok(());
            }
            "ready" => {
                ensure!(args.next().is_none(), "unexpected arguments");
                println!("{}", linux::ready()?);
                return Ok(());
            }
            "shell" => {
                use std::os::unix::process::CommandExt;
                let restore = args.next();
                ensure!(args.next().is_none(), "unexpected arguments");
                ensure!(io::stdin().is_terminal(), "shell requires a tty");
                let run = Run {
                    cwd: env::current_dir()?,
                    ..Default::default()
                };
                match linux::shell(restore, run) {
                    Ok(frame) => return attach(frame.info.address),
                    Err(error) => {
                        eprintln!("Using native terminal because jegd failed: {error:#}");
                        return Err(std::process::Command::new(
                            env::var_os("SHELL").unwrap_or_else(|| "/bin/sh".into()),
                        )
                        .exec()
                        .into());
                    }
                }
            }
            "ls" | "list" => {
                if let Some(arg) = args.next() {
                    ensure!(arg == "--json", "unknown option");
                }
                Request::List
            }
            "run" => {
                let mut run = Run {
                    cwd: env::current_dir()?,
                    parent: env::var("JEG_TERMINAL").ok(),
                    env: env::vars_os()
                        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
                        .collect(),
                    ..Default::default()
                };
                while let Some(arg) = args.next() {
                    match arg.as_str() {
                        "--" => {
                            run.argv = args.by_ref().collect();
                            break;
                        }
                        "--label" => label(&mut run.labels, args.next().context("missing label")?)?,
                        "--json" => json = true,
                        "--cwd" => {
                            run.cwd = env::current_dir()?.join(args.next().context("missing cwd")?)
                        }
                        "--keep" => run.keep = true,
                        "--outlive-parent" => run.outlive_parent = true,
                        _ => bail!("unexpected argument {arg}"),
                    }
                }
                Request::Run(run)
            }
            _ => {
                let id = args.next().context("expected terminal address")?;
                match op.as_str() {
                    "kill" => Request::Kill(id),
                    "restart" => Request::Restart(id),
                    "keep" => Request::Keep(id),
                    "park" => Request::Park(id),
                    "label" => {
                        let mut labels = Labels::new();
                        label(&mut labels, args.next().context("missing label")?)?;
                        Request::Label(id, labels)
                    }
                    "send" => Request::Send(id, args.next().context("missing text")?.into_bytes()),
                    "wait" => {
                        println!("{:?}", Client.wait(&id, Duration::from_secs(86400))?);
                        return Ok(());
                    }
                    "attach" => return attach(id),
                    "read" => {
                        let lines = if let Some(opt) = args.next() {
                            ensure!(opt == "--lines", "expected --lines");
                            Some(args.next().context("missing count")?.parse::<usize>()?)
                        } else {
                            None
                        };
                        let mut b = Vec::new();
                        let mut frame = Client.call(Request::Attach(id.clone()))?.frame()?;
                        while !frame.bytes.is_empty() && b.len() < HISTORY {
                            b.extend(frame.bytes);
                            frame = Client
                                .call(Request::Read(id.clone(), frame.next))?
                                .frame()?;
                        }
                        let text = String::from_utf8_lossy(&b);
                        if let Some(n) = lines {
                            for line in text.lines().skip(text.lines().count().saturating_sub(n)) {
                                println!("{line}")
                            }
                        } else {
                            print!("{text}")
                        }
                        return Ok(());
                    }
                    _ => bail!("unknown command, see ja --help"),
                }
            }
        };
        ensure!(args.next().is_none(), "unexpected arguments");
        match Client.call(req)? {
            Reply::Ready(_) => bail!("unexpected readiness response"),
            Reply::List(entries) => println!("{}", serde_json::to_string(&entries)?),
            Reply::Frame(frame) if op == "run" && !json => println!("{}", frame.info.address),
            Reply::Frame(frame) => println!("{}", serde_json::to_string(&frame.info)?),
        }
        Ok(())
    }
}
