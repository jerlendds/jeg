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

impl Registry {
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

    fn apply(&mut self, mut catalog: Catalog, changes: watch::Changes, cx: &mut Context<Self>) {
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
            let may_retain =
                previous.is_some_and(|previous| {
                    previous.source.is_some()
                        && catalog.may_retain(config, previous)
                        && (candidate.is_none() && catalog.errors.contains_key(&manifest_path)
                            || catalog.errors.contains_key(&source_path))
                        && candidate.as_ref().is_none_or(|candidate| {
                            previous.manifest.permissions.iter().all(|permission| {
                                candidate.manifest.permissions.contains(permission)
                            })
                        })
                });
            let forced = changes.all || changes.mods.contains(&id);
            if !forced && previous == candidate.as_ref() && !may_retain {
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
                if !may_retain {
                    self.mods.remove(&id);
                    for view in views {
                        view.update(cx, ModView::unload);
                    }
                }
                continue;
            };

            if may_retain {
                continue;
            }
            if candidate.source.is_none() {
                self.mods.insert(id, candidate);
                for view in views {
                    view.update(cx, ModView::unload);
                }
                continue;
            }

            // Build and render all copies before replacing any, with each
            // copy's own props and workspace snapshot.
            let mut transaction = Store::transaction(cx);
            let prepared = if views.is_empty() {
                let check = |props: Value| {
                    ModView::prepare(
                        &candidate,
                        &props,
                        &LocalKey::new(&candidate.id, &props)?,
                        None,
                        Mode::Check,
                        &mut Transaction::default(),
                        cx,
                    )
                };
                check(Value::Null)
                    .or_else(|error| check(json!({ "inSplit": true })).map_err(|_| error))
                    .map(|_| Vec::new())
            } else {
                views
                    .iter()
                    .map(|view| {
                        let view = view.read(cx);
                        ModView::prepare(
                            &candidate,
                            &view.props,
                            &view.local_key,
                            Some(&view.project),
                            Mode::Live,
                            &mut transaction,
                            cx,
                        )
                    })
                    .collect()
            };
            match prepared {
                Ok(prepared) => {
                    Store::commit(transaction, cx);
                    for (view, (script, tree, pending)) in views.into_iter().zip(prepared) {
                        view.update(cx, |view, cx| {
                            view.install(candidate.clone(), script, tree, pending, cx)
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
                if this
                    .update(cx, |registry, cx| {
                        if let Some(catalog) = catalog {
                            registry.apply(catalog, changes, cx);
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
