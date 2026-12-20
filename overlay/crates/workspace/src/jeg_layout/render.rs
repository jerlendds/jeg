use super::{
    Content, Header, Providers, Resource, Select,
    appearance::{Pressed, drag_region, pressed},
    edit,
    options::Field,
    schema::{Kind, Node, Position, Size},
    state::{Composition, Layouts},
};
use crate::{
    Workspace,
    dock::DockPosition,
    jeg_panes::{BlockFocus, Blocks},
};
use gpui::{
    Action as _, AnyElement, App, DragMoveEvent, EntityId, FocusHandle, MouseButton, Pixels,
    SharedString, Window, canvas, px,
};
use std::{cell::Cell, collections::HashSet, rc::Rc};
use ui::prelude::*;

pub(crate) struct Prepared {
    composition: Composition,
    node: Option<Plan>,
    pub(crate) modes: std::collections::HashMap<EntityId, super::PanelMode>,
    pub(crate) claims: HashSet<EntityId>,
}

pub(super) struct Plan {
    pub node: Node,
    pub body: Body,
    overlays: Option<(super::overlays::Scene, Vec<Plan>)>,
    /// Set if the node looks different with focus inside, with whether it is.
    focus: Option<(FocusHandle, bool)>,
    /// Set if dragging the node moves the window.
    drag: Option<Pressed>,
}

pub(super) enum Body {
    Editor,
    /// `panel` is set for views that rely on their dock's frame.
    View {
        view: gpui::AnyView,
        panel: bool,
        focus: Option<BlockFocus>,
    },
    Missing,
    Axis(Vec<Plan>),
    Stack {
        selected: Option<Box<Plan>>,
        header: Option<gpui::AnyView>,
    },
}

/// Window slots belong to the card. Native terminal blocks still use the
/// workspace provider and report focus through the normal block probes.
pub fn render_window(
    root: &Node,
    slots: std::collections::HashMap<String, Resource>,
    workspace: &Workspace,
    window: &mut Window,
    cx: &mut gpui::Context<Workspace>,
) -> AnyElement {
    let composition = Composition::embedded(root.clone());
    let mut claims = Claims {
        embedded: Some(slots),
        ..Default::default()
    };
    let mut editor = Some(|_: &mut gpui::Context<Workspace>| div().into_any_element());
    plan(root, &composition, workspace, &mut claims, window, cx)
        .map(|plan| {
            render(
                plan,
                &composition,
                &mut editor,
                workspace.jeg_panes.blocks(),
                false,
                cx,
            )
        })
        .unwrap_or_else(|| div().into_any_element())
}

pub(crate) fn prepare(
    workspace: &Workspace,
    window: &mut Window,
    cx: &mut App,
) -> Option<Prepared> {
    let composition = Layouts::active(cx);
    let reconcile = cx
        .try_global::<Providers>()
        .map(|providers| providers.reconcile);
    if let Some(reconcile) = reconcile {
        reconcile(
            workspace,
            composition
                .as_ref()
                .map(|value| (value.name.as_str(), value.authored.as_ref())),
            cx,
        );
    }
    // Let the existing native zoom/restore path own the surface while zoomed.
    if workspace.zoomed_item().is_some() {
        return None;
    }
    let mut claims = Claims::default();
    if let Some(windows) = cx
        .try_global::<Providers>()
        .map(|providers| providers.window_claims)
    {
        claims.views = windows(workspace, window, cx);
    }
    let composition = composition?;
    let mut node = plan(
        &composition.layout().root,
        &composition,
        workspace,
        &mut claims,
        window,
        cx,
    );
    // Resolve the visible tree first. An overlay must never take a view
    // from a normal block, even if it belongs to an earlier sibling.
    if let Some(root) = &mut node {
        root.plan_overlays(&composition, workspace, &mut claims, window, cx);
    }
    Some(Prepared {
        composition,
        node,
        modes: claims.modes,
        claims: claims.views,
    })
}

