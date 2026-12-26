//! Network v1 is deliberately separate from the local enum protocol. The only
//! remotely reachable operations are the typed ones here. All frames use a
//! four-byte big-endian length followed by UTF-8 JSON, inside pinned TLS.
use super::Service;
use anyhow::{Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use jeg_core::{Backend, Reply, Request, Run, linux};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    net::IpAddr,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::TcpStream,
    sync::watch,
    task::spawn_blocking,
    time::{sleep, timeout},
};
use tokio_rustls::server::TlsStream;

pub(super) const LIMIT: usize = 4 * 1024 * 1024;
type Socket = TlsStream<TcpStream>;

pub async fn read<T: DeserializeOwned>(
    io: &mut (impl AsyncRead + Unpin),
    limit: usize,
) -> Result<T> {
    let n = io.read_u32().await? as usize;
    ensure!((1..=limit).contains(&n), "invalid frame size");
    let mut buf = vec![0; n];
    io.read_exact(&mut buf).await?;
    Ok(serde_json::from_slice(&buf)?)
}

pub async fn write(io: &mut (impl AsyncWrite + Unpin), value: &impl Serialize) -> Result<()> {
    let msg = serde_json::to_vec(value)?;
    ensure!(msg.len() <= LIMIT, "response too large");
    timeout(Duration::from_secs(8), async {
        io.write_u32(msg.len() as u32).await?;
        io.write_all(&msg).await?;
        io.flush().await
    })
    .await??;
    Ok(())
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Hello {
    Pair {
        version: u8,
        code: String,
        name: String,
    },
    Login {
        version: u8,
        device: String,
        token: String,
    },
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Command {
    Agent { action: super::chat::Action },
    Sessions,
    OpenShell {
        path: String,
    },
    Send {
        id: String,
        data: String,
    },
    Resize {
        id: String,
        rows: u16,
        cols: u16,
    },
    Watch {
        id: String,
        epoch: String,
        after: u64,
    },
    Locations,
    EditorPanes,
    Language {
        path: String,
        revision: String,
        offset: usize,
        feature: String,
    },
    MobileScript {
        screen: String,
        revision: String,
        script: String,
        input: Value,
    },
    MobileMods {
        revision: String,
    },
    Files {
        path: String,
    },
    ReadFile {
        path: String,
    },
    PasteImage {
        data: String,
    },
    SaveFile {
        path: String,
        revision: String,
        text: String,
    },
}

fn error(code: &str, msg: &str) -> Value {
    json!({"error":code,"message":msg})
}

async fn reply(tls: &mut Socket, result: Result<Value>) -> Result<()> {
    let response = match result {
        Ok(value) => json!({"ok":value}),
        Err(e) if e.to_string() == "conflict" => error(
            "conflict",
            "This file changed on the host. Your edits are still here. Review the disk version before saving.",
        ),
        Err(e) => error("operation", &e.to_string()),
    };
    write(tls, &response).await
}

pub async fn serve(
    mut tls: Socket,
    service: Arc<Service>,
    peer: IpAddr,
    window: Instant,
) -> Result<()> {
    let hello = timeout(Duration::from_secs(8), read::<Hello>(&mut tls, 2048)).await??;
    let mut revoked = match hello {
        Hello::Pair {
            version: 1,
            code,
            name,
        } => {
            let result = service.registry.lock().await.pair(&code, &name);
            let response = match result {
                Ok((device, token)) => {
                    service.attempts.lock().await.authenticated(peer, window);
                    json!({"ok":{"device":device,"token":token}})
                }
                Err(_) => error(
                    "pair",
                    "Pairing failed. Get a fresh code from “jeg: pair mobile device” or jegd pair. Keep the desktop dialog open while pairing.",
                ),
            };
            return write(&mut tls, &response).await;
        }
        Hello::Login {
            version: 1,
            device,
            token,
        } => {
            let grant = service.registry.lock().await.authenticate(&device, &token);
            let Some(revoked) = grant else {
                return write(
                    &mut tls,
                    &error(
                        "revoked",
                        "This device is no longer paired. Open “jeg: pair mobile device” on the computer or run jegd pair.",
                    ),
                )
                .await;
            };
            revoked
        }
        _ => {
            return write(
                &mut tls,
                &error(
                    "version",
                    "Incompatible mobile protocol. Update Jeg on your phone and jegd on your computer.",
                ),
            )
            .await;
        }
    };
    service.attempts.lock().await.authenticated(peer, window);
    write(&mut tls, &json!({"ok":{"version":1}})).await?;
    loop {
        let command = tokio::select! {
            biased;
            _=revoked.changed()=>return revoked_notice(&mut tls).await,
            request=timeout(Duration::from_secs(300),read::<Command>(&mut tls,LIMIT))=>request??,
        };
        if let Command::Watch {
            id,
            epoch: previous,
            after,
        } = command
        {
            // A subscription has its own socket. No command traffic can hold
            // up output, and a slow subscriber cannot block other clients.
            let (mut reader, mut writer) = tokio::io::split(tls);
            return tokio::select! {
                _=reader.read_u8()=>Ok(()),
                result=stream(&mut writer,&mut revoked,id,&service.epoch,previous,after)=>result,
            };
        }
        let service = service.clone();
        let grant = revoked.clone();
        let result = spawn_blocking(move || {
            ensure!(grant.has_changed().is_ok(), "device revoked");
            execute(&service, command)
        })
        .await?;
        if revoked.has_changed().is_err() {
            return revoked_notice(&mut tls).await;
        }
        reply(&mut tls, result).await?;
    }
}

async fn revoked_notice(io: &mut (impl AsyncWrite + Unpin)) -> Result<()> {
    write(
        io,
        &error(
            "revoked",
            "This device was revoked on the host. Pair again to reconnect.",
        ),
    )
    .await
}

fn execute(service: &Service, cmd: Command) -> Result<Value> {
    match cmd {
        Command::Agent { action } => super::chat::execute(service, action),
        Command::Sessions => {
            linux::ready()?;
            let Reply::List(entries) = linux::Client.call(Request::List)? else {
                anyhow::bail!("expected sessions")
            };
            let sessions = entries.into_iter().filter(|e| e.status.live()).map(|info| {
                json!({
                    "address":info.address,"agent":info.agent,"process":info.process,
                    "thread":info.labels.get("codex-thread"),"cwd":info.cwd,"status":info.status,
                })
            }).collect::<Vec<_>>();
            Ok(json!({"sessions":sessions}))
        }
        Command::OpenShell { path } => {
            // Use the same default shell as a service terminal in the editor.
            // The phone supplies only a working directory, never an argv or environment.
            let run = Run {
                cwd: service.files.directory(&path)?,
                env: [("COLORTERM".into(), "truecolor".into())].into(),
                ..Run::default()
            };
            let info = linux::shell(None, run)?.info;
            Ok(json!({"address":info.address, "cwd":info.cwd}))
        }
        Command::Send { id, data } => {
            ensure!(data.len() <= 21848, "input exceeds 16 KiB");
            let bytes = B64.decode(data)?;
            ensure!(bytes.len() <= 16384, "input exceeds 16 KiB");
            linux::Client.call(Request::Send(id, bytes))?;
            Ok(json!({}))
        }
        Command::Resize { id, rows, cols } => {
            ensure!(
                (2..=300).contains(&rows) && (4..=600).contains(&cols),
                "invalid terminal dimensions"
            );
            linux::Client.call(Request::Resize(id, rows, cols))?;
            Ok(json!({}))
        }
        Command::PasteImage { data } => {
            use std::io::Write;
            let bytes = B64.decode(data)?;
            ensure!(bytes.len() <= 2 * 1024 * 1024, "image exceeds 2 MiB");
            let extension = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                ".png"
            } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
                ".jpg"
            } else {
                anyhow::bail!("expected PNG or JPEG");
            };
            // Keep the owner-only file available after the TUI receives its path.
            let mut image = tempfile::Builder::new()
                .prefix("jeg-image-")
                .suffix(extension)
                .tempfile_in("/tmp")?;
            image.write_all(&bytes)?;
            let (_, path) = image.keep()?;
            Ok(json!({"path":path}))
        }
        Command::Language {
            path,
            revision,
            offset,
            feature,
        } => {
            ensure!(
                matches!(feature.as_str(), "diagnostics" | "complete" | "hover"),
                "Unknown language feature"
            );
            let disk = service.files.text(&path, None)?;
            ensure!(
                disk["revision"] == revision,
                "File changed on disk. Reopen it first."
            );
            let source = disk["text"].as_str().unwrap().replace("\r\n", "\n");
            ensure!(source.is_char_boundary(offset), "Invalid cursor position");
            let value = editor_request(
                "mobile.language",
                json!({"path":path,"offset":offset,"feature":feature}),
            )?;
            ensure!(
                service.files.text(&path, None)?["revision"] == revision,
                "File changed during request"
            );
            Ok(value)
        }
        Command::EditorPanes => {
            let panes = editor_request("host.snapshot", json!({"topic":"panes"}))?;
            ensure!(panes.is_array(), "Expected a pane list");
            Ok(json!({"panes":panes}))
        }
        Command::MobileScript { screen, revision, script, input } => {
            let home = std::env::var_os("HOME").ok_or_else(|| anyhow::anyhow!("missing HOME"))?;
            super::scripts::run(
                &std::path::PathBuf::from(home).join(".config/jeg"),
                &screen, &revision, &script, input,
            )
        }
        Command::MobileMods { revision } => {
            let home = std::env::var_os("HOME").ok_or_else(|| anyhow::anyhow!("missing HOME"))?;
            super::files::mobile_mods(
                &std::path::PathBuf::from(home).join(".config/jeg/mods/mobile"),
                &revision,
            )
        }
        Command::Locations => Ok(json!({
            "paths":service.projects,
            "recent":linux::mobile::recent_folders().unwrap_or_default(),
        })),
        Command::Files { path } => service.files.list(&path),
        Command::ReadFile { path } => service.files.text(&path, None),
        Command::SaveFile {
            path,
            revision,
            text,
        } => service.files.text(&path, Some((&revision, &text))),
        Command::Watch { .. } => anyhow::bail!("stream expected"),
    }
}

