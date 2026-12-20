//! What is drawn around and over a pane.
use super::{Panes, Zone, metadata::program_color, policy::zone, style::*};
use crate::{
    Pane, PaneRenderContext, Workspace, WorkspaceSettings,
    pane_group::{LeaderDecoration, PaneLeaderDecorator},
};
use gpui::{
    AnyElement, App, Bounds, DispatchPhase, DragMoveEvent, Entity, Focusable as _, HitboxBehavior,
    KeystrokeEvent, MouseButton, MouseExitEvent, MouseMoveEvent, Pixels, StyleRefinement,
    Subscription, WeakEntity, Window, canvas, px, size,
};
use settings::Settings as _;
use ui::prelude::*;

/// How close to a pane's top edge the pointer reveals its grip.
const GRIP: f32 = 12.;

/// Payload of a drag that started on a pane's grip.
pub(super) struct PaneDrag {
    pub pane: Entity<Pane>,
    pub workspace: WeakEntity<Workspace>,
}

struct Dragged {
    title: SharedString,
    _escape: Subscription,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(cx.theme().colors().elevated_surface_background)
            .child(Label::new(self.title.clone()))
    }
}

/// How a pane shows its native tab bar.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct TabBar {
    pub hidden: bool,
    pub bottom: bool,
    pub on_hover: bool,
}

/// Adds pane frames to the editor's own pane group, and not to others that
/// use the same renderer, such as the terminal panel's.
pub(crate) struct CenterDecorator<'a> {
    pub native: &'a PaneRenderContext<'a>,
    pub panes: &'a Panes,
}

impl PaneLeaderDecorator for CenterDecorator<'_> {
    fn decorate(&self, pane: &Entity<Pane>, cx: &App) -> LeaderDecoration {
        self.native.decorate(pane, cx)
    }

    fn active_pane(&self) -> &Entity<Pane> {
        self.native.active_pane()
    }

    fn workspace(&self) -> &WeakEntity<Workspace> {
        self.native.workspace
    }

    fn jeg_panes(&self) -> Option<&Panes> {
        Some(self.panes)
    }
}

impl Panes {
    /// Frame a pane. `body` is the pane's own view.
    pub(crate) fn wrap(
        &self,
        pane: &Entity<Pane>,
        workspace: &WeakEntity<Workspace>,
        body: AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let Some(style) = &self.style else {
            return body;
        };
        let look = &style.look;
        let id = pane.entity_id();
        let is_alone = self.count < 2 || self.zoomed.is_some();
        let focused = self.focused == Some(id) && (look.focus_lone || !is_alone);
        let is_framed = self.is_framed();
        let is_empty = pane.read(cx).items_len() == 0;

        let mut content = v_flex().relative().size_full();
        content = match self.headers.get(&id) {
            Some(header) => {
                let is_hover = look.header.reveal == Reveal::Hover;
                let hover = is_hover.then(|| hovering(key("header", pane), None, window, cx));
                let header = hover.as_ref().is_none_or(|(shown, _)| *shown).then(|| {
                    let view = header
                        .clone()
                        .cached(StyleRefinement::default().size_full());
                    let focus = pane.read(cx).focus_handle(cx);
                    div()
                        .id(key("header-row", pane))
                        .flex_none()
                        .w_full()
                        .h(px(look.header.height()))
                        .overflow_hidden()
                        .when_some(program_color(look, pane.read(cx), cx), |row, color| {
                            row.bg(color)
                        })
                        // A press gives the keyboard to the pane, not the mod.
                        .capture_any_mouse_down(move |_, window, cx| {
                            window.prevent_default();
                            window.focus(&focus, cx);
                        })
                        .child(view)
                });
                let bottom = look.header.position == HeaderPosition::Bottom;
                let body = div().flex_1().min_h_0().w_full().child(body);
                match hover {
                    Some((_, probe)) => content
                        .child(body)
                        .child(probe)
                        .children(header.map(|header| overlay(header.occlude(), bottom))),
                    None if bottom => content.child(body).children(header),
                    None => content.children(header).child(body),
                }
            }
            None => content.child(body),
        };

        let veil = self.veil(pane, cx);
        let mut element = if is_framed {
            let inside =
                look.radius.unwrap_or(0.) - look.line(focused, cx).map_or(0., |line| line.width);
            look.frame()
                .apply(focused, cx)
                .relative()
                .child(content)
                .children(veil.map(|color| {
                    // Without listeners, so presses go through it.
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(inside.max(0.)))
                        .bg(color)
                }))
                .into_any_element()
        } else {
            content.into_any_element()
        };
        if let Some(cut) = style
            .cut
            .clone()
            .filter(|_| self.is_composed && !(is_empty && self.count < 2))
        {
            let line = is_framed.then(|| look.line(focused, cx)).flatten();
            element = cut.with_line(line).wrap(element);
        }

