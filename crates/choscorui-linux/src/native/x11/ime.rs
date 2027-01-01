use super::{Client, X11Surface};
use crate::ffi::xlib::{self, ImEvent, InputContext, InputMethod, Opened, PreeditChange, XimWatch};
use crate::ffi::xlib_xcb::{SharedDisplay, XlibEvent};
use crate::native::types::{ImeEvent, WindowEvent};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::rc::Rc;

struct Context {
    context: InputContext,
    focused: bool,
}

#[derive(Default)]
pub(crate) struct Composition {
    marked: HashMap<u32, Vec<char>>,
}

impl Composition {
    pub(crate) fn convert(&mut self, event: ImEvent) -> Option<(u32, ImeEvent)> {
        match event {
            ImEvent::Key { .. } => None,
            ImEvent::Commit { window, text } => {
                self.marked.remove(&window);
                let event = ImeEvent::CommitText {
                    text,
                    replacement_utf16: None,
                };
                Some((window, event))
            }
            ImEvent::Preedit(PreeditChange::Start(window)) => {
                self.marked.insert(window, Vec::new());
                None
            }
            ImEvent::Preedit(PreeditChange::Draw {
                window,
                caret,
                first,
                length,
                text,
            }) => {
                if text.is_empty() && !self.marked.contains_key(&window) {
                    return None;
                }
                let marked = self.marked.entry(window).or_default();
                let (text, caret) = draw(marked, (caret, first, length), &text);
                let event = ImeEvent::SetMarkedText {
                    text,
                    selected_utf16: caret..caret,
                    replacement_utf16: None,
                };
                Some((window, event))
            }
            ImEvent::Preedit(PreeditChange::Done(window)) => {
                self.end(window).map(|event| (window, event))
            }
        }
    }

    pub(crate) fn end(&mut self, window: u32) -> Option<ImeEvent> {
        self.marked.remove(&window).map(|_| ImeEvent::Unmark)
    }

    pub(crate) fn end_all(&mut self) -> Vec<(u32, ImeEvent)> {
        let mut windows: Vec<u32> = self.marked.drain().map(|(window, _)| window).collect();
        windows.sort_unstable();
        windows
            .into_iter()
            .map(|window| (window, ImeEvent::Unmark))
            .collect()
    }
}

fn draw(
    marked: &mut Vec<char>,
    (caret, first, length): (usize, usize, usize),
    text: &str,
) -> (String, usize) {
    let first = first.min(marked.len());
    let end = first.saturating_add(length).min(marked.len());
    marked.splice(first..end, text.chars());
    let caret = marked[..caret.min(marked.len())]
        .iter()
        .map(|character| character.len_utf16())
        .sum();
    (marked.iter().collect(), caret)
}

enum Instantiated {
    Nothing,
    Method,
    Unusable,
}

pub(crate) struct Ime {
    display: Rc<SharedDisplay>,
    watch: XimWatch,
    method: Option<Rc<InputMethod>>,
    contexts: HashMap<u32, Context>,
    composition: Composition,
}

impl Ime {
    pub(crate) fn open(display: &Rc<SharedDisplay>) -> Option<Self> {
        let watch = XimWatch::new(display);
        if !watch.watch() {
            return None;
        }
        let mut ime = Self {
            display: Rc::clone(display),
            watch,
            method: None,
            contexts: HashMap::new(),
            composition: Composition::default(),
        };
        match ime.instantiate() {
            Instantiated::Unusable => None,
            Instantiated::Nothing | Instantiated::Method => Some(ime),
        }
    }

    fn instantiate(&mut self) -> Instantiated {
        if self.method.is_some() || !self.watch.take_instantiable() {
            return Instantiated::Nothing;
        }
        match InputMethod::open(&self.display) {
            Opened::Method(method) => {
                self.watch.unwatch();
                self.method = Some(method);
                Instantiated::Method
            }
            Opened::Unusable => {
                self.watch.unwatch();
                Instantiated::Unusable
            }
            Opened::Missing => Instantiated::Nothing,
        }
    }
}

impl Client {
    pub(crate) fn has_input_method(&self) -> bool {
        self.ime
            .borrow()
            .as_ref()
            .is_some_and(|ime| ime.method.is_some())
    }

