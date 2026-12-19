use super::*;
use workspace::jeg_layout::overlays::{self as saved, Placement};

pub(super) use saved::Options;
use saved::{Entry, Kind, Stack};

struct Card {
    card: Entity<FloatingMod>,
    focus: FocusHandle,
    previous: Option<FocusHandle>,
}

#[derive(Default)]
pub(super) struct Layer {
    entries: Stack<EntityId, Card>,
    layout: Option<String>,
    generation: Option<u64>,
}

pub(super) fn layer(workspace: &Workspace, cx: &App) -> Option<Entity<Layer>> {
    Some(workspace.panel::<ModsPanel>(cx)?.read(cx).overlays.clone())
}

pub(super) fn register(
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let Some(layer) = layer(workspace, cx) else {
        return;
    };
    // The existing workspace hook owns the one full-size compositor. Notify
    // visibility subscribers when a covered copy comes back to the front.
    cx.observe(&layer, |_, _, cx| cx.notify()).detach();
    workspace.add_floating_view(layer.into(), cx);
    let registry = cx.global::<Mods>().0.clone();
    cx.observe_in(&registry, window, |workspace, _, window, cx| {
        reconcile(workspace, window, cx)
    })
    .detach();
    saved::observe_in(window, cx, reconcile);
    cx.defer_in(window, reconcile);
}

fn reconcile(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some(layer) = layer(workspace, cx) else {
        return;
    };
    let scope = saved::scope(cx);
    let registry = cx.global::<Mods>().0.clone();
    let generation = registry.read(cx).generation;
    if layer.read(cx).layout == scope && layer.read(cx).generation == Some(generation) {
        return;
    }
    layer.update(cx, |layer, cx| {
        if layer.layout != scope {
            for i in (0..layer.entries.nodes.len()).rev() {
                if layer.entries.nodes[i].kind == Kind::Window {
                    layer.remove(i, false, window, cx);
                }
            }
            layer.layout = scope;
        }
        layer.generation = Some(generation);
    });
    for placement in saved::placements(cx)
        .to_vec()
        .into_iter()
        .filter(|p| p.reopen)
    {
        if !registry
            .read(cx)
            .mods
            .get(&placement.owner)
            .is_some_and(|definition| definition.allows(Permission::OpenView))
            || layer
                .read(cx)
                .entries
                .keyed(&placement.owner, &placement.key)
                .is_some()
        {
            continue;
        }
        let options = Options {
            kind: Kind::Window,
            key: Some(placement.key),
            reopen: true,
            restoring: true,
            ..Default::default()
        };
        if options.valid() {
            let action = OpenContribution {
                id: placement.owner,
                surface: Surface::Overlay,
                generation,
            };
            if let Err(error) = open_view(
                action,
                Value::Null,
                SplitDirection::Right,
                None,
                options,
                workspace,
                window,
                cx,
            ) {
                log::warn!("Could not restore mod window: {error:#}");
            }
        }
    }
}

impl Layer {
    pub(super) fn visible(&self, id: EntityId) -> bool {
        self.entries.visible(id)
    }

    fn remove(
        &mut self,
        index: usize,
        explicit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entry = self.entries.nodes.remove(index);
        if explicit
            && let (Some(layout), Some(key)) = (&self.layout, entry.key)
            && let Some(mut record) = saved::placements(cx)
                .iter()
                .find(|p| p.owner == entry.owner && p.key == key)
                .cloned()
        {
            record.reopen = false;
            if let Err(error) = saved::remember(layout, record, cx) {
                log::warn!("{error:#}");
            }
        }
        for next in &mut self.entries.nodes {
            if next.node.previous.as_ref().is_some_and(|previous| {
                previous == &entry.node.focus || entry.node.focus.contains(previous, window)
            }) {
                next.node.previous = entry.node.previous.clone();
            }
        }
        if entry.node.focus.is_focused(window) || entry.node.focus.contains_focused(window, cx) {
            if let Some(target) = self
                .entries
                .top()
                .map(|e| &e.node.focus)
                .or(entry.node.previous.as_ref())
            {
                window.focus(target, cx);
            }
        }
        cx.notify();
    }
    pub(super) fn close(
        &mut self,
        owner: &str,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(index) = self.entries.owned(owner, id) else {
            return false;
        };
        self.remove(index, true, window, cx);
        true
    }
}

