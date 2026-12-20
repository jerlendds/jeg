//! Paint shared by authored nodes, layout options and panes.
use super::{super::state::Layouts, theme};
use ::theme::ThemeColorField;
use anyhow::{Result, ensure};
use gpui::{AnyElement, App, Div, Hsla, ObjectFit, linear_color_stop, linear_gradient, px};
use serde::{Deserialize, Serialize};
use std::path::{Component, Path};
use ui::prelude::*;

/// How far a circle's edge is from the corner of its square, per unit of
/// radius. Content inset by this much stays inside a rounded frame.
const CORNER_INSET: f32 = 1. - std::f32::consts::FRAC_1_SQRT_2;

/// A theme color name or `#rrggbb[aa]`. Names resolve at paint time, so they
/// follow theme changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Paint(String);

impl Paint {
    pub(crate) fn resolve(&self, cx: &App) -> Hsla {
        theme::color(&self.0, cx)
            .or_else(|| theme::hex(&self.0).map(Into::into))
            .unwrap_or_else(gpui::transparent_black)
    }
}

impl TryFrom<String> for Paint {
    type Error = anyhow::Error;

    fn try_from(value: String) -> Result<Self> {
        ensure!(
            theme::is_color(&value) || theme::hex(&value).is_some(),
            "unknown color {value:?}; use a theme color or #rrggbb[aa]"
        );
        Ok(Self(value))
    }
}

