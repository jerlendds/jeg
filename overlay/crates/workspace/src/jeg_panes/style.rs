//! How the panes of the editor block look, as written in a layout.
use crate::jeg_layout::{
    ModSlot, Node,
    appearance::{Border, Corners, Cut, Fill, Frame, Line, within},
};
use ::theme::ThemeColorField;
use anyhow::Result;
use gpui::App;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PaneLook {
    /// The space between panes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Fill>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border: Option<Border>,
    /// Replaces `border` while the pane has the keyboard.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub focus: Option<Border>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corners: Option<Corners>,
    /// How far panes other than the selected one fade into the background.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub veil: Option<f32>,
    pub header: PaneHeader,
    /// Frame the only pane too.
    pub lone: bool,
    /// Whether the only pane, or a zoomed one, shows `focus`.
    pub focus_lone: bool,
}

impl Default for PaneLook {
    fn default() -> Self {
        Self {
            gap: None,
            background: None,
            border: None,
            focus: None,
            radius: None,
            corners: None,
            veil: None,
            header: PaneHeader::default(),
            lone: false,
            focus_lone: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PaneHeader {
    /// A mod drawn on each framed pane, in place of its native tab bar.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<ModSlot>,
    /// The height of a mod header. The native tab bar has its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
    pub position: HeaderPosition,
    pub reveal: Reveal,
    /// Paint a full-screen program's solid background under the mod.
    pub program_background: bool,
    pub hidden: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeaderPosition {
    #[default]
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reveal {
    #[default]
    Always,
    /// Show the header over the content while the pointer is on the pane.
    Hover,
}

impl PaneHeader {
    const HEIGHT: f32 = 30.;

    pub(super) fn height(&self) -> f32 {
        self.height.unwrap_or(Self::HEIGHT)
    }
}

impl PaneLook {
    pub(crate) fn validate(&self) -> Result<()> {
        within("pane gap", self.gap, 256.)?;
        within("pane veil", self.veil, 1.)?;
        within("pane header height", self.header.height, 256.)?;
        if let Some(corners) = &self.corners {
            corners.validate()?;
        }
        if let Some(slot) = &self.header.content {
            slot.validate()?;
        }
        self.frame().validate()
    }

    pub(super) fn frame(&self) -> Frame<'_> {
        Frame {
            background: self.background.as_ref(),
            border: self.border.as_ref(),
            focus: self.focus.as_ref(),
            radius: self.radius,
            native: Some(ThemeColorField::EditorBackground),
            ..Default::default()
        }
    }

    /// The corners to cut, given the nodes from the root to the editor block.
    pub(super) fn cut(&self, path: &[&Node], cx: &App) -> Option<Cut> {
        let cut = self.corners.as_ref()?.covers(cx)?;
        let Some(Fill::Color(desk)) = path.last()?.background.as_ref() else {
            return None;
        };
        let is_rounded = |node: &&Node| {
            node.radius.is_some_and(|radius| radius > 0.)
                || node
                    .corners
                    .as_ref()
                    .is_some_and(|corners| !corners.is_square())
        };
        let has_solid_frame = self
            .background
            .as_ref()
            .is_some_and(|fill| fill.is_opaque(cx));
        let has_solid_lines = [&self.border, &self.focus]
            .into_iter()
            .flatten()
            .filter(|line| line.is_visible(cx))
            .all(|line| line.color.resolve(cx).is_opaque());
        let is_clean = desk.resolve(cx) == cut.outside
            && !path.iter().any(is_rounded)
            && self.radius.is_none_or(|radius| radius == 0.)
            && (has_solid_frame || has_solid_lines);
        is_clean.then_some(cut)
    }

    /// The frame's line where it turns a cut corner.
    pub(super) fn line(&self, focused: bool, cx: &App) -> Option<Line> {
        let line = self
            .focus
            .as_ref()
            .filter(|_| focused)
            .or(self.border.as_ref())
            .filter(|line| line.is_visible(cx))?;
        let color = line.color.resolve(cx);
        let behind = match &self.background {
            Some(Fill::Color(fill)) if !color.is_opaque() => Some(fill.resolve(cx)),
            _ => None,
        };
        Some(Line {
            width: line.width,
            color,
            behind,
        })
    }
}
