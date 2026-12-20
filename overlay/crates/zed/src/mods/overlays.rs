use super::*;
use workspace::jeg_layout::overlays::{self as saved, Placement};

pub(super) use saved::Options;
use saved::{Entry, Kind, Stack};

struct Card {
    card: Entity<FloatingMod>,
    children: Vec<EntityId>,
    focus: FocusHandle,
    previous: Option<FocusHandle>,
}

#[derive(Default)]
pub(super) struct Layer {
    background: Vec<Entity<ModView>>,
    entries: Stack<EntityId, Card>,
    layout: Option<String>,
    generation: Option<u64>,
}

pub(super) fn layer(workspace: &Workspace, cx: &App) -> Option<Entity<Layer>> {
    Some(workspace.panel::<ModsPanel>(cx)?.read(cx).overlays.clone())
}

/// Reserve each live terminal once, before pane and layout rendering. Re-resolve
/// on workspace redraw so a kept window can precede its terminal at startup.
pub(super) fn window_claims(
    workspace: &Workspace,
    window: &mut Window,
    cx: &mut App,
) -> std::collections::HashSet<EntityId> {
    use workspace::jeg_layout::{Content, Node};
    fn terminals<'a>(node: &'a Node, output: &mut Vec<&'a Node>) {
        if node.hidden {
            return;
        }
        if matches!(node.content, Some(Content::Terminal { .. })) {
            output.push(node);
        }
        for child in &node.children {
            terminals(child, output);
        }
    }
    let mut claims = std::collections::HashSet::new();
    let Some(layer) = layer(workspace, cx) else {
        return claims;
    };
    let cards = layer
        .read(cx)
        .entries
        .scene()
        .map(|e| e.node.card.clone())
        .collect::<Vec<_>>();
    for card in cards.into_iter().rev() {
        let Some(root) = card.read(cx).root.clone() else {
            continue;
        };
        let mut blocks = Vec::new();
        terminals(&root, &mut blocks);
        let mut slots = std::collections::HashMap::new();
        for block in blocks {
            if let Some(resource) = layout::resolve(
                workspace,
                &block.id,
                block.content.as_ref().unwrap(),
                window,
                cx,
            ) && claims.insert(resource.view.entity_id())
            {
                slots.insert(block.id.clone(), resource);
            }
        }
        card.read(cx).terminals.replace(slots);
    }
    claims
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
        // A popup holds transient props from the version that opened it.
        for i in (0..layer.entries.nodes.len()).rev() {
            let entry = &layer.entries.nodes[i];
            if entry.kind == Kind::Popup && entry.node.card.read(cx).views.values().any(|view| {
                let old = &view.read(cx).definition;
                registry.read(cx).mods.get(&old.id) != Some(old)
            }) {
                layer.remove(i, false, window, cx);
            }
        }
        layer.generation = Some(generation);
    });
    // Background copies own their worker and subscriptions, never a floating card.
    let definitions: Vec<_> = registry
        .read(cx)
        .mods
        .values()
        .filter(|d| d.allows(Permission::EditorBackground) && d.allows(Permission::ReadEditor))
        .cloned()
        .collect();
    layer.update(cx, |layer, cx| {
        layer
            .background
            .retain(|v| definitions.iter().any(|d| d.id == v.read(cx).definition.id));
    });
    for definition in definitions {
        if layer
            .read(cx)
            .background
            .iter()
            .any(|v| v.read(cx).definition.id == definition.id)
        {
            continue;
        }
        let props = serde_json::json!({"editorBackground":true});
        let Ok(key) = LocalKey::new(&definition.id, &props) else {
            continue;
        };
        let view = layout::mount(workspace, definition, props, key, Surface::Overlay, window, cx);
        if let Some(view) = view {
            layer.update(cx, |layer, cx| {
                layer.background.push(view);
                cx.notify();
            });
        }
    }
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
        if let Some((options, props)) = placement.restore() {
            let action = OpenContribution {
                id: placement.owner,
                surface: Surface::Overlay,
                generation,
            };
            if let Err(error) = open_view(
                action,
                props,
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
        self.background.iter().any(|view| view.entity_id() == id) ||
        self.entries.scene().any(|e| e.node.children.contains(&id))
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
            record.content = None;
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
        origin: Option<EntityId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(index) = self.entries.owned(owner, id).or_else(|| {
            let origin = origin?;
            self.entries.nodes.iter().position(|e| {
                e.node.children.contains(&origin)
                    && (id == e.id.to_string() || id == origin.to_string())
            })
        }) else {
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
            .children(self.background.iter().map(|view| {
                div()
                    .absolute()
                    .size(gpui::px(0.))
                    .overflow_hidden()
                    .child(view.clone())
            }))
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
    definition: Arc<Definition>,
    props: Value,
    options: Options,
    workspace: &Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<EntityId> {
    use workspace::jeg_layout::{Content, ModSlot, Node};
    fn collect(node: &Node, slots: &mut Vec<(String, ModSlot)>) {
        if let Some(Content::Mod(slot)) = &node.content {
            slots.push((node.id.clone(), slot.clone()));
        }
        for child in &node.children {
            collect(child, slots);
        }
    }
    let layer = layer(workspace, cx).context("No overlay layer")?;
    let owner = definition.id.clone();
    let reservation = cx.reserve_entity::<FloatingMod>();
    let id = reservation.entity_id();
    let root = options.layout.as_ref().map(saved::embedded).transpose()?;
    let mut slots = Vec::new();
    if let Some(root) = &root {
        collect(root, &mut slots);
    } else {
        slots.push((
            String::new(),
            ModSlot {
                name: options.target.clone().unwrap_or_else(|| owner.clone()),
                props: props.clone(),
            },
        ));
    }
    let mut views = std::collections::HashMap::new();
    for (slot, spec) in slots {
        let target = cx
            .global::<Mods>()
            .0
            .read(cx)
            .mods
            .get(&spec.name)
            .cloned()
            .context("Unknown overlay mod")?;
        ensure!(target.source.is_some(), "Overlay mod is not approved");
        let key = LocalKey::new(&spec.name, &spec.props)?;
        let mut input = spec.props;
        if input.is_null() {
            input = json!({});
        }
        if let Some(object) = input.as_object_mut() {
            object.insert("overlay".into(), json!(id.to_string()));
        }
        let view = layout::mount(workspace, target, input, key, Surface::Overlay, window, cx)
            .context("Unable to mount overlay mod")?;
        views.insert(slot, view);
    }
    let mut position = options.anchor;
    let mut persistent = None;
    if let Some(key) = &options.key {
        let layout = saved::scope(cx).context("A saved window needs an active layout")?;
        position = saved::placements(cx)
            .iter()
            .find(|p| p.owner == owner && &p.key == key)
            .and_then(|p| p.position)
            .or(position);
        let record = Placement::window(owner.clone(), &options, &props, position)
            .context("Missing window key")?;
        if !options.restoring {
            saved::remember(&layout, record.clone(), cx)?;
        }
        persistent = Some((layout, record.key));
    }
    if options.kind == Kind::Window {
        for view in views.values() {
            view.update(cx, |view, cx| {
                view.placement = json!({"key":options.key,"position":position});
                view.invalidate(Topic::Placement, cx);
            });
        }
    }
    let children = views.values().map(|view| view.entity_id()).collect();
    let card = cx.insert_entity(reservation, |cx| FloatingMod {
        workspace: workspace.weak_handle(),
        title: views
            .get("")
            .map(|view| view.read(cx).definition.manifest.name.clone())
            .unwrap_or_else(|| definition.manifest.name.clone())
            .into(),
        owner: owner.clone(),
        width: options.width,
        height: options.height,
        root,
        terminals: Default::default(),
        views,
        focus: cx.focus_handle(),
        layer: layer.downgrade(),
        position: position.map(|[x, y]| gpui::point(px(x), px(y))),
        kind: options.kind,
        frameless: options.frameless || matches!(options.frame, Some(saved::Frame::None)),
        persistent,
    });
    let focus = card.read(cx).focus.clone();
    layer.update(cx, |layer, cx| {
        if let Some(key) = &options.key
            && let Some(index) = layer
                .entries
                .nodes
                .iter()
                .position(|e| e.owner == owner && e.key.as_ref() == Some(key))
        {
            layer.remove(index, false, window, cx);
        }
        let previous = window.focused(cx);
        if !options.restoring && (options.kind != Kind::Window || layer.entries.top().is_none()) {
            window.focus(&focus, cx);
        }
        layer.entries.nodes.push(Entry {
            id,
            owner,
            node: Card {
                card,
                children,
                focus,
                previous,
            },
            kind: options.kind,
            key: options.key,
        });
        cx.notify();
    });
    cx.notify();
    Ok(id)
}

struct FloatingMod {
    workspace: WeakEntity<Workspace>,
    owner: String,
    title: SharedString,
    width: Option<f32>,
    height: Option<f32>,
    root: Option<workspace::jeg_layout::Node>,
    terminals:
        std::cell::RefCell<std::collections::HashMap<String, workspace::jeg_layout::Resource>>,
    views: std::collections::HashMap<String, Entity<ModView>>,
    focus: FocusHandle,
    layer: WeakEntity<Layer>,
    kind: Kind,
    frameless: bool,
    persistent: Option<(String, String)>,
    position: Option<Point<Pixels>>,
}

impl FloatingMod {
    fn close(&self, window: &mut Window, cx: &mut Context<Self>) {
        let id = cx.entity_id();
        let _ = self.layer.update(cx, |layer, cx| {
            if let Some(index) = layer.entries.nodes.iter().position(|e| e.id == id) {
                layer.remove(index, true, window, cx);
            }
        });
    }
    fn raise(&self, window: &mut Window, cx: &mut Context<Self>) {
        let id = cx.entity_id();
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
        // A drag callback may still be updating the mod itself.
        for view in self.views.values() {
            let view = view.downgrade();
            cx.defer(move |cx| {
                let _ = view.update(cx, |view, cx| {
                    view.placement["position"] = json!([point.x.as_f32(), point.y.as_f32()]);
                    view.invalidate(Topic::Placement, cx);
                });
            });
        }
        if let Some((layout, key)) = &self.persistent {
            saved::moved(
                layout,
                &self.owner,
                key,
                [point.x.as_f32(), point.y.as_f32()],
                cx,
            );
        }
        cx.notify();
    }
}
impl Render for FloatingMod {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let main = self.views.get("");
        let title = self.title.clone();
        let generation = main.map_or(0, |v| v.read(cx).snapshot_generation);
        let callback = main
            .and_then(|v| v.read(cx).script.as_ref())
            .is_some_and(|script| script.titlebar_drag);
        let body = if let Some(root) = &self.root {
            let mut slots: std::collections::HashMap<_, _> = self
                .views
                .iter()
                .map(|(id, view)| {
                    (
                        id.clone(),
                        workspace::jeg_layout::Resource {
                            view: view.clone().into(),
                            exclusive: None,
                            focus: None,
                        },
                    )
                })
                .collect();
            slots.extend(self.terminals.borrow().clone());
            self.workspace
                .update(cx, |workspace, cx| {
                    saved::render_window(root, slots, workspace, window, cx)
                })
                .unwrap_or_else(|_| div().into_any_element())
        } else {
            main.unwrap().clone().into_any_element()
        };
        let draggable = callback || self.kind == Kind::Window;
        let card = v_flex()
            .id("floating-ui-mod")
            .key_context(super::keymap::context("UiModOverlay", &self.owner))
            .track_focus(&self.focus)
            .when_some(self.width, |card, w| card.w(px(w)))
            .when_some(self.height, |card, h| card.h(px(h)))
            .max_w(window.viewport_size().width)
            .max_h(window.viewport_size().height)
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
                            overlay.views[""].update(cx, |view, cx| {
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
                                    let view = main.map(|v| v.downgrade());
                                    titlebar.cursor_grab().on_drag(
                                        ModDrag::new(cx.entity_id()),
                                        move |drag, _, window, cx| {
                                            if callback {
                                                drag.start(
                                                    view.as_ref().unwrap(),
                                                    None,
                                                    generation,
                                                    window,
                                                    cx,
                                                )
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
            .child(
                div()
                    .id("window-body")
                    .min_h_0()
                    .when(self.height.is_some(), |d| d.flex_1())
                    .child(body)
                    .when(self.kind == Kind::Window, |body| {
                        body.on_drag(ModDrag::new(cx.entity_id()), |drag, _, window, cx| {
                            drag.pointer_start.set(Some(window.mouse_position()));
                            cx.new(|_| gpui::Empty)
                        })
                    }),
            )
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
