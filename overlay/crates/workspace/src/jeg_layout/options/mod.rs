//! Layout-specific options: typed declarations, the person's choices, and the
//! field overrides a choice applies on top of the authored layout and clicks.
mod choices;
mod patch;
#[cfg(test)]
mod tests;

use super::{
    schema::{Content, Layout, Node},
    state::Layouts,
};
use anyhow::{Context as _, Result, ensure};
use gpui::{App, BorrowAppContext as _};
use patch::Patch;
use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{Error as _, MapAccess, Visitor},
    ser::SerializeMap as _,
};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

pub(super) use choices::{Choices, Preferences, Write, observe_settings, save};

const MAX_OPTIONS: usize = 32;

/// Node patches by position, then by node ID.
type Overrides = BTreeMap<String, BTreeMap<String, Patch>>;

/// A layout's `options` object, in file order.
#[derive(Clone, Debug, Default)]
pub struct Declarations(Vec<Declaration>);

/// An option as written. Unsupported kinds remain in the layout file and are
/// reported, but don't affect the other options.
#[derive(Clone, Debug)]
struct Declaration {
    id: String,
    raw: Value,
    option: Option<LayoutOption>,
}

#[derive(Clone, Debug, Deserialize)]
struct LayoutOption {
    /// The declaration's key.
    #[serde(skip)]
    id: String,
    kind: OptionKind,
    label: String,
    #[serde(default)]
    description: Option<String>,
    default: Value,
    #[serde(default)]
    choices: Vec<Choice>,
    #[serde(default)]
    set: Overrides,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum OptionKind {
    Switch,
    Choice,
}

#[derive(Clone, Debug, Deserialize)]
struct Choice {
    value: String,
    label: String,
}

impl Declaration {
    fn new(id: String, raw: Value) -> Result<Self, String> {
        let option = match raw.get("kind").and_then(Value::as_str) {
            Some("switch" | "choice") => {
                let mut option = LayoutOption::deserialize(&raw)
                    .map_err(|error| format!("layout option {id}: {error}"))?;
                option.id.clone_from(&id);
                Some(option)
            }
            Some(_) => None,
            None => return Err(format!("layout option {id} needs a kind")),
        };
        Ok(Self { id, raw, option })
    }
}

impl Declarations {
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl<'de> Deserialize<'de> for Declarations {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct InOrder;

        impl<'de> Visitor<'de> for InOrder {
            type Value = Declarations;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("an object of layout options by name")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut declarations = Vec::new();
                while let Some((id, raw)) = map.next_entry()? {
                    declarations.push(Declaration::new(id, raw).map_err(A::Error::custom)?);
                }
                Ok(Declarations(declarations))
            }
        }

        deserializer.deserialize_map(InOrder)
    }
}

impl Serialize for Declarations {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for declaration in &self.0 {
            map.serialize_entry(&declaration.id, &declaration.raw)?;
        }
        map.end()
    }
}

const OFF: &str = "off";
const ON: &str = "on";

impl LayoutOption {
    /// Position names and labels, in display order.
    fn positions(&self) -> Vec<(&str, &str)> {
        match self.kind {
            OptionKind::Switch => vec![(OFF, "Off"), (ON, "On")],
            OptionKind::Choice => self
                .choices
                .iter()
                .map(|choice| (choice.value.as_str(), choice.label.as_str()))
                .collect(),
        }
    }

    /// The position a saved or requested value names, if it is declared.
    fn position(&self, value: &Value) -> Option<&str> {
        match self.kind {
            OptionKind::Switch => value.as_bool().map(|on| if on { ON } else { OFF }),
            OptionKind::Choice => {
                let value = value.as_str()?;
                self.choices
                    .iter()
                    .map(|choice| choice.value.as_str())
                    .find(|choice| *choice == value)
            }
        }
    }

    fn default(&self) -> &str {
        // Validation requires a declared default.
        self.position(&self.default).unwrap_or(OFF)
    }

