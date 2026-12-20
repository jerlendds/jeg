use super::{
    appearance::{
        Border, Corners, Fill, FocusLook, Frame, Padding, Paint, Shadow, ThemeChoice, Titlebar,
        within,
    },
    options::Declarations,
};
use crate::jeg_panes::PaneLook;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use theme::ThemeColorField;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    #[serde(alias = "name")]
    pub title: String,
    #[serde(default)]
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
    #[serde(deserialize_with = "read_root")]
    pub root: Node,
    #[serde(default, skip_serializing_if = "Declarations::is_empty")]
    pub options: Declarations,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloned_from: Option<Origin>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Origin {
    pub name: String,
    pub version: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Block,
    Row,
    Column,
    Stack,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Divider {
    pub width: f32,
    pub color: Paint,
    pub hover: Option<Paint>,
    pub active: Option<Paint>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overlays: Vec<Node>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floating: Option<super::overlays::Float>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub panel_mode: Option<PanelMode>,
    pub id: String,
    #[serde(rename = "type")]
    pub kind: Kind,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub size: Size,
    #[serde(default)]
    pub min: Option<f32>,
    #[serde(default)]
    pub max: Option<f32>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub dividers: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub divider: Option<Divider>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resizable: Option<bool>,
    #[serde(default)]
    pub active: Option<String>,
    #[serde(default)]
    pub header: Option<Header>,
    #[serde(default)]
    pub content: Option<Content>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<Padding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<Fill>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<Border>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<FocusLook>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<Shadow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corners: Option<Corners>,
    /// Whether panes inside can be dragged. The nearest explicit value wins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub movable: Option<bool>,
    /// Drag this node to move the window; double-click it to maximize.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub window_drag: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<ThemeChoice>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub colors: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_fallbacks: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_weight_bold: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_font: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui_font_fallbacks: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub titlebar: Option<Titlebar>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub traffic_lights: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub window_blur: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Header {
    Native(Tabs),
    Mod(ModSlot),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tabs {
    Tabs,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModSlot {
    #[serde(rename = "mod")]
    pub name: String,
    #[serde(default)]
    pub props: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Content {
    Editor {
        tab: Active,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pane: Option<PaneLook>,
    },
    Panel {
        panel: String,
    },
    Dock {
        dock: Position,
    },
    Mod(ModSlot),
    Terminal {
        terminal: String,
    },
    Agent {
        agent: String,
    },
    Slot {
        slot: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Active {
    Active,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Position {
    Left,
    Right,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Size {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub px: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<f32>,
}

impl Default for Size {
    fn default() -> Self {
        Self {
            px: None,
            weight: Some(1.),
        }
    }
}

impl Size {
    pub fn fixed(px: f32) -> Self {
        Self {
            px: Some(px),
            weight: None,
        }
    }

    pub fn weighted(weight: f32) -> Self {
        Self {
            px: None,
            weight: Some(weight),
        }
    }

    pub fn validate(self) -> Result<Self> {
        let valid = match (self.px, self.weight) {
            (Some(px), None) => (0. ..=16384.).contains(&px),
            (None, Some(weight)) => (0.001..=1024.).contains(&weight),
            _ => false,
        };
        ensure!(valid, "expected one valid px or weight size");
        Ok(self)
    }
}

pub(super) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'
        })
}

// Decode each node separately so errors in untagged content retain the
// author's path, including indices in shorthand floating lists.
fn read_root<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Node, D::Error> {
    read_node(Value::deserialize(input)?, "$.root", 0).map_err(serde::de::Error::custom)
}

fn read_node(mut value: Value, path: &str, depth: usize) -> Result<Node> {
    ensure!(depth <= 12, "{path}: layout tree is too deep");
    let object = value
        .as_object_mut()
        .ok_or_else(|| anyhow::anyhow!("{path}: expected a node"))?;
    let children = object.remove("children");
    let overlays = if object.get("floating").is_some_and(Value::is_array) {
        ensure!(
            !object.contains_key("overlays"),
            "{path}: duplicate floating lists"
        );
        object.remove("floating")
    } else {
        object.remove("overlays")
    };
    if let Some(kind) = object.get("type") {
        serde_json::from_value::<Kind>(kind.clone())
            .map_err(|error| anyhow::anyhow!("{path}.type: {error}"))?;
    }
    let mut node: Node =
        serde_json::from_value(value).map_err(|error| anyhow::anyhow!("{path}: {error}"))?;
    for (key, list, target) in [
        ("children", children, &mut node.children),
        ("floating", overlays, &mut node.overlays),
    ] {
        let Some(list) = list else { continue };
        let Value::Array(list) = list else {
            anyhow::bail!("{path}.{key}: expected an array")
        };
        for (index, mut item) in list.into_iter().enumerate() {
            let location = format!("{path}.{key}[{index}]");
            if key == "floating"
                && let Some(block) = item.as_object_mut()
            {
                block.entry("type").or_insert_with(|| Value::from("block"));
                if !block.contains_key("floating") {
                    let mut spec = serde_json::Map::new();
                    for field in ["edge", "align", "peek", "offset", "width", "height"] {
                        if let Some(value) = block.remove(field) {
                            spec.insert(field.into(), value);
                        }
                    }
                    block.insert("floating".into(), Value::Object(spec));
                }
            }
            target.push(read_node(item, &location, depth + 1)?);
        }
    }
    Ok(node)
}

impl Layout {
    /// Guide examples are root nodes. Keep metadata and options at file scope.
    pub fn parse(mut value: Value, name: &str) -> Result<Self> {
        if value.get("type").is_some() && value.get("root").is_none() {
            let options = value
                .as_object_mut()
                .and_then(|object| object.remove("options"));
            // Report paths relative to the actual input, before wrapping it.
            let root = read_node(value, "$", 0)?;
            return Ok(Self {
                title: name.to_owned(),
                version: 0,
                preview: None,
                root,
                options: options
                    .map(serde_json::from_value)
                    .transpose()?
                    .unwrap_or_default(),
                cloned_from: None,
            });
        }
        Ok(serde_json::from_value(value)?)
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.title.trim().is_empty() && self.title.len() <= 100,
            "invalid layout title"
        );
        ensure!(
            self.preview
                .as_ref()
                .is_none_or(|preview| preview.len() <= 180),
            "preview is too long"
        );
        let mut ids = BTreeSet::new();
        let mut editors = 0;
        self.root.validate(0, &mut ids, &mut editors)?;
        if self.root.kind == Kind::Stack {
            ensure!(
                self.root
                    .children
                    .iter()
                    .all(|child| child.floating.is_none()),
                "floating blocks need a row or column"
            );
        }
        ensure!(
            editors == 1,
            "a layout needs exactly one active editor block"
        );
        self.validate_options()
    }

    pub(super) fn describe(&self) -> String {
        self.preview.clone().unwrap_or_else(|| {
            let mut blocks = Vec::new();
            self.root.visit(&mut |node| {
                if node.content.is_some() && blocks.len() < 6 {
                    blocks.push(node.label().to_owned());
                }
            });
            blocks.join(" · ")
        })
    }
}

impl Node {
    pub(super) fn validate<'a>(
        &'a self,
        depth: usize,
        ids: &mut BTreeSet<&'a str>,
        editors: &mut usize,
    ) -> Result<()> {
        ensure!(depth <= 12 && ids.len() < 128, "layout tree is too large");
        ensure!(
            valid_id(&self.id) && ids.insert(&self.id),
            "invalid or duplicate node ID: {}",
            self.id
        );
        ensure!(
            self.title.as_ref().is_none_or(|title| title.len() <= 80),
            "node title is too long"
        );
        self.validate_fields()?;
        self.validate_window(depth == 0)?;
        if let Some(float) = self.floating {
            ensure!(
                depth > 0
                    && self.kind == Kind::Block
                    && !matches!(self.content, Some(Content::Editor { .. }))
                    && !self.window_drag,
                "only non-editor blocks without window_drag can float"
            );
            float.validate()?;
        }
        ensure!(
            self.kind == Kind::Stack || (self.header.is_none() && self.active.is_none()),
            "only stacks accept header and active"
        );
        if let Some(Header::Mod(slot)) = &self.header {
            slot.validate()?;
        }
        if self.panel_mode.is_some() {
            ensure!(
                self.content.as_ref().is_some_and(Content::is_project_panel),
                "panel_mode requires Files or Changes"
            );
        }
        for overlay in &self.overlays {
            ensure!(
                overlay.floating.is_some() && overlay.overlays.is_empty(),
                "invalid floating block {}",
                overlay.id
            );
            overlay.validate(depth + 1, ids, editors)?;
        }
        if self.kind == Kind::Block {
            ensure!(
                self.children.is_empty(),
                "block {} cannot have children",
                self.id
            );
            match self
                .content
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("block {} has no content", self.id))?
            {
                Content::Editor { .. } => *editors += 1,
                Content::Mod(slot) => slot.validate()?,
                Content::Panel { panel } => {
                    ensure!(!panel.is_empty() && panel.len() <= 100, "invalid panel key")
                }
                Content::Terminal { terminal } | Content::Agent { agent: terminal } => ensure!(
                    !terminal.is_empty() && terminal.len() <= 120,
                    "invalid terminal or agent selector"
                ),
                Content::Slot { slot } => ensure!(valid_id(slot), "invalid slot name"),
                Content::Dock { .. } => {}
            }
        } else {
            ensure!(
                self.content.is_none() && !self.children.is_empty(),
                "container {} needs children, not content",
                self.id
            );
            ensure!(
                self.active
                    .as_ref()
                    .is_none_or(|id| self.children.iter().any(|child| &child.id == id)),
                "stack {} has no selected child",
                self.id
            );
            for child in &self.children {
                ensure!(
                    child.floating.is_none() || (depth == 0 && self.kind != Kind::Stack),
                    "floating children require a root axis"
                );
                child.validate(depth + 1, ids, editors)?;
            }
        }
        Ok(())
    }

    /// Check the fields that a layout option can replace.
    pub(super) fn validate_fields(&self) -> Result<()> {
        ensure!(
            (0. ..=16384.).contains(&self.min.unwrap_or(0.))
                && (self.min.unwrap_or(0.)..=16384.).contains(&self.max.unwrap_or(16384.)),
            "invalid limits for {}",
            self.id
        );
        self.size.validate()?;
        ensure!(
            matches!(self.kind, Kind::Row | Kind::Column)
                || (self.divider.is_none() && self.resizable.is_none()),
            "divider and resizable require an axis"
        );
        if let Some(divider) = &self.divider {
            within("divider width", Some(divider.width), 256.)?;
        }
        ensure!(
            self.gap.is_none() || matches!(self.kind, Kind::Row | Kind::Column),
            "only rows and columns accept gap"
        );
        within("gap", self.gap, 256.)?;
        self.frame().validate()?;
        self.validate_look()?;
        if let Some(Content::Editor {
            pane: Some(pane), ..
        }) = &self.content
        {
            pane.validate()?;
        }
        Ok(())
    }

    pub(super) fn frame(&self) -> Frame<'_> {
        Frame {
            padding: self.padding,
            background: self.background.as_ref(),
            border: self.border.as_ref(),
            focus: self.focus.as_ref().map(|focus| &focus.border),
            radius: self.radius,
            shadow: self.shadow,
            native: self.content.as_ref().and_then(|content| match content {
                Content::Editor { .. } => Some(ThemeColorField::EditorBackground),
                Content::Terminal { .. } | Content::Agent { .. } => {
                    Some(ThemeColorField::TerminalBackground)
                }
                Content::Panel { .. } | Content::Dock { .. } => {
                    Some(ThemeColorField::PanelBackground)
                }
                Content::Mod(_) | Content::Slot { .. } => None,
            }),
        }
    }

    pub(super) fn label(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.id)
    }

    pub(super) fn visit(&self, visit: &mut impl FnMut(&Self)) {
        visit(self);
        for child in self.children.iter().chain(&self.overlays) {
            child.visit(visit);
        }
    }

    /// The nodes from here down to the editor block.
    pub(super) fn editor_path<'a>(&'a self, path: &mut Vec<&'a Self>) -> bool {
        path.push(self);
        let is_found = matches!(self.content, Some(Content::Editor { .. }))
            || self.children.iter().any(|child| child.editor_path(path));
        if !is_found {
            path.pop();
        }
        is_found
    }

    pub(super) fn find(&self, id: &str) -> Option<&Self> {
        if self.id == id {
            Some(self)
        } else {
            self.children
                .iter()
                .chain(&self.overlays)
                .find_map(|child| child.find(id))
        }
    }

    pub(super) fn find_mut(&mut self, id: &str) -> Option<&mut Self> {
        if self.id == id {
            Some(self)
        } else {
            self.children
                .iter_mut()
                .chain(&mut self.overlays)
                .find_map(|child| child.find_mut(id))
        }
    }

    pub(super) fn clamp(&self, px: f32) -> f32 {
        // Separate options can set crossing limits. As in layout, min wins.
        px.min(self.max.unwrap_or(16384.))
            .max(self.min.unwrap_or(0.))
    }
}

impl ModSlot {
    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(valid_id(&self.name), "invalid mod name");
        ensure!(
            serde_json::to_vec(&self.props)?.len() <= 16 * 1024,
            "mod props are too large"
        );
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PanelMode {
    #[default]
    Normal,
    Compact,
    Bare,
}

impl PanelMode {
    pub fn slim(self) -> bool {
        self != Self::Normal
    }
    pub fn bare(self) -> bool {
        self == Self::Bare
    }
    pub fn indent(self, configured: f32) -> f32 {
        match self {
            Self::Normal => configured,
            Self::Compact => configured.min(12.),
            Self::Bare => configured.min(8.),
        }
    }
}

impl Content {
    pub(super) fn is_project_panel(&self) -> bool {
        match self {
            Content::Panel { panel } => matches!(
                panel.as_str(),
                "ProjectPanel" | "Project Panel" | "GitPanel"
            ),
            Content::Slot { slot } => matches!(slot.as_str(), "space-files" | "space-changes"),
            _ => false,
        }
    }
}
