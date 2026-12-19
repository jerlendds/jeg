//! Per-view native state and the allowlist for element listeners.
use super::{ModDrag, ModView, Node};
use gpui::{Context, Div, MouseButton, ScrollHandle, Stateful, Window, point, prelude::*, px};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Deserialize, Ord, PartialOrd, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Event {
    MouseDown,
    MouseUp,
    MouseMove,
    Hover,
    KeyDown,
    KeyUp,
    Drop,
    Wheel,
    Pinch,
    Size,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Target {
    Item { item: usize },
    Position { x: f32, y: f32 },
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Bindings {
    listeners: BTreeMap<Event, usize>,
    focus_target: bool,
    scroll: bool,
    target: Option<Target>,
    extent: Option<f32>,
    row_top: Option<f32>,
}

#[derive(Default)]
pub(super) struct Registry {
    handles: BTreeMap<String, ScrollHandle>,
    sizes: BTreeMap<String, gpui::Size<gpui::Pixels>>,
    budget: Option<(Instant, u32)>,
    pub(super) escape: Option<gpui::Subscription>,
    pub(super) activation: Option<gpui::Subscription>,
}

impl Registry {
    pub(super) fn allow(&mut self) -> bool {
        let (start, count) = self.budget.get_or_insert_with(|| (Instant::now(), 0));
        if start.elapsed() >= Duration::from_secs(1) {
            *start = Instant::now();
            *count = 0;
        }
        *count += 1;
        *count <= 240
    }

    pub(super) fn has_scroll(&self) -> bool { !self.handles.is_empty() }

    pub(super) fn metrics(&self) -> String {
        let mut values = serde_json::Map::new();
        for (id, h) in &self.handles {
            let p = h.offset();
            let max = h.max_offset();
            let size = h.bounds().size;
            values.insert(
                id.clone(),
                json!({"x":f32::from(-p.x),"y":f32::from(-p.y),
                "maxX":f32::from(max.x),"maxY":f32::from(max.y),
                "width":f32::from(size.width),"height":f32::from(size.height)}),
            );
        }
        Value::Object(values).to_string()
    }

    pub(super) fn reconcile(&mut self, node: &Node) {
        let mut old = std::mem::take(&mut self.handles);
        let mut sizes = std::mem::take(&mut self.sizes);
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            if let Node::Element {
                key,
                bindings,
                children,
                ..
            } = node
            {
                stack.extend(children);
                if bindings.listeners.contains_key(&Event::Size)
                    && let Some(size) = sizes.remove(key)
                {
                    self.sizes.insert(key.clone(), size);
                }
                if bindings.scroll {
                    let handle = old.remove(key).unwrap_or_default();
                    match bindings.target {
                        Some(Target::Item { item }) => handle.scroll_to_item(item),
                        Some(Target::Position { x, y }) => handle.set_offset(point(px(-x), px(-y))),
                        None => {}
                    }
                    self.handles.insert(key.clone(), handle);
                }
            }
        }
    }
}

impl Bindings {
    pub(super) fn validate(&self, key: &str) -> anyhow::Result<()> {
        anyhow::ensure!(
            (!key.is_empty() || (!self.scroll && !self.focus_target && self.listeners.is_empty()))
                && self.listeners.values().all(|i| *i < 512)
                && [self.extent, self.row_top]
                    .into_iter()
                    .flatten()
                    .all(|n| (0.0..=8000000.).contains(&n))
                && match self.target {
                    Some(Target::Item { item }) => item < 100000,
                    Some(Target::Position { x, y }) =>
                        [x, y].iter().all(|n| (0.0..=8000000.).contains(n)),
                    None => true,
                },
            "Invalid element bindings"
        );
        Ok(())
    }

    pub(super) fn layout(&self, element: Div) -> Div {
        element
            .when_some(self.extent, |el, h| el.h(px(h)).w_full())
            .when_some(self.row_top, |el, y| el.top(px(y)))
    }

    pub(super) fn attach(
        &self,
        mut el: Stateful<Div>,
        key: &str,
        registry: &Registry,
        generation: u64,
        cx: &Context<ModView>,
    ) -> Stateful<Div> {
        if self.focus_target {
            el = el.focusable().tab_index(0).tab_stop(true);
        }
        if self.scroll
            && let Some(handle) = registry.handles.get(key)
        {
            el = el
                .overflow_scroll()
                .track_scroll(handle)
                .on_scroll(cx.listener(|view, _, _, cx| {
                    view.dirty = true;
                    cx.notify();
                }));
        }
        for (&event, &index) in &self.listeners {
            let dispatch = move |view: &mut ModView,
                                 payload: Value,
                                 window: &mut Window,
                                 cx: &mut Context<ModView>| {
                view.element_event(index, generation, payload, window, cx);
            };
            macro_rules! listen {
                ($e:ident: $ty:ty, $body:expr) => {
                    cx.listener(move |view, $e: &$ty, window, cx| dispatch(view, $body, window, cx))
                };
            }
            macro_rules! mouse {
                ($e:ident: $ty:ty, $name:literal)=>{listen!($e: $ty,json!({"type":$name,"x":f32::from($e.position.x),"y":f32::from($e.position.y)}))};
            }
            el=match event {
                Event::MouseDown=>el.on_mouse_down(MouseButton::Left,mouse!(e: gpui::MouseDownEvent, "mouse_down")),
                Event::MouseUp=>el.on_mouse_up(MouseButton::Left,mouse!(e: gpui::MouseUpEvent, "mouse_up")),
                Event::MouseMove=>el.on_mouse_move(mouse!(e: gpui::MouseMoveEvent, "mouse_move")),
                Event::Hover=>el.on_hover(listen!(e: bool, json!({"type":"hover","inside":e}))),
                Event::KeyDown=>el.on_key_down(listen!(e: gpui::KeyDownEvent, json!({"type":"key_down","key":e.keystroke.key}))),
                Event::KeyUp=>el.on_key_up(listen!(e: gpui::KeyUpEvent, json!({"type":"key_up","key":e.keystroke.key}))),
                Event::Pinch=>el.on_pinch(listen!(e: gpui::PinchEvent, json!({"type":"pinch","delta":e.delta,"x":f32::from(e.position.x),"y":f32::from(e.position.y)}))),
                Event::Wheel=>el.on_scroll(cx.listener(move |view,e: &gpui::ScrollEvent,window,cx|{
                    let delta=e.delta.pixel_delta(window.line_height());
                    dispatch(view,json!({"type":"wheel","x":f32::from(e.position.x),"y":f32::from(e.position.y),"deltaX":f32::from(delta.x),"deltaY":f32::from(delta.y)}),window,cx)
                })),
                Event::Drop=>el.on_drop(cx.listener(move |view: &mut ModView,external:&gpui::ExternalPaths,window,cx|{
                    if view.definition.allows(super::Permission::PickFiles)
                        && let Some(paths) = super::files::drop_paths(external.paths())
                    {
                        let p=window.mouse_position();
                        dispatch(view,json!({"type":"drop","paths":paths,"x":f32::from(p.x),"y":f32::from(p.y)}),window,cx);
                    }
                })).on_drop(cx.listener(move |view,drag:&ModDrag,window,cx|{
                    if drag.owner==cx.entity_id() {
                        let p=window.mouse_position();
                        dispatch(view,json!({"type":"drop","x":f32::from(p.x),"y":f32::from(p.y)}),window,cx);
                    }
                })),
                Event::Size=>{
                    let id=key.to_owned();
                    let weak=cx.weak_entity();
                    el.child(gpui::canvas(|_,_,_|(), move |bounds,_,window,_|{
                        window.on_next_frame(move |window,cx|{
                            weak.update(cx, |view,cx|{
                                if generation==view.snapshot_generation && view.elements.sizes.insert(id,bounds.size)!=Some(bounds.size) {
                                    dispatch(view,json!({"type":"size","width":f32::from(bounds.size.width),"height":f32::from(bounds.size.height)}),window,cx);
                                }
                            }).ok();
                        });
                    }).absolute().size_full())
                }
            };
        }
        el
    }
}
