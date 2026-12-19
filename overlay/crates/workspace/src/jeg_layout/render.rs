use super::{
    Content, Header, Providers, Resource, Select, edit,
    schema::{Kind, Node, Position, Size},
    state::{Composition, Layouts},
};
use crate::{Workspace, dock::DockPosition};
use gpui::{
    Action as _, AnyElement, App, DragMoveEvent, EntityId, MouseButton, Pixels, SharedString,
    Window, canvas, px,
};
use std::{cell::Cell, collections::HashSet, rc::Rc};
use ui::prelude::*;

pub(crate) struct Prepared {
    composition: Composition,
    node: Option<Plan>,
    pub(crate) claims: HashSet<EntityId>,
}

struct Plan {
    node: Node,
    body: Body,
}

enum Body {
    Editor,
    View(gpui::AnyView),
    Missing,
    Axis(Vec<Plan>),
    Stack {
        selected: Option<Box<Plan>>,
        header: Option<gpui::AnyView>,
    },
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
                .map(|value| (value.name.as_str(), value.layout.as_ref())),
            cx,
        );
    }
    // Let the existing native zoom/restore path own the surface while zoomed.
    if workspace.zoomed_item().is_some() {
        return None;
    }
    let composition = composition?;
    let mut claims = Claims::default();
    let node = plan(
        &composition.layout.root,
        &composition,
        workspace,
        &mut claims,
        window,
        cx,
    );
    Some(Prepared {
        composition,
        node,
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
                let view = resolve(workspace, &node.id, content, window, cx)
                    .and_then(|resource| claim(resource, claims));
                match view {
                    Some(view) => Body::View(view),
                    None if node.optional => return None,
                    None => Body::Missing,
                }
            }
        },
        Kind::Row | Kind::Column => {
            let children: Vec<_> = node
                .children
                .iter()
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
    Some(Plan {
        node: node.clone(),
        body,
    })
}

#[derive(Default)]
struct Claims {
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
    })
}

impl Plan {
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
        cx: &mut gpui::Context<Workspace>,
    ) -> AnyElement {
        let mut editor = Some(editor);
        div()
            .id("jeg-layout")
            .size_full()
            .overflow_hidden()
            .children(
                self.node
                    .map(|node| render(node, &self.composition, &mut editor, cx)),
            )
            .into_any_element()
    }
}

fn render(
    plan: Plan,
    composition: &Composition,
    editor: &mut Option<impl FnOnce(&mut gpui::Context<Workspace>) -> AnyElement>,
    cx: &mut gpui::Context<Workspace>,
) -> AnyElement {
    let node = plan.node;
    let label = SharedString::from(node.label().to_owned());
    let id = SharedString::from(node.id.clone());
    match plan.body {
        Body::Editor => editor.take().expect("layout has one editor slot")(cx),
        Body::View(view) => div()
            .size_full()
            .overflow_hidden()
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
            let content = selected.map(|plan| render(*plan, composition, editor, cx));
            v_flex()
                .id(id)
                .size_full()
                .overflow_hidden()
                .child(match header {
                    Some(header) => header.into_any_element(),
                    None => tabs().into_any_element(),
                })
                .child(div().flex_1().min_h_0().overflow_hidden().children(content))
                .into_any_element()
        }
        Body::Axis(children) => {
            let horizontal = node.kind == Kind::Row;
            let axis_id = node.id.clone();
            let mut row = div()
                .id(id)
                .flex()
                .size_full()
                .min_w_0()
                .min_h_0()
                .overflow_hidden()
                .when(!horizontal, |row| row.flex_col())
                .on_drag_move(cx.listener(
                    move |workspace, event: &DragMoveEvent<ResizeDrag>, window, cx| {
                        let drag = event.drag(cx);
                        if drag.axis != axis_id {
                            return;
                        }
                        let Some(origin) = drag.start.get() else {
                            return;
                        };
                        if Layouts::active(cx).is_none_or(|layout| layout.name != drag.layout) {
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
                if node.dividers
                    && let Some((before, before_measure)) = previous.take()
                {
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
                        cx.theme().colors().border,
                    ));
                }
                let mut cell = div()
                    .relative()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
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
                    .child(render(child, composition, editor, cx));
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
    border: gpui::Hsla,
) -> impl IntoElement {
    let horizontal = drag.horizontal;
    div()
        .id(SharedString::from(format!(
            "resize-{}-{}",
            drag.first.id, drag.second.id
        )))
        .flex_none()
        .occlude()
        .bg(border)
        .when(horizontal, |div| div.h_full().w(px(5.)).cursor_col_resize())
        .when(!horizontal, |div| {
            div.w_full().h(px(5.)).cursor_row_resize()
        })
        .hover(|style| style.bg(gpui::rgba(0x6688bb55)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_drag(drag, move |drag, _, window, cx| {
            drag.start.set(Some(DragStart {
                pointer: window.mouse_position(),
                first: first.get(),
                second: second.get(),
            }));
            cx.new(|_| gpui::Empty)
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
                    exclusive: Some(enclosing.entity_id())
                },
                &mut claimed
            )
            .is_some()
        );
        assert!(
            claim(
                Resource {
                    view: first,
                    exclusive: None
                },
                &mut claimed
            )
            .is_none()
        );
        assert!(
            claim(
                Resource {
                    view: enclosing,
                    exclusive: None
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
    let node = |id: &str| Node {
        id: id.to_owned(),
        kind: Kind::Block,
        title: None,
        size: Size::default(),
        min: Some(50.),
        max: None,
        hidden: false,
        optional: false,
        dividers: false,
        active: None,
        header: None,
        content: None,
        children: Vec::new(),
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
