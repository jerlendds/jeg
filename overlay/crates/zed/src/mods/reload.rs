use super::{
    ModView,
    catalog::{self, Catalog, Definition, Surface},
    config, errors, recovery,
    runtime::Mode,
    state::{LocalKey, Store, Transaction},
    watch,
};
use futures::{StreamExt as _, channel::mpsc};
use gpui::{App, AppContext as _, Context, Entity, Task, WeakEntity};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::Arc,
};

pub(super) struct Registry {
    pub(super) mods: BTreeMap<String, Arc<Definition>>,
    pub(super) generation: u64,
    pub(super) views: Vec<WeakEntity<ModView>>,
    catalog_errors: BTreeSet<PathBuf>,
    config_files: BTreeSet<PathBuf>,
    reload: mpsc::UnboundedSender<watch::Changes>,
    _load_task: Task<()>,
    _watch_task: Option<Task<()>>,
}

type Staged = BTreeMap<
    String,
    (
        Vec<gpui::EntityId>,
        anyhow::Result<Vec<super::worker::Prepared>>,
    ),
>;

impl Registry {
    // Snapshot inputs on the foreground, then await each isolated copy without
    // borrowing the registry. Commit all copies of a mod together in apply().
    async fn stage(
        this: &WeakEntity<Self>,
        catalog: &Catalog,
        changes: &watch::Changes,
        cx: &mut gpui::AsyncApp,
    ) -> anyhow::Result<Staged> {
        let mut staged = Staged::new();
        for (id, candidate) in &catalog.mods {
            if candidate.source.is_none() {
                continue;
            }
            let inputs = this.read_with(cx, |registry, cx| {
                if !changes.all
                    && !changes.mods.contains(id)
                    && registry.mods.get(id) == Some(candidate)
                {
                    return None;
                }
                let transaction = Store::transaction(cx);
                let mut copies = Vec::new();
                for entity in registry.views.iter().filter_map(WeakEntity::upgrade) {
                    let view = entity.read(cx);
                    if view.definition.id == *id {
                        let mut initial = ModView::initial(
                            candidate,
                            &view.local_key,
                            Some(&view.project),
                            &transaction,
                            cx,
                        );
                        if let Some(file) = &view.file
                            && super::file_handlers::matches(candidate, &file.path)
                        {
                            initial["openedFile"] = file.snapshot.clone();
                        }
                        copies.push((
                            entity.entity_id(),
                            if view.file.is_some() && initial.get("openedFile").is_none() {
                                Value::Null
                            } else {
                                view.props.clone()
                            },
                            view.local_key.clone(),
                            initial,
                        ));
                    }
                }
                let check = copies
                    .is_empty()
                    .then(|| super::snapshot(candidate, None, false, cx));
                Some((transaction, copies, check))
            })?;
            let Some((mut transaction, copies, check)) = inputs else {
                continue;
            };
            let ids = copies.iter().map(|copy| copy.0).collect();
            let result = async {
                let shared = candidate.allows(super::Permission::SharedState);
                if let Some(initial) = check {
                    let mut error = None;
                    for props in [Value::Null, json!({"inSplit":true})] {
                        let key = LocalKey::new(id, &props)?;
                        let mut empty = Transaction::default();
                        let mut input = initial.clone();
                        empty.snapshot(&key, shared, &mut input);
                        let result = ModView::prepare(candidate, props, input, Mode::Check)
                            .await
                            .and_then(|(_, _, pending)| empty.apply(&key, shared, pending.writes));
                        match result {
                            Ok(()) => return Ok(Vec::new()),
                            Err(e) => {
                                error.get_or_insert(e);
                            }
                        }
                    }
                    return Err(error.unwrap());
                }
                let mut prepared = Vec::new();
                for (_, props, key, mut input) in copies {
                    transaction.snapshot(&key, shared, &mut input);
                    let copy = ModView::prepare(candidate, props, input, Mode::Live).await?;
                    transaction.apply(&key, shared, copy.2.writes.clone())?;
                    prepared.push(copy);
                }
                Ok(prepared)
            }
            .await;
            staged.insert(id.clone(), (ids, result));
        }
        Ok(staged)
    }

