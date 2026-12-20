mod persist;
mod topic;

pub(super) use topic::{Topic, Topics};

use anyhow::{Result, ensure};
use gpui::{App, AppContext as _, Context, Entity, EventEmitter, Global, Subscription, Task};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

const MAX_PROPS: usize = 16 * 1024;
const MAX_BUCKETS: usize = 128;
const MAX_ENTRIES: usize = 128;
const MAX_KEY: usize = 256;
const MAX_VALUE: usize = 8 * 1024;
const MAX_BUCKET_BYTES: usize = 24 * 1024;
const MAX_OPERATIONS: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct LocalKey(String);

impl LocalKey {
    // A handler without a view uses Value::Null, the same partition as a
    // null-props view. The link dispatcher itself is owned by task 016.
    pub(super) fn new(mod_id: &str, props: &Value) -> Result<Self> {
        let mut canonical = props.clone();
        canonicalize(&mut canonical);
        let canonical = serde_json::to_string(&canonical)?;
        ensure!(canonical.len() <= MAX_PROPS, "Mod props are too large");
        Ok(Self(format!("{mod_id}:{canonical}")))
    }
}

fn canonicalize(value: &mut Value) {
    match value {
        Value::Object(object) => {
            object.sort_keys();
            object.values_mut().for_each(canonicalize);
        }
        Value::Array(array) => array.iter_mut().for_each(canonicalize),
        Value::Number(number) => {
            // Props enter QuickJS as ECMAScript numbers, regardless of the
            // original JSON spelling (including integral doubles and -0).
            if let Some(n) = number.as_f64() {
                *number = if n.fract() == 0.0 && n.abs() <= (1_u64 << 53) as f64 {
                    (n as i64).into()
                } else if let Some(normalized) = serde_json::Number::from_f64(n) {
                    normalized
                } else {
                    return;
                };
            }
        }
        _ => {}
    }
}

type Local = BTreeMap<String, String>;
type Shared = BTreeMap<String, Value>;

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Data {
    local: BTreeMap<String, Arc<Local>>,
    shared: Arc<Shared>,
}

impl Data {
    fn validate(&self) -> Result<()> {
        ensure!(
            self.local.len() <= MAX_BUCKETS,
            "Too many mod storage partitions"
        );
        for (partition, entries) in &self.local {
            let (id, props) = partition
                .split_once(':')
                .ok_or_else(|| anyhow::anyhow!("Invalid mod storage partition"))?;
            ensure!(
                super::catalog::valid_id(id) && props.len() <= MAX_PROPS,
                "Invalid mod storage partition"
            );
            ensure!(
                LocalKey::new(id, &serde_json::from_str(props)?)?.0 == *partition,
                "Noncanonical mod storage partition"
            );
            for (key, value) in entries.iter() {
                ensure!(
                    key.len() <= MAX_KEY && value.len() <= MAX_VALUE,
                    "Mod storage entry is too large"
                );
            }
            validate_bucket(entries.as_ref())?;
        }
        for (key, value) in self.shared.iter() {
            validate_shared(key, value)?;
        }
        validate_bucket(self.shared.as_ref())
    }

