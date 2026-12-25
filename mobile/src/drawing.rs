//! Mobile implementation of the shared gpui-kit canvas operations.
use gpui::{
    fill, pattern_slash, point, px, quad, size, Bounds, Hsla, PathBuilder, Pixels, Point, Window,
};
use serde::Deserialize;

/// Coordinates are in the drawing's own `view` units and stretch to fill the
/// element. Stroke widths, dashes and radii stay in pixels.
#[derive(Clone, Deserialize)]
pub struct Drawing {
    pub view: [f32; 2],
    ops: Vec<Op>,
}

#[derive(Clone, Deserialize)]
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
    pub fn validate(&self) -> Result<(), String> {
        let valid = |n: &f32| n.is_finite() && n.abs() <= 65536.;
        if !self.view.iter().all(|n| valid(n) && *n >= 1.) || self.ops.len() > 4096 {
            return Err("Invalid canvas dimensions or operation count".into());
        }
        let mut count = 0;
        for op in &self.ops {
            let good = match op {
                Op::Line { points, .. } | Op::Area { points, .. } => {
                    count += points.len();
                    points.len() % 2 == 0 && points.iter().all(valid)
                }
                Op::Gradient { at, .. } | Op::Rect { at, .. } => {
                    at.iter().all(valid) && at[2] >= 0. && at[3] >= 0.
                }
                Op::Dot { at, .. } => at.iter().all(valid),
            };
            if !good || count > 16384 {
                return Err("Invalid canvas geometry".into());
            }
        }
        Ok(())
    }

    pub fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let scale = [
            f32::from(bounds.size.width) / self.view[0],
            f32::from(bounds.size.height) / self.view[1],
        ];
        let place = |x: f32, y: f32| bounds.origin + point(px(x * scale[0]), px(y * scale[1]));
        for op in &self.ops {
            match op {
                Op::Gradient {
                    at: [x, y, w, h],
                    angle,
                    from,
                    to,
                } => {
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
                    window.paint_quad(
                        fill(area, background).corner_radii(px(radius.clamp(0., 1024.))),
                    );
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
