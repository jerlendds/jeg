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
    WindowMouseMove,
    WindowMouseUp,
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

#[derive(Deserialize)]
struct FocusRequest {
    id: usize,
    revision: usize,
}

#[derive(Default, Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Button {
    #[default]
    Left,
    Middle,
    Right,
    Back,
    Forward,
}
fn button_name(button: MouseButton) -> &'static str {
    match button {
        MouseButton::Left => "left",
        MouseButton::Right => "right",
        MouseButton::Middle => "middle",
        MouseButton::Navigate(gpui::NavigationDirection::Back) => "back",
        MouseButton::Navigate(gpui::NavigationDirection::Forward) => "forward",
    }
}

impl Button {
    fn native(self) -> MouseButton {
        match self {
            Self::Left => MouseButton::Left,
            Self::Right => MouseButton::Right,
            Self::Middle => MouseButton::Middle,
            Self::Back => MouseButton::Navigate(gpui::NavigationDirection::Back),
            Self::Forward => MouseButton::Navigate(gpui::NavigationDirection::Forward),
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Bindings {
    listeners: BTreeMap<Event, usize>,
    focus_target: bool,
    focus_handle: Option<FocusRequest>,
    pub(super) stop: bool,
    down: Button,
    up: Button,
    window_up: Button,
    paths: Option<Vec<std::path::PathBuf>>,
    machine: Option<String>,
    scroll: bool,
    target: Option<Target>,
    extent: Option<f32>,
    row_top: Option<f32>,
    horizontal_extent: Option<f32>,
    row_left: Option<f32>,
}

#[derive(Default)]
pub(super) struct Registry {
    focus: BTreeMap<usize, (gpui::FocusHandle, usize)>,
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

    pub(super) fn has_scroll(&self) -> bool {
        !self.handles.is_empty()
    }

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

    pub(super) fn reconcile(
        &mut self,
        node: &Node,
        window: &mut Window,
        cx: &mut Context<ModView>,
    ) {
        let mut focus = std::mem::take(&mut self.focus);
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
                if let Some(request) = &bindings.focus_handle {
                    let (handle, revision) = focus
                        .remove(&request.id)
                        .unwrap_or_else(|| (cx.focus_handle(), 0));
                    if request.revision > revision {
                        window.focus(&handle, cx);
                    }
                    self.focus.insert(request.id, (handle, request.revision));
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
        // Keep hidden scroll areas within the same budget as mounted ones.
        for (key, handle) in old
            .into_iter()
            .take(64usize.saturating_sub(self.handles.len()))
        {
            self.handles.insert(key, handle);
        }
    }
}

impl Bindings {
    pub(super) fn validate(&self, key: &str) -> anyhow::Result<()> {
        if let Some(paths) = &self.paths {
            anyhow::ensure!(
                !key.is_empty()
                    && paths.iter().all(|p| p.is_absolute())
                    && super::files::drop_paths(paths).is_some(),
                "Invalid drag paths"
            );
        }
        anyhow::ensure!(
            (!key.is_empty() || (!self.scroll && !self.focus_target && self.listeners.is_empty()))
                && self.listeners.values().all(|i| *i < 512)
                && [
                    self.extent,
                    self.row_top,
                    self.horizontal_extent,
                    self.row_left
                ]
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
            .when_some(self.horizontal_extent, |el, w| el.w(px(w)).h_full())
            .when_some(self.row_left, |el, x| el.left(px(x)))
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
        if let Some(paths) = &self.paths {
            el = el.on_drag(
                terminal_view::ModPaths {
                    paths: paths.clone(),
                    machine: self.machine.clone(),
                },
                |_, _, _, cx| cx.new(|_| gpui::Empty),
            );
        }
        if let Some(request) = &self.focus_handle
            && let Some((handle, _)) = registry.focus.get(&request.id)
        {
            el = el.track_focus(handle).tab_index(0).tab_stop(true);
        } else if self.focus_target {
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
        let stop = self.stop;
        // Share one measurement across pointer listeners for this element.
        let bounds = std::rc::Rc::new(std::cell::Cell::new(gpui::Bounds::<gpui::Pixels>::default()));
        if self.listeners.keys().any(|event| matches!(event, Event::MouseDown | Event::MouseUp | Event::MouseMove)) {
            let measured = bounds.clone();
            el = el.child(gpui::canvas(|_, _, _| (), move |rect, _, _, _| measured.set(rect))
                .absolute().inset_0().size_full());
        }
        for (&event, &index) in &self.listeners {
            let bounds = bounds.clone();
            let dispatch = move |view: &mut ModView,
                                 payload: Value,
                                 window: &mut Window,
                                 cx: &mut Context<ModView>| {
                if stop {
                    cx.stop_propagation();
                }
                view.element_event(index, generation, payload, window, cx);
            };
            macro_rules! listen {
                ($e:ident: $ty:ty, $body:expr) => {
                    cx.listener(move |view, $e: &$ty, window, cx| dispatch(view, $body, window, cx))
                };
            }
            macro_rules! mouse {
                ($e:ident: $ty:ty, $name:literal)=>{listen!($e: $ty, {
                    let rect = bounds.get();
                    let local = $e.position - rect.origin;
                    json!({"type":$name,"x":f32::from($e.position.x),"y":f32::from($e.position.y),
                        "localX":f32::from(local.x),"localY":f32::from(local.y),
                        "width":f32::from(rect.size.width),"height":f32::from(rect.size.height)})
                })};
            }
            el=match event {
                Event::MouseDown=>el.on_mouse_down(self.down.native(),mouse!(e: gpui::MouseDownEvent, "mouse_down")),
                Event::MouseUp=>el.on_mouse_up(self.up.native(),mouse!(e: gpui::MouseUpEvent, "mouse_up")),
                Event::MouseMove=>el.on_mouse_move(mouse!(e: gpui::MouseMoveEvent, "mouse_move")),
                Event::Hover=>el.on_hover(listen!(e: bool, json!({"type":"hover","inside":e}))),
                Event::KeyDown=>el.on_key_down(listen!(e: gpui::KeyDownEvent, json!({"type":"key_down","key":e.keystroke.key}))),
                Event::KeyUp=>el.on_key_up(listen!(e: gpui::KeyUpEvent, json!({"type":"key_up","key":e.keystroke.key}))),
                Event::Pinch=>el.on_pinch(listen!(e: gpui::PinchEvent, json!({"type":"pinch","delta":e.delta,"x":f32::from(e.position.x),"y":f32::from(e.position.y)}))),
                Event::Wheel=>el.on_scroll(cx.listener(move |view,e: &gpui::ScrollEvent,window,cx|{
                    let delta=e.delta.pixel_delta(window.line_height());
                    dispatch(view, json!({
                        "type": "wheel",
                        "x": f32::from(e.position.x),
                        "y": f32::from(e.position.y),
                        "deltaX": f32::from(delta.x),
                        "deltaY": f32::from(delta.y),
                        "control": e.modifiers.control,
                        "shift": e.modifiers.shift,
                        "alt": e.modifiers.alt,
                        "platform": e.modifiers.platform,
                        "function": e.modifiers.function,
                    }), window, cx)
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
                Event::WindowMouseMove | Event::WindowMouseUp => {
                    let weak = cx.weak_entity();
                    let button = self.window_up.native();
                    el.child(gpui::canvas(|_,_,_| (), move |bounds, _, window, _| {
                        let observe = move |position: gpui::Point<gpui::Pixels>, pressed: Option<MouseButton>, window: &mut Window, cx: &mut gpui::App| {
                            let local = position - bounds.origin;
                            let mut payload = json!({"x":f32::from(position.x), "y":f32::from(position.y),
                                "local_position":{"x":f32::from(local.x), "y":f32::from(local.y)}});
                            if event == Event::WindowMouseMove {
                                payload["type"] = json!("window_mouse_move");
                                payload["pressed_button"] = json!(pressed.map(button_name));
                            } else {
                                payload["type"] = json!("window_mouse_up");
                                payload["button"] = json!(button_name(button));
                            }
                            // Observers never consume the underlying gesture.
                            weak.update(cx, |view, cx| view.element_event(index, generation, payload, window, cx)).ok();
                        };
                        if event == Event::WindowMouseMove {
                            window.on_mouse_event(move |e: &gpui::MouseMoveEvent, phase, window, cx| {
                                if phase == gpui::DispatchPhase::Capture {
                                    observe(e.position, e.pressed_button, window, cx);
                                }
                            });
                        } else {
                            window.on_mouse_event(move |e: &gpui::MouseUpEvent, phase, window, cx| {
                                if phase == gpui::DispatchPhase::Capture && e.button == button {
                                    observe(e.position, None, window, cx);
                                }
                            });
                        }
                    }).absolute().size_full())
                }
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