impl Render for Layer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .relative()
            .children(self.entries.scene().map(|entry| {
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(entry.kind == Kind::Dialog, |d| {
                        d.child(div().absolute().inset_0().occlude().on_any_mouse_down(
                            |_, window, cx| {
                                window.prevent_default();
                                cx.stop_propagation();
                            },
                        ))
                    })
                    .child(entry.node.card.clone())
            }))
    }
}

pub(super) fn mount(
    view: Entity<ModView>,
    options: Options,
    workspace: &Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<()> {
    let layer = layer(workspace, cx).context("No overlay layer")?;
    let owner = view.read(cx).definition.id.clone();
    let id = view.entity_id();
    let mut position = options.anchor;
    let mut persistent = None;
    if let Some(key) = &options.key {
        let layout = saved::scope(cx).context("A saved window needs an active layout")?;
        ensure!(
            layer.read(cx).entries.keyed(&owner, key).is_none(),
            "Window key already open"
        );
        position = saved::placements(cx)
            .iter()
            .find(|p| p.owner == owner && &p.key == key)
            .and_then(|p| p.position);
        let record = Placement {
            owner: owner.clone(),
            key: key.clone(),
            position,
            reopen: options.reopen,
        };
        if !options.restoring {
            saved::remember(&layout, record.clone(), cx)?;
        }
        persistent = Some((layout, record));
    }
    if options.kind == Kind::Window && position.is_none() {
        let index = layer
            .read(cx)
            .entries
            .nodes
            .iter()
            .filter(|e| e.kind == Kind::Window)
            .count();
        let offset = (index % 8) as f32 * 28.;
        position = Some([32. + offset, 48. + offset]);
    }
    let previous = window.focused(cx);
    let card = cx.new(|cx| FloatingMod {
        _title: cx.observe(&view, |_, _, cx| cx.notify()),
        view,
        focus: cx.focus_handle(),
        layer: layer.downgrade(),
        position: position.map(|[x, y]| gpui::point(px(x), px(y))),
        kind: options.kind,
        frameless: options.frameless,
        persistent,
    });
    let focus = card.read(cx).focus.clone();
    layer.update(cx, |layer, cx| {
        if !options.restoring && (options.kind != Kind::Window || layer.entries.top().is_none()) {
            window.focus(&focus, cx);
        }
        layer.entries.nodes.push(Entry {
            id,
            owner,
            node: Card {
                card,
                focus,
                previous,
            },
            kind: options.kind,
            key: options.key,
        });
        cx.notify();
    });
    cx.notify();
    Ok(())
}

struct FloatingMod {
    view: Entity<ModView>,
    focus: FocusHandle,
    layer: WeakEntity<Layer>,
    kind: Kind,
    frameless: bool,
    persistent: Option<(String, Placement)>,
    position: Option<Point<Pixels>>,
    _title: Subscription,
}

impl FloatingMod {
    fn close(&self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.view.entity_id();
        let _ = self.layer.update(cx, |layer, cx| {
            if let Some(index) = layer.entries.nodes.iter().position(|e| e.id == id) {
                layer.remove(index, true, window, cx);
            }
        });
    }
    fn raise(&self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.view.entity_id();
        let _ = self.layer.update(cx, |layer, cx| {
            if layer.entries.raise(id) {
                cx.notify();
            }
        });
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
    }
}
impl FloatingMod {
    fn move_to(&mut self, point: Point<Pixels>, cx: &mut Context<Self>) {
        self.position = Some(point);
        if let Some((layout, record)) = &mut self.persistent {
            record.position = Some([point.x.as_f32(), point.y.as_f32()]);
            if let Err(error) = saved::remember(layout, record.clone(), cx) {
                log::warn!("{error:#}");
            }
        }
        cx.notify();
    }
}
impl Render for FloatingMod {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = self.view.read(cx);
        let title = view.definition.manifest.name.clone();
        let generation = view.snapshot_generation;
        let callback = view
            .script
            .as_ref()
            .is_some_and(|script| script.titlebar_drag);
        let draggable = callback || self.kind == Kind::Window;
        let card = v_flex()
            .id("floating-ui-mod")
            .key_context(super::keymap::context("UiModOverlay", &view.definition.id))
            .track_focus(&self.focus)
            .w(gpui::rems(28.))
            .max_w(window.viewport_size().width * 0.9)
            .max_h(window.viewport_size().height * 0.8)
            .overflow_hidden()
            .occlude()
            .when(!self.frameless, |card| {
                card.rounded_md()
                    .border_1()
                    .border_color(cx.theme().colors().border)
                    .bg(cx.theme().colors().elevated_surface_background)
                    .shadow_lg()
                    .p_3()
                    .gap_2()
            })
            .when(self.kind == Kind::Popup, |card| {
                card.on_mouse_down_out(
                    cx.listener(|overlay, _, window, cx| overlay.close(window, cx)),
                )
            })
            .when(matches!(self.kind, Kind::Popup | Kind::Dialog), |card| {
                card.capture_key_down(cx.listener(|overlay, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" && !event.is_held {
                        cx.stop_propagation();
                        overlay.close(window, cx);
                    }
                }))
            })
            .when(self.kind != Kind::Window, |card| {
                card.on_action(cx.listener(|overlay, _: &menu::Cancel, window, cx| {
                    overlay.close(window, cx);
                }))
            })
            .when(draggable, |card| {
                card.on_drag_move(cx.listener(
                    move |overlay, event: &DragMoveEvent<ModDrag>, _, cx| {
                        let drag = event.drag(cx);
                        if drag.owner != cx.entity_id() {
                            return;
                        }
                        let Some(start) = drag.pointer_start.get() else {
                            return;
                        };
                        let origin = *drag.pane_origin.get_or_init(|| event.bounds.origin);
                        let delta = event.event.position - start;
                        let point = origin + delta;
                        if callback {
                            let weak = cx.weak_entity();
                            overlay.view.update(cx, |view, cx| {
                                view.drag(
                                    event.event.position,
                                    delta,
                                    Some(Box::new(move |cx| {
                                        let _ = weak
                                            .update(cx, |overlay, cx| overlay.move_to(point, cx));
                                    })),
                                    cx,
                                )
                            });
                        } else {
                            overlay.move_to(point, cx);
                        }
                    },
                ))
            })
            .when(!self.frameless, |card| {
                card.child(
                    h_flex()
                        .flex_shrink_0()
                        .justify_between()
                        .gap_2()
                        .child(
                            h_flex()
                                .id("floating-ui-mod-titlebar")
                                .flex_1()
                                .min_w_0()
                                .self_stretch()
                                .child(Label::new(title).truncate())
                                .when(draggable, |titlebar| {
                                    let view = self.view.downgrade();
                                    titlebar.cursor_grab().on_drag(
                                        ModDrag::new(cx.entity_id()),
                                        move |drag, _, window, cx| {
                                            if callback {
                                                drag.start(&view, None, generation, window, cx)
                                            } else {
                                                drag.pointer_start
                                                    .set(Some(window.mouse_position()));
                                                cx.new(|_| gpui::Empty)
                                            }
                                        },
                                    )
                                }),
                        )
                        .child(
                            Button::new("close-floating-ui-mod", "Close")
                                .tab_index(0isize)
                                .on_click(cx.listener(|overlay, _, window, cx| {
                                    overlay.close(window, cx);
                                })),
                        ),
                )
            })
            .child(self.view.clone())
            .when(self.kind == Kind::Window, |card| {
                // Observe presses above occluding controls without consuming them.
                card.child(div().absolute().inset_0().capture_any_mouse_down(
                    cx.listener(|overlay, _, window, cx| overlay.raise(window, cx)),
                ))
            });
        match self.position {
            Some(position) => gpui::anchored()
                .position(position)
                .snap_to_window()
                .child(card)
                .into_any_element(),
            None => card.into_any_element(),
        }
    }
}

pub(super) fn status(workspace: &Workspace, cx: &App) -> Vec<Value> {
    let Some(layer) = layer(workspace, cx) else {
        return Vec::new();
    };
    let entries = &layer.read(cx).entries;
    entries
        .nodes
        .iter()
        .map(|entry| {
            json!({
                "id": entry.id.to_string(), "owner": entry.owner, "key": entry.key,
                "visible": entries.visible(entry.id)
            })
        })
        .collect()
}
