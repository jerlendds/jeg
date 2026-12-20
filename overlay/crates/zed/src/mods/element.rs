//! Styling and drawing for the elements a mod describes.

use anyhow::{Result, ensure};
use gpui::{
    AnyElement, Bounds, Div, FontWeight, Hsla, IntoElement, Length, PathBuilder, Pixels, Point,
    Stateful, Styled, Window, canvas, fill, pattern_slash, point, prelude::*, px, quad, relative,
    size,
};
use serde::Deserialize;
use std::sync::Arc;

const MAX_OPS: usize = 4096;
const MAX_COORDINATES: usize = 16 * 1024;
const MAX_LENGTH: f32 = 10_000.;

#[derive(Clone, Copy, Deserialize)]
#[serde(untagged)]
pub enum Size {
    Px(f32),
    Fraction { fraction: f32 },
}

impl From<Size> for Length {
    fn from(size: Size) -> Self {
        match size {
            Size::Px(value) => length(value).into(),
            Size::Fraction { fraction } => relative(fraction.clamp(-10., 10.)).into(),
        }
    }
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Start,
    Center,
    End,
    Baseline,
    Between,
}

/// Field names match the setters in `api/gpui-kit.js`, which validates values
/// so that a mistake is reported against the mod's own source line.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Style {
    w: Option<Size>,
    h: Option<Size>,
    min_w: Option<Size>,
    min_h: Option<Size>,
    max_w: Option<Size>,
    max_h: Option<Size>,
    left: Option<Size>,
    right: Option<Size>,
    top: Option<Size>,
    bottom: Option<Size>,
    absolute: bool,
    grow: bool,
    fixed: bool,
    align: Option<Align>,
    justify: Option<Align>,
    pt: Option<f32>,
    pr: Option<f32>,
    pb: Option<f32>,
    pl: Option<f32>,
    mt: Option<f32>,
    ml: Option<f32>,
    pub bg: Option<Hsla>,
    pub active_bg: Option<Hsla>,
    pub focus_bg: Option<Hsla>,
    pub hover_bg: Option<Hsla>,
    hatch: Option<Hsla>,
    text_color: Option<Hsla>,
    border_t: Option<f32>,
    border_r: Option<f32>,
    border_b: Option<f32>,
    border_l: Option<f32>,
    border_color: Option<Hsla>,
    pub rounded: Option<f32>,
    text_size: Option<f32>,
    line_height: Option<f32>,
    weight: Option<f32>,
    pub mono: bool,
    pub truncate: bool,
    nowrap: bool,
    clip: bool,
    opacity: Option<f32>,
}

fn length(value: f32) -> Pixels {
    px(value.clamp(-MAX_LENGTH, MAX_LENGTH))
}

impl Style {
    pub fn apply(&self, mut element: Div) -> Div {
        macro_rules! set {
            ($($field:ident => $method:ident($convert:expr)),* $(,)?) => {
                $(if let Some(value) = self.$field {
                    element = element.$method($convert(value));
                })*
            };
        }
        set! {
            w => w(Length::from), h => h(Length::from),
            min_w => min_w(Length::from), min_h => min_h(Length::from),
            max_w => max_w(Length::from), max_h => max_h(Length::from),
            left => left(Length::from), right => right(Length::from),
            top => top(Length::from), bottom => bottom(Length::from),
            pt => pt(length), pr => pr(length), pb => pb(length), pl => pl(length),
            mt => mt(length), ml => ml(length),
            border_t => border_t(length), border_r => border_r(length),
            border_b => border_b(length), border_l => border_l(length),
            border_color => border_color(std::convert::identity),
            rounded => rounded(length),
            text_color => text_color(std::convert::identity),
            text_size => text_size(|size: f32| px(size.clamp(6., 96.))),
            line_height => line_height(|height: f32| px(height.clamp(6., 128.))),
            weight => font_weight(|weight: f32| FontWeight(weight.clamp(100., 900.))),
            opacity => opacity(|opacity: f32| opacity.clamp(0., 1.)),
            bg => bg(std::convert::identity),
            hatch => bg(|color: Hsla| pattern_slash(color, 1., 5.)),
        }
        element = match self.align {
            Some(Align::Start) => element.items_start(),
            Some(Align::Center) => element.items_center(),
            Some(Align::End) => element.items_end(),
            Some(Align::Baseline) => element.items_baseline(),
            Some(Align::Between) | None => element,
        };
        element = match self.justify {
            Some(Align::Start) => element.justify_start(),
            Some(Align::Center) => element.justify_center(),
            Some(Align::End) => element.justify_end(),
            Some(Align::Between) => element.justify_between(),
            Some(Align::Baseline) | None => element,
        };
        element
            .when(self.absolute, |element| element.absolute())
            .when(self.grow, |element| element.flex_1().min_w_0())
            .when(self.fixed, |element| element.flex_none())
            .when(self.clip, |element| element.overflow_hidden())
            .when(self.nowrap, |element| element.whitespace_nowrap())
            .when(self.truncate, |element| element.truncate())
    }

