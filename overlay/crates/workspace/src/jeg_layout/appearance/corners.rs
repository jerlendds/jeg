//! Rounded corners for rows, columns and stacks. Square content runs to the
//! container's edge and the desk's color is painted over its corners, so the
//! color must be known and nothing with its own outline may be cut.
use super::{
    super::{
        render::{Body, Plan},
        schema::{Content, Kind, Node},
    },
    paint::{Border, Paint, within},
};
use crate::jeg_panes::PaneLook;
use anyhow::Result;
use gpui::{
    AnyElement, App, Bounds, Hsla, PathBuilder, Pixels, Window, WindowBackgroundAppearance, canvas,
    point, px,
};
use serde::{Deserialize, Serialize};
use ui::prelude::*;

const MAX_RADIUS: f32 = 13.;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Corners {
    /// Top left, top right, bottom right, bottom left.
    radii: [f32; 4],
    /// The color behind the container.
    outside: Paint,
}

#[derive(Clone, Copy)]
struct Corner {
    right: bool,
    bottom: bool,
}

const CORNERS: [Corner; 4] = [
    Corner {
        right: false,
        bottom: false,
    },
    Corner {
        right: true,
        bottom: false,
    },
    Corner {
        right: true,
        bottom: true,
    },
    Corner {
        right: false,
        bottom: true,
    },
];

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Cut {
    radii: [f32; 4],
    pub(crate) outside: Hsla,
    line: Option<Line>,
}

/// A border that turns with the curve.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub width: f32,
    pub color: Hsla,
    /// What is behind a translucent line.
    pub behind: Option<Hsla>,
}

impl Corners {
    pub(crate) fn validate(&self) -> Result<()> {
        self.radii
            .into_iter()
            .try_for_each(|radius| within("corner radius", Some(radius), 256.))
    }

    pub(crate) fn is_square(&self) -> bool {
        self.radii == [0.; 4]
    }

    /// The covers to paint, if their color can match what is behind them.
    pub(crate) fn covers(&self, cx: &App) -> Option<Cut> {
        let outside = self.outside.resolve(cx);
        let is_solid = outside.is_opaque()
            && cx.theme().window_background_appearance() == WindowBackgroundAppearance::Opaque;
        (is_solid && !self.is_square()).then(|| Cut {
            radii: self.radii.map(|radius| radius.min(MAX_RADIUS)),
            outside,
            line: None,
        })
    }

    /// The cut to paint, or `None` where it would look broken.
    pub(in super::super) fn cut(&self, plan: &Plan, cx: &App) -> Option<Cut> {
        let cut = self.covers(cx)?;
        if has_outline(&plan.node, cx) {
            return None;
        }
        let padding = padding(&plan.node);
        CORNERS
            .into_iter()
            .zip(cut.radii)
            .all(|(corner, radius)| {
                radius == 0.
                    || inside(plan, corner)
                        .is_none_or(|child| is_clear(child, corner, padding, radius, cx))
            })
            .then_some(cut)
    }
}

fn padding(node: &Node) -> [f32; 2] {
    node.padding.map_or([0.; 2], |padding| padding.axes())
}

fn has_outline(node: &Node, cx: &App) -> bool {
    let focus = node.focus.as_ref().map(|focus| &focus.border);
    node.radius.is_some_and(|radius| radius > 0.)
        || node.shadow.is_some()
        || [node.border.as_ref(), focus]
            .into_iter()
            .flatten()
            .any(|border| border.is_visible(cx))
}

/// The child that reaches a corner of its container.
fn inside(plan: &Plan, corner: Corner) -> Option<&Plan> {
    match &plan.body {
        Body::Axis(children) => {
            let at_end = match plan.node.kind {
                Kind::Row => corner.right,
                _ => corner.bottom,
            };
            if at_end {
                children.last()
            } else {
                children.first()
            }
        }
        // The header, which has no outline, takes the top corners.
        Body::Stack { selected, .. } => selected.as_deref().filter(|_| corner.bottom),
        _ => None,
    }
}