fn plan(
    node: &Node,
    composition: &Composition,
    workspace: &Workspace,
    claims: &mut Claims,
    window: &mut Window,
    cx: &mut App,
) -> Option<Plan> {
    if composition.hidden(node) {
        return None;
    }
    let body = match node.kind {
        Kind::Block => match node.content.as_ref()? {
            Content::Editor { .. } => Body::Editor,
            content => {
                let resource = match (&mut claims.embedded, content) {
                    (Some(slots), _) => slots.remove(&node.id),
                    _ => resolve(workspace, &node.id, content, window, cx),
                };
                let focus = resource
                    .as_ref()
                    .and_then(|resource| resource.focus.clone());
                match resource.and_then(|resource| claim(resource, claims)) {
                    Some(view) => {
                        if content.is_project_panel() {
                            if let Some(visible) =
                                cx.try_global::<Providers>().map(|p| p.visible_panel)
                            {
                                visible(workspace, view.entity_id(), window, cx);
                            }
                            claims
                                .modes
                                .insert(view.entity_id(), node.panel_mode.unwrap_or_default());
                        }
                        Body::View {
                            view,
                            focus,
                            panel: matches!(content, Content::Dock { .. } | Content::Panel { .. }),
                        }
                    }
                    None if node.optional => return None,
                    None => Body::Missing,
                }
            }
        },
        Kind::Row | Kind::Column => {
            let children: Vec<_> = node
                .children
                .iter()
                .filter(|child| child.floating.is_none())
                .filter_map(|child| plan(child, composition, workspace, claims, window, cx))
                .collect();
            if children.is_empty() && node.optional {
                return None;
            }
            Body::Axis(children)
        }
        Kind::Stack => {
            let selected = composition.selected(node);
            let mut children = node.children.iter();
            let first = children
                .clone()
                .find(|child| Some(child.id.as_str()) == selected);
            let selected = first
                .into_iter()
                .chain(
                    children
                        .by_ref()
                        .filter(|child| first.is_none_or(|first| first.id != child.id)),
                )
                .find_map(|child| plan(child, composition, workspace, claims, window, cx));
            if selected.is_none() && node.optional {
                return None;
            }
            let header = if let Some(Header::Mod(slot)) = &node.header {
                resolve(
                    workspace,
                    &format!("{}:header", node.id),
                    &Content::Mod(slot.clone()),
                    window,
                    cx,
                )
                .and_then(|resource| claim(resource, claims))
            } else {
                None
            };
            Body::Stack {
                selected: selected.map(Box::new),
                header,
            }
        }
    };
    let focus = node.focus.is_some().then(|| {
        let key = SharedString::from(format!("layout-focus-{}", node.id));
        let state = window.use_keyed_state(key, cx, |_, cx| cx.focus_handle());
        let handle = state.read(cx).clone();
        let is_inside = handle.contains_focused(window, cx);
        (handle, is_inside)
    });
    Some(Plan {
        overlays: None,
        body,
        focus,
        drag: node.window_drag.then(|| pressed(&node.id, window, cx)),
        node: node.clone(),
    })
}

#[derive(Default)]
struct Claims {
    embedded: Option<std::collections::HashMap<String, Resource>>,
    modes: std::collections::HashMap<EntityId, super::PanelMode>,
    views: HashSet<EntityId>,
    containers: HashSet<EntityId>,
}

fn claim(resource: Resource, claims: &mut Claims) -> Option<gpui::AnyView> {
    let id = resource.view.entity_id();
    if claims.views.contains(&id)
        || claims.containers.contains(&id)
        || resource
            .exclusive
            .is_some_and(|id| claims.views.contains(&id))
    {
        return None;
    }
    claims.views.insert(id);
    claims.containers.extend(resource.exclusive);
    Some(resource.view)
}

fn resolve(
    workspace: &Workspace,
    id: &str,
    content: &Content,
    window: &mut Window,
    cx: &mut App,
) -> Option<Resource> {
    let view = match content {
        Content::Dock { dock } => {
            let position = match dock {
                Position::Left => DockPosition::Left,
                Position::Right => DockPosition::Right,
                Position::Bottom => DockPosition::Bottom,
            };
            workspace
                .dock_at_position(position)
                .read(cx)
                .visible_panel()?
                .to_any()
        }
        Content::Panel { panel } => workspace
            .all_docks()
            .iter()
            .find_map(|dock| dock.read(cx).jeg_panel(panel, cx))?,
        Content::Slot { slot } => return super::slot(slot, workspace, window, cx),
        _ => {
            let resolve = cx.try_global::<Providers>()?.resolve;
            return resolve(workspace, id, content, window, cx);
        }
    };
    Some(Resource {
        view,
        exclusive: None,
        focus: None,
    })
}