    fn value(&self, position: &str) -> Value {
        match self.kind {
            OptionKind::Switch => Value::Bool(position == ON),
            OptionKind::Choice => Value::from(position),
        }
    }

    fn preferred(&self, preferences: &Preferences) -> &str {
        preferences
            .get(&self.id)
            .and_then(|value| self.position(value))
            .unwrap_or_else(|| self.default())
    }

    /// The preference, or the nearest usable position if its mods are missing.
    fn applied(&self, layout: &Layout, preferences: &Preferences, mods: &Mods) -> &str {
        let usable = |position: &&str| self.missing(position, layout, mods).is_empty();
        [self.preferred(preferences), self.default()]
            .into_iter()
            .chain(self.positions().into_iter().map(|(position, _)| position))
            .find(usable)
            .unwrap_or_else(|| self.default())
    }

    /// Mods that this position explicitly shows but that can't be mounted.
    fn missing(&self, position: &str, layout: &Layout, mods: &Mods) -> BTreeSet<String> {
        let mut missing = BTreeSet::new();
        if let (Some(mods), Some(patches)) = (mods, self.set.get(position)) {
            for (id, patch) in patches {
                if patch.hidden == Some(false)
                    && let Some(node) = layout.root.find(id)
                {
                    collect_missing(node, patches, mods, &mut missing);
                }
            }
        }
        missing
    }

    fn validate(&self, layout: &Layout) -> Result<()> {
        let mut bytes = self.id.bytes();
        ensure!(
            self.id.len() <= 64
                && self.id != "__proto__"
                && bytes
                    .next()
                    .is_some_and(|byte| byte == b'_' || byte.is_ascii_lowercase())
                && bytes.all(|byte| {
                    byte == b'_' || byte.is_ascii_lowercase() || byte.is_ascii_digit()
                }),
            "invalid option ID"
        );
        ensure!(valid_text(&self.label, 100), "invalid label");
        ensure!(
            self.description
                .as_ref()
                .is_none_or(|description| description.len() <= 400),
            "description is too long"
        );
        match self.kind {
            OptionKind::Switch => ensure!(
                self.choices.is_empty(),
                "only a choice option accepts choices"
            ),
            OptionKind::Choice => ensure!(
                (2..=6).contains(&self.choices.len()),
                "expected two to six choices"
            ),
        }
        let mut values = BTreeSet::new();
        for choice in &self.choices {
            ensure!(
                valid_text(&choice.value, 64) && values.insert(&choice.value),
                "choice values must be distinct and nonempty"
            );
            ensure!(valid_text(&choice.label, 100), "invalid choice label");
        }
        ensure!(
            self.position(&self.default).is_some(),
            "the default is not a declared value"
        );
        for (position, patches) in &self.set {
            ensure!(
                self.positions().iter().any(|(value, _)| value == position),
                "set has undeclared value {position:?}"
            );
            let mut root = layout.root.clone();
            for (id, patch) in patches {
                root.find_mut(id)
                    .with_context(|| format!("set.{position} has unknown node {id}"))
                    .and_then(|node| {
                        patch.apply(node)?;
                        node.validate_fields()
                    })
                    .with_context(|| format!("set.{position}.{id}"))?;
            }
        }
        Ok(())
    }
}

fn valid_text(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.len() <= max
}

fn collect_missing(
    node: &Node,
    patches: &BTreeMap<String, Patch>,
    mods: &BTreeSet<String>,
    missing: &mut BTreeSet<String>,
) {
    if let Some(Content::Mod(slot)) = &node.content
        && !mods.contains(&slot.name)
    {
        missing.insert(slot.name.clone());
    }
    for child in node.children.iter().chain(&node.overlays) {
        let hidden = patches
            .get(&child.id)
            .and_then(|patch| patch.hidden)
            .unwrap_or(child.hidden);
        if !hidden {
            collect_missing(child, patches, mods, missing);
        }
    }
}

/// Names of mountable mods. None until the catalog has loaded, when every
/// position counts as available.
pub(super) type Mods = Option<BTreeSet<String>>;

