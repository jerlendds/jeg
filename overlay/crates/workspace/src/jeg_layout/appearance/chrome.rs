//! Window chrome that a layout can replace.
use gpui::{AnyElement, App, MouseButton, SharedString, Window, WindowControlArea};
use std::{cell::Cell, rc::Rc};
use ui::{PlatformStyle, prelude::*};

/// Kept between frames: whether the next pointer move starts a window move.
pub(in super::super) type Pressed = Rc<Cell<bool>>;

pub(in super::super) fn pressed(id: &str, window: &mut Window, cx: &mut App) -> Pressed {
    let key = SharedString::from(format!("window-drag-{id}"));
    let state = window.use_keyed_state(key, cx, |_, _| Pressed::default());
    state.read(cx).clone()
}

/// Make a node act as a title bar. A control inside opts out by stopping the
/// mouse press from propagating.
pub(in super::super) fn drag_region(pressed: Pressed, body: AnyElement) -> AnyElement {
    let (press, release, leave) = (pressed.clone(), pressed.clone(), pressed.clone());
    div()
        .size_full()
        // Windows moves and maximizes from this area itself.
        .window_control_area(WindowControlArea::Drag)
        .on_mouse_down(MouseButton::Left, move |event, window, _| {
            press.set(event.click_count < 2);
            if event.click_count == 2 {
                match PlatformStyle::platform() {
                    PlatformStyle::Mac => window.titlebar_double_click(),
                    PlatformStyle::Linux
                        if window.window_controls().maximize && window.is_resizable() =>
                    {
                        window.zoom_window()
                    }
                    PlatformStyle::Linux | PlatformStyle::Windows => {}
                }
            }
        })
        .on_mouse_up(MouseButton::Left, move |_, _, _| release.set(false))
        .on_mouse_down_out(move |_, _, _| leave.set(false))
        .on_mouse_move(move |event, window, _| {
            // A release outside the window leaves the press behind.
            if pressed.take() && event.pressed_button == Some(MouseButton::Left) {
                window.start_window_move();
            }
        })
        .child(body)
        .into_any_element()
}