    fn snapshot(&self, key: &LocalKey, shared: bool, snapshot: &mut Value) {
        snapshot["localStorage"] = self
            .local
            .get(&key.0)
            .map_or_else(|| json!({}), |local| json!(local));
        if shared {
            snapshot["shared"] = json!(self.shared);
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Write {
    LocalSet { key: String, value: String },
    LocalRemove { key: String },
    LocalClear,
    SharedSet { key: String, value: Value },
    SharedRemove { key: String },
}

#[derive(Default)]
pub(super) struct Invalidation {
    local: BTreeSet<LocalKey>,
    shared: bool,
}

impl Invalidation {
    pub(super) fn affects(&self, key: &LocalKey, topics: &Topics, shared: bool) -> bool {
        (shared && self.shared && topics.contains(Topic::Shared))
            || (topics.contains(Topic::LocalStorage) && self.local.contains(key))
    }
}

#[derive(Default)]
pub(super) struct Transaction {
    data: Data,
    invalidation: Invalidation,
    read_only: bool,
}

impl Transaction {
    pub(super) fn snapshot(&self, key: &LocalKey, shared: bool, snapshot: &mut Value) {
        self.data.snapshot(key, shared, snapshot);
    }

    /// Apply a callback's operations in order without exposing a partial turn.
    /// The editor commits the staged data only after the view/check succeeds.
    pub(super) fn apply(&mut self, key: &LocalKey, shared: bool, writes: Vec<Write>) -> Result<()> {
        if writes.is_empty() {
            return Ok(());
        }
        ensure!(!self.read_only, "Mod state could not be opened safely");
        ensure!(
            writes.len() <= MAX_OPERATIONS,
            "Too many mod state writes in one callback"
        );
        let original = self.data.local.get(&key.0);
        let mut local = original.map_or_else(Local::new, |entries| (**entries).clone());
        let mut shared_entries = self.data.shared.clone();
        for write in writes {
            match write {
                Write::LocalSet { key, value } => {
                    ensure!(
                        key.len() <= MAX_KEY && value.len() <= MAX_VALUE,
                        "Mod storage entry is too large"
                    );
                    local.insert(key, value);
                }
                Write::LocalRemove { key } => {
                    local.remove(&key);
                }
                Write::LocalClear => local.clear(),
                Write::SharedSet { key, value } => {
                    ensure!(shared, "state.shared is not granted");
                    validate_shared(&key, &value)?;
                    Arc::make_mut(&mut shared_entries).insert(key, value);
                }
                Write::SharedRemove { key } => {
                    ensure!(shared, "state.shared is not granted");
                    Arc::make_mut(&mut shared_entries).remove(&key);
                }
            }
        }
        validate_bucket(&local)?;
        validate_bucket(shared_entries.as_ref())?;
        let local_changed = original.map_or(!local.is_empty(), |old| **old != local);
        if local_changed {
            if local.is_empty() {
                self.data.local.remove(&key.0);
            } else {
                ensure!(
                    original.is_some() || self.data.local.len() < MAX_BUCKETS,
                    "Too many mod storage partitions"
                );
                self.data.local.insert(key.0.clone(), Arc::new(local));
            }
            self.invalidation.local.insert(key.clone());
        }
        if shared_entries != self.data.shared {
            self.data.shared = shared_entries;
            self.invalidation.shared = true;
        }
        Ok(())
    }
}

fn validate_shared(key: &str, value: &Value) -> Result<()> {
    ensure!(
        key.len() <= MAX_KEY && serde_json::to_vec(value)?.len() <= MAX_VALUE,
        "Shared state entry is too large"
    );
    Ok(())
}

fn validate_bucket<O: Serialize>(bucket: &BTreeMap<String, O>) -> Result<()> {
    ensure!(
        bucket.len() <= MAX_ENTRIES && serde_json::to_vec(bucket)?.len() <= MAX_BUCKET_BYTES,
        "Mod state bucket is full"
    );
    Ok(())
}

pub(super) struct Store {
    data: Data,
    read_only: bool,
    writer: Option<persist::Writer>,
    _worker: Option<Task<()>>,
    _quit: Subscription,
}

impl EventEmitter<Invalidation> for Store {}

struct State(Entity<Store>);
impl Global for State {}

impl Store {
    pub(super) fn start(fs: Arc<dyn fs::Fs>, cx: &mut App) -> Task<()> {
        let path = paths::data_dir().join("ui-mod-state.json");
        let production = !fs.is_fake();
        let store = cx.new(|cx: &mut Context<Self>| {
            let (writer, worker) = if production {
                let (writer, worker) = persist::Writer::start(fs.clone(), path.clone(), cx);
                (Some(writer), Some(worker))
            } else {
                (None, None)
            };
            let quit = cx.on_app_quit(|store, _| {
                let flush = store.writer.as_mut().map(persist::Writer::flush);
                async move {
                    if let Some(flush) = flush {
                        let _ = flush.await;
                    }
                }
            });
            Self {
                data: Data::default(),
                read_only: production,
                writer,
                _worker: worker,
                _quit: quit,
            }
        });
        cx.set_global(State(store.clone()));
        cx.spawn(async move |cx| {
            if production {
                let executor = cx.background_executor().clone();
                let result = executor.spawn(persist::load(fs, path)).await;
                let _ = store.update(cx, |store, _| match result {
                    Ok(data) => {
                        store.data = data;
                        store.read_only = false;
                    }
                    Err(error) => log::error!("UI mod state is read-only: {error:#}"),
                });
            }
        })
    }

    pub(super) fn entity(cx: &App) -> Entity<Self> {
        cx.global::<State>().0.clone()
    }

    pub(super) fn transaction(cx: &App) -> Transaction {
        let state = cx.global::<State>().0.read(cx);
        Transaction {
            data: state.data.clone(),
            read_only: state.read_only,
            ..Transaction::default()
        }
    }

    pub(super) fn snapshot(cx: &App, key: &LocalKey, shared: bool, snapshot: &mut Value) {
        cx.global::<State>()
            .0
            .read(cx)
            .data
            .snapshot(key, shared, snapshot);
    }

    pub(super) fn commit(transaction: Transaction, cx: &mut App) {
        let Invalidation { local, shared } = &transaction.invalidation;
        if local.is_empty() && !shared {
            return;
        }
        Self::entity(cx).update(cx, |store, cx| {
            store.data = transaction.data;
            if let Some(writer) = &mut store.writer {
                writer.save(store.data.clone());
            }
            cx.emit(transaction.invalidation);
        });
    }
}

#[cfg(test)]
mod tests;
