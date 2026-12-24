//! Local terminal protocol. No command line, environment or output enters the journal.
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    time::{Duration, Instant},
};

pub mod agents;
#[cfg(target_os = "linux")]
pub mod linux;

pub const VERSION: u8 = 1;
pub const HISTORY: usize = 256 * 1024;
pub type Labels = BTreeMap<String, String>;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Run {
    pub argv: Vec<String>,
    pub cwd: PathBuf,
    pub env: Labels,
    pub labels: Labels,
    pub parent: Option<String>,
    pub outlive_parent: bool,
    pub keep: bool,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Status {
    Running,
    Recovered,
    Exited(i32),
    Killed,
    Lost,
}
impl Status {
    pub fn live(self) -> bool {
        matches!(self, Self::Running | Self::Recovered)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Info {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<agents::Snapshot>,
    pub address: String,
    pub cwd: PathBuf,
    pub pid: Option<u32>,
    pub process: String,
    pub status: Status,
    pub labels: Labels,
    pub parent: Option<String>,
    pub outlive_parent: bool,
    pub keep: bool,
}
#[derive(Debug, Serialize, Deserialize)]
pub enum Request {
    Ready,
    List,
    Run(Run),
    Attach(String),
    Read(String, u64),
    Viewed(String, u64),
    Send(String, Vec<u8>),
    Label(String, Labels),
    Keep(String),
    Park(String),
    Kill(String),
    Restart(String),
    Resize(String, u16, u16),
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Frame {
    pub info: Info,
    pub bytes: Vec<u8>,
    pub next: u64,
    pub truncated: bool,
}
#[derive(Debug, Serialize, Deserialize)]
pub enum Reply {
    Ready(u32),
    List(Vec<Info>),
    Frame(Frame),
}
impl Reply {
    pub fn frame(self) -> Result<Frame> {
        match self {
            Self::Frame(f) => Ok(f),
            _ => bail!("expected terminal"),
        }
    }
}
pub trait Backend {
    fn call(&mut self, request: Request) -> Result<Reply>;
    fn wait(&mut self, id: &str, timeout: Duration) -> Result<Status> {
        let start = Instant::now();
        loop {
            let status = self
                .call(Request::Read(id.into(), u64::MAX))?
                .frame()?
                .info
                .status;
            if !status.live() {
                return Ok(status);
            }
            ensure!(start.elapsed() < timeout, "wait timed out");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

#[derive(Default)]
struct History {
    scanner: agents::Scanner,
    agent: agents::State,
    revision: u64,
    data: VecDeque<u8>,
    end: u64,
}
impl History {
    fn push(&mut self, b: &[u8]) {
        self.end += b.len() as u64;
        self.scanner.feed(b, |report| {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;
            self.agent.update(report, now);
            self.revision = self.end;
        });
        self.data.extend(b);
        self.data.drain(..self.data.len().saturating_sub(HISTORY));
    }
    fn snapshot(&self) -> Option<agents::Snapshot> {
        Some(agents::Snapshot {
            report: self.agent.report.clone()?,
            since_ms: self.agent.since_ms,
            revision: self.revision,
        })
    }

    fn frame(&self, mut info: Info, cursor: u64) -> Frame {
        info.agent = self.snapshot();
        let first = self.end - self.data.len() as u64;
        let offset = cursor.clamp(first, self.end);
        let bytes: Vec<_> = self
            .data
            .iter()
            .skip((offset - first) as usize)
            .take(16384)
            .copied()
            .collect();
        Frame {
            info,
            next: offset + bytes.len() as u64,
            bytes,
            truncated: cursor < first,
        }
    }
}

#[derive(Default)]
pub struct Memory {
    entries: BTreeMap<String, Info>,
    history: BTreeMap<String, History>,
}
impl Memory {
    pub fn output(&mut self, id: &str, b: &[u8]) {
        self.history.entry(id.into()).or_default().push(b)
    }
    pub fn finish(&mut self, id: &str, status: Status) {
        let mut pending = vec![(id.to_owned(), status)];
        while let Some((id, status)) = pending.pop() {
            let Some(entry) = self.entries.get_mut(&id) else {
                continue;
            };
            if !entry.status.live() {
                continue;
            }
            entry.status = status;
            entry.keep = false;
            entry.pid = None;
            for child in self.entries.values() {
                if child.status.live()
                    && !child.outlive_parent
                    && child.parent.as_ref() == Some(&id)
                {
                    pending.push((child.address.clone(), Status::Killed));
                }
            }
        }
    }
    fn lost(&mut self) {
        self.history.clear();
        let lost: Vec<_> = self
            .entries
            .values()
            .filter(|e| e.status.live() && !e.keep)
            .map(|e| e.address.clone())
            .collect();
        for id in lost {
            self.finish(&id, Status::Lost)
        }
        for e in self.entries.values_mut().filter(|e| e.status.live()) {
            e.status = Status::Recovered;
            e.pid = None;
            e.process.clear();
        }
    }
}
impl Backend for Memory {
    fn call(&mut self, req: Request) -> Result<Reply> {
        use Request::*;
        let mut cursor = u64::MAX;
        let id = match req {
            Ready => return Ok(Reply::Ready(std::process::id())),
            List => {
                return Ok(Reply::List(
                    self.entries
                        .values()
                        .cloned()
                        .map(|mut info| {
                            info.agent =
                                self.history.get(&info.address).and_then(History::snapshot);
                            info
                        })
                        .collect(),
                ));
            }
            Run(run) => {
                if let Some(p) = &run.parent {
                    ensure!(
                        self.entries.get(p).is_some_and(|e| e.status.live()),
                        "parent unavailable"
                    )
                }
                let id = format!("t{}", self.entries.len() + 1);
                self.entries.insert(
                    id.clone(),
                    Info {
                        agent: None,
                        address: id.clone(),
                        cwd: run.cwd,
                        pid: None,
                        process: run.argv.first().cloned().unwrap_or_default(),
                        status: Status::Running,
                        labels: run.labels,
                        parent: run.parent,
                        outlive_parent: run.outlive_parent,
                        keep: run.keep,
                    },
                );
                id
            }
            Attach(id) => {
                cursor = 0;
                id
            }
            Viewed(id, revision) => {
                // A delayed acknowledgement must never clear a later completion.
                if let Some(history) = self.history.get_mut(&id)
                    && history.revision == revision
                {
                    history.agent.focus(true);
                    history.agent.focus(false);
                }
                id
            }
            Read(id, pos) => {
                cursor = pos;
                id
            }
            Kill(id) => {
                self.finish(&id, Status::Killed);
                id
            }
            Restart(id) => {
                let mut fresh = self
                    .entries
                    .get(&id)
                    .filter(|info| info.status.live())
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("terminal closed"))?;
                // Preserve the session address and labels. Children that depend
                // on the outgoing shell end just as they would on shell exit.
                self.finish(&id, Status::Killed);
                fresh.status = Status::Running;
                fresh.pid = None;
                fresh.process.clear();
                fresh.agent = None;
                self.entries.insert(id.clone(), fresh);
                let history = self.history.entry(id.clone()).or_default();
                *history = History {
                    end: history.end,
                    ..History::default()
                };
                // Keep stream offsets monotonic for already attached clients.
                history.push(b"\x1bc");
                id
            }
            Keep(ref id)
            | Park(ref id)
            | Label(ref id, _)
            | Resize(ref id, ..)
            | Send(ref id, _) => {
                let id = id.clone();
                let e = self
                    .entries
                    .get_mut(&id)
                    .ok_or_else(|| anyhow::anyhow!("unknown terminal"))?;
                ensure!(e.status.live(), "terminal closed");
                match req {
                    Keep(_) => e.keep = true,
                    Park(_) => e.keep = false,
                    Label(_, labels) => e.labels.extend(labels),
                    Send(_, b) => self.output(&id, &b),
                    _ => {}
                }
                id
            }
        };
        let info = self
            .entries
            .get(&id)
            .ok_or_else(|| anyhow::anyhow!("unknown terminal"))?
            .clone();
        Ok(Reply::Frame(
            self.history.entry(id).or_default().frame(info, cursor),
        ))
    }
}

#[cfg(test)]
mod tests;