    /// Forget closed views and check the limit for another. Headers come and
    /// go with panes, so they don't use up the places of opened views.
    pub(super) fn has_room(&mut self, surface: Surface, cx: &App) -> bool {
        self.views.retain(|view| view.upgrade().is_some());
        let is_header = surface == Surface::Header;
        let limit = if is_header {
            super::MAX_HEADERS
        } else {
            super::MAX_VIEWS
        };
        let open = self.views.iter().filter_map(WeakEntity::upgrade);
        open.filter(|view| (view.read(cx).surface == Surface::Header) == is_header)
            .count()
            < limit
    }

    pub(super) fn reload(&self) {
        self.reload
            .unbounded_send(watch::Changes {
                all: true,
                ..Default::default()
            })
            .ok();
    }

    fn apply(
        &mut self,
        mut catalog: Catalog,
        changes: watch::Changes,
        mut staged: Staged,
        cx: &mut Context<Self>,
    ) {
        self.views.retain(|view| view.upgrade().is_some());
        let config = paths::config_dir();
        let ids: BTreeSet<_> = self
            .mods
            .keys()
            .chain(catalog.mods.keys())
            .cloned()
            .collect();
        let mut touched =
            BTreeSet::from([PathBuf::from(catalog::GRANTS_FILE), PathBuf::from("mods")]);

        for id in ids {
            let manifest_path = catalog::mod_file(&id, "mod.json");
            let source_path = catalog::mod_file(&id, "main.js");
            let previous = self.mods.get(&id);
            let candidate = catalog.mods.remove(&id);
            if previous
                .is_some_and(|old| catalog.retain_previous(config, old, candidate.as_deref()))
            {
                continue;
            }
            let forced = changes.all || changes.mods.contains(&id);
            if !forced && previous == candidate.as_ref() {
                continue;
            }
            if id != catalog::BUILTIN_ID && id != super::chrome::ID {
                touched.extend([manifest_path, source_path.clone()]);
            }
            let views: Vec<_> = self
                .views
                .iter()
                .filter_map(WeakEntity::upgrade)
                .filter(|view| view.read(cx).definition.id == id)
                .collect();

            let Some(candidate) = candidate.filter(|candidate| {
                candidate.source.is_none() || candidate.still_authorized(config)
            }) else {
                self.mods.remove(&id);
                for view in views {
                    view.update(cx, ModView::unload);
                }
                continue;
            };

            if candidate.source.is_none() {
                self.mods.insert(id, candidate);
                for view in views {
                    view.update(cx, ModView::unload);
                }
                continue;
            }

            let Some((ids, prepared)) = staged.remove(&id) else {
                continue;
            };
            if !views.iter().map(|view| view.entity_id()).eq(ids) {
                // A view opened or closed while the replacement was staging.
                let _ = self.reload.unbounded_send(watch::Changes {
                    mods: BTreeSet::from([id]),
                    ..Default::default()
                });
                continue;
            }
            // Replay writes on current state so other mods' intervening writes survive.
            let mut transaction = Store::transaction(cx);
            let prepared = prepared.and_then(|mut copies| {
                for (view, (_, _, pending)) in views.iter().zip(&mut copies) {
                    transaction.apply(
                        &view.read(cx).local_key,
                        candidate.allows(super::Permission::SharedState),
                        std::mem::take(&mut pending.writes),
                    )?;
                }
                Ok(copies)
            });
            match prepared {
                Ok(prepared) => {
                    Store::commit(transaction, cx);
                    for (view, (script, tree, pending)) in views.into_iter().zip(prepared) {
                        view.update(cx, |view, cx| {
                            if view.file.as_ref().is_some_and(|file| {
                                !super::file_handlers::matches(&candidate, &file.path)
                            }) {
                                view.unload(cx);
                            } else {
                                view.install(candidate.clone(), script, tree, pending, cx)
                            }
                        });
                    }
                    self.mods.insert(id, candidate);
                }
                Err(error) => {
                    catalog.errors.insert(source_path, format!("{error:#}"));
                    if !previous.is_some_and(|definition| definition.still_authorized(config)) {
                        self.mods.remove(&id);
                        for view in views {
                            view.update(cx, ModView::unload);
                        }
                    }
                }
            }
        }
        self.generation += 1;

        touched.extend(self.catalog_errors.iter().cloned());
        touched.extend(catalog.errors.keys().cloned());
        self.catalog_errors = catalog.errors.keys().cloned().collect();
        for path in touched {
            errors::set(&path, catalog.errors.remove(&path), cx);
        }
        cx.notify();
    }
}