    pub(crate) fn text_input_changed(&self, window: &X11Surface) {
        let state = window.shared.text_input.borrow().clone();
        let focused = window.shared.focused.get();
        let mut slot = self.ime.borrow_mut();
        let Some(ime) = slot.as_mut() else {
            return;
        };
        if !state.active || state.secure {
            let removed = ime.contexts.remove(&window.id);
            let unmark = ime.composition.end(window.id);
            drop(slot);
            drop(removed);
            xlib::take_preedit_changes();
            if let Some(event) = unmark {
                window.shared.push(WindowEvent::Ime(event));
            }
            return;
        }
        let Some(method) = ime.method.as_ref() else {
            return;
        };
        let context = match ime.contexts.entry(window.id) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let Some(context) = method.create_context(window.id) else {
                    return;
                };
                entry.insert(Context {
                    context,
                    focused: false,
                })
            }
        };
        if context.focused != focused {
            context.context.set_focus(focused);
            context.focused = focused;
        }
        let scale = window.shared.scale.get();
        let caret = state.caret;
        let spot = |value: f64| (value * scale).round().clamp(0.0, f64::from(i16::MAX)) as i16;
        context.context.set_spot((
            spot(caret.origin.x),
            spot(caret.origin.y + caret.size.height),
        ));
    }

    pub(crate) fn ime_focus(&self, id: u32, focused: bool) {
        if let Some(context) = self
            .ime
            .borrow_mut()
            .as_mut()
            .and_then(|ime| ime.contexts.get_mut(&id))
            .filter(|context| context.focused != focused)
        {
            context.context.set_focus(focused);
            context.focused = focused;
        }
    }

    pub(crate) fn ime_forget(&self, id: u32) {
        let removed = self.ime.borrow_mut().as_mut().map(|ime| {
            ime.composition.end(id);
            ime.contexts.remove(&id)
        });
        drop(removed);
        xlib::take_preedit_changes();
    }

    pub(crate) fn ime_filter_key(&self, window: u32, event: &mut XlibEvent) -> bool {
        let focused = self
            .ime
            .borrow()
            .as_ref()
            .and_then(|ime| ime.contexts.get(&window))
            .is_some_and(|context| context.focused);
        if focused {
            event.set_key_window(window);
        }
        self.ime_filter(event)
    }

    pub(crate) fn ime_filter(&self, event: &mut XlibEvent) -> bool {
        let taken = self.display.filter(event);
        for change in xlib::take_preedit_changes() {
            self.ime_push(ImEvent::Preedit(change));
        }
        taken
    }

    pub(crate) fn ime_put_back(&self, event: &XlibEvent) {
        let put_back = self.display.put_back(event, &|window| {
            self.ime
                .borrow()
                .as_ref()?
                .contexts
                .get(&window)
                .and_then(|context| context.context.raw())
        });
        match put_back {
            Some(ImEvent::Key {
                window,
                keycode,
                pressed,
            }) => self.key_code(u32::from(keycode), pressed, window),
            Some(event) => self.ime_push(event),
            None => {}
        }
    }

    fn ime_push(&self, event: ImEvent) {
        let converted = self
            .ime
            .borrow_mut()
            .as_mut()
            .and_then(|ime| ime.composition.convert(event));
        if let Some((id, event)) = converted
            && let Some(window) = self.window(id)
        {
            window.shared.push(WindowEvent::Ime(event));
        }
    }

    pub(crate) fn ime_refresh(&self) -> bool {
        let (lost, unmarks, stopped, instantiated) = {
            let mut slot = self.ime.borrow_mut();
            let Some(ime) = slot.as_mut() else {
                return false;
            };
            let mut lost = HashMap::new();
            let mut unmarks = Vec::new();
            let stopped = ime.method.as_ref().is_some_and(|method| !method.is_alive());
            if stopped {
                lost = std::mem::take(&mut ime.contexts);
                ime.method = None;
                unmarks = ime.composition.end_all();
                ime.watch.watch();
            }
            (lost, unmarks, stopped, ime.instantiate())
        };
        drop(lost);
        for (id, event) in unmarks {
            if let Some(window) = self.window(id) {
                window.shared.push(WindowEvent::Ime(event));
            }
        }
        if matches!(instantiated, Instantiated::Method) {
            let windows: Vec<Rc<X11Surface>> = self.windows.borrow().clone();
            for window in windows {
                self.text_input_changed(&window);
            }
        }
        stopped || !matches!(instantiated, Instantiated::Nothing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_splice_the_marked_text_and_count_the_caret_in_utf16() {
        let mut marked = Vec::new();
        assert_eq!(draw(&mut marked, (2, 0, 0), "xin"), ("xin".to_owned(), 2));
        assert_eq!(draw(&mut marked, (4, 1, 2), "👩a"), ("x👩a".to_owned(), 4));
        assert_eq!(draw(&mut marked, (9, 7, 4), "!"), ("x👩a!".to_owned(), 5));
        assert_eq!(draw(&mut marked, (0, 0, 9), ""), (String::new(), 0));
    }

    #[test]
    fn a_stop_of_the_input_method_unmarks_each_composition() {
        let mut composition = Composition::default();
        for window in [9, 4] {
            composition.convert(ImEvent::Preedit(PreeditChange::Start(window)));
        }
        composition.convert(ImEvent::Preedit(PreeditChange::Draw {
            window: 4,
            caret: 1,
            first: 0,
            length: 0,
            text: "é".to_owned(),
        }));
        assert_eq!(
            composition.end_all(),
            vec![(4, ImeEvent::Unmark), (9, ImeEvent::Unmark)]
        );
        assert!(composition.end_all().is_empty());
        assert_eq!(composition.end(4), None);
        assert_eq!(
            composition.convert(ImEvent::Preedit(PreeditChange::Done(4))),
            None
        );
    }
}
