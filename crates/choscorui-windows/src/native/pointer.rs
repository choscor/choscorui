use super::keyboard::modifiers;
use super::window::WindowShared;
use crate::ffi::input::{
    PEN_FLAG_ERASER, PEN_FLAG_INVERTED, PEN_MASK_PRESSURE, POINTER_FLAG_CANCELED,
    POINTER_FLAG_INCONTACT, POINTER_FLAG_SECONDBUTTON, POINTER_PEN_INFO, WHEEL_DELTA, XBUTTON1,
    pen, release_capture,
};
use crate::ffi::system::{SPI_GETWHEELSCROLLCHARS, SPI_GETWHEELSCROLLLINES, parameter};
use crate::ffi::window::{
    Hwnd, Message, POINT, WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
    WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSELEAVE, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_POINTERCAPTURECHANGED, WM_POINTERDOWN, WM_POINTERUP, WM_POINTERUPDATE, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
};
use choscorui_core::{
    ClickCounter, Point, PointerButton, PointerDetails, PointerEvent, PointerKind, TouchPointer,
    WheelUnit, WindowEvent, touch_details,
};
use std::time::Instant;

const OUTSIDE: Point = Point::new(-1.0e9, -1.0e9);
const FULL_PRESSURE: f64 = 1024.0;
const PAGE_OF_LINES: u32 = 20;

#[derive(Default)]
pub(super) struct Seat {
    clicks: ClickCounter,
    pressed: Vec<PointerButton>,
    touch: TouchPointer,
    pen: Option<PointerButton>,
    inside: bool,
}

impl Seat {
    pub(super) fn is_inside(&self) -> bool {
        self.inside
    }
}

fn mouse_button(message: &Message) -> Option<(PointerButton, bool)> {
    let extra = |down| {
        let first = Message::high_word(message.wparam) == XBUTTON1;
        (PointerButton::Other(if first { 3 } else { 4 }), down)
    };
    Some(match message.id {
        WM_LBUTTONDOWN => (PointerButton::Primary, true),
        WM_LBUTTONUP => (PointerButton::Primary, false),
        WM_RBUTTONDOWN => (PointerButton::Secondary, true),
        WM_RBUTTONUP => (PointerButton::Secondary, false),
        WM_MBUTTONDOWN => (PointerButton::Middle, true),
        WM_MBUTTONUP => (PointerButton::Middle, false),
        WM_XBUTTONDOWN => extra(true),
        WM_XBUTTONUP => extra(false),
        _ => return None,
    })
}

fn wheel(message: &Message, step: u32) -> Point {
    let turned = f64::from(Message::high_word(message.wparam) as u16 as i16);
    let step = if step > PAGE_OF_LINES {
        PAGE_OF_LINES
    } else {
        step
    };
    let lines = turned / f64::from(WHEEL_DELTA) * f64::from(step);
    if message.id == WM_MOUSEHWHEEL {
        Point::new(lines, 0.0)
    } else {
        Point::new(0.0, -lines)
    }
}

fn pen_details(info: &POINTER_PEN_INFO, click_count: u32) -> PointerDetails {
    let eraser = info.penFlags & (PEN_FLAG_ERASER | PEN_FLAG_INVERTED) != 0;
    PointerDetails {
        kind: if eraser {
            PointerKind::Eraser
        } else {
            PointerKind::Pen
        },
        pressure: if info.penMask & PEN_MASK_PRESSURE == 0 {
            1.0
        } else {
            f64::from(info.pressure) / FULL_PRESSURE
        },
        tilt: Point::new(f64::from(info.tiltX) / 90.0, f64::from(info.tiltY) / 90.0),
        click_count,
    }
}

impl WindowShared {
    pub(super) fn position(&self, point: POINT) -> Point {
        let scale = self.scale.get();
        Point::new(f64::from(point.x) / scale, f64::from(point.y) / scale)
    }

    fn send(&self, event: PointerEvent, details: PointerDetails) {
        self.push(WindowEvent::Pointer {
            event,
            modifiers: modifiers(),
            details,
        });
    }

    fn send_mouse(&self, event: PointerEvent, click_count: u32) {
        let details = PointerDetails {
            click_count,
            ..PointerDetails::default()
        };
        self.send(event, details);
    }

    pub(super) fn pointer(&self, window: Hwnd, message: &Message) -> Option<isize> {
        match message.id {
            WM_MOUSEMOVE => {
                if !std::mem::replace(&mut self.seat.borrow_mut().inside, true) {
                    window.track_leave();
                }
                let position = self.position(message.point());
                self.send_mouse(PointerEvent::Move { position }, 1);
                Some(0)
            }
            WM_MOUSELEAVE => {
                let mut seat = self.seat.borrow_mut();
                seat.inside = false;
                let dragging = !seat.pressed.is_empty();
                drop(seat);
                if !dragging {
                    self.send_mouse(PointerEvent::Move { position: OUTSIDE }, 1);
                }
                Some(0)
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let setting = if message.id == WM_MOUSEWHEEL {
                    SPI_GETWHEELSCROLLLINES
                } else {
                    SPI_GETWHEELSCROLLCHARS
                };
                let position = self.position(window.to_client(message.point()));
                let delta = wheel(message, parameter(setting).unwrap_or(3));
                let unit = WheelUnit::Lines;
                let event = PointerEvent::Wheel {
                    position,
                    delta,
                    unit,
                };
                self.send_mouse(event, 1);
                Some(0)
            }
            WM_CAPTURECHANGED => {
                let pressed = std::mem::take(&mut self.seat.borrow_mut().pressed);
                for button in pressed {
                    let position = OUTSIDE;
                    self.send_mouse(PointerEvent::Up { position, button }, 1);
                }
                Some(0)
            }
            WM_POINTERDOWN | WM_POINTERUP | WM_POINTERUPDATE | WM_POINTERCAPTURECHANGED => {
                let pointer = Message::low_word(message.wparam);
                match pen(pointer) {
                    Some(info) => self.pen(window, message, &info),
                    None => self.touch(window, message, pointer),
                }
                Some(0)
            }
            _ => {
                let (button, down) = mouse_button(message)?;
                self.press(window, self.position(message.point()), button, down);
                let extra = matches!(message.id, WM_XBUTTONDOWN | WM_XBUTTONUP);
                Some(isize::from(extra))
            }
        }
    }