/// Whether a square corner at this `[y, x]` inset lies outside the curve.
fn is_cut([y, x]: [f32; 2], radius: f32) -> bool {
    let (y, x) = (radius - y, radius - x);
    y > 0. && x > 0. && y * y + x * x > radius * radius
}

fn is_clear(plan: &Plan, corner: Corner, inset: [f32; 2], radius: f32, cx: &App) -> bool {
    if !is_cut(inset, radius) {
        return true;
    }
    let node = &plan.node;
    if has_outline(node, cx) {
        return false;
    }
    let [y, x] = padding(node);
    let inset = [inset[0] + y, inset[1] + x];
    if let Some(Content::Editor {
        pane: Some(pane), ..
    }) = &node.content
    {
        return is_pane_clear(pane, inset, radius, cx);
    }
    inside(plan, corner).is_none_or(|child| is_clear(child, corner, inset, radius, cx))
}

/// Square pane frames along the edge are cut with it. Rounded and inset ones
/// would lose part of their outline.
fn is_pane_clear(pane: &PaneLook, [y, x]: [f32; 2], radius: f32, cx: &App) -> bool {
    let gap = pane.gap.unwrap_or(0.) / 2.;
    let [y, x] = [y + gap, x + gap];
    if !is_cut([y, x], radius) {
        return true;
    }
    let mut lines = [&pane.border, &pane.focus]
        .into_iter()
        .flatten()
        .filter(|line| line.is_visible(cx))
        .peekable();
    let is_inset = y > 0. || x > 0.;
    if pane.radius.is_some_and(|radius| radius > 0.) || (is_inset && lines.peek().is_some()) {
        return false;
    }
    let has_solid_frame = pane
        .background
        .as_ref()
        .is_some_and(|fill| fill.is_opaque(cx));
    let is_opaque = |line: &Border| line.color.resolve(cx).is_opaque();
    has_solid_frame || lines.all(is_opaque)
}

impl Cut {
    pub(crate) fn with_line(self, line: Option<Line>) -> Self {
        Self { line, ..self }
    }

    pub(crate) fn wrap(self, body: AnyElement) -> AnyElement {
        div()
            .relative()
            .size_full()
            .child(body)
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| self.paint(bounds, window),
                )
                .absolute()
                .inset_0()
                .size_full(),
            )
            .into_any_element()
    }

    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        /// Where a cubic curve's handles go to draw a quarter circle.
        const HANDLE: f32 = 0.447_715_2;
        let limit = bounds.size.width.min(bounds.size.height) / 2.;
        for (corner, radius) in CORNERS.into_iter().zip(self.radii) {
            let radius = px(radius).min(limit);
            if radius <= px(0.) {
                continue;
            }
            let (x, dx) = if corner.right {
                (bounds.right(), -radius)
            } else {
                (bounds.left(), radius)
            };
            let (y, dy) = if corner.bottom {
                (bounds.bottom(), -radius)
            } else {
                (bounds.top(), radius)
            };
            let mut path = PathBuilder::fill();
            path.move_to(point(x, y));
            path.line_to(point(x + dx, y));
            path.cubic_bezier_to(
                point(x, y + dy),
                point(x + dx * HANDLE, y),
                point(x, y + dy * HANDLE),
            );
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, self.outside);
            }

            let Some(line) = &self.line else { continue };
            // The inner edge of the line is an arc around the same center.
            let width = px(line.width).min(radius);
            let (in_x, in_y) = (dx.signum() * width, dy.signum() * width);
            let (inner_x, inner_y) = (dx - in_x, dy - in_y);
            for color in line.behind.into_iter().chain([line.color]) {
                let mut path = PathBuilder::fill();
                path.move_to(point(x + dx, y));
                path.cubic_bezier_to(
                    point(x, y + dy),
                    point(x + dx * HANDLE, y),
                    point(x, y + dy * HANDLE),
                );
                path.line_to(point(x + in_x, y + dy));
                path.cubic_bezier_to(
                    point(x + dx, y + in_y),
                    point(x + in_x, y + in_y + inner_y * HANDLE),
                    point(x + in_x + inner_x * HANDLE, y + in_y),
                );
                path.close();
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            }
        }
    }
}
