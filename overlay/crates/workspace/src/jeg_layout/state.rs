use super::{
    Layout, Node, Size,
    files::{Files, STOCK, STOCK_SOURCE},
    schema::{Kind, Origin, valid_id},
};
use anyhow::{Context as _, Result, ensure};
use gpui::{App, BorrowAppContext as _, Context, Global, Task};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Saved {
    pub active: Option<String>,
    pub clicks: BTreeMap<String, Clicks>,
}

pub(super) type Clicks = BTreeMap<String, Click>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Click {
    size: Option<Override<Size>>,
    hidden: Option<Override<bool>>,
    selected: Option<Override<Option<String>>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Override<T> {
    authored: T,
    chosen: T,
}

impl Click {
    fn empty(&self) -> bool {
        self.size.is_none() && self.hidden.is_none() && self.selected.is_none()
    }
}

pub(super) struct Layouts {
    pub entries: BTreeMap<String, Arc<Layout>>,
    pub saved: Saved,
    files: Option<Files>,
    save: Option<Task<()>>,
}

impl Global for Layouts {}

#[derive(Clone)]
pub(super) struct Composition {
    pub name: String,
    pub layout: Arc<Layout>,
    clicks: Clicks,
}

impl Composition {
    pub fn size(&self, node: &Node) -> Size {
        self.clicks
            .get(&node.id)
            .and_then(|click| click.size.as_ref())
            .filter(|size| size.authored == node.size && size.chosen.validate().is_ok())
            .map_or(node.size, |size| size.chosen)
    }

    pub fn hidden(&self, node: &Node) -> bool {
        self.clicks
            .get(&node.id)
            .and_then(|click| click.hidden.as_ref())
            .filter(|hidden| hidden.authored == node.hidden)
            .map_or(node.hidden, |hidden| hidden.chosen)
    }

    pub fn selected<'a>(&'a self, node: &'a Node) -> Option<&'a str> {
        self.clicks
            .get(&node.id)
            .and_then(|click| click.selected.as_ref())
            .filter(|selected| selected.authored == node.active)
            .map_or(node.active.as_deref(), |selected| {
                selected.chosen.as_deref()
            })
    }
}

impl Layouts {
    pub fn init(root: Option<PathBuf>, cx: &mut App) {
        let mut files = root.map(Files::new);
        let mut saved = Saved::default();
        if let Some(disk) = &files {
            match disk.load_state() {
                Ok(state) => {
                    saved = state;
                    if let Err(error) = disk.stock(&mut saved) {
                        log::warn!("Could not provision the shipped workspace layout: {error:#}");
                    }
                }
                Err(error) => {
                    log::warn!("Could not open workspace layout state: {error:#}");
                    files = None;
                }
            }
        }
        cx.set_global(Self {
            entries: BTreeMap::new(),
            saved,
            files,
            save: None,
        });
        cx.on_app_quit(|cx| {
            if let Some(layouts) = cx.try_global::<Self>()
                && let Err(error) = layouts.persist(&layouts.saved)
            {
                log::warn!("Could not save workspace layout state: {error:#}");
            }
            async {}
        })
        .detach();
    }

    pub fn active(cx: &App) -> Option<Composition> {
        let layouts = cx.try_global::<Self>()?;
        let name = layouts.saved.active.as_ref()?;
        let layout = layouts.entries.get(name)?.clone();
        let clicks = layouts.saved.clicks.get(name).cloned().unwrap_or_default();
        Some(Composition {
            name: name.clone(),
            layout,
            clicks,
        })
    }

    fn persist(&self, state: &Saved) -> Result<()> {
        if let Some(files) = &self.files {
            files.save_state(state)?;
        }
        Ok(())
    }

    fn update(&mut self, update: impl FnOnce(&mut Saved), durable: bool) -> Result<()> {
        let mut next = self.saved.clone();
        update(&mut next);
        if durable {
            self.persist(&next)?;
        }
        self.saved = next;
        Ok(())
    }

    pub fn ingest(&mut self, name: &str, layout: Option<Layout>) -> Result<()> {
        ensure!(
            valid_id(name) && name != "native",
            "invalid or reserved layout name"
        );
        if let Some(layout) = layout {
            layout.validate()?;
            self.update(
                |saved| {
                    let Some(clicks) = saved.clicks.get_mut(name) else {
                        return;
                    };
                    clicks.retain(|id, click| {
                        let Some(node) = layout.root.find(id) else {
                            return false;
                        };
                        click.size.take_if(|size| {
                            size.authored != node.size || size.chosen.validate().is_err()
                        });
                        click
                            .hidden
                            .take_if(|hidden| hidden.authored != node.hidden);
                        click.selected.take_if(|selected| {
                            selected.authored != node.active
                                || selected.chosen.as_ref().is_some_and(|child| {
                                    !node.children.iter().any(|node| &node.id == child)
                                })
                        });
                        !click.empty()
                    });
                },
                self.saved.clicks.contains_key(name),
            )?;
            self.entries.insert(name.to_owned(), Arc::new(layout));
        } else {
            let active = self.saved.active.as_deref() == Some(name);
            self.entries.remove(name);
            if active {
                // Switch to native even if the state file is not writable.
                self.saved.active = None;
                self.persist(&self.saved)?;
            }
        }
        Ok(())
    }

    pub fn switch(&mut self, name: Option<&str>) -> Result<()> {
        let next = match name {
            Some("native") => None,
            Some(name) => {
                ensure!(
                    self.entries.contains_key(name),
                    "layout {name} is unavailable"
                );
                Some(name.to_owned())
            }
            None => self.saved.active.as_ref().map_or_else(
                || self.entries.keys().next().cloned(),
                |active| self.entries.keys().find(|name| *name > active).cloned(),
            ),
        };
        self.update(|saved| saved.active = next, true)
    }

    pub fn hidden(&mut self, id: &str, hidden: Option<bool>) -> Result<()> {
        let (name, node) = self.node(id)?;
        let authored = node.hidden;
        let current = self
            .saved
            .clicks
            .get(&name)
            .and_then(|clicks| clicks.get(id))
            .and_then(|click| click.hidden.as_ref())
            .map_or(authored, |entry| entry.chosen);
        let chosen = hidden.unwrap_or(!current);
        self.edit(&name, id, true, |click| {
            click.hidden = change(authored, chosen)
        })
    }

    pub fn select(&mut self, stack: &str, child: &str) -> Result<()> {
        let (name, node) = self.node(stack)?;
        ensure!(
            node.kind == Kind::Stack && node.children.iter().any(|node| node.id == child),
            "unknown stack child"
        );
        let authored = node.active.clone();
        self.edit(&name, stack, true, |click| {
            click.selected = change(authored, Some(child.to_owned()))
        })
    }

    pub fn resize(&mut self, sizes: &[(&str, Size)], durable: bool) -> Result<()> {
        let name = self
            .saved
            .active
            .clone()
            .context("no file-defined layout is active")?;
        let layout = self
            .entries
            .get(&name)
            .context("active layout is unavailable")?;
        let mut updates = Vec::with_capacity(sizes.len());
        for (id, size) in sizes {
            let node = layout
                .root
                .find(id)
                .with_context(|| format!("unknown layout node {id}"))?;
            let mut chosen = size.validate()?;
            if let Some(px) = chosen.px {
                chosen = Size::fixed(node.clamp(px));
            }
            updates.push((*id, change(node.size, chosen)));
        }
        self.update(
            |saved| {
                let clicks = saved.clicks.entry(name).or_default();
                for (id, size) in updates {
                    let click = clicks.entry(id.to_owned()).or_default();
                    click.size = size;
                    if click.empty() {
                        clicks.remove(id);
                    }
                }
            },
            durable,
        )
    }

    fn node(&self, id: &str) -> Result<(String, &Node)> {
        let name = self
            .saved
            .active
            .clone()
            .context("no file-defined layout is active")?;
        let node = self
            .entries
            .get(&name)
            .and_then(|layout| layout.root.find(id))
            .with_context(|| format!("unknown layout node {id}"))?;
        Ok((name, node))
    }

    fn edit(
        &mut self,
        name: &str,
        id: &str,
        durable: bool,
        edit: impl FnOnce(&mut Click),
    ) -> Result<()> {
        self.update(
            |saved| {
                let clicks = saved.clicks.entry(name.to_owned()).or_default();
                let click = clicks.entry(id.to_owned()).or_default();
                edit(click);
                if click.empty() {
                    clicks.remove(id);
                }
            },
            durable,
        )
    }

    pub fn set(&mut self, name: Option<&str>, layout: Layout) -> Result<()> {
        let name = name
            .map(str::to_owned)
            .or_else(|| self.saved.active.clone())
            .context("choose a layout name")?;
        ensure!(
            valid_id(&name) && name != STOCK && name != "native",
            "choose a personal layout name"
        );
        layout.validate()?;
        if let Some(files) = &self.files {
            // Never replace an unparsed personal file without an explicit reset.
            files.write_layout(&name, &layout, self.entries.contains_key(&name))?;
        }
        self.ingest(&name, Some(layout))?;
        self.switch(Some(&name))
    }

    pub fn duplicate(&mut self, from: Option<&str>, to: Option<&str>) -> Result<()> {
        let from = from
            .map(str::to_owned)
            .or_else(|| self.saved.active.clone())
            .unwrap_or_else(|| STOCK.to_owned());
        let mut layout = (**self
            .entries
            .get(&from)
            .context("source layout is unavailable")?)
        .clone();
        let to = match (to, &self.files) {
            (Some(name), _) => name.to_owned(),
            (None, Some(files)) => {
                let from = &from[..from.len().min(54)];
                files.free_name(&format!("{from}-copy"), &self.saved)?
            }
            (None, None) => format!("{from}-copy"),
        };
        ensure!(
            valid_id(&to)
                && to != STOCK
                && to != "native"
                && !self.entries.contains_key(&to)
                && !self.saved.clicks.contains_key(&to),
            "layout name is unavailable"
        );
        layout.cloned_from = Some(Origin {
            name: from.clone(),
            version: layout.version,
        });
        if let Some(files) = &self.files {
            ensure!(
                files.available(&to, &self.saved)?,
                "layout name is unavailable"
            );
            files.clone_layout(&from, &to, &layout)?;
        }
        self.update(
            |saved| {
                if let Some(clicks) = saved.clicks.get(&from).cloned() {
                    saved.clicks.insert(to.clone(), clicks);
                }
                saved.active = Some(to.clone());
            },
            true,
        )?;
        self.entries.insert(to, Arc::new(layout));
        Ok(())
    }

    pub fn reset(&mut self, name: Option<&str>) -> Result<()> {
        let name = name
            .map(str::to_owned)
            .or_else(|| self.saved.active.clone())
            .context("no layout selected")?;
        ensure!(
            self.entries.contains_key(&name),
            "layout {name} is unavailable"
        );
        if let Some(files) = &self.files {
            files.reset(&name, self.saved.clicks.get(&name))?;
        }
        self.update(
            |saved| {
                saved.clicks.remove(&name);
            },
            true,
        )?;
        if name == STOCK {
            let layout = serde_json::from_str(STOCK_SOURCE)?;
            self.ingest(STOCK, Some(layout))?;
        }
        Ok(())
    }

    pub fn schedule_save(cx: &mut App) {
        let timer = cx.background_executor().timer(Duration::from_millis(180));
        let task = cx.spawn(async move |cx| {
            timer.await;
            let _ = cx.update(|cx| {
                let layouts = cx.global::<Self>();
                if let Err(error) = layouts.persist(&layouts.saved) {
                    log::warn!("Could not persist workspace layout resize: {error:#}");
                }
            });
        });
        cx.update_global::<Self, _>(|layouts, _| layouts.save = Some(task));
    }
}

fn change<T: PartialEq>(authored: T, chosen: T) -> Option<Override<T>> {
    (authored != chosen).then_some(Override { authored, chosen })
}

pub(super) fn filepath(name: &str) -> PathBuf {
    Path::new("layouts").join(format!("{name}.json"))
}

pub fn observe(cx: &mut Context<crate::Workspace>) {
    cx.observe_global::<Layouts>(|_, cx| cx.notify()).detach();
}