async fn stream(
    io: &mut (impl AsyncWrite + Unpin),
    revoked: &mut watch::Receiver<()>,
    id: String,
    listener: &str,
    mut epoch: String,
    mut cursor: u64,
) -> Result<()> {
    // Re-open the local service if it exited between connections. Do not
    // repeat any input when recovering a session.
    spawn_blocking(linux::ready).await??;
    let mut owner = None;
    let mut reset = false;
    let mut first = true;
    let mut last = Instant::now();
    let mut cwd = std::path::PathBuf::new();
    let mut history_end = 0;
    loop {
        if revoked.has_changed().is_err() {
            return revoked_notice(io).await;
        }
        let address = id.clone();
        let result = spawn_blocking(move || -> Result<_> {
            // Answer live terminal queries (DA, DSR, etc.) only. Mark bytes
            // that were already in scrollback when this client attached.
            let tail = if owner.is_none() {
                linux::Client
                    .call(Request::Read(address.clone(), u64::MAX))?
                    .frame()?
                    .next
            } else {
                history_end
            };
            let (pid, reply) = linux::Client.call_with_pid(Request::Read(address, cursor))?;
            Ok((pid, reply.frame()?, tail))
        })
        .await?;
        let (pid, frame) = match result {
            Ok((pid, frame, tail)) => {
                history_end = tail;
                (pid, frame)
            }
            // Local service restart. Closing the stream triggers backoff
            // and a fresh attach on the phone.
            Err(err) if err.is::<std::io::Error>() => return Err(err),
            Err(err) => {
                write(io, &error("terminal", &err.to_string())).await?;
                return Ok(());
            }
        };
        if owner.is_some_and(|old| old != pid) {
            return Ok(());
        }
        if owner.is_none() {
            owner = Some(pid);
            let current = format!("{listener}.{pid}");
            reset = epoch != current || frame.next < cursor;
            epoch = current;
            if reset && cursor != 0 {
                cursor = 0;
                continue;
            }
        }
        let closed = !frame.info.status.live();
        let count = frame.bytes.len();
        cursor = frame.next;
        let moved = frame.info.cwd != cwd;
        if first || count > 0 || moved || closed || last.elapsed() >= Duration::from_secs(4) {
            if revoked.has_changed().is_err() {
                return revoked_notice(io).await;
            }
            let start = cursor.saturating_sub(count as u64);
            let mut body = json!({
                "data":B64.encode(&frame.bytes),"next":cursor,
                "history":history_end.saturating_sub(start).min(count as u64),
                "reset":(first && reset) || frame.truncated,
                "truncated":frame.truncated,"closed":closed && count<16384,
            });
            if first {
                body["epoch"] = json!(epoch);
            }
            if moved || first {
                cwd = frame.info.cwd;
                body["cwd"] = json!(cwd);
            }
            write(io, &json!({"ok":body})).await?;
            last = Instant::now();
            first = false;
        }
        if count < 16384 {
            if closed {
                return Ok(());
            }
            tokio::select! {
                _=revoked.changed()=>return revoked_notice(io).await,
                _=sleep(Duration::from_millis(35))=>{}
            }
        }
    }
}

// Installed bundles put the CLI in bin, development builds beside jegd.
// The systemd copy keeps a source symlink to the original executable.
fn editor_request(command: &str, args: Value) -> Result<Value> {
    let exe = std::env::current_exe()?;
    let source = exe
        .with_file_name("source")
        .canonicalize()
        .ok()
        .filter(|p| p.file_name() == exe.file_name())
        .unwrap_or(exe);
    let dir = source.parent().unwrap();
    let cli = [dir.join("../bin/jeg"), dir.join("cli")]
        .into_iter()
        .find(|p| p.is_file())
        .unwrap_or_else(|| "jeg".into());
    let output = std::process::Command::new(cli)
        .args(["app", "do", command, &args.to_string()])
        .output()
        .map_err(|e| anyhow::anyhow!("Cannot run Jeg CLI: {e}"))?;
    let response: Value = serde_json::from_slice(&output.stdout)
        .map_err(|_| anyhow::anyhow!("Open desktop Jeg and check the matching CLI is installed"))?;
    ensure!(
        output.status.success() && response["ok"] == true,
        "{}",
        response["error"]
            .as_str()
            .unwrap_or("Desktop Jeg rejected request")
    );
    Ok(response["value"].clone())
}