impl Plan {
    fn plan_overlays(
        &mut self,
        composition: &Composition,
        workspace: &Workspace,
        claims: &mut Claims,
        window: &mut Window,
        cx: &mut App,
    ) {
        let floats: Vec<_> = self
            .node
            .overlays
            .iter()
            .chain(
                self.node
                    .children
                    .iter()
                    .filter(|child| child.floating.is_some()),
            )
            .filter_map(|child| plan(child, composition, workspace, claims, window, cx))
            .collect();
        if !floats.is_empty() {
            self.overlays = Some((
                super::overlays::Scene::new(&composition.name, &self.node.id, window, cx),
                floats,
            ));
        }
        match &mut self.body {
            Body::Axis(children) => {
                for child in children {
                    child.plan_overlays(composition, workspace, claims, window, cx);
                }
            }
            Body::Stack {
                selected: Some(child),
                ..
            } => child.plan_overlays(composition, workspace, claims, window, cx),
            _ => {}
        }
    }

    fn shows_editor(&self) -> bool {
        match &self.body {
            Body::Editor => true,
            Body::Axis(children) => children.iter().any(Plan::shows_editor),
            Body::Stack { selected, .. } => {
                selected.as_ref().is_some_and(|plan| plan.shows_editor())
            }
            _ => false,
        }
    }
}

impl Prepared {
    pub(crate) fn shows_editor(&self) -> bool {
        self.node.as_ref().is_some_and(Plan::shows_editor)
    }

    pub(crate) fn render(
        self,
        editor: impl FnOnce(&mut gpui::Context<Workspace>) -> AnyElement,
        blocks: &Blocks,
        cx: &mut gpui::Context<Workspace>,
    ) -> AnyElement {
        let mut editor = Some(editor);
        div()
            .id("jeg-layout")
            .relative()
            .size_full()
            .overflow_hidden()
            .children(
                self.node
                    .map(|node| render(node, &self.composition, &mut editor, blocks, false, cx)),
            )
            .into_any_element()
    }
}

/// `rounded` is set inside a container that already rounds its corners.
fn render(
    mut plan: Plan,
    composition: &Composition,
    editor: &mut Option<impl FnOnce(&mut gpui::Context<Workspace>) -> AnyElement>,
    blocks: &Blocks,
    rounded: bool,
    cx: &mut gpui::Context<Workspace>,
) -> AnyElement {
    let node = plan.node.clone();
    let cut = node
        .corners
        .as_ref()
        .filter(|_| !rounded)
        .and_then(|corners| corners.cut(&plan, cx));
    let rounded = rounded || cut.is_some() || node.radius.is_some_and(|radius| radius > 0.);
    let (focus, drag) = (plan.focus.take(), plan.drag.take());

    let overlays = plan.overlays.take();
    let body = render_body(plan, composition, editor, blocks, rounded, cx);
    let is_focused = focus.as_ref().is_some_and(|(_, is_inside)| *is_inside);
    let mut element = node.frame().wrap(is_focused, body, cx);
    if let Some(cut) = cut {
        element = cut.wrap(element);
    }
    if let Some((handle, _)) = focus {
        // The handle only reports focus inside. A press on empty space must
        // not move the keyboard here; this runs before the handle's listener.
        element = div()
            .size_full()
            .track_focus(&handle)
            .on_any_mouse_down(|_, window, _| window.prevent_default())
            .child(element)
            .into_any_element();
    }
    if let Some(pressed) = drag {
        element = drag_region(pressed, element);
    }
    if let Some((scene, floats)) = overlays {
        let cards = floats
            .into_iter()
            .map(|float| {
                let spec = float.node.clone();
                (spec, render(float, composition, editor, blocks, false, cx))
            })
            .collect();
        element = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(element)
            .children(scene.render(cards, cx))
            .into_any_element();
    }
    element
}