impl From<Paint> for String {
    fn from(paint: Paint) -> Self {
        paint.0
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Fill {
    Color(Paint),
    Gradient(Gradient),
    Image(Image),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gradient {
    gradient: [Paint; 2],
    /// Degrees clockwise from up, as in CSS.
    #[serde(default = "downwards")]
    angle: f32,
}

fn downwards() -> f32 {
    180.
}

/// A picture in the config folder.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Image {
    image: String,
    #[serde(default)]
    fit: Fit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Fit {
    #[default]
    Cover,
    Contain,
}

impl Fill {
    fn validate(&self) -> Result<()> {
        match self {
            Self::Color(_) => {}
            Self::Gradient(gradient) => ensure!(
                (-360. ..=360.).contains(&gradient.angle),
                "gradient angle must be from -360 to 360"
            ),
            Self::Image(Image { image, .. }) => ensure!(
                !image.is_empty()
                    && image.len() <= 512
                    && Path::new(image)
                        .components()
                        .all(|part| matches!(part, Component::Normal(_))),
                "image {image:?} must be a path inside the config folder"
            ),
        }
        Ok(())
    }

    pub(crate) fn is_opaque(&self, cx: &App) -> bool {
        matches!(self, Self::Color(color) if color.resolve(cx).is_opaque())
    }

    fn paint(&self, frame: Div, radius: f32, cx: &App) -> Div {
        match self {
            Self::Color(color) => frame.bg(color.resolve(cx)),
            Self::Gradient(Gradient {
                gradient: [from, to],
                angle,
            }) => frame.bg(linear_gradient(
                angle.rem_euclid(360.),
                linear_color_stop(from.resolve(cx), 0.),
                linear_color_stop(to.resolve(cx), 1.),
            )),
            Self::Image(Image { image, fit }) => {
                let Some(home) = cx.try_global::<Layouts>().and_then(Layouts::home) else {
                    return frame;
                };
                // A picture that can't load leaves what is behind the node.
                let picture = gpui::img(home.join(image))
                    .absolute()
                    .inset_0()
                    .size_full()
                    .rounded(px(radius))
                    .object_fit(match fit {
                        Fit::Cover => ObjectFit::Cover,
                        Fit::Contain => ObjectFit::Contain,
                    });
                frame.relative().child(picture)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Border {
    pub width: f32,
    pub color: Paint,
}

impl Border {
    fn validate(border: Option<&Self>) -> Result<()> {
        within("border width", border.map(|border| border.width), 16.)
    }

    pub(crate) fn is_visible(&self, cx: &App) -> bool {
        self.width > 0. && !self.color.resolve(cx).is_transparent()
    }
}

/// What changes while the focused pane is inside a node.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FocusLook {
    pub border: Border,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shadow {
    Sm,
    Md,
    Lg,
}

/// One value for every edge, or `[vertical, horizontal]`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Padding {
    All(f32),
    Axes([f32; 2]),
}

impl Padding {
    pub(super) fn axes(self) -> [f32; 2] {
        match self {
            Self::All(value) => [value; 2],
            Self::Axes(axes) => axes,
        }
    }

    fn validate(self) -> Result<()> {
        self.axes()
            .into_iter()
            .try_for_each(|value| within("padding", Some(value), 256.))
    }
}

#[derive(Default)]
pub(crate) struct Frame<'a> {
    pub padding: Option<Padding>,
    pub background: Option<&'a Fill>,
    pub border: Option<&'a Border>,
    /// Replaces `border` while focus is inside.
    pub focus: Option<&'a Border>,
    pub radius: Option<f32>,
    pub shadow: Option<Shadow>,
    /// The background of the native view inside. It fills the space that a
    /// radius leaves around the view when the layout sets no background.
    pub native: Option<ThemeColorField>,
}

impl Frame<'_> {
    fn is_empty(&self) -> bool {
        self.padding.is_none()
            && self.background.is_none()
            && self.border.is_none()
            && self.focus.is_none()
            && self.radius.is_none()
            && self.shadow.is_none()
    }

    pub(crate) fn validate(&self) -> Result<()> {
        if let Some(padding) = self.padding {
            padding.validate()?;
        }
        if let Some(background) = self.background {
            background.validate()?;
        }
        Border::validate(self.border)?;
        Border::validate(self.focus)?;
        within("radius", self.radius, 256.)
    }

    pub(crate) fn apply(&self, focused: bool, cx: &App) -> Div {
        let width = |border: Option<&Border>| border.map_or(0., |border| border.width);
        let border = self.focus.filter(|_| focused).or(self.border);
        let widest = width(self.border).max(width(self.focus));
        let radius = self.radius.unwrap_or(0.);
        // GPUI clips content to rectangles, so keep it out of rounded corners.
        // Also keep it still when focus changes the border's width.
        let corner = (radius - widest).max(0.) * CORNER_INSET;
        let [y, x] = self
            .padding
            .map_or([0.; 2], Padding::axes)
            .map(|padding| padding.max(corner) + widest - width(border));

        let mut frame = div()
            .size_full()
            .overflow_hidden()
            .py(px(y))
            .px(px(x))
            .rounded(px(radius));
        frame = match (self.background, self.native) {
            (Some(fill), _) => fill.paint(frame, (radius - width(border)).max(0.), cx),
            (None, Some(native)) if radius > 0. => frame.bg(cx.theme().colors().color(native)),
            _ => frame,
        };
        frame = match self.shadow {
            Some(Shadow::Sm) => frame.shadow_sm(),
            Some(Shadow::Md) => frame.shadow_md(),
            Some(Shadow::Lg) => frame.shadow_lg(),
            None => frame,
        };
        if let Some(border) = border {
            let width = Some(px(border.width).into());
            let widths = &mut frame.style().border_widths;
            widths.top = width;
            widths.right = width;
            widths.bottom = width;
            widths.left = width;
            frame = frame.border_color(border.color.resolve(cx));
        }
        frame
    }

    pub(in super::super) fn wrap(&self, focused: bool, body: AnyElement, cx: &App) -> AnyElement {
        if self.is_empty() {
            return body;
        }
        self.apply(focused, cx).child(body).into_any_element()
    }
}

pub(crate) fn within(name: &str, value: Option<f32>, max: f32) -> Result<()> {
    ensure!(
        value.is_none_or(|value| (0. ..=max).contains(&value)),
        "{name} must be from 0 to {max}"
    );
    Ok(())
}
