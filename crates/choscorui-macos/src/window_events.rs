use super::{
    GestureEvent, ImeEvent, KeyEvent, MenuRole, Modifiers, Point, PointerDetails, PointerEvent,
    Size, metal, read_content_size, window_queues, window_state, window_style,
};
use crate::ffi::Obj;
use crate::ffi::appkit::{BACKING_SCALE_FACTOR, ChoscoruiV2WindowDelegate, NSWindow};
use crate::ffi::foundation::{NOTIFICATION_OBJECT, NSNotification};

#[derive(Clone, Debug, PartialEq)]
pub enum WindowEvent {
    Resized {
        size: Size,
        scale: f64,
    },
    ScaleChanged {
        scale: f64,
    },
    Focused(bool),
    Moved(Point),
    Minimized(bool),
    FullScreen(bool),
    CloseRequested,
    Closing,
    Menu(MenuRole),
    Pointer {
        event: PointerEvent,
        modifiers: Modifiers,
        details: PointerDetails,
    },
    Key {
        event: KeyEvent,
        modifiers: Modifiers,
    },
    Gesture {
        event: GestureEvent,
        modifiers: Modifiers,
    },
    Text {
        text: String,
    },
    Ime(ImeEvent),
    Occluded(bool),
    Drag(choscorui_core::DragEvent),
    DragEnded(choscorui_core::DragOperation),
}

pub(crate) fn notification_window(
    notification: Option<&Obj<NSNotification>>,
) -> Option<&Obj<NSWindow>> {
    notification
        .and_then(|notification| NOTIFICATION_OBJECT.send(notification, ()))
        .and_then(|object| object.downcast::<NSWindow>())
}

pub(crate) fn record_window_event(
    notification: Option<&Obj<NSNotification>>,
    make_event: fn(&Obj<NSWindow>) -> WindowEvent,
) {
    let Some(window) = notification_window(notification) else {
        return;
    };
    let queue = window_queues().lock().unwrap().get(&window.addr()).cloned();
    if let Some(queue) = queue {
        let event = make_event(window);
        queue.lock().unwrap().push_back(event);
    }
}

pub(crate) fn did_resize(
    _: &Obj<ChoscoruiV2WindowDelegate>,
    notification: Option<&Obj<NSNotification>>,
) {
    record_window_event(notification, |window| WindowEvent::Resized {
        size: read_content_size(window),
        scale: BACKING_SCALE_FACTOR.send(window, ()),
    });
    if let Some(window) = notification_window(notification) {
        window_style::place_buttons(window);
        metal::surface::window_changed(window.addr());
    }
}

pub(crate) fn did_change_scale(
    _: &Obj<ChoscoruiV2WindowDelegate>,
    notification: Option<&Obj<NSNotification>>,
) {
    record_window_event(notification, |window| WindowEvent::ScaleChanged {
        scale: BACKING_SCALE_FACTOR.send(window, ()),
    });
    if let Some(window) = notification_window(notification) {
        metal::surface::window_changed(window.addr());
    }
}
pub(crate) fn did_focus(
    _: &Obj<ChoscoruiV2WindowDelegate>,
    notification: Option<&Obj<NSNotification>>,
) {
    record_window_event(notification, |_| WindowEvent::Focused(true));
}
pub(crate) fn did_blur(
    _: &Obj<ChoscoruiV2WindowDelegate>,
    notification: Option<&Obj<NSNotification>>,
) {
    record_window_event(notification, |_| WindowEvent::Focused(false));
}
pub(crate) fn will_close(
    _: &Obj<ChoscoruiV2WindowDelegate>,
    notification: Option<&Obj<NSNotification>>,
) {
    record_window_event(notification, |_| WindowEvent::Closing);
}

pub(crate) fn did_move(
    _: &Obj<ChoscoruiV2WindowDelegate>,
    notification: Option<&Obj<NSNotification>>,
) {
    record_window_event(notification, |window| {
        WindowEvent::Moved(window_state::frame(window).origin)
    });
}

pub(crate) fn did_minimize(
    _: &Obj<ChoscoruiV2WindowDelegate>,
    notification: Option<&Obj<NSNotification>>,
) {
    record_window_event(notification, |_| WindowEvent::Minimized(true));
}

pub(crate) fn did_restore(
    _: &Obj<ChoscoruiV2WindowDelegate>,
    notification: Option<&Obj<NSNotification>>,
) {
    record_window_event(notification, |_| WindowEvent::Minimized(false));
}

pub(crate) fn did_enter_full_screen(
    _: &Obj<ChoscoruiV2WindowDelegate>,
    notification: Option<&Obj<NSNotification>>,
) {
    record_window_event(notification, |_| WindowEvent::FullScreen(true));
}

pub(crate) fn did_exit_full_screen(
    _: &Obj<ChoscoruiV2WindowDelegate>,
    notification: Option<&Obj<NSNotification>>,
) {
    record_window_event(notification, |_| WindowEvent::FullScreen(false));
    if let Some(window) = notification_window(notification) {
        window_style::place_buttons(window);
    }
}