    fn press(&self, window: Hwnd, position: Point, button: PointerButton, down: bool) {
        let mut seat = self.seat.borrow_mut();
        let was_pressed = seat.pressed.contains(&button);
        if down {
            let count = seat.clicks.press(Instant::now(), position, button);
            let first = seat.pressed.is_empty();
            if !was_pressed {
                seat.pressed.push(button);
            }
            drop(seat);
            if first {
                window.capture_pointer();
            }
            self.send_mouse(PointerEvent::Down { position, button }, count);
        } else if was_pressed {
            seat.pressed.retain(|pressed| *pressed != button);
            let count = seat.clicks.release();
            let last = seat.pressed.is_empty();
            drop(seat);
            if last {
                release_capture();
            }
            self.send_mouse(PointerEvent::Up { position, button }, count);
        }
    }

    fn touch(&self, window: Hwnd, message: &Message, pointer: u32) {
        let cancelled = message.id == WM_POINTERCAPTURECHANGED
            || Message::high_word(message.wparam) & POINTER_FLAG_CANCELED != 0;
        let position = self.position(window.to_client(message.point()));
        let mut seat = self.seat.borrow_mut();
        let events = match message.id {
            _ if cancelled => vec![seat.touch.cancel()],
            WM_POINTERDOWN => vec![seat.touch.down(pointer, position)],
            WM_POINTERUP => vec![seat.touch.motion(pointer, position), seat.touch.up(pointer)],
            _ => vec![seat.touch.motion(pointer, position)],
        };
        let now = Instant::now();
        let events: Vec<_> = events
            .into_iter()
            .flatten()
            .map(|event| (event, touch_details(&mut seat.clicks, now, event)))
            .collect();
        drop(seat);
        for (event, details) in events {
            self.send(event, details);
        }
    }

    fn pen(&self, window: Hwnd, message: &Message, info: &POINTER_PEN_INFO) {
        let flags = Message::high_word(message.wparam);
        let cancelled =
            message.id == WM_POINTERCAPTURECHANGED || flags & POINTER_FLAG_CANCELED != 0;
        let position = if cancelled {
            OUTSIDE
        } else {
            self.position(window.to_client(message.point()))
        };
        let contact = flags & POINTER_FLAG_INCONTACT != 0 && !cancelled;
        let mut seat = self.seat.borrow_mut();
        let (event, count) = match (seat.pen, contact) {
            (None, true) => {
                let button = if flags & POINTER_FLAG_SECONDBUTTON == 0 {
                    PointerButton::Primary
                } else {
                    PointerButton::Secondary
                };
                seat.pen = Some(button);
                let count = seat.clicks.press(Instant::now(), position, button);
                (PointerEvent::Down { position, button }, count)
            }
            (Some(button), false) => {
                seat.pen = None;
                let count = seat.clicks.release();
                (PointerEvent::Up { position, button }, count)
            }
            _ => (PointerEvent::Move { position }, 1),
        };
        drop(seat);
        self.send(event, pen_details(info, count));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(id: u32, high: u16) -> Message {
        Message {
            id,
            wparam: usize::from(high) << 16,
            lparam: 0,
        }
    }

    #[test]
    fn a_wheel_turn_away_from_the_user_scrolls_up() {
        let up = wheel(&message(WM_MOUSEWHEEL, 120), 3);
        assert_eq!(up, Point::new(0.0, -3.0));
        let fine = wheel(&message(WM_MOUSEWHEEL, -30_i16 as u16), 4);
        assert_eq!(fine, Point::new(0.0, 1.0));
        let right = wheel(&message(WM_MOUSEHWHEEL, 120), 3);
        assert_eq!(right, Point::new(3.0, 0.0));
        let page = wheel(&message(WM_MOUSEWHEEL, 120), u32::MAX);
        assert_eq!(page, Point::new(0.0, -20.0), "one page per notch");
    }

    #[test]
    fn extra_buttons_have_numbers() {
        let back = mouse_button(&message(WM_XBUTTONDOWN, 1));
        assert_eq!(back, Some((PointerButton::Other(3), true)));
        let forward = mouse_button(&message(WM_XBUTTONUP, 2));
        assert_eq!(forward, Some((PointerButton::Other(4), false)));
        assert_eq!(mouse_button(&message(WM_MOUSEMOVE, 0)), None);
    }

    #[test]
    fn a_pen_reports_its_end_and_pressure() {
        let mut info = POINTER_PEN_INFO {
            penMask: PEN_MASK_PRESSURE,
            pressure: 512,
            tiltX: 45,
            ..POINTER_PEN_INFO::default()
        };
        let details = pen_details(&info, 2);
        assert_eq!(details.kind, PointerKind::Pen);
        assert_eq!(details.pressure, 0.5);
        assert_eq!(details.tilt, Point::new(0.5, 0.0));
        info.penFlags = PEN_FLAG_ERASER;
        info.penMask = 0;
        let details = pen_details(&info, 1);
        assert_eq!((details.kind, details.pressure), (PointerKind::Eraser, 1.0));
    }
}
