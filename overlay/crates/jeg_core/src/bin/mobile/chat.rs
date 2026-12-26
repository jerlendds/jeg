//! One local app-server per listener. Only the typed subset below crosses TLS.
//! The stdout reader stays alive while a phone sleeps or switches pages.
use super::{Service, auth};
use anyhow::{Context, Result, bail, ensure};
use jeg_core::{Backend, Reply, Request, Run, linux};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, VecDeque},
    io::{BufRead, BufReader, Write},
    process::{ChildStdin, Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Action {
    Terminal {
        provider: String,
        cwd: String,
    },
    Attach {
        thread: String,
    },
    List {
        cursor: Option<String>,
    },
    Start {
        cwd: String,
    },
    Resume {
        thread: String,
    },
    History {
        thread: String,
        cursor: Option<String>,
    },
    Events {
        thread: String,
        epoch: String,
        after: u64,
    },
    Send {
        thread: String,
        text: String,
        image: Option<String>,
        turn: Option<String>,
    },
    Stop {
        thread: String,
        turn: String,
    },
    Decide {
        thread: String,
        ticket: String,
        accept: bool,
    },
}

#[derive(Default)]
struct State {
    closed: bool,
    seq: u64,
    lost: HashMap<String, u64>,
    bytes: usize,
    events: VecDeque<(String, u64, usize, Value)>,
    pending: HashMap<String, Value>,
    replies: HashMap<u64, mpsc::Sender<Value>>,
}
type Shared = Arc<Mutex<State>>;
#[derive(Clone)]
enum Input {
    Stdio(Arc<Mutex<ChildStdin>>),
    Socket(mpsc::SyncSender<String>),
}
struct Server {
    proxy: bool,
    input: Input,
    state: Shared,
    next: u64,
    epoch: String,
}
static SERVER: Mutex<Option<Server>> = Mutex::new(None);

fn write(input: &Input, value: Value) -> Result<()> {
    let out = match input {
        Input::Socket(tx) => {
            return tx
                .try_send(serde_json::to_string(&value)?)
                .context("Codex socket is unavailable or busy");
        }
        Input::Stdio(stdin) => stdin,
    };
    let mut out = out.lock().unwrap();
    serde_json::to_writer(&mut *out, &value)?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}

// Do not forward embedded images, reasoning or raw tool payloads to the phone.
fn compact_item(item: &mut Value) {
    let kind = item["type"].as_str().unwrap_or_default().to_owned();
    if let Some(fields) = item.as_object_mut() {
        fields.retain(|key, _| {
            matches!(
                key.as_str(),
                "type"
                    | "id"
                    | "status"
                    | "text"
                    | "tool"
                    | "command"
                    | "aggregatedOutput"
                    | "changes"
            ) || (kind == "userMessage" && key == "content")
        });
    }
    if let Some(content) = item.get_mut("content").and_then(Value::as_array_mut) {
        for part in content {
            if let Some(fields) = part.as_object_mut() {
                fields.retain(|key, _| matches!(key.as_str(), "text" | "type"));
            }
        }
    }
}

fn receive(state: &Shared, input: &Input, mut msg: Value) -> Result<()> {
    let mut s = state.lock().unwrap();
    let Some(method) = msg["method"].as_str() else {
        if let Some(id) = msg["id"].as_u64()
            && let Some(tx) = s.replies.remove(&id)
        {
            let _ = tx.send(msg);
        }
        return Ok(());
    };
    if matches!(method, "item/started" | "item/completed") {
        compact_item(&mut msg["params"]["item"]);
    }
    let method = msg["method"].as_str().unwrap();
    let p = &msg["params"];
    let thread = p["threadId"].as_str().unwrap_or_default();
    if let Some(id) = msg.get("id") {
        if !thread.is_empty()
            && matches!(
                method,
                "item/commandExecution/requestApproval" | "item/fileChange/requestApproval"
            )
        {
            let ticket = auth::random::<16>()?;
            s.pending.insert(
                ticket.clone(),
                json!({"ticket":ticket,"rpc":id,"method":method,"params":p}),
            );
        } else {
            drop(s);
            write(
                input,
                json!({"id":id,"error":{"code":-32601,"message":"Unsupported interactive request in Jeg"}}),
            )?;
        }
        return Ok(());
    }
    if method == "serverRequest/resolved" {
        s.pending.retain(|_, v| v["rpc"] != p["requestId"]);
    }
    if thread.is_empty()
        || !matches!(
            method,
            "turn/started"
                | "turn/completed"
                | "turn/diff/updated"
                | "item/started"
                | "item/completed"
                | "item/agentMessage/delta"
                | "item/commandExecution/outputDelta"
                | "error"
        )
    {
        return Ok(());
    }
    if method == "turn/completed" {
        s.pending.retain(|_, v| {
            v["params"]["turnId"] != p["turn"]["id"] || v["params"]["threadId"] != thread
        });
    }
    if method == "turn/completed" || method == "turn/started" {
        if let Some(turn) = msg["params"]["turn"].as_object_mut() {
            turn.remove("items");
        }
    }
    let thread = msg["params"]["threadId"].as_str().unwrap().to_owned();
    s.seq += 1;
    let n = s.seq;
    let size = serde_json::to_vec(&msg)?.len();
    s.bytes += size;
    s.events.push_back((thread.to_owned(), n, size, msg));
    while s.bytes > 8 * 1024 * 1024 || s.events.len() > 8192 {
        let (key, seq, size, _) = s.events.pop_front().unwrap();
        s.lost.insert(key, seq);
        s.bytes -= size;
    }
    Ok(())
}

fn disconnected(shared: &Shared) {
    let mut s = shared.lock().unwrap();
    s.closed = true;
    s.replies.clear();
}

impl Server {
    fn launch() -> Result<Self> {
        let mut command =
            Command::new(std::env::var_os("JEG_CODEX").unwrap_or_else(|| "codex".into()));
        command.arg("app-server");
        let home = std::env::var_os("CODEX_HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                    .join(".codex")
            });
        let proxy = match std::env::var("JEG_CODEX_PROXY").as_deref() {
            Ok("1") => true,
            Ok("0") => false,
            _ => home
                .join("app-server-control/app-server-control.sock")
                .exists(),
        };
        let state = Shared::default();
        let input = if proxy {
            use std::os::unix::net::UnixStream;
            let stream = UnixStream::connect(
                home.join("app-server-control/app-server-control.sock"),
            )
            .context(
                "Cannot connect to shared Codex. Restart the Codex daemon or set JEG_CODEX_PROXY=0",
            )?;
            stream.set_read_timeout(Some(Duration::from_secs(3)))?;
            stream.set_write_timeout(Some(Duration::from_secs(3)))?;
            let (mut socket, _) = tungstenite::client("ws://localhost/", stream)
                .map_err(|e| anyhow::anyhow!("Codex socket handshake failed: {e}"))?;
            socket
                .get_mut()
                .set_read_timeout(Some(Duration::from_millis(50)))?;
            let (tx, rx) = mpsc::sync_channel::<String>(32);
            let input = Input::Socket(tx);
            let writer = input.clone();
            let shared = state.clone();
            std::thread::spawn(move || {
                'read: loop {
                    while let Ok(line) = rx.try_recv() {
                        if socket
                            .send(tungstenite::Message::Text(line.into()))
                            .is_err()
                        {
                            break 'read;
                        }
                    }
                    match socket.read() {
                        Ok(tungstenite::Message::Text(text)) => {
                            if let Ok(msg) = serde_json::from_str(&text)
                                && receive(&shared, &writer, msg).is_err()
                            {
                                break;
                            }
                        }
                        Ok(tungstenite::Message::Close(_)) => break,
                        Ok(_) => continue,
                        Err(tungstenite::Error::Io(e))
                            if matches!(
                                e.kind(),
                                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                            ) =>
                        {
                            continue;
                        }
                        Err(_) => break,
                    }
                }
                disconnected(&shared);
            });
            input
        } else {
            let mut child = command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .context(
                    "Cannot start codex app-server. Install Codex or set JEG_CODEX on the listener",
                )?;
            let stdout = child.stdout.take().unwrap();
            let input = Input::Stdio(Arc::new(Mutex::new(child.stdin.take().unwrap())));
            let shared = state.clone();
            let writer = input.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    let Ok(msg) = serde_json::from_str(&line) else {
                        continue;
                    };
                    if receive(&shared, &writer, msg).is_err() {
                        break;
                    }
                }
                disconnected(&shared);
                let _ = child.kill();
                let _ = child.wait();
            });
            input
        };
        let mut server = Self {
            proxy,
            input,
            state,
            next: 0,
            epoch: auth::random::<16>()?,
        };
        server.call(
            "initialize",
            json!({"clientInfo":{"name":"jeg_mobile","title":"Jeg","version":"1.0"}}),
        )?;
        write(&server.input, json!({"method":"initialized"}))?;
        Ok(server)
    }

    fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.next += 1;
        let id = self.next;
        let (tx, rx) = mpsc::channel();
        self.state.lock().unwrap().replies.insert(id, tx);
        let result = write(
            &self.input,
            json!({"method":method,"id":id,"params":params}),
        )
        .and_then(|_| {
            rx.recv_timeout(Duration::from_secs(8))
                .context("Codex stopped or timed out. Check the thread before retrying")
        });
        self.state.lock().unwrap().replies.remove(&id);
        let msg = result?;
        if let Some(error) = msg.get("error") {
            bail!(
                "{}",
                error["message"].as_str().unwrap_or("Codex request failed")
            )
        }
        Ok(msg["result"].clone())
    }

    fn events(&self, thread: &str, epoch: &str, after: u64) -> Value {
        let s = self.state.lock().unwrap();
        if epoch != self.epoch || after < s.lost.get(thread).copied().unwrap_or(0) {
            return json!({"reset":true});
        }
        let mut events = Vec::new();
        let mut next = after;
        let mut bytes = 0;
        for (key, n, size, msg) in &s.events {
            if key != thread || *n <= after {
                continue;
            }
            if bytes + size > 1024 * 1024 && !events.is_empty() {
                break;
            }
            bytes += size;
            events.push(msg);
            next = *n;
        }
        let pending = s
            .pending
            .values()
            .filter(|v| v["params"]["threadId"] == thread)
            .collect::<Vec<_>>();
        json!({"events":events,"next":next,"pending":pending})
    }
}