impl Layout {
    fn supported(&self) -> impl Iterator<Item = &LayoutOption> {
        self.options
            .0
            .iter()
            .filter_map(|entry| entry.option.as_ref())
    }

    pub(super) fn validate_options(&self) -> Result<()> {
        ensure!(
            self.options.0.len() <= MAX_OPTIONS,
            "too many layout options"
        );
        let mut ids = BTreeSet::new();
        for option in self.supported() {
            ensure!(
                ids.insert(&option.id),
                "duplicate layout option {}",
                option.id
            );
            option
                .validate(self)
                .with_context(|| format!("layout option {}", option.id))?;
        }
        Ok(())
    }

    /// Declarations this version skipped.
    pub(super) fn unsupported_options(&self) -> Vec<String> {
        self.options
            .0
            .iter()
            .filter(|entry| entry.option.is_none())
            .map(|entry| {
                format!(
                    "layout option {} has unsupported kind {}",
                    entry.id, entry.raw["kind"]
                )
            })
            .collect()
    }
}

/// Fields that have both a click and an option override.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Field {
    Hidden,
    Size,
}

/// A command tried to change a field that a selected option controls.
#[derive(Debug)]
pub struct Locked {
    node: String,
    field: Field,
    option: String,
}

impl std::fmt::Display for Locked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let field = match self.field {
            Field::Hidden => "visibility",
            Field::Size => "size",
        };
        write!(
            f,
            "{}'s {field} is set by the \"{}\" layout option",
            self.node, self.option
        )
    }
}

impl std::error::Error for Locked {}

/// The authored layout with the applied option positions on top.
#[derive(Clone)]
pub(super) struct Resolved {
    pub layout: Arc<Layout>,
    /// The label of the last option to set each lockable field.
    locks: BTreeMap<(String, Field), String>,
}

impl Resolved {
    pub fn new(authored: &Arc<Layout>, preferences: &Preferences, mods: &Mods) -> Self {
        let mut resolved = Self {
            layout: authored.clone(),
            locks: BTreeMap::new(),
        };
        for option in authored.supported() {
            let position = option.applied(authored, preferences, mods);
            let Some(patches) = option.set.get(position) else {
                continue;
            };
            let layout = Arc::make_mut(&mut resolved.layout);
            for (id, patch) in patches {
                // Validation already applied this patch to the authored node.
                let Some(node) = layout.root.find_mut(id) else {
                    continue;
                };
                if patch.apply(node).is_err() {
                    continue;
                }
                let fields = [
                    (patch.hidden.is_some(), Field::Hidden),
                    (patch.size.is_some(), Field::Size),
                ];
                for (_, field) in fields.into_iter().filter(|(set, _)| *set) {
                    resolved
                        .locks
                        .insert((id.clone(), field), option.label.clone());
                }
            }
        }
        resolved
    }

    pub fn is_locked(&self, id: &str, field: Field) -> bool {
        self.locks.contains_key(&(id.to_owned(), field))
    }

    pub fn ensure_unlocked(&self, id: &str, field: Field) -> Result<()> {
        match self.locks.get(&(id.to_owned(), field)) {
            Some(option) => Err(Locked {
                node: id.to_owned(),
                field,
                option: option.clone(),
            }
            .into()),
            None => Ok(()),
        }
    }
}

/// The active layout's card in Settings > Look.
#[derive(Debug)]
pub struct Card {
    pub layout: String,
    pub title: String,
    pub options: Vec<CardOption>,
    pub problems: Vec<String>,
}

#[derive(Debug)]
pub struct CardOption {
    pub id: String,
    pub label: String,
    pub description: Option<String>,
    pub is_switch: bool,
    pub positions: Vec<Position>,
    /// Set when the saved choice can't be shown and another position is used.
    pub fallback: Option<String>,
}

#[derive(Debug)]
pub struct Position {
    pub value: Value,
    pub label: String,
    /// The position in effect, which can differ from the saved choice.
    pub applied: bool,
    pub missing_mods: Vec<String>,
}

