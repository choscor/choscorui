use super::adapt::watch_node;
use super::effects::Attach;
use super::state::Binding;
use choscorui_controls::{ControlMessage, ControlValue, SheetSide};
use choscorui_core::{Length, NodeId, Rect, Size};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SheetStop {
    Fraction(f64),
    Points(f64),
}

impl SheetStop {
    pub const HALF: Self = Self::Fraction(0.5);
    pub const FULL: Self = Self::Fraction(1.0);

    fn length(self, room: f64) -> f64 {
        let length = match self {
            Self::Fraction(part) => room * part,
            Self::Points(points) => points,
        };
        length.max(0.0).min(room)
    }
}

const DISMISS: f64 = 0.75;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Release {
    Stay(usize),
    Dismiss,
}

#[derive(Default)]
pub(super) struct SheetStops {
    stops: RefCell<Vec<SheetStop>>,
    room: Cell<f64>,
}

impl SheetStops {
    pub fn is_empty(&self) -> bool {
        self.stops.borrow().is_empty()
    }

    fn lengths(&self) -> Vec<f64> {
        let room = self.room.get();
        let stops = self.stops.borrow();
        stops.iter().map(|stop| stop.length(room)).collect()
    }

    fn range(&self) -> (f64, f64) {
        let lengths = self.lengths();
        (
            lengths.iter().copied().fold(f64::INFINITY, f64::min),
            lengths.iter().copied().fold(0.0, f64::max),
        )
    }

    pub fn shown(&self, wanted: f64) -> (f64, f64) {
        let (least, most) = self.range();
        (wanted.clamp(least, most), (least - wanted).max(0.0))
    }

    pub fn release(&self, wanted: f64) -> Release {
        if wanted < self.range().0 * DISMISS {
            return Release::Dismiss;
        }
        let lengths = self.lengths();
        let distance = |index: &usize| (lengths[*index] - wanted).abs();
        let nearest = (0..lengths.len()).min_by(|a, b| distance(a).total_cmp(&distance(b)));
        Release::Stay(nearest.unwrap_or(0))
    }
}

#[derive(Clone)]
pub(super) struct SheetPanel {
    pub layer: NodeId,
    pub panel: NodeId,
    pub side: SheetSide,
    pub stops: Rc<SheetStops>,
}

pub(super) fn sheet_stops(stops: Vec<SheetStop>, stop: Binding<usize>) -> Attach {
    Box::new(move |cx, _| {
        let Some(sheet) = cx.env.value::<SheetPanel>().cloned() else {
            return;
        };
        let tall = matches!(sheet.side, SheetSide::Top | SheetSide::Bottom);
        *sheet.stops.stops.borrow_mut() = stops;
        let room = cx.state(0.0);
        let held = cx.state(None::<f64>);
        let known = sheet.stops.clone();
        watch_node(cx, sheet.layer, move |frame: Rect| {
            let length = if tall {
                frame.size.height
            } else {
                frame.size.width
            };
            known.room.set(length);
            room.set(length);
        });
        cx.inner
            .data(sheet.panel)
            .handlers
            .push(Rc::new(move |message| match message {
                ControlMessage::Changed(ControlValue::Number(length)) => held.set(Some(*length)),
                ControlMessage::Changed(ControlValue::Index(Some(index))) => {
                    held.set(None);
                    stop.set(*index);
                }
                _ => {}
            }));
        cx.react(move |inner| {
            if room.get() <= 0.0 {
                return;
            }
            let lengths = sheet.stops.lengths();
            let chosen = lengths.get(stop.get()).or(lengths.last());
            let Some(length) = held.get().or(chosen.copied()) else {
                return;
            };
            let mut style = inner.engine.style(sheet.panel).cloned().unwrap_or_default();
            let length = Length::Points(length);
            if tall {
                style.height = length;
            } else {
                style.width = length;
                style.min = Size::new(0.0, style.min.height);
                style.max = Size::new(f64::INFINITY, style.max.height);
            }
            inner.set_style(sheet.panel, style);
        });
    })
}
