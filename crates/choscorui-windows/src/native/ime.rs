use super::window::WindowShared;
use crate::ffi::ime::{
    GCS_COMPSTR, GCS_RESULTSTR, ISC_SHOWUICOMPOSITIONWINDOW, InputContext, enable,
};
use crate::ffi::window::{
    Hwnd, Message, RECT, WM_IME_CHAR, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_IME_SETCONTEXT,
    WM_IME_STARTCOMPOSITION,
};
use choscorui_core::{ImeEvent, TextInputState, WindowEvent};

impl WindowShared {
    pub(super) fn input_method(&self, window: Hwnd, message: &Message) -> Option<isize> {
        match message.id {
            WM_IME_SETCONTEXT => {
                let hidden = ISC_SHOWUICOMPOSITIONWINDOW as i32 as isize;
                Some(window.default(&Message {
                    lparam: message.lparam & !hidden,
                    ..*message
                }))
            }
            WM_IME_STARTCOMPOSITION => {
                self.place_input_method(window);
                Some(0)
            }
            WM_IME_COMPOSITION => {
                self.compose(window, message.lparam as u32);
                Some(0)
            }
            WM_IME_ENDCOMPOSITION => {
                self.stop_composing();
                Some(0)
            }
            WM_IME_CHAR => Some(0),
            _ => None,
        }
    }

    fn compose(&self, window: Hwnd, parts: u32) {
        let Some(context) = InputContext::of(window) else {
            return;
        };
        if parts & GCS_RESULTSTR != 0
            && let Some(text) = context.text(GCS_RESULTSTR)
        {
            self.composing.set(false);
            self.push(WindowEvent::Ime(ImeEvent::CommitText {
                text,
                replacement_utf16: None,
            }));
        }
        if parts & GCS_COMPSTR == 0 {
            if parts == 0 {
                self.stop_composing();
            }
            return;
        }
        let text = context.text(GCS_COMPSTR).unwrap_or_default();
        if text.is_empty() {
            self.stop_composing();
            return;
        }
        let cursor = context.cursor().min(text.encode_utf16().count());
        self.composing.set(true);
        self.push(WindowEvent::Ime(ImeEvent::SetMarkedText {
            text,
            selected_utf16: cursor..cursor,
            replacement_utf16: None,
        }));
    }

    fn stop_composing(&self) {
        if self.composing.replace(false) {
            self.push(WindowEvent::Ime(ImeEvent::SetMarkedText {
                text: String::new(),
                selected_utf16: 0..0,
                replacement_utf16: None,
            }));
        }
    }

    fn place_input_method(&self, window: Hwnd) {
        let caret = self.text_input.borrow().caret;
        let scale = self.scale.get();
        let pixel = |points: f64| (points * scale).round() as i32;
        if let Some(context) = InputContext::of(window) {
            context.place(RECT {
                left: pixel(caret.min_x()),
                top: pixel(caret.min_y()),
                right: pixel(caret.max_x()),
                bottom: pixel(caret.max_y()),
            });
        }
    }

    pub(super) fn set_text_input(&self, state: TextInputState) {
        let previous = self.text_input.replace(state.clone());
        if previous == state {
            return;
        }
        let window = self.hwnd.get();
        let enabled = state.active && !state.secure;
        if enabled != (previous.active && !previous.secure) {
            if !enabled && let Some(context) = InputContext::of(window) {
                context.cancel();
            }
            enable(window, enabled);
        }
        if enabled && previous.caret != state.caret {
            self.place_input_method(window);
        }
        if self.composing.get() && state.marked_utf16.is_none() && previous.marked_utf16.is_some() {
            self.composing.set(false);
            if let Some(context) = InputContext::of(window) {
                context.cancel();
            }
        }
    }
}
