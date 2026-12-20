use super::{Args, InstalledApp};
use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use cli::{CliRequest, JegControl};
use std::{
    env,
    path::PathBuf,
    process::{Command, exit},
};

mod terminal;

#[derive(Parser)]
#[command(name = "jeg")]
pub(super) struct Control {
    #[arg(long, global = true, value_name = "DATA_DIR")]
    profile: Option<PathBuf>,
    #[arg(long, global = true)]
    window: Option<String>,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// Control the selected running workspace.
    App {
        #[command(subcommand)]
        action: App,
    },
    /// Print all command schemas or help for one command.
    Commands { id: Option<String> },
    /// Check a mod or manage local packages and public GitHub recipes.
    Mod {
        #[command(subcommand)]
        action: Mod,
    },
    /// Save the selected window as a new PNG file.
    Screenshot { path: PathBuf },
    /// Address the terminal service independently of editor windows.
    Terminal {
        #[command(subcommand)]
        action: terminal::Operation,
    },
}

#[derive(Subcommand)]
enum Mod {
    Check {
        directory: PathBuf,
    },
    /// Inspect a folder, archive, or https://github.com/OWNER/REPO/tree/REF/FOLDER.
    Review {
        package: PathBuf,
    },
    Preview {
        package: PathBuf,
        png: PathBuf,
    },
    Export {
        directory: PathBuf,
        archive: PathBuf,
    },
    Install {
        package: PathBuf,
    },
    Uninstall {
        id: String,
    },
}

#[derive(Subcommand)]
enum App {
    List,
    Status,
    Do {
        command: String,
        #[arg(value_name = "JSON")]
        args: Option<String>,
    },
}

pub(super) fn finish(result: Result<serde_json::Value>) -> ! {
    match result {
        Ok(value) => {
            println!("{}", serde_json::json!({"ok":true,"value":value}));
            exit(0)
        }
        Err(error) => {
            println!(
                "{}",
                serde_json::json!({"ok":false,"error":format!("{error:#}")})
            );
            exit(if error.is::<std::io::Error>() { 3 } else { 1 })
        }
    }
}

pub(super) fn parse() -> Result<(Args, Option<Control>)> {
    let mut input = env::args_os().skip(1);
    // Ordinary files and URLs keep the stock parser, including "-- app".
    let first = input.next();
    let second = input.next();
    let next = second.as_deref().and_then(|arg| arg.to_str());
    if first.as_deref() == Some(std::ffi::OsStr::new("--skill")) {
        anyhow::ensure!(second.is_none(), "usage: jeg --skill");
        print!("{}", include_str!("skill.md"));
        exit(0)
    }
    let control = match first.as_deref().and_then(|s| s.to_str()) {
        Some("--profile" | "--window") => true,
        Some("app") => matches!(
            next,
            Some("status" | "list" | "do" | "help" | "-h" | "--help" | "--window" | "--profile")
        ),
        Some("mod") => matches!(
            next,
            Some(
                "check"
                    | "review"
                    | "preview"
                    | "export"
                    | "install"
                    | "uninstall"
                    | "help"
                    | "-h"
                    | "--help"
            )
        ),
        Some("terminal") => matches!(
            next,
            Some(
                "list"
                    | "run"
                    | "read"
                    | "send"
                    | "wait"
                    | "label"
                    | "kill"
                    | "help"
                    | "-h"
                    | "--help"
            )
        ),
        Some("screenshot") => second.is_some(),
        Some("commands") => !std::path::Path::new("commands").exists() || second.is_some(),
        _ => false,
    };
    if !control {
        return Ok((Args::parse(), None));
    }
    let mut command = Control::parse();
    let mut args = Args::parse_from(["jeg"]);
    match command.action {
        Action::Terminal { action } => {
            if command.window.is_some() || command.profile.is_some() {
                finish(Err(anyhow::anyhow!(
                    "terminal uses --machine and JEG_CORE_HOME"
                )));
            }
            finish(terminal::run(action))
        }
        Action::App { .. } | Action::Screenshot { .. } => {
            if let Some(path) = command.profile.take() {
                if !path.is_dir() {
                    finish(Err(std::io::Error::new(
                        std::io::ErrorKind::NotFound,
                        "profile directory unavailable",
                    )
                    .into()));
                }
                args.user_data_dir = Some(
                    std::path::absolute(path)?
                        .into_os_string()
                        .into_string()
                        .map_err(|_| anyhow::anyhow!("profile must be UTF-8"))?,
                );
            }
        }
        _ => {}
    }
    Ok((args, Some(command)))
}

