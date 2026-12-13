use std::cell::RefCell;

use gtk::gdk::{
    Cursor, CursorType, Event, EventMask, EventType, InputSource, ModifierType, Window, WindowEdge,
    WindowState,
};
use gtk::glib::Propagation;
use gtk::prelude::*;
use webkit2gtk::WebView;

const RESIZE_INSET: f64 = 5.0;

pub(crate) fn attach(webview: &WebView) {
    if WidgetExt::display(webview).type_().name() != "GdkWaylandDisplay" {
        return;
    }

    // Tauri's unstable feature skips the native resize handler for this WebView
    // (tauri-apps/tauri#16266). Use the original GDK event for the Wayland grab.
    webview.add_events(
        EventMask::POINTER_MOTION_MASK
            | EventMask::LEAVE_NOTIFY_MASK
            | EventMask::BUTTON_PRESS_MASK
            | EventMask::TOUCH_MASK,
    );
    let cursor = RefCell::new(None);
    webview.connect_event(move |webview, event| match event.event_type() {
        EventType::MotionNotify => update_cursor(webview, event, &mut cursor.borrow_mut()),
        EventType::LeaveNotify | EventType::Unmap => {
            restore_cursor(&mut cursor.borrow_mut());
            Propagation::Proceed
        }
        EventType::ButtonPress
            if event.button() == Some(1)
                && !event
                    .source_device()
                    .is_some_and(|device| device.source() == InputSource::Touchscreen) =>
        {
            begin_resize(webview, event, 1)
        }
        EventType::TouchBegin => begin_resize(webview, event, 0),
        _ => Propagation::Proceed,
    });
}

fn resize_target(webview: &WebView, root_x: f64, root_y: f64) -> Option<(Window, WindowEdge)> {
    let toplevel = webview.toplevel()?.downcast::<gtk::Window>().ok()?;
    if toplevel.is_decorated() || !toplevel.is_resizable() {
        return None;
    }
    let window = toplevel.window()?;
    if window
        .state()
        .intersects(WindowState::MAXIMIZED | WindowState::FULLSCREEN)
    {
        return None;
    }

    let (origin_x, origin_y) = window.root_coords(0, 0);
    let edge = resize_edge(
        root_x - f64::from(origin_x),
        root_y - f64::from(origin_y),
        f64::from(window.width()),
        f64::from(window.height()),
    )?;
    Some((window, edge))
}

fn resize_edge(x: f64, y: f64, width: f64, height: f64) -> Option<WindowEdge> {
    if !(0.0..width).contains(&x) || !(0.0..height).contains(&y) {
        return None;
    }

    let west = x < RESIZE_INSET;
    let east = x >= width - RESIZE_INSET;
    if y < RESIZE_INSET {
        return Some(match (west, east) {
            (true, _) => WindowEdge::NorthWest,
            (_, true) => WindowEdge::NorthEast,
            _ => WindowEdge::North,
        });
    }
    if y >= height - RESIZE_INSET {
        return Some(match (west, east) {
            (true, _) => WindowEdge::SouthWest,
            (_, true) => WindowEdge::SouthEast,
            _ => WindowEdge::South,
        });
    }
    match (west, east) {
        (true, _) => Some(WindowEdge::West),
        (_, true) => Some(WindowEdge::East),
        _ => None,
    }
}

fn begin_resize(webview: &WebView, event: &Event, button: i32) -> Propagation {
    let Some((x, y)) = event.root_coords() else {
        return Propagation::Proceed;
    };
    let Some((window, edge)) = resize_target(webview, x, y) else {
        return Propagation::Proceed;
    };
    let Some(device) = event.device() else {
        return Propagation::Proceed;
    };

    window.begin_resize_drag_for_device(edge, &device, button, x as i32, y as i32, event.time());
    Propagation::Stop
}

struct ResizeCursor {
    window: Window,
    edge: WindowEdge,
    icon: Cursor,
    previous: Option<Cursor>,
}

fn update_cursor(
    webview: &WebView,
    event: &Event,
    cursor: &mut Option<ResizeCursor>,
) -> Propagation {
    let buttons =
        ModifierType::BUTTON1_MASK | ModifierType::BUTTON2_MASK | ModifierType::BUTTON3_MASK;
    let target = event
        .root_coords()
        .filter(|_| !event.state().is_some_and(|state| state.intersects(buttons)))
        .and_then(|(x, y)| resize_target(webview, x, y));
    let (Some((_, edge)), Some(window)) = (target, webview.window()) else {
        restore_cursor(cursor);
        return Propagation::Proceed;
    };

    if cursor.as_ref().is_some_and(|current| {
        current.edge == edge
            && current.window == window
            && window.cursor().as_ref() == Some(&current.icon)
    }) {
        return Propagation::Stop;
    }
    restore_cursor(cursor);
    let kind = match edge {
        WindowEdge::NorthWest => CursorType::TopLeftCorner,
        WindowEdge::North => CursorType::TopSide,
        WindowEdge::NorthEast => CursorType::TopRightCorner,
        WindowEdge::West => CursorType::LeftSide,
        WindowEdge::East => CursorType::RightSide,
        WindowEdge::SouthWest => CursorType::BottomLeftCorner,
        WindowEdge::South => CursorType::BottomSide,
        WindowEdge::SouthEast => CursorType::BottomRightCorner,
        _ => return Propagation::Proceed,
    };
    let Some(icon) = Cursor::for_display(&window.display(), kind) else {
        return Propagation::Proceed;
    };
    let previous = window.cursor();
    window.set_cursor(Some(&icon));
    *cursor = Some(ResizeCursor {
        window,
        edge,
        icon,
        previous,
    });
    Propagation::Stop
}

fn restore_cursor(cursor: &mut Option<ResizeCursor>) {
    if let Some(cursor) = cursor.take() {
        if !cursor.window.is_destroyed() && cursor.window.cursor().as_ref() == Some(&cursor.icon) {
            cursor.window.set_cursor(cursor.previous.as_ref());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_edges_and_corners_use_logical_window_bounds() {
        for (x, y, expected) in [
            (0.0, 0.0, Some(WindowEdge::NorthWest)),
            (5.0, 4.9, Some(WindowEdge::North)),
            (955.0, 0.0, Some(WindowEdge::NorthEast)),
            (0.0, 300.0, Some(WindowEdge::West)),
            (959.9, 300.0, Some(WindowEdge::East)),
            (0.0, 595.0, Some(WindowEdge::SouthWest)),
            (480.0, 599.9, Some(WindowEdge::South)),
            (959.9, 599.9, Some(WindowEdge::SouthEast)),
            (5.0, 5.0, None),
            (954.9, 594.9, None),
            (-0.1, 0.0, None),
            (960.0, 300.0, None),
            (480.0, 600.0, None),
        ] {
            assert_eq!(resize_edge(x, y, 960.0, 600.0), expected, "({x}, {y})");
        }
    }
}