pub fn card(cx: &App) -> Option<Card> {
    let layouts = cx.try_global::<Layouts>()?;
    let id = layouts.saved.active.as_ref()?;
    let layout = layouts.entries.get(id)?;
    let preferences = layouts.preferences(id);
    let options = layout
        .supported()
        .map(|option| {
            let preferred = option.preferred(preferences);
            let applied = option.applied(layout, preferences, &layouts.mods);
            let positions: Vec<_> = option
                .positions()
                .into_iter()
                .map(|(position, label)| Position {
                    value: option.value(position),
                    label: label.to_owned(),
                    applied: position == applied,
                    missing_mods: option
                        .missing(position, layout, &layouts.mods)
                        .into_iter()
                        .collect(),
                })
                .collect();
            let missing = option.missing(preferred, layout, &layouts.mods);
            let label = |position: &str| {
                option
                    .positions()
                    .into_iter()
                    .find(|(value, _)| *value == position)
                    .map_or("", |(_, label)| label)
            };
            let fallback = (!missing.is_empty()).then(|| {
                let missing = missing.into_iter().collect::<Vec<_>>().join(", ");
                if preferred == applied {
                    format!("{} needs missing mod: {missing}.", label(preferred))
                } else {
                    format!(
                        "{} needs missing mod: {missing}. Using {} until it is available.",
                        label(preferred),
                        label(applied)
                    )
                }
            });
            CardOption {
                id: option.id.clone(),
                label: option.label.clone(),
                description: option.description.clone(),
                is_switch: option.kind == OptionKind::Switch,
                positions,
                fallback,
            }
        })
        .collect();
    let mut problems = layout.unsupported_options();
    problems.extend(
        layouts
            .choice_error
            .as_ref()
            .filter(|(name, _)| name == id)
            .map(|(_, error)| error.clone()),
    );
    Some(Card {
        layout: id.clone(),
        title: layout.title.clone(),
        options,
        problems,
    })
}

/// Saved choices for the active layout's declared options, or their defaults.
/// This reports the preference even while a missing mod forces a fallback.
pub fn values(cx: &App) -> Value {
    let Some(layouts) = cx.try_global::<Layouts>() else {
        return Value::Object(Map::new());
    };
    let active = layouts
        .saved
        .active
        .as_ref()
        .and_then(|id| Some((layouts.entries.get(id)?, layouts.preferences(id))));
    Value::Object(
        active
            .into_iter()
            .flat_map(|(layout, preferences)| {
                layout.supported().map(move |option| {
                    let preferred = option.preferred(preferences);
                    (option.id.clone(), option.value(preferred))
                })
            })
            .collect(),
    )
}

/// Apply a choice from Settings and save it. A failure appears on the card.
pub fn choose(layout: &str, option: &str, value: Value, cx: &mut App) {
    Layouts::change(cx, |layouts| {
        let result = layouts.choose(layout, option, value);
        layouts.choice_error = result.err().map(|error| {
            log::warn!("Could not select a layout option: {error:#}");
            (layout.to_owned(), format!("Could not select: {error:#}"))
        });
    });
}

/// Publish the mods that a layout can mount.
pub fn set_available_mods(mods: BTreeSet<String>, cx: &mut App) {
    if cx
        .try_global::<Layouts>()
        .is_some_and(|layouts| layouts.mods.as_ref() != Some(&mods))
    {
        cx.update_global::<Layouts, _>(|layouts, _| layouts.mods = Some(mods));
    }
}

pub(super) fn ensure_choice(layout: &Layout, id: &str, value: &Value, mods: &Mods) -> Result<()> {
    let option = layout
        .supported()
        .find(|option| option.id == id)
        .with_context(|| format!("unknown layout option {id}"))?;
    let position = option
        .position(value)
        .with_context(|| format!("layout option {id} has no such value"))?;
    let missing = option.missing(position, layout, mods);
    ensure!(
        missing.is_empty(),
        "this choice needs missing mod: {}",
        missing.into_iter().collect::<Vec<_>>().join(", ")
    );
    Ok(())
}
