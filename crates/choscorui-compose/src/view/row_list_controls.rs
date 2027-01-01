use choscorui_controls::{
    ControlContext, ControlEvent, ControlKind, CustomControl, MeasureContext, PaintContext,
    ShortcutModifiers, Slot, StyleQuery, VisualState,
};
use choscorui_core::{
    ColorRole, EventPhase, EventReply, Key, KeyEvent, Measured, Point, PointerButton, PointerEvent,
    Rect, SemanticAction, SemanticNode, SemanticRole, SemanticState,
};
use std::cell::Cell;
use std::rc::Rc;

const DRAG_DISTANCE: f64 = 4.0;
const DROP_LINE: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum RowAct {
    Press {
        index: usize,
        modifiers: ShortcutModifiers,
    },
    Click {
        index: usize,
    },
    Activate {
        index: usize,
    },
    Key {
        key: Key,
        modifiers: ShortcutModifiers,
    },
    Drag {
        y: f64,
    },
    Drop {
        y: f64,
    },
    Cancel,
}

pub(super) type Act = Rc<dyn Fn(RowAct) -> bool>;

pub(super) struct ListControl {
    pub(super) act: Act,
    pub(super) row: Rc<dyn Fn(f64) -> Option<usize>>,
    pub(super) movable: bool,
    press: Option<(Point, usize, ShortcutModifiers)>,
    dragging: bool,
}

impl ListControl {
    pub(super) fn new(act: Act, row: Rc<dyn Fn(f64) -> Option<usize>>, movable: bool) -> Self {
        Self {
            act,
            row,
            movable,
            press: None,
            dragging: false,
        }
    }

    fn cancel(&mut self, cx: &mut ControlContext<'_>) -> bool {
        self.press = None;
        let dragging = std::mem::take(&mut self.dragging);
        if dragging {
            cx.capture_pointer(false);
            (self.act)(RowAct::Cancel);
        }
        dragging
    }

    fn pointer(&mut self, cx: &mut ControlContext<'_>, event: PointerEvent) -> EventReply {
        let top = cx.bounds().min_y();
        match event {
            PointerEvent::Down {
                position,
                button: PointerButton::Primary,
            } => {
                cx.request_focus();
                let Some(index) = (self.row)(position.y - top) else {
                    return EventReply::Continue;
                };
                let modifiers = cx.modifiers();
                if cx.click_count() == 2 {
                    self.press = None;
                    (self.act)(RowAct::Activate { index });
                } else {
                    self.press = Some((position, index, modifiers));
                    (self.act)(RowAct::Press { index, modifiers });
                }
                EventReply::Continue
            }
            PointerEvent::Move { position } => {
                if let Some((start, ..)) = self.press
                    && self.movable
                    && !self.dragging
                {
                    self.dragging = (position.y - start.y).abs() >= DRAG_DISTANCE;
                    if self.dragging {
                        cx.capture_pointer(true);
                    }
                }
                if !self.dragging {
                    return EventReply::Continue;
                }
                let y = position.y - top;
                (self.act)(RowAct::Drag { y });
                EventReply::Stop
            }
            PointerEvent::Up {
                position,
                button: PointerButton::Primary,
            } => {
                let press = self.press.take();
                if std::mem::take(&mut self.dragging) {
                    cx.capture_pointer(false);
                    let y = position.y - top;
                    (self.act)(RowAct::Drop { y });
                    return EventReply::Stop;
                }
                if let Some((_, index, modifiers)) = press
                    && modifiers == ShortcutModifiers::default()
                {
                    (self.act)(RowAct::Click { index });
                }
                EventReply::Continue
            }
            _ => EventReply::Continue,
        }
    }
}

impl CustomControl for ListControl {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        Measured::new(cx.constraints.min)
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        if cx.phase() == EventPhase::Capture {
            return EventReply::Continue;
        }
        match event {
            ControlEvent::Pointer(event) => self.pointer(cx, *event),
            ControlEvent::Key(KeyEvent::Down { key, .. }) if cx.is_focused() => {
                if *key == Key::Escape && self.cancel(cx) {
                    return EventReply::Stop;
                }
                let modifiers = cx.modifiers();
                if (self.act)(RowAct::Key {
                    key: *key,
                    modifiers,
                }) {
                    EventReply::Stop
                } else {
                    EventReply::Continue
                }
            }
            ControlEvent::Dismiss => {
                self.cancel(cx);
                EventReply::Continue
            }
            _ => EventReply::Continue,
        }
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let root = cx.style(StyleQuery::new(ControlKind::ScrollArea, Slot::Root).state(cx.state));
        cx.ring_inside(cx.bounds, &root);
    }

    fn semantics(&self) -> SemanticNode {
        node(SemanticRole::List, None)
    }
}

#[derive(Default)]
pub(super) struct RowFlags {
    pub(super) selected: Cell<bool>,
    pub(super) active: Cell<bool>,
    pub(super) current: Cell<bool>,
    pub(super) above: Cell<bool>,
    pub(super) below: Cell<bool>,
}

pub(super) struct RowControl {
    pub(super) index: usize,
    pub(super) act: Act,
    pub(super) flags: Rc<RowFlags>,
}

impl CustomControl for RowControl {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        Measured::new(cx.constraints.min)
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        if matches!(event, ControlEvent::Hover(_)) {
            cx.request_paint();
        }
        EventReply::Continue
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let flags = &self.flags;
        let (selected, active) = (flags.selected.get(), flags.active.get());
        let state = cx
            .state
            .set(VisualState::SELECTED, selected)
            .set(VisualState::HIGHLIGHTED, selected && active);
        let row = cx.style(StyleQuery::new(ControlKind::ListView, Slot::Row).state(state));
        cx.paint_box(cx.bounds, &row);
        if flags.current.get() && active {
            let ring = StyleQuery::new(ControlKind::ListView, Slot::Root)
                .state(VisualState::FOCUS_VISIBLE);
            let ring = cx.style(ring);
            cx.ring_inside(cx.bounds, &ring);
        }
        let bounds = cx.bounds;
        let color = cx.tokens.color(ColorRole::Primary);
        for (shown, y) in [
            (flags.above.get(), bounds.min_y()),
            (flags.below.get(), bounds.max_y() - DROP_LINE),
        ] {
            if shown {
                let line = Rect::from_xywh(bounds.min_x(), y, bounds.size.width, DROP_LINE);
                cx.list.fill_rect(line, color);
            }
        }
    }

    fn semantics(&self) -> SemanticNode {
        node(SemanticRole::ListItem, Some(self.flags.selected.get()))
    }

    fn perform(
        &mut self,
        _cx: &mut ControlContext<'_>,
        action: SemanticAction,
        _value: Option<&str>,
    ) -> bool {
        action == SemanticAction::Activate
            && (self.act)(RowAct::Press {
                index: self.index,
                modifiers: ShortcutModifiers::default(),
            })
    }

    fn focusable(&self) -> bool {
        false
    }
}

fn node(role: SemanticRole, selected: Option<bool>) -> SemanticNode {
    SemanticNode {
        role,
        name: String::new(),
        description: String::new(),
        value: None,
        state: SemanticState {
            selected,
            ..SemanticState::default()
        },
        relations: Vec::new(),
        actions: match role {
            SemanticRole::ListItem => vec![SemanticAction::Activate],
            _ => vec![SemanticAction::Focus],
        },
        text: None,
    }
}