        let gap = look.gap.filter(|_| is_framed).unwrap_or(0.);
        div()
            .size_full()
            .p(px(gap / 2.))
            .child(
                div()
                    .relative()
                    .size_full()
                    .child(element)
                    .children(self.grip(pane, workspace, window, cx))
                    .children(self.drop_target(pane, workspace, cx)),
            )
            .into_any_element()
    }

    /// The bar at the top edge that moves a pane within its split.
    fn grip(
        &self,
        pane: &Entity<Pane>,
        workspace: &WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        if !self.can_move() || self.dragging.is_some() {
            return None;
        }
        let (shown, probe) = hovering(key("grip", pane), Some(px(GRIP)), window, cx);
        let bar = shown.then(|| {
            let drag = PaneDrag {
                pane: pane.clone(),
                workspace: workspace.clone(),
            };
            div()
                .id(key("grip-bar", pane))
                .debug_selector(|| "jeg-pane-grip".into())
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .w(px(48.))
                .h(px(GRIP))
                .cursor_grab()
                .child(
                    div()
                        .w(px(32.))
                        .h(px(4.))
                        .rounded_full()
                        .bg(cx.theme().colors().text_muted),
                )
                .on_mouse_down(MouseButton::Left, |_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .on_drag(drag, start_drag)
        });
        Some(
            div()
                .absolute()
                .inset_0()
                .child(probe)
                .children(bar.map(|bar| {
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .flex()
                        .justify_center()
                        .child(bar)
                }))
                .into_any_element(),
        )
    }

    /// Covers other panes during a drag, so nothing inside them takes the drop.
    fn drop_target(
        &self,
        pane: &Entity<Pane>,
        workspace: &WeakEntity<Workspace>,
        cx: &App,
    ) -> Option<AnyElement> {
        let id = pane.entity_id();
        if self.dragging.is_none_or(|dragged| dragged == id) || !self.can_move() {
            return None;
        }
        let preview = self
            .drop
            .filter(|(target, _)| *target == id)
            .map(|(_, zone)| {
                let half = gpui::relative(0.5);
                let preview = div()
                    .absolute()
                    .bg(cx.theme().colors().drop_target_background);
                match zone {
                    Zone::Swap => preview.inset_0(),
                    Zone::Beside(side) => match side {
                        crate::SplitDirection::Up => preview.top_0().left_0().w_full().h(half),
                        crate::SplitDirection::Down => preview.bottom_0().left_0().w_full().h(half),
                        crate::SplitDirection::Left => preview.left_0().top_0().h_full().w(half),
                        crate::SplitDirection::Right => preview.right_0().top_0().h_full().w(half),
                    },
                }
            });
        let (over, target, owner) = (workspace.clone(), pane.clone(), workspace.clone());
        Some(
            div()
                .id(key("drop", pane))
                .absolute()
                .inset_0()
                .occlude()
                .on_drag_move::<PaneDrag>(move |event: &DragMoveEvent<PaneDrag>, _, cx| {
                    let edge = WorkspaceSettings::get_global(cx).drop_target_size;
                    let pointer = event.event.position;
                    let zone = event
                        .bounds
                        .contains(&pointer)
                        .then(|| zone(event.bounds, pointer, edge));
                    over.update(cx, |workspace, cx| workspace.jeg_panes.hover(id, zone, cx))
                        .ok();
                })
                .on_drop::<PaneDrag>(move |drag, window, cx| {
                    if drag.workspace != owner {
                        return;
                    }
                    owner
                        .update(cx, |workspace, cx| {
                            super::place(workspace, &drag.pane, &target, window, cx)
                        })
                        .ok();
                })
                .children(preview)
                .into_any_element(),
        )
    }
}

fn start_drag(
    drag: &PaneDrag,
    _: gpui::Point<Pixels>,
    _: &mut Window,
    cx: &mut App,
) -> Entity<Dragged> {
    let pane = drag.pane.entity_id();
    let title = drag
        .workspace
        .update(cx, |workspace, cx| {
            workspace.jeg_panes.dragging = Some(pane);
            cx.notify();
            workspace.jeg_panes.name(pane).cloned()
        })
        .ok()
        .flatten()
        .or_else(|| {
            let item = drag.pane.read(cx).active_item()?;
            Some(item.tab_content_text(0, cx))
        })
        .unwrap_or_else(|| "Empty pane".into());
    // Lives as long as the drag. The focused editor would take Escape first.
    let escape = cx.intercept_keystrokes(|event: &KeystrokeEvent, window, cx| {
        if event.keystroke.key == "escape" && cx.stop_active_drag(window) {
            cx.stop_propagation();
        }
    });
    cx.new(|_| Dragged {
        title,
        _escape: escape,
    })
}

fn key(part: &str, pane: &Entity<Pane>) -> SharedString {
    format!("jeg-pane-{part}-{}", pane.entity_id()).into()
}

/// Place a header over the pane's content.
pub(crate) fn overlay(header: impl IntoElement, bottom: bool) -> Div {
    div()
        .absolute()
        .left_0()
        .w_full()
        .map(|row| if bottom { row.bottom_0() } else { row.top_0() })
        .child(header)
}

/// Whether the pointer is over the parent element, or a strip at its top, and
/// an invisible child that keeps track of it. Unlike a hover style, this still
/// holds while the pointer is on something drawn because of it.
pub(crate) fn hovering(
    key: SharedString,
    strip: Option<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> (bool, AnyElement) {
    let state = window.use_keyed_state(key, cx, |_, _| false);
    let shown = *state.read(cx);
    let set = move |inside: bool, cx: &mut App| {
        if *state.read(cx) != inside {
            state.update(cx, |state, cx| {
                *state = inside;
                cx.notify();
            });
        }
    };
    let probe = canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, _| {
            let height = strip.map_or(bounds.size.height, |strip| strip.min(bounds.size.height));
            let area = Bounds::new(bounds.origin, size(bounds.size.width, height));
            let leave = set.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    let is_inside =
                        area.contains(&event.position) && (shown || hitbox.is_hovered(window));
                    set(is_inside, cx);
                }
            });
            window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture {
                    leave(false, cx);
                }
            });
        },
    )
    .absolute()
    .inset_0()
    .size_full();
    (shown, probe.into_any_element())
}
