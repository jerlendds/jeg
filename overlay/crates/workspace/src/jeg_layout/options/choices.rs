//! Choices live in `settings.json` under `layout_options`. Edits apply in
//! memory at once and stay pending until the settings file has them.
use super::super::{files::STOCK, state::Layouts};
use anyhow::{Context as _, Result};
use fs::Fs;
use gpui::{App, BorrowAppContext as _};
use serde_json::Value;
use settings::{RegisterSetting, Settings, SettingsContent, SettingsStore};
use std::collections::BTreeMap;

/// Saved values by option ID. Undeclared IDs and outdated values are kept, so
/// a choice returns if the layout declares it again.
pub(in super::super) type Preferences = BTreeMap<String, Value>;

/// Preferences by layout name.
type Saved = BTreeMap<String, Preferences>;

#[derive(Clone, Debug, Default, PartialEq, RegisterSetting)]
struct LayoutOptionsSetting(Saved);

impl Settings for LayoutOptionsSetting {
    fn from_settings(content: &SettingsContent) -> Self {
        Self(preferences(content))
    }
}

fn preferences(content: &SettingsContent) -> Saved {
    let mut saved = content.workspace.layouts.clone().unwrap_or_default();
    if let Some(native) = &content.workspace.layout_options {
        for (name, choices) in native {
            saved
                .entry(name.clone())
                .or_default()
                .extend(choices.clone());
        }
    }
    saved
}

#[derive(Clone, Debug)]
pub(in super::super) enum Write {
    Choose {
        layout: String,
        option: String,
        value: Value,
    },
    Copy {
        from: String,
        to: String,
    },
}

impl Write {
    fn layout(&self) -> &str {
        match self {
            Self::Choose { layout, .. } => layout,
            Self::Copy { to, .. } => to,
        }
    }

    fn apply(&self, saved: &mut Saved) {
        match self {
            Self::Choose {
                layout,
                option,
                value,
            } => {
                saved
                    .entry(layout.clone())
                    .or_default()
                    .insert(option.clone(), value.clone());
            }
            Self::Copy { from, to } => {
                if let Some(preferences) = saved.get(from).cloned() {
                    saved.insert(to.clone(), preferences);
                }
            }
        }
    }
}

struct Pending {
    id: usize,
    write: Write,
    sent: bool,
}

#[derive(Default)]
pub(in super::super) struct Choices {
    /// What the settings say, or the only copy when nothing is persisted.
    settled: Saved,
    pending: Vec<Pending>,
    /// `settled` with the pending writes on top.
    current: Saved,
    next_id: usize,
    persistent: bool,
}

impl Choices {
    pub fn new(persistent: bool, cx: &App) -> Self {
        let settled = if persistent {
            LayoutOptionsSetting::get_global(cx).0.clone()
        } else {
            Saved::default()
        };
        Self {
            current: settled.clone(),
            settled,
            persistent,
            ..Self::default()
        }
    }

    pub fn get(&self, layout: &str) -> Option<&Preferences> {
        self.current.get(layout)
    }

    pub fn contains(&self, layout: &str) -> bool {
        self.current.contains_key(layout)
    }

    pub fn write(&mut self, write: Write) {
        write.apply(&mut self.current);
        if !self.persistent {
            write.apply(&mut self.settled);
            return;
        }
        self.pending.push(Pending {
            id: self.next_id,
            write,
            sent: false,
        });
        self.next_id += 1;
    }

    /// The shipped layout's edited copy takes the choices made for it.
    pub fn rescue_stock(&mut self, to: String) {
        self.write(Write::Copy {
            from: STOCK.to_owned(),
            to,
        });
    }

    fn refresh(&mut self) {
        self.current = self.settled.clone();
        for pending in &self.pending {
            pending.write.apply(&mut self.current);
        }
    }
}

/// Follow edits to the settings file.
pub(in super::super) fn observe_settings(cx: &mut App) {
    cx.observe_global::<SettingsStore>(|cx| {
        let settled = &LayoutOptionsSetting::get_global(cx).0;
        if cx
            .try_global::<Layouts>()
            .is_none_or(|layouts| &layouts.choices.settled == settled)
        {
            return;
        }
        let settled = settled.clone();
        cx.update_global::<Layouts, _>(|layouts, _| {
            layouts.choices.settled = settled;
            layouts.choices.refresh();
        });
    })
    .detach();
}

/// Send new writes to the settings file. Settings applies them in order.
pub(in super::super) fn save(cx: &mut App) {
    if !cx
        .global::<Layouts>()
        .choices
        .pending
        .iter()
        .any(|pending| !pending.sent)
    {
        return;
    }
    let writes = cx.update_global::<Layouts, _>(|layouts, _| {
        layouts
            .choices
            .pending
            .iter_mut()
            .filter(|pending| !pending.sent)
            .map(|pending| {
                pending.sent = true;
                (pending.id, pending.write.clone())
            })
            .collect::<Vec<_>>()
    });
    let fs = <dyn Fs>::global(cx);
    for (id, write) in writes {
        let layout = write.layout().to_owned();
        let done =
            settings::update_settings_file_with_completion(fs.clone(), cx, move |content, _| {
                if let Write::Copy { from, to } = &write {
                    if let Some(source) = preferences(content).remove(from) {
                        content
                            .workspace
                            .layout_options
                            .get_or_insert_default()
                            .insert(to.clone(), source);
                    }
                } else {
                    write.apply(content.workspace.layout_options.get_or_insert_default());
                }
            });
        cx.spawn(async move |cx| {
            let result = done
                .await
                .context("the settings update was dropped")
                .and_then(|result| result);
            cx.update(|cx| finish(id, layout, result, cx));
        })
        .detach();
    }
}

fn finish(id: usize, layout: String, result: Result<()>, cx: &mut App) {
    cx.update_global::<Layouts, _>(|layouts, _| {
        layouts.choices.pending.retain(|pending| pending.id != id);
        layouts.choices.refresh();
        if let Err(error) = result {
            log::warn!("Could not save options for layout {layout}: {error:#}");
            layouts.choice_error = Some((
                layout,
                format!("Could not save to settings.json: {error:#}"),
            ));
        }
    });
}
