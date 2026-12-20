use super::super::{
    appearance::{Border, Corners, Fill, FocusLook, Padding, Shadow},
    schema::{Content, Divider, Kind, ModSlot, Node, Size},
};
use crate::jeg_panes::{HeaderPosition, Reveal};
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Deserializer};

/// Fields an option may replace on an existing node. Anything absent here,
/// such as structure, content or a theme, is rejected by the parser. A JSON
/// null clears an optional field; required fields don't accept it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Patch {
    #[serde(deserialize_with = "present")]
    pub hidden: Option<bool>,
    #[serde(deserialize_with = "present")]
    pub size: Option<Size>,
    #[serde(deserialize_with = "present")]
    min: Option<Option<f32>>,
    #[serde(deserialize_with = "present")]
    max: Option<Option<f32>>,
    #[serde(deserialize_with = "present")]
    dividers: Option<bool>,
    #[serde(deserialize_with = "present")]
    divider: Option<Option<Divider>>,
    #[serde(deserialize_with = "present")]
    gap: Option<Option<f32>>,
    #[serde(deserialize_with = "present")]
    padding: Option<Option<Padding>>,
    #[serde(deserialize_with = "present")]
    background: Option<Option<Fill>>,
    #[serde(deserialize_with = "present")]
    border: Option<Option<Border>>,
    #[serde(deserialize_with = "present")]
    radius: Option<Option<f32>>,
    #[serde(deserialize_with = "present")]
    focus: Option<Option<FocusLook>>,
    #[serde(deserialize_with = "present")]
    shadow: Option<Option<Shadow>>,
    #[serde(deserialize_with = "present")]
    corners: Option<Option<Corners>>,
    #[serde(deserialize_with = "present")]
    movable: Option<Option<bool>>,
    #[serde(deserialize_with = "present")]
    font: Option<Option<String>>,
    #[serde(deserialize_with = "present")]
    font_fallbacks: Option<Option<Vec<String>>>,
    #[serde(deserialize_with = "present")]
    font_size: Option<Option<f32>>,
    #[serde(deserialize_with = "present")]
    font_weight: Option<Option<f32>>,
    #[serde(deserialize_with = "present")]
    font_weight_bold: Option<Option<f32>>,
    #[serde(deserialize_with = "present")]
    ui_font: Option<Option<String>>,
    #[serde(deserialize_with = "present")]
    ui_font_fallbacks: Option<Option<Vec<String>>>,
    #[serde(deserialize_with = "present")]
    content: Option<ContentPatch>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ContentPatch {
    pane: PanePatch,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct PanePatch {
    #[serde(deserialize_with = "present")]
    gap: Option<Option<f32>>,
    #[serde(deserialize_with = "present")]
    background: Option<Option<Fill>>,
    #[serde(deserialize_with = "present")]
    border: Option<Option<Border>>,
    #[serde(deserialize_with = "present")]
    focus: Option<Option<Border>>,
    #[serde(deserialize_with = "present")]
    radius: Option<Option<f32>>,
    #[serde(deserialize_with = "present")]
    corners: Option<Option<Corners>>,
    #[serde(deserialize_with = "present")]
    veil: Option<Option<f32>>,
    #[serde(deserialize_with = "present")]
    lone: Option<bool>,
    #[serde(deserialize_with = "present")]
    focus_lone: Option<bool>,
    header: HeaderPatch,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct HeaderPatch {
    #[serde(deserialize_with = "present")]
    hidden: Option<bool>,
    #[serde(deserialize_with = "present")]
    position: Option<HeaderPosition>,
    #[serde(deserialize_with = "present")]
    content: Option<Option<ModSlot>>,
    #[serde(deserialize_with = "present")]
    height: Option<Option<f32>>,
    #[serde(deserialize_with = "present")]
    reveal: Option<Reveal>,
    #[serde(deserialize_with = "present")]
    program_background: Option<bool>,
}

/// Distinguish an explicit null (`Some(None)`) from an absent field (`None`).
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

fn replace<T: Clone>(target: &mut T, value: &Option<T>) {
    if let Some(value) = value {
        target.clone_from(value);
    }
}

impl Patch {
    pub(super) fn apply(&self, node: &mut Node) -> Result<()> {
        ensure!(
            self.dividers.is_none() || matches!(node.kind, Kind::Row | Kind::Column),
            "only rows and columns accept dividers"
        );
        if let Some(ContentPatch { pane: patch }) = &self.content {
            let Some(Content::Editor { pane, .. }) = &mut node.content else {
                bail!("only the active editor block accepts content.pane");
            };
            let pane = pane.get_or_insert_default();
            replace(&mut pane.gap, &patch.gap);
            replace(&mut pane.background, &patch.background);
            replace(&mut pane.border, &patch.border);
            replace(&mut pane.focus, &patch.focus);
            replace(&mut pane.radius, &patch.radius);
            replace(&mut pane.corners, &patch.corners);
            replace(&mut pane.veil, &patch.veil);
            replace(&mut pane.lone, &patch.lone);
            replace(&mut pane.focus_lone, &patch.focus_lone);
            let (header, patch) = (&mut pane.header, &patch.header);
            replace(&mut header.hidden, &patch.hidden);
            replace(&mut header.position, &patch.position);
            replace(&mut header.content, &patch.content);
            replace(&mut header.height, &patch.height);
            replace(&mut header.reveal, &patch.reveal);
            replace(&mut header.program_background, &patch.program_background);
        }
        replace(&mut node.hidden, &self.hidden);
        replace(&mut node.size, &self.size);
        replace(&mut node.min, &self.min);
        replace(&mut node.max, &self.max);
        replace(&mut node.divider, &self.divider);
        replace(&mut node.dividers, &self.dividers);
        replace(&mut node.gap, &self.gap);
        replace(&mut node.padding, &self.padding);
        replace(&mut node.background, &self.background);
        replace(&mut node.border, &self.border);
        replace(&mut node.radius, &self.radius);
        replace(&mut node.focus, &self.focus);
        replace(&mut node.shadow, &self.shadow);
        replace(&mut node.corners, &self.corners);
        replace(&mut node.movable, &self.movable);
        replace(&mut node.font, &self.font);
        replace(&mut node.font_fallbacks, &self.font_fallbacks);
        replace(&mut node.font_size, &self.font_size);
        replace(&mut node.font_weight, &self.font_weight);
        replace(&mut node.font_weight_bold, &self.font_weight_bold);
        replace(&mut node.ui_font, &self.ui_font);
        replace(&mut node.ui_font_fallbacks, &self.ui_font_fallbacks);
        Ok(())
    }
}
