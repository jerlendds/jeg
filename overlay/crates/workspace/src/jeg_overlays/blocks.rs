use super::{Layouts, scope, snap};
use crate::jeg_layout::Node;
use gpui::{
    AnyElement, App, BorrowAppContext as _, DragMoveEvent, SharedString, Window, canvas, px,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Instant,
};
use ui::prelude::*;

#[derive(Default)]
struct State {
    viewport: Cell<[f32; 2]>,
    order: RefCell<Vec<String>>,
    measured: RefCell<std::collections::BTreeMap<String, [f32; 2]>>,
    drawers: RefCell<std::collections::BTreeMap<String, Drawer>>,
}
struct Drawer {
    hovered: bool,
    reveal: f32,
    last: Instant,
}

pub(in crate::jeg_layout) struct Scene {
    layout: String,
    state: Rc<State>,
}

struct Move {
    layout: String,
    id: String,
    start: Cell<[f32; 2]>,
}

impl Scene {
    pub(in crate::jeg_layout) fn new(
        layout: &str,
        owner: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let key = SharedString::from(format!("jeg-floats-{layout}:{owner}"));
        let state = window.use_keyed_state(key, cx, |_, _| Rc::<State>::default());
        let state = state.read(cx).clone();
        let now = Instant::now();
        for drawer in state.drawers.borrow_mut().values_mut() {
            let target = if drawer.hovered { 1. } else { 0. };
            let step = now.duration_since(drawer.last).as_secs_f32() / 0.16;
            drawer.last = now;
            drawer.reveal += (target - drawer.reveal).clamp(-step, step);
            if drawer.reveal != target {
                window.request_animation_frame();
            }
        }
        Self {
            layout: layout.into(),
            state,
        }
    }

    pub(in crate::jeg_layout) fn render(
        self,
        mut blocks: Vec<(Node, AnyElement)>,
        cx: &App,
    ) -> Vec<AnyElement> {
        if blocks.is_empty() {
            return Vec::new();
        }
        let state = self.state.clone();
        let mut result = vec![
            canvas(
                move |bounds, window, _| {
                    let size = [bounds.size.width.as_f32(), bounds.size.height.as_f32()];
                    if state.viewport.replace(size) != size {
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full()
            .into_any_element(),
        ];
        let order = self.state.order.borrow();
        blocks.sort_by_key(|(node, _)| {
            order
                .iter()
                .position(|id| id == &node.id)
                .map_or(0, |i| i + 1)
        });
        for (node, body) in blocks {
            let spec = node.floating.unwrap();
            let id = node.id.clone();
            let viewport = self.state.viewport.get();
            let saved = cx
                .global::<Layouts>()
                .saved
                .clicks
                .get(&self.layout)
                .and_then(|clicks| clicks.get(&id))
                .and_then(|click| click.placement)
                .filter(|(_, old)| *old == spec)
                .map(|(point, _)| point);
            let reveal = self
                .state
                .drawers
                .borrow()
                .get(&id)
                .map_or(0., |d| d.reveal);
            let [width, height] = self
                .state
                .measured
                .borrow()
                .get(&id)
                .copied()
                .unwrap_or_default();
            let width = spec.width.unwrap_or(width);
            let height = spec.height.unwrap_or(height);
            let [x, y] = spec.origin(viewport, [width, height], saved, reveal);
            let measure = self.state.clone();
            let key = id.clone();
            let raise = self.state.clone();
            let raised = id.clone();
            let mut card = v_flex()
                .id(SharedString::from(format!("float-{id}")))
                .absolute()
                .left(px(x))
                .top(px(y))
                .max_w(px(viewport[0]))
                .max_h(px(viewport[1]))
                .when_some(spec.width, |card, width| card.w(px(width)))
                .when_some(spec.height, |card, height| card.h(px(height)))
                .when(spec.width.is_none() || spec.height.is_none(), |card| {
                    // Keep placement independent of content measurement. Moving a
                    // drawer offscreen must not change its available width.
                    card.border_1()
                        .border_color(cx.theme().colors().border)
                        .rounded_md()
                        .shadow_md()
                        .py(px(5.))
                        .child(
                            canvas(
                                move |bounds, window, _| {
                                    let size =
                                        [bounds.size.width.as_f32(), bounds.size.height.as_f32()];
                                    if measure.measured.borrow_mut().insert(key, size) != Some(size)
                                    {
                                        window.request_animation_frame();
                                    }
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .size_full(),
                        )
                })
                .overflow_hidden()
                .occlude()
                .bg(cx.theme().colors().elevated_surface_background);
            // Paint a transparent hitbox last. A terminal or editor can occlude
            // the parent hitbox. Never consume a press, drag, or scroll here.
            let mut probe = div()
                .id("float-probe")
                .absolute()
                .inset_0()
                .capture_any_mouse_down(move |_, window, _| {
                    let mut order = raise.order.borrow_mut();
                    order.retain(|i| i != &raised);
                    order.push(raised.clone());
                    window.refresh();
                });
            if spec.peek.is_some() {
                let hover = self.state.clone();
                probe = probe.on_hover(move |inside, window, _| {
                    let mut drawers = hover.drawers.borrow_mut();
                    let now = Instant::now();
                    let d = drawers.entry(id.clone()).or_insert(Drawer {
                        hovered: false,
                        reveal: 0.,
                        last: now,
                    });
                    d.hovered = *inside;
                    d.last = now;
                    window.refresh();
                });
            } else {
                let layout = self.layout.clone();
                let drag = Move {
                    layout: layout.clone(),
                    id: id.clone(),
                    start: Cell::default(),
                };
                card = card
                    .child(
                        div()
                            .id("handle")
                            .flex_none()
                            .cursor_grab()
                            .px_2()
                            .py_1()
                            .child(Label::new(node.label().to_owned()).truncate())
                            .on_drag(drag, move |drag, _, window, cx| {
                                let p = window.mouse_position();
                                drag.start.set([p.x.as_f32() - x, p.y.as_f32() - y]);
                                cx.new(|_| gpui::Empty)
                            }),
                    )
                    .on_drag_move(move |event: &DragMoveEvent<Move>, window, cx| {
                        let drag = event.drag(cx);
                        if drag.layout != layout
                            || drag.id != id
                            || scope(cx).as_ref() != Some(&layout)
                        {
                            return;
                        }
                        let [dx, dy] = drag.start.get();
                        let p = window.mouse_position();
                        let point = [
                            snap(p.x.as_f32() - dx, viewport[0] - width),
                            snap(p.y.as_f32() - dy, viewport[1] - height),
                        ];
                        cx.update_global::<Layouts, _>(|layouts, _| {
                            layouts
                                .saved
                                .clicks
                                .entry(layout.clone())
                                .or_default()
                                .entry(id.clone())
                                .or_default()
                                .placement = Some((point, spec));
                        });
                        Layouts::schedule_save(cx);
                    });
            }
            result.push(
                card.child(
                    div()
                        .when(spec.height.is_some(), |body| body.flex_1())
                        .min_h_0()
                        .overflow_hidden()
                        .child(body),
                )
                .child(probe)
                .into_any_element(),
            );
        }
        result
    }
}
