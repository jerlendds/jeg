use super::{
    Layout, Node, Size,
    appearance::ThemePick,
    files::{Files, STOCK, STOCK_SOURCE},
    options::{self, Choices, Field, Mods, Preferences, Resolved, Write, ensure_choice},
    schema::{Kind, Origin, valid_id},
};
use anyhow::{Context as _, Result, ensure};
use gpui::{App, BorrowAppContext as _, Context, Global, Task};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
    time::Duration,
};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Saved {
    pub active: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub windows: BTreeMap<String, Vec<super::overlays::Placement>>,
    pub clicks: BTreeMap<String, Clicks>,
}

pub(super) type Clicks = BTreeMap<String, Click>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Click {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placement: Option<([f32; 2], super::overlays::Float)>,
    size: Option<Override<Size>>,
    hidden: Option<Override<bool>>,
    selected: Option<Override<Option<String>>>,
    /// Set on the root only.
    #[serde(skip_serializing_if = "Option::is_none")]
    theme: Option<Override<ThemePick>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Override<T> {
    authored: T,
    chosen: T,
}

impl Click {
    fn empty(&self) -> bool {
        *self == Self::default()
    }
}

pub(super) struct Layouts {
    pub entries: BTreeMap<String, Arc<Layout>>,
    pub saved: Saved,
    pub mods: Mods,
    /// The layout and message of the last choice that could not be saved.
    pub choice_error: Option<(String, String)>,
    pub choices: Choices,
    files: Option<Files>,
    save: Option<Task<()>>,
}

impl Global for Layouts {}

#[derive(Clone)]
pub(super) struct Composition {
    pub name: String,
    /// The layout as written. Clicks are recorded against these values.
    pub authored: Arc<Layout>,
    /// The layout to show, with the selected options applied.
    resolved: Resolved,
    clicks: Clicks,
}

impl Composition {
    pub(super) fn embedded(root: Node) -> Self {
        let authored = Arc::new(Layout {
            title: "Window".into(),
            root,
            version: 0,
            preview: None,
            options: Default::default(),
            cloned_from: None,
        });
        Self {
            name: String::new(),
            resolved: Resolved::new(&authored, &Preferences::new(), &None),
            authored,
            clicks: Default::default(),
        }
    }

    pub fn layout(&self) -> &Layout {
        &self.resolved.layout
    }

    pub fn is_locked(&self, node: &Node, field: Field) -> bool {
        self.resolved.is_locked(&node.id, field)
    }

    // These take nodes from `layout`. A field without a lock still has its
    // authored value there, so it can be compared with the click's record.
    pub fn size(&self, node: &Node) -> Size {
        if self.is_locked(node, Field::Size) {
            return node.size;
        }
        self.clicks
            .get(&node.id)
            .and_then(|click| click.size.as_ref())
            .filter(|size| size.authored == node.size && size.chosen.validate().is_ok())
            .map_or(node.size, |size| size.chosen)
    }

    pub fn hidden(&self, node: &Node) -> bool {
        if self.is_locked(node, Field::Hidden) {
            return node.hidden;
        }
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

    /// The picker's theme, or the authored one once that changes.
    pub fn theme_pick(&self) -> ThemePick {
        let root = &self.authored.root;
        let authored = ThemePick::authored(root);
        self.clicks
            .get(&root.id)
            .and_then(|click| click.theme.as_ref())
            .filter(|theme| theme.authored == authored)
            .map_or(authored, |theme| theme.chosen.clone())
    }
}

impl Layouts {
    pub fn init(root: Option<PathBuf>, cx: &mut App) {
        let mut files = root.map(Files::new);
        let persistent = files.is_some();
        let mut choices = Choices::new(persistent, cx);
        let mut saved = Saved::default();
        if let Some(disk) = &files {
            match disk.load_state() {
                Ok(state) => {
                    saved = state;
                    if let Err(error) = disk.stock(&mut saved, &mut choices) {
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
            mods: None,
            choice_error: None,
            choices,
            files,
            save: None,
        });
        if persistent {
            options::observe_settings(cx);
            options::save(cx);
        }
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

    /// Run a command, then save any option choices it changed.
    pub fn change<R>(cx: &mut App, change: impl FnOnce(&mut Self) -> R) -> R {
        let result = cx.update_global::<Self, _>(|layouts, _| change(layouts));
        options::save(cx);
        result
    }

    pub fn active(cx: &App) -> Option<Composition> {
        let layouts = cx.try_global::<Self>()?;
        let name = layouts.saved.active.as_ref()?;
        let authored = layouts.entries.get(name)?.clone();
        let clicks = layouts.saved.clicks.get(name).cloned().unwrap_or_default();
        Some(Composition {
            name: name.clone(),
            resolved: layouts.resolve(name, &authored),
            authored,
            clicks,
        })
    }

    /// The folder that layout pictures and fonts are relative to.
    pub fn home(&self) -> Option<&Path> {
        self.files.as_ref()?.home()
    }

    pub fn preferences(&self, name: &str) -> &Preferences {
        static NONE: LazyLock<Preferences> = LazyLock::new(Preferences::new);
        self.choices.get(name).unwrap_or(&NONE)
    }

    fn resolve(&self, name: &str, authored: &Arc<Layout>) -> Resolved {
        Resolved::new(authored, self.preferences(name), &self.mods)
    }

    pub fn choose(&mut self, name: &str, option: &str, value: Value) -> Result<()> {
        let layout = self
            .entries
            .get(name)
            .with_context(|| format!("layout {name} is unavailable"))?;
        ensure_choice(layout, option, &value, &self.mods)?;
        self.choices.write(Write::Choose {
            layout: name.to_owned(),
            option: option.to_owned(),
            value,
        });
        Ok(())
    }

    pub(super) fn persist(&self, state: &Saved) -> Result<()> {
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
                        click
                            .placement
                            .take_if(|(_, authored)| node.floating != Some(*authored));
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
                        click.theme.take_if(|theme| {
                            id != &layout.root.id
                                || theme.authored != ThemePick::authored(&layout.root)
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
        let (name, layout, node) = self.node(id)?;
        self.resolve(&name, layout)
            .ensure_unlocked(id, Field::Hidden)?;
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
        let (name, _, node) = self.node(stack)?;
        ensure!(
            node.kind == Kind::Stack && node.children.iter().any(|node| node.id == child),
            "unknown stack child"
        );
        let authored = node.active.clone();
        self.edit(&name, stack, true, |click| {
            click.selected = change(authored, Some(child.to_owned()))
        })
    }

    pub fn pick_theme(&mut self, chosen: ThemePick) -> Result<()> {
        let name = self
            .saved
            .active
            .clone()
            .context("no file-defined layout is active")?;
        let root = &self
            .entries
            .get(&name)
            .context("active layout is unavailable")?
            .root;
        let (id, authored) = (root.id.clone(), ThemePick::authored(root));
        self.edit(&name, &id, true, |click| {
            click.theme = change(authored, chosen)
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
        let resolved = self.resolve(&name, layout);
        let mut updates = Vec::with_capacity(sizes.len());
        for (id, size) in sizes {
            let node = layout
                .root
                .find(id)
                .with_context(|| format!("unknown layout node {id}"))?;
            resolved.ensure_unlocked(id, Field::Size)?;
            let mut chosen = size.validate()?;
            if let Some(px) = chosen.px {
                let limits = resolved.layout.root.find(id).unwrap_or(node);
                chosen = Size::fixed(limits.clamp(px));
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

    fn node(&self, id: &str) -> Result<(String, &Arc<Layout>, &Node)> {
        let name = self
            .saved
            .active
            .clone()
            .context("no file-defined layout is active")?;
        let layout = self
            .entries
            .get(&name)
            .context("active layout is unavailable")?;
        let node = layout
            .root
            .find(id)
            .with_context(|| format!("unknown layout node {id}"))?;
        Ok((name, layout, node))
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
                files.free_name(&format!("{from}-copy"), &self.saved, &self.choices)?
            }
            (None, None) => format!("{from}-copy"),
        };
        ensure!(
            valid_id(&to)
                && to != STOCK
                && to != "native"
                && !self.entries.contains_key(&to)
                && !self.saved.clicks.contains_key(&to)
                && !self.choices.contains(&to),
            "layout name is unavailable"
        );
        layout.cloned_from = Some(Origin {
            name: from.clone(),
            version: layout.version,
        });
        if let Some(files) = &self.files {
            ensure!(
                files.available(&to, &self.saved, &self.choices)?,
                "layout name is unavailable"
            );
            files.write_layout(&to, &layout, false)?;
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
        if self.choices.contains(&from) {
            let to = to.clone();
            self.choices.write(Write::Copy { from, to });
        }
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
                saved.windows.remove(&name);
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

struct Authored(Arc<Layout>);

impl PartialEq for Authored {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

// Saving a choice also changes the pending write queue and the settings
// snapshot. Neither should trigger another render of the same layout.
fn visible_state(cx: &App) -> Option<impl PartialEq + use<>> {
    let layouts = cx.try_global::<Layouts>()?;
    let name = layouts.saved.active.as_ref()?;
    let layout = layouts.entries.get(name)?;
    Some((
        name.clone(),
        Authored(layout.clone()),
        layouts.saved.clicks.get(name).cloned(),
        layouts.mods.clone(),
        options::values(cx),
        layouts.choice_error.clone().filter(|(id, _)| id == name),
    ))
}

/// Run when the active layout, its controls or its selected choices change.
pub fn observe<T: 'static>(
    cx: &mut Context<T>,
    mut changed: impl FnMut(&mut T, &mut Context<T>) + 'static,
) {
    let mut previous = visible_state(cx);
    cx.observe_global::<Layouts>(move |view, cx| {
        let next = visible_state(cx);
        if previous != next {
            previous = next;
            changed(view, cx);
        }
    })
    .detach();
}
