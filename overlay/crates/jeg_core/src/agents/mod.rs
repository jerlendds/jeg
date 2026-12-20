mod osc;
pub use osc::Scanner;
use serde::{Deserialize, Serialize};
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Status {
    #[default]
    Idle,
    Working,
    Done,
    Blocked,
}

impl Status {
    pub fn native(waiting_for_confirmation: bool, generating: bool) -> Self {
        if waiting_for_confirmation {
            Self::Blocked
        } else if generating {
            Self::Working
        } else {
            Self::Idle
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Working => "working",
            Self::Done => "done",
            Self::Blocked => "blocked",
        }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub program: String,
    pub status: Status,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    pub report: Option<Report>,
    pub since_ms: u64,
    pub focused: bool,
    pub pinned: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attention {
    pub previous: Status,
    pub current: Status,
}

impl State {
    pub fn status(&self) -> Status {
        self.report.as_ref().map(|r| r.status).unwrap_or_default()
    }

    pub fn update(&mut self, mut report: Report, now_ms: u64) -> Option<Attention> {
        let previous = self.status();
        if self.focused && report.status == Status::Done {
            report.status = Status::Idle;
        }
        if self.report.as_ref() != Some(&report) {
            self.since_ms = now_ms;
            self.report = Some(report);
        }
        self.transition(previous)
    }

    pub fn focus(&mut self, focused: bool) -> Option<Attention> {
        self.focused = focused;
        let previous = self.status();
        if focused
            && let Some(report) = &mut self.report
            && report.status == Status::Done
        {
            report.status = Status::Idle;
        }
        self.transition(previous)
    }

    fn transition(&self, previous: Status) -> Option<Attention> {
        let current = self.status();
        (previous != current).then_some(Attention { previous, current })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub report: Report,
    pub since_ms: u64,
    pub revision: u64,
}