fn render_body(
    plan: Plan,
    composition: &Composition,
    editor: &mut Option<impl FnOnce(&mut gpui::Context<Workspace>) -> AnyElement>,
    blocks: &Blocks,
    rounded: bool,
    cx: &mut gpui::Context<Workspace>,
) -> AnyElement {
    let node = plan.node;
    let label = SharedString::from(node.label().to_owned());
    let id = SharedString::from(node.id.clone());
    match plan.body {
        Body::Editor => editor.take().expect("layout has one editor slot")(cx),
        // As in a dock, fill the block and paint behind the panel's rows.
        Body::View {
            view, panel: true, ..
        } => div()
            .size_full()
            .overflow_hidden()
            .when(node.background.is_none(), |div| {
                div.bg(cx.theme().colors().panel_background)
            })
            .child(if node.panel_mode.is_some() {
                view.into_any_element()
            } else {
                view.cached(gpui::StyleRefinement::default().v_flex().size_full())
                    .into_any_element()
            })
            .into_any_element(),
        Body::View { view, focus, .. } => div()
            .relative()
            .size_full()
            .overflow_hidden()
            .when(
                composition.name.is_empty()
                    && matches!(node.content, Some(Content::Terminal { .. })),
                |body| body.on_any_mouse_down(|_, _, cx| cx.stop_propagation()),
            )
            .children(focus.map(|focus| blocks.probe(view.entity_id(), focus)))
            .child(view)
            .into_any_element(),
        Body::Missing => div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(Label::new(format!("{label} unavailable")).color(Color::Muted))
            .into_any_element(),
        Body::Stack { selected, header } => {
            let chosen = selected.as_ref().map(|plan| plan.node.id.clone());
            let tabs = || {
                h_flex().gap_1().px_2().py_1().children(
                    node.children
                        .iter()
                        .filter(|child| !composition.hidden(child))
                        .map(|child| {
                            let action = Select {
                                stack: node.id.clone(),
                                child: child.id.clone(),
                            };
                            Button::new(
                                SharedString::from(child.id.clone()),
                                child.label().to_owned(),
                            )
                            .toggle_state(chosen.as_deref() == Some(child.id.as_str()))
                            .on_click(move |_, window, cx| {
                                window.dispatch_action(action.boxed_clone(), cx)
                            })
                        })
                        .collect::<Vec<_>>(),
                )
            };
            let has_shadow = selected
                .as_ref()
                .is_some_and(|plan| plan.node.shadow.is_some());
            let content =
                selected.map(|plan| render(*plan, composition, editor, blocks, rounded, cx));
            v_flex()
                .id(id)
                .size_full()
                .when(!has_shadow, |stack| stack.overflow_hidden())
                .child(match header {
                    Some(header) => header.into_any_element(),
                    None => tabs().into_any_element(),
                })
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .when(!has_shadow, |div| div.overflow_hidden())
                        .children(content),
                )
                .into_any_element()
        }
        Body::Axis(children) => {
            let horizontal = node.kind == Kind::Row;
            let axis_id = node.id.clone();
            let resizable = node.resizable.unwrap_or(true) && !composition.name.is_empty();
            let legacy = node.dividers && node.divider.is_none();
            let boundary = legacy || node.divider.is_some() || resizable;
            // Flex inserts a gap on both sides of a handle. Legacy layouts
            // intentionally used both gaps around a five-pixel splitter.
            let gap = node.gap.unwrap_or_default() / if boundary && !legacy { 2. } else { 1. };
            // A clip here would cut the shadow. Framed content clips itself.
            let has_shadow = children.iter().any(|child| child.node.shadow.is_some());
            let mut row = div()
                .id(id)
                .flex()
                .size_full()
                .min_w_0()
                .min_h_0()
                .when(!has_shadow, |row| row.overflow_hidden())
                .when(!horizontal, |row| row.flex_col())
                .gap(px(gap))
                .on_drag_move(cx.listener(
                    move |workspace, event: &DragMoveEvent<ResizeDrag>, window, cx| {
                        let drag = event.drag(cx);
                        if drag.axis != axis_id {
                            return;
                        }
                        let Some(origin) = drag.start.get() else {
                            return;
                        };
                        // An option can take over a size during a drag.
                        if Layouts::active(cx).is_none_or(|layout| {
                            layout.name != drag.layout
                                || layout.is_locked(&drag.first, Field::Size)
                                || layout.is_locked(&drag.second, Field::Size)
                        }) {
                            return;
                        }
                        let pointer = window.mouse_position();
                        let delta = if drag.horizontal {
                            pointer.x - origin.pointer.x
                        } else {
                            pointer.y - origin.pointer.y
                        };
                        let (first, second) =
                            drag.sizes(origin.first, origin.second, delta.as_f32());
                        let first_id = drag.first.id.clone();
                        let second_id = drag.second.id.clone();
                        edit(workspace, cx, |layouts| {
                            layouts.resize(&[(&first_id, first), (&second_id, second)], false)
                        });
                        Layouts::schedule_save(cx);
                    },
                ));
            let mut previous: Option<(Node, Rc<Cell<f32>>)> = None;
            for child in children {
                let limits = child.node.clone();
                let measure = Rc::new(Cell::new(0.));
                let update = measure.clone();
                let size = composition.size(&limits);
                if boundary && let Some((before, before_measure)) = previous.take() {
                    let locked = !resizable
                        || composition.is_locked(&before, Field::Size)
                        || composition.is_locked(&limits, Field::Size);
                    row = row.child(handle(
                        ResizeDrag {
                            layout: composition.name.clone(),
                            axis: node.id.clone(),
                            horizontal,
                            first_size: composition.size(&before),
                            second_size: size,
                            first: before,
                            second: limits.clone(),
                            start: Cell::new(None),
                        },
                        before_measure,
                        measure.clone(),
                        &node,
                        locked,
                        cx,
                    ));
                }
                let mut cell = div()
                    .relative()
                    .min_w_0()
                    .min_h_0()
                    .when(limits.shadow.is_none(), |cell| cell.overflow_hidden())
                    .child(
                        canvas(
                            move |bounds, _, _| {
                                update.set(if horizontal {
                                    bounds.size.width.as_f32()
                                } else {
                                    bounds.size.height.as_f32()
                                });
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(render(child, composition, editor, blocks, rounded, cx));
                if let Some(value) = size.px {
                    let length = px(limits.clamp(value));
                    cell = if horizontal {
                        cell.w(length)
                    } else {
                        cell.h(length)
                    }
                    .flex_none();
                } else {
                    cell.style().flex_grow = size.weight;
                    cell.style().flex_basis = Some(px(0.).into());
                }
                if horizontal {
                    cell = cell
                        .h_full()
                        .when_some(limits.min, |div, min| div.min_w(px(min)))
                        .when_some(limits.max, |div, max| div.max_w(px(max)));
                } else {
                    cell = cell
                        .w_full()
                        .when_some(limits.min, |div, min| div.min_h(px(min)))
                        .when_some(limits.max, |div, max| div.max_h(px(max)));
                }
                row = row.child(cell);
                previous = Some((limits, measure));
            }
            row.into_any_element()
        }
    }
}

#[derive(Clone, Copy)]
struct DragStart {
    pointer: gpui::Point<Pixels>,
    first: f32,
    second: f32,
}

#[derive(Clone)]
struct ResizeDrag {
    layout: String,
    axis: String,
    horizontal: bool,
    first: Node,
    second: Node,
    first_size: Size,
    second_size: Size,
    start: Cell<Option<DragStart>>,
}

impl ResizeDrag {
    fn sizes(&self, first: f32, second: f32, delta: f32) -> (Size, Size) {
        let total = first + second;
        let min = self
            .first
            .min
            .unwrap_or(0.)
            .max(total - self.second.max.unwrap_or(16384.));
        let max = self
            .first
            .max
            .unwrap_or(16384.)
            .min(total - self.second.min.unwrap_or(0.));
        let first = if min <= max {
            (first + delta).clamp(min, max)
        } else {
            first
        };
        match (self.first_size.weight, self.second_size.weight) {
            (Some(a), Some(b)) if total > 0. => {
                let share = (first / total).clamp(0.001, 0.999);
                let sum = a + b;
                (
                    Size::weighted((sum * share).clamp(0.001, 1024.)),
                    Size::weighted((sum * (1. - share)).clamp(0.001, 1024.)),
                )
            }
            (first_weight, second_weight) => (
                first_weight.map_or_else(|| Size::fixed(first.clamp(0., 16384.)), Size::weighted),
                second_weight.map_or_else(
                    || Size::fixed((total - first).clamp(0., 16384.)),
                    Size::weighted,
                ),
            ),
        }
    }
}

fn handle(
    drag: ResizeDrag,
    first: Rc<Cell<f32>>,
    second: Rc<Cell<f32>>,
    axis: &Node,
    locked: bool,
    cx: &App,
) -> impl IntoElement {
    let horizontal = drag.horizontal;
    let (width, border, hover, active) = if let Some(line) = &axis.divider {
        let border = line.color.resolve(cx);
        let hover = line
            .hover
            .as_ref()
            .map_or(border, |paint| paint.resolve(cx));
        let active = line
            .active
            .as_ref()
            .map_or(hover, |paint| paint.resolve(cx));
        (line.width, border, hover, active)
    } else {
        let hover = gpui::Hsla::from(gpui::rgba(0x6688bb55));
        let border = if axis.dividers {
            cx.theme().colors().border
        } else {
            gpui::transparent_black()
        };
        (if axis.dividers { 5. } else { 0. }, border, hover, hover)
    };
    // A transparent boundary still needs a hit target without changing
    // the available space for weighted siblings.
    let hit = if width == 0. && !locked { 5. } else { width };
    let margin = px((width - hit) / 2.);
    div()
        .id(SharedString::from(format!(
            "resize-{}-{}",
            drag.first.id, drag.second.id
        )))
        .flex_none()
        .occlude()
        .bg(border)
        .when(horizontal, |div| div.h_full().w(px(hit)).mx(margin))
        .when(!horizontal, |div| div.w_full().h(px(hit)).my(margin))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .when(!locked, |div| {
            div.map(|div| {
                if horizontal {
                    div.cursor_col_resize()
                } else {
                    div.cursor_row_resize()
                }
            })
            .hover(|style| style.bg(hover))
            .active(|style| style.bg(active))
            .on_drag(drag, move |drag, _, window, cx| {
                drag.start.set(Some(DragStart {
                    pointer: window.mouse_position(),
                    first: first.get(),
                    second: second.get(),
                }));
                cx.new(|_| gpui::Empty)
            })
        })
}

#[cfg(test)]
#[gpui::test]
fn a_placeholder_view_can_only_claim_one_layout_surface(cx: &mut gpui::TestAppContext) {
    use gpui::AppContext as _;
    cx.update(|cx| {
        let first: gpui::AnyView = cx.new(|_| gpui::Empty).into();
        let enclosing: gpui::AnyView = cx.new(|_| gpui::Empty).into();
        let mut claimed = Claims::default();
        assert!(
            claim(
                Resource {
                    view: first.clone(),
                    exclusive: Some(enclosing.entity_id()),
                    focus: None
                },
                &mut claimed
            )
            .is_some()
        );
        assert!(
            claim(
                Resource {
                    view: first,
                    exclusive: None,
                    focus: None
                },
                &mut claimed
            )
            .is_none()
        );
        assert!(
            claim(
                Resource {
                    view: enclosing,
                    exclusive: None,
                    focus: None
                },
                &mut claimed
            )
            .is_none()
        );
    });
}

#[cfg(test)]
#[test]
fn resizing_a_fixed_sibling_preserves_the_editors_weight() {
    let node = |id: &str| -> Node {
        serde_json::from_value(serde_json::json!({"id": id, "type": "block", "min": 50})).unwrap()
    };
    let drag = ResizeDrag {
        layout: "test".into(),
        axis: "root".into(),
        horizontal: true,
        first: node("editor"),
        second: node("tools"),
        first_size: Size::weighted(2.),
        second_size: Size::fixed(200.),
        start: Cell::new(None),
    };
    assert_eq!(
        drag.sizes(600., 200., -70.),
        (Size::weighted(2.), Size::fixed(270.))
    );
    assert_eq!(
        drag.sizes(600., 200., 500.),
        (Size::weighted(2.), Size::fixed(50.))
    );
}

#[cfg(test)]
impl Plan {
    /// The plan for a tree without a workspace. Only editors resolve.
    pub(super) fn fixture(node: Node) -> Self {
        let mut children = node.children.iter().cloned().map(Self::fixture);
        let body = match (node.kind, &node.content) {
            (Kind::Block, Some(Content::Editor { .. })) => Body::Editor,
            (Kind::Block, _) => Body::Missing,
            (Kind::Row | Kind::Column, _) => Body::Axis(children.collect()),
            (Kind::Stack, _) => Body::Stack {
                selected: children.next().map(Box::new),
                header: None,
            },
        };
        Self {
            node,
            body,
            focus: None,
            drag: None,
            overlays: None,
        }
    }
}
