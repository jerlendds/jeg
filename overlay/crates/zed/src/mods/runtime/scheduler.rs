//! Mirror the VM's bounded queue without keeping any JS values in host tasks.
use super::super::state::{Topics, Write};
use anyhow::{Result, ensure};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::time::Duration;

pub(super) const MAX_JOBS: usize = 8;
pub(super) const MAX_DELAY_MS: u32 = 60_000;
pub const CLOSE_BUDGET: Duration = Duration::from_millis(100);

#[derive(Deserialize)]
pub struct Job {
    pub effect: Option<String>,
    pub id: u32,
    delay: u32,
}

impl Job {
    pub fn delay(&self) -> Duration {
        Duration::from_millis(u64::from(self.delay))
    }
}

#[derive(Deserialize)]
pub struct Pending {
    pub jobs: Vec<Job>,
    pub dirty: bool,
    pub closed: bool,
    pub topics: Topics,
    pub writes: Vec<Write>,
}

impl Pending {
    pub(super) fn validate(self) -> Result<Self> {
        ensure!(
            self.jobs.len() <= MAX_JOBS
                && self
                    .jobs
                    .iter()
                    .all(|job| (16..=MAX_DELAY_MS).contains(&job.delay)),
            "Invalid mod job queue"
        );
        Ok(self)
    }
}

/// The view owns one cancellable handle per job. IDs are never reused within
/// a runtime, so later turns cannot reset an existing job's deadline.
pub struct Queue<T>(BTreeMap<u32, T>);

impl<T> Queue<T> {
    pub fn new() -> Self {
        Self(BTreeMap::new())
    }

    pub fn reconcile(&mut self, jobs: Vec<Job>, mut spawn: impl FnMut(Job) -> T) {
        self.0.retain(|id, _| jobs.iter().any(|job| job.id == *id));
        for job in jobs {
            self.0.entry(job.id).or_insert_with(|| spawn(job));
        }
    }

    pub fn contains(&self, id: u32) -> bool {
        self.0.contains_key(&id)
    }

    #[cfg(test)]
    pub fn take(&mut self, id: u32) -> Option<T> {
        self.0.remove(&id)
    }

    pub fn cancel(&mut self) {
        self.0.clear();
    }
}