pub(super) fn execute(service: &Service, action: Action) -> Result<Value> {
    if let Action::Terminal { provider, cwd } = action {
        ensure!(
            matches!(
                provider.as_str(),
                "codex" | "claude" | "opencode" | "gemini" | "shell"
            ),
            "Unknown provider"
        );
        let run = Run {
            cwd: service.files.directory(&cwd)?,
            argv: if provider == "shell" {
                vec![]
            } else {
                vec![provider]
            },
            ..Run::default()
        };
        let info = linux::shell(None, run)?.info;
        return Ok(json!({"address":info.address,"cwd":info.cwd}));
    }
    let mut slot = SERVER.lock().unwrap();
    if slot.as_ref().is_none_or(|c| c.state.lock().unwrap().closed) {
        *slot = Some(Server::launch()?);
    }
    let c = slot.as_mut().unwrap();
    let before = c.state.lock().unwrap().seq;
    match action {
        Action::Terminal { .. } => unreachable!(),
        Action::Attach { thread } => {
            ensure!(
                c.proxy,
                "This server is standalone. Use a project shell or enable the shared Codex daemon."
            );
            ensure!(
                thread.len() == 36
                    && thread.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
                    && !thread.starts_with('-'),
                "Invalid thread id"
            );
            linux::ready()?;
            if let Reply::List(entries) = linux::Client.call(Request::List)?
                && let Some(info) = entries
                    .iter()
                    .find(|e| e.status.live() && e.labels.get("codex-thread") == Some(&thread))
            {
                return Ok(json!({"address":info.address,"cwd":info.cwd}));
            }
            let result = c.call(
                "thread/read",
                json!({"threadId":thread,"includeTurns":false}),
            )?;
            let run = Run {
                cwd: service
                    .files
                    .directory(result["thread"]["cwd"].as_str().context("Missing folder")?)?,
                argv: vec![
                    std::env::var("JEG_CODEX").unwrap_or_else(|_| "codex".into()),
                    "resume".into(),
                    "--remote".into(),
                    "unix://".into(),
                    thread.clone(),
                ],
                labels: [("codex-thread".into(), thread)].into(),
                ..Run::default()
            };
            let info = linux::shell(None, run)?.info;
            Ok(json!({"address":info.address,"cwd":info.cwd}))
        }
        Action::List { cursor } => {
            let mut page = c.call(
                "thread/list",
                json!({"limit":40,"cursor":cursor,"sortKey":"updated_at"}),
            )?;
            page["loaded"] = c.call("thread/loaded/list", json!({}))?["data"].clone();
            Ok(page)
        }
        Action::Start { cwd } => {
            let r = c.call(
                "thread/start",
                json!({"cwd":service.files.directory(&cwd)?}),
            )?;
            Ok(
                json!({"thread":{"id":r["thread"]["id"],"cwd":r["thread"]["cwd"]},"proxy":c.proxy,"epoch":c.epoch,"next":before}),
            )
        }
        Action::Resume { thread } => {
            let r = c.call(
                "thread/resume",
                json!({"threadId":thread,"excludeTurns":true}),
            )?;
            Ok(
                json!({"thread":{"id":r["thread"]["id"],"cwd":r["thread"]["cwd"]},"proxy":c.proxy,"epoch":c.epoch,"next":before}),
            )
        }
        Action::History { thread, cursor } => {
            let mut limit = 8;
            loop {
                let mut page = c.call(
                    "thread/turns/list",
                    json!({"threadId":thread,"cursor":cursor,"limit":limit,"itemsView":"full"}),
                )?;
                for turn in page["data"].as_array_mut().context("Missing turn data")? {
                    if let Some(items) = turn["items"].as_array_mut() {
                        for item in items {
                            compact_item(item);
                        }
                    }
                }
                if serde_json::to_vec(&page)?.len() < super::wire::LIMIT - 128 {
                    break Ok(page);
                }
                ensure!(limit > 1, "This turn is too large to load on mobile");
                limit /= 2;
            }
        }
        Action::Events {
            thread,
            epoch,
            after,
        } => Ok(c.events(&thread, &epoch, after)),
        Action::Send {
            thread,
            text,
            image,
            turn,
        } => {
            use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
            ensure!(text.len() <= 65536, "Message exceeds 65536 bytes");
            let mut input = Vec::new();
            if let Some(data) = image {
                let bytes = B64.decode(&data)?;
                ensure!(bytes.len() <= 2 * 1024 * 1024, "Image exceeds 2 MiB");
                let mime = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                    "image/png"
                } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
                    "image/jpeg"
                } else {
                    bail!("Expected PNG or JPEG");
                };
                input.push(json!({"type":"image","url":format!("data:{mime};base64,{data}")}));
            }
            if !text.trim().is_empty() {
                input.push(json!({"type":"text","text":text}));
            }
            ensure!(!input.is_empty(), "Enter a message or attach an image");
            let mut params = json!({"threadId":thread,"input":input});
            if let Some(turn) = turn {
                params["expectedTurnId"] = json!(turn);
                c.call("turn/steer", params)
            } else {
                c.call("turn/start", params)
            }
        }
        Action::Stop { thread, turn } => {
            c.call("turn/interrupt", json!({"threadId":thread,"turnId":turn}))
        }
        Action::Decide {
            thread,
            ticket,
            accept,
        } => {
            let mut s = c.state.lock().unwrap();
            let request = s
                .pending
                .get(&ticket)
                .context("Approval no longer pending")?;
            ensure!(
                request["params"]["threadId"] == thread,
                "Wrong conversation"
            );
            let id = request["rpc"].clone();
            write(
                &c.input,
                json!({"id":id,"result":{"decision":if accept{"accept"}else{"decline"}}}),
            )?;
            s.pending.remove(&ticket);
            Ok(json!({}))
        }
    }
}