    pub fn icon_color(&self) -> Option<Hsla> {
        self.text_color
    }

    pub fn hover(&self, element: Stateful<Div>) -> Stateful<Div> {
        match self.hover_bg {
            Some(color) => element.hover(move |style| style.bg(color)),
            None => element,
        }
    }
}

/// Coordinates are in the drawing's own `view` units and stretch to fill the
/// element. Stroke widths, dashes and radii stay in pixels.
#[derive(Deserialize)]
pub struct Drawing {
    view: [f32; 2],
    ops: Vec<Op>,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Op {
    Gradient {
        at: [f32; 4],
        angle: f32,
        from: Hsla,
        to: Hsla,
    },
    Rect {
        at: [f32; 4],
        color: Hsla,
        #[serde(default)]
        radius: f32,
        #[serde(default)]
        hatch: bool,
    },
    Line {
        points: Vec<f32>,
        color: Hsla,
        width: f32,
        dash: Option<[f32; 2]>,
    },
    Area {
        points: Vec<f32>,
        color: Hsla,
    },
    Dot {
        at: [f32; 2],
        color: Hsla,
        radius: f32,
    },
}

impl Drawing {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            self.view.iter().all(|side| side.is_finite() && *side > 0.),
            "A canvas needs a positive size"
        );
        ensure!(self.ops.len() <= MAX_OPS, "Canvas has too many shapes");
        let mut coordinates = 0;
        for op in &self.ops {
            if let Op::Line { points, .. } | Op::Area { points, .. } = op {
                ensure!(points.len() % 2 == 0, "Canvas points must be x, y pairs");
                coordinates += points.len();
            }
        }
        ensure!(coordinates <= MAX_COORDINATES, "Canvas has too many points");
        Ok(())
    }

    pub fn element(self: &Arc<Self>) -> AnyElement {
        let drawing = self.clone();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| drawing.paint(bounds, window),
        )
        .size_full()
        .into_any_element()
    }

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let scale = [
            bounds.size.width.as_f32() / self.view[0],
            bounds.size.height.as_f32() / self.view[1],
        ];
        let place = |x: f32, y: f32| bounds.origin + point(px(x * scale[0]), px(y * scale[1]));
        for op in &self.ops {
            match op {
                Op::Gradient { at: [x, y, w, h], angle, from, to } => {
                    let area = Bounds::new(place(*x, *y), size(px(w * scale[0]), px(h * scale[1])));
                    let background = gpui::linear_gradient(
                        *angle,
                        gpui::linear_color_stop(*from, 0.),
                        gpui::linear_color_stop(*to, 1.),
                    );
                    window.paint_quad(fill(area, background));
                }
                Op::Rect {
                    at: [x, y, w, h],
                    color,
                    radius,
                    hatch,
                } => {
                    let area = Bounds::new(place(*x, *y), size(px(w * scale[0]), px(h * scale[1])));
                    let background = if *hatch {
                        pattern_slash(*color, 1., 5.)
                    } else {
                        (*color).into()
                    };
                    window.paint_quad(fill(area, background).corner_radii(px(*radius)));
                }
                Op::Dot { at, color, radius } => {
                    let center = place(at[0], at[1]);
                    let radius = px(radius.clamp(0., 64.));
                    let area = Bounds::new(
                        center - point(radius, radius),
                        size(radius * 2., radius * 2.),
                    );
                    window.paint_quad(quad(
                        area,
                        radius,
                        *color,
                        px(0.),
                        gpui::transparent_black(),
                        Default::default(),
                    ));
                }
                Op::Line {
                    points,
                    color,
                    width,
                    dash,
                } => {
                    let mut path = PathBuilder::stroke(px(width.clamp(0.25, 32.)));
                    if let Some(dash) = dash {
                        path = path.dash_array(&dash.map(|part| px(part.clamp(1., 64.))));
                    }
                    paint_path(path, points, place, *color, false, window);
                }
                Op::Area { points, color } => {
                    paint_path(PathBuilder::fill(), points, place, *color, true, window);
                }
            }
        }
    }
}

fn paint_path(
    mut path: PathBuilder,
    points: &[f32],
    place: impl Fn(f32, f32) -> Point<Pixels>,
    color: Hsla,
    close: bool,
    window: &mut Window,
) {
    if points.len() < 4 {
        return;
    }
    for (index, pair) in points.chunks_exact(2).enumerate() {
        let position = place(pair[0], pair[1]);
        if index == 0 {
            path.move_to(position);
        } else {
            path.line_to(position);
        }
    }
    if close {
        path.close();
    }
    // Degenerate shapes, such as a flat area, have nothing to draw.
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}