pub(super) fn prepare(
    command: Option<Control>,
    app: &impl InstalledApp,
) -> Result<Option<CliRequest>> {
    let Some(command) = command else {
        return Ok(None);
    };
    let control = match command.action {
        Action::Terminal { .. } => unreachable!(),
        Action::Commands { .. } | Action::Mod { .. } => {
            let mut child = Command::new(app.path());
            match command.action {
                Action::Commands { id } => {
                    child.arg("--jeg-schemas").args(id);
                }
                Action::Mod {
                    action: Mod::Check { directory },
                } => {
                    child.arg("--jeg-check").arg(directory);
                }
                Action::Mod { action } => {
                    anyhow::ensure!(command.window.is_none(), "packages do not target a window");
                    child.arg("--jeg-package");
                    if let Some(profile) = command.profile {
                        anyhow::ensure!(profile.is_dir(), "profile directory unavailable");
                        child.arg("--profile").arg(std::path::absolute(profile)?);
                    }
                    match action {
                        Mod::Review { package } => child.arg("review").arg(package),
                        Mod::Preview { package, png } => child.arg("preview").arg(package).arg(png),
                        Mod::Export { directory, archive } => {
                            child.arg("export").arg(directory).arg(archive)
                        }
                        Mod::Install { package } => child.arg("install").arg(package),
                        Mod::Uninstall { id } => child.arg("uninstall").arg(id),
                        Mod::Check { .. } => unreachable!(),
                    };
                }
                _ => unreachable!(),
            }
            exit(
                child
                    .status()
                    .context("running offline Jeg validator")?
                    .code()
                    .unwrap_or(1),
            )
        }
        Action::App { action } => match action {
            App::List => JegControl::List,
            App::Status => JegControl::Status,
            App::Do { command, args } => JegControl::Do { command, args },
        },
        Action::Screenshot { path } => JegControl::Screenshot {
            path: std::path::absolute(path)?,
        },
    };
    Ok(Some(CliRequest::Jeg {
        profile: paths::data_dir().clone(),
        window: command.window,
        control,
    }))
}

// A control request cannot be satisfied by booting an empty editor.
#[cfg(unix)]
pub(super) fn send(
    request: CliRequest,
    server: cli::ipc::IpcOneShotServer<cli::IpcHandshake>,
    url: String,
) -> ! {
    use std::{os::unix::net::UnixDatagram, time::Duration};
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let result = (|| -> Result<_> {
            let path = paths::data_dir().join(format!(
                "zed-{}.sock",
                *release_channel::RELEASE_CHANNEL_NAME
            ));
            let socket = UnixDatagram::unbound()?;
            socket
                .send_to(url.as_bytes(), path)
                .context("editor profile unavailable")?;
            let (_, handshake) = server.accept()?;
            handshake.requests.send(request)?;
            let mut message = None;
            loop {
                match handshake.responses.recv()? {
                    cli::CliResponse::Ping => {}
                    cli::CliResponse::Stdout { message: body } => message = Some(body),
                    cli::CliResponse::Exit { status } => {
                        return Ok((message.context("no response")?, status));
                    }
                    _ => anyhow::bail!("unexpected control response"),
                }
            }
        })();
        let _ = tx.send(result);
    });
    match rx
        .recv_timeout(Duration::from_secs(30))
        .context("editor response timed out")
        .and_then(|reply| reply)
    {
        Ok((body, status)) => {
            println!("{body}");
            exit(status)
        }
        Err(error) => {
            println!(
                "{}",
                serde_json::json!({"ok":false,"error":format!("{error:#}")})
            );
            exit(3)
        }
    }
}