pub(super) fn start(fs: Arc<dyn fs::Fs>, state_ready: Task<()>, cx: &mut App) -> Entity<Registry> {
    let production = !fs.is_fake();
    if production {
        super::enable_config_status(cx);
        recovery::install(cx);
        cx.background_spawn(async {
            if let Err(error) = config::generate(paths::config_dir()) {
                log::warn!("Couldn't generate the local Jeg reference: {error:#}");
            }
        })
        .detach();
    }

    cx.new(|cx: &mut Context<Registry>| {
        let (reload, mut events) = mpsc::unbounded::<watch::Changes>();
        let watcher_tx = reload.clone();
        let config_root = paths::config_dir().clone();
        let watch_task = production.then(|| {
            cx.background_spawn(watch::watch(fs, config_root, move |changes| {
                watcher_tx.unbounded_send(changes).is_ok()
            }))
        });
        if !production {
            reload
                .unbounded_send(watch::Changes {
                    all: true,
                    ..Default::default()
                })
                .ok();
        }
        let load_task = cx.spawn(async move |this, cx| {
            state_ready.await;
            while let Some(mut changes) = events.next().await {
                while let Ok(next) = events.try_recv() {
                    changes.merge(next);
                }
                let config_root = paths::config_dir();
                let Ok(known) = this.read_with(cx, |registry, _| registry.config_files.clone())
                else {
                    break;
                };
                let read = cx
                    .background_spawn(async move {
                        let mut files = changes.configs.clone();
                        if changes.all || changes.scan_layouts {
                            files.extend(known);
                            files.extend(config::files(config_root));
                        }
                        let configs: Vec<_> = files
                            .into_iter()
                            .map(|path| {
                                let value = config::read(config_root, &path);
                                (path, value)
                            })
                            .collect();
                        let catalog =
                            (changes.all || changes.scan_mods || !changes.mods.is_empty())
                                .then(|| Catalog::read(config_root));
                        (changes, configs, catalog)
                    })
                    .await;
                let (changes, configs, catalog) = read;
                let staged = if let Some(catalog) = &catalog {
                    let Ok(staged) = Registry::stage(&this, catalog, &changes, cx).await else {
                        break;
                    };
                    staged
                } else {
                    Staged::new()
                };
                if this
                    .update(cx, |registry, cx| {
                        if let Some(catalog) = catalog {
                            registry.apply(catalog, changes, staged, cx);
                        }
                        for (path, value) in configs {
                            if config::apply(&path, value, cx) {
                                registry.config_files.insert(path);
                            } else {
                                registry.config_files.remove(&path);
                            }
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        Registry {
            mods: BTreeMap::new(),
            generation: 0,
            views: Vec::new(),
            catalog_errors: BTreeSet::new(),
            config_files: BTreeSet::new(),
            reload,
            _load_task: load_task,
            _watch_task: watch_task,
        }
    })
}
