use super::{
    appearance::{
        Border, Corners, Fill, FocusLook, Frame, Padding, Shadow, ThemeChoice, Titlebar, within,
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
pub struct Node {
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

impl Layout {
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
    fn validate<'a>(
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
                depth == 1
                    && self.kind == Kind::Block
                    && !matches!(self.content, Some(Content::Editor { .. }))
                    && !self.window_drag,
                "only non-editor blocks directly under the root axis can float"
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
        for child in &self.children {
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
            self.children.iter().find_map(|child| child.find(id))
        }
    }

    pub(super) fn find_mut(&mut self, id: &str) -> Option<&mut Self> {
        if self.id == id {
            Some(self)
        } else {
            self.children
                .iter_mut()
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
