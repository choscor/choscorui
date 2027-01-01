use super::Client;
use crate::InputEvent;
use crate::ffi::x11::{Bytes, XCB_INPUT_TOUCH_BEGIN, XCB_INPUT_TOUCH_UPDATE};
use choscorui_core::WindowEvent;
use std::time::Instant;

impl Client {
    pub(super) fn touch_event(&self, event: &Bytes) {
        let id = event.u32(16);
        let pixels = (event.fp1616(40), event.fp1616(44));
        let Some((window, position)) = self.pointer_target(event.u32(24), pixels) else {
            return;
        };
        let now = Instant::now();
        let (modifiers, events) = {
            let mut seat = self.seat.borrow_mut();
            seat.device = event.u16(10);
            seat.root = (
                event.fp1616(32).round() as i32,
                event.fp1616(36).round() as i32,
            );
            let touch = InputEvent::Touch {
                id: id.cast_signed(),
                x: position.x,
                y: position.y,
            };
            if seat.input.dispatch(touch).is_err() {
                return;
            }
            let mut changes = Vec::with_capacity(2);
            match event.u16(8) {
                XCB_INPUT_TOUCH_BEGIN => changes.extend(seat.touch.down(id, position)),
                XCB_INPUT_TOUCH_UPDATE => changes.extend(seat.touch.motion(id, position)),
                _ => {
                    changes.extend(seat.touch.motion(id, position));
                    changes.extend(seat.touch.up(id));
                }
            }
            let modifiers = seat.keyboard.modifiers();
            let events: Vec<_> = changes
                .into_iter()
                .map(|event| {
                    (
                        event,
                        choscorui_core::touch_details(&mut seat.clicks, now, event),
                    )
                })
                .collect();
            (modifiers, events)
        };
        for (event, details) in events {
            window.shared.push(WindowEvent::Pointer {
                event,
                modifiers,
                details,
            });
        }
    }
}
