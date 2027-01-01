use super::{ScrollBar, ScrollBarInput, ScrollOrientation};
use crate::custom::{ControlContext, MeasureContext};
use crate::style::{ControlKind, PaintContext, Slot, StyleQuery, VisualState};
use choscorui_core::{EventReply, Point, PointerButton, PointerEvent, Rect, WheelUnit};

const OVERFLOW: f64 = 0.5;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct OverlayScrollReply {
    pub consumed: bool,
    pub scrolled: bool,
    pub repaint: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OverlayScrollBar {
    bar: ScrollBar,
    viewport: Rect,
    thickness: f64,
    hovered: bool,
}

impl OverlayScrollBar {
    pub fn new(orientation: ScrollOrientation) -> Self {
        Self {
            bar: ScrollBar::new("", orientation),
            viewport: Rect::default(),
            thickness: 0.0,
            hovered: false,
        }
    }

    pub fn orientation(&self) -> ScrollOrientation {
        self.bar.orientation()
    }

    pub fn arrange(&mut self, cx: &MeasureContext<'_>, viewport: Rect) {
        let bar = cx.style(StyleQuery::new(ControlKind::ScrollArea, Slot::Scrollbar));
        self.thickness = match self.orientation() {
            ScrollOrientation::Vertical => bar.min_width,
            ScrollOrientation::Horizontal => bar.min_height,
        };
        self.viewport = viewport;
        self.bar.set_direction(cx.direction);
        let (content, offset) = (self.bar.content, self.bar.value());
        self.set_scroll(content, offset);
    }

    pub fn set_scroll(&mut self, content: f64, offset: f64) {
        let length = self.length();
        self.bar.set_range(content, length, length);
        self.bar.set_value(offset);
    }

    pub fn offset(&self) -> f64 {
        self.bar.value()
    }

    pub fn maximum(&self) -> f64 {
        self.bar.maximum()
    }

    pub fn length(&self) -> f64 {
        match self.orientation() {
            ScrollOrientation::Vertical => self.viewport.size.height,
            ScrollOrientation::Horizontal => self.viewport.size.width,
        }
    }

    pub fn is_needed(&self) -> bool {
        self.length() > 0.0 && self.bar.content > self.length() + OVERFLOW
    }

    pub fn dragging(&self) -> bool {
        self.bar.drag.is_some()
    }

    pub fn track(&self) -> Option<Rect> {
        if !self.is_needed() {
            return None;
        }
        let (view, t) = (self.viewport, self.thickness);
        Some(match self.orientation() {
            ScrollOrientation::Vertical => {
                let x = if self.bar.rtl {
                    view.min_x()
                } else {
                    view.max_x() - t
                };
                Rect::from_xywh(x, view.min_y(), t, view.size.height)
            }
            ScrollOrientation::Horizontal => {
                Rect::from_xywh(view.min_x(), view.max_y() - t, view.size.width, t)
            }
        })
    }

    pub fn thumb(&self) -> Option<Rect> {
        self.track().map(|track| self.bar.thumb_rect(track))
    }

    pub fn pointer(&mut self, event: &PointerEvent) -> OverlayScrollReply {
        let mut reply = OverlayScrollReply::default();
        let Some(track) = self.track() else {
            reply.repaint = self.release();
            return reply;
        };
        match *event {
            PointerEvent::Down {
                position,
                button: PointerButton::Primary,
            } if track.contains(position) => {
                let before = self.dragging();
                reply.scrolled = self.bar.handle(ScrollBarInput::Press {
                    at: self.bar.along(track, position),
                });
                reply.consumed = true;
                reply.repaint = reply.scrolled || before != self.dragging();
            }
            PointerEvent::Move { position } => {
                let hovered = self.thumb().is_some_and(|thumb| thumb.contains(position));
                reply.repaint = hovered != self.hovered;
                self.hovered = hovered;
                if self.dragging() {
                    reply.scrolled = self.bar.handle(ScrollBarInput::Drag {
                        at: self.bar.along(track, position),
                    });
                    reply.consumed = true;
                }
            }
            PointerEvent::Up {
                button: PointerButton::Primary,
                ..
            } if self.dragging() => {
                self.bar.handle(ScrollBarInput::Release);
                reply.consumed = true;
                reply.repaint = true;
            }
            _ => {}
        }
        reply
    }

    pub fn release(&mut self) -> bool {
        let changed = self.hovered || self.dragging();
        self.hovered = false;
        self.bar.handle(ScrollBarInput::Release);
        changed
    }

    pub fn paint(&self, cx: &mut PaintContext<'_>) {
        let Some(track) = self.track() else {
            return;
        };
        let state = cx
            .state
            .set(VisualState::HOVERED, self.hovered)
            .set(VisualState::PRESSED, self.dragging());
        self.bar.paint_track(cx, track, state);
    }

    pub(crate) fn set_viewport(&mut self, viewport: Rect) {
        self.viewport = viewport;
        self.set_content(self.bar.content);
    }

    pub(crate) fn scroll_to(&mut self, offset: f64) -> bool {
        self.bar.set_value(offset)
    }

    pub(crate) fn set_content(&mut self, content: f64) {
        self.set_scroll(content, self.offset());
    }

    pub(crate) fn reveal(&mut self, start: f64, end: f64) -> bool {
        let (offset, length) = (self.offset(), self.length());
        if start < offset {
            self.scroll_to(start)
        } else if end > offset + length {
            self.scroll_to(end.min(start + length) - length)
        } else {
            false
        }
    }

    pub(crate) fn wheel(
        &mut self,
        cx: &mut ControlContext<'_>,
        delta: Point,
        unit: WheelUnit,
        line: f64,
    ) -> EventReply {
        let scale = match unit {
            WheelUnit::Points => 1.0,
            WheelUnit::Lines => line,
        };
        if delta.y != 0.0 && self.scroll_to(self.offset() + delta.y * scale) {
            cx.request_paint();
            EventReply::Stop
        } else {
            EventReply::Continue
        }
    }

    pub(crate) fn hosted_pointer(
        &mut self,
        cx: &mut ControlContext<'_>,
        event: &PointerEvent,
    ) -> Option<bool> {
        let dragging = self.dragging();
        let reply = self.pointer(event);
        if dragging != self.dragging() {
            cx.capture_pointer(self.dragging());
        }
        if reply.repaint || reply.scrolled {
            cx.request_paint();
        }
        reply.consumed.then_some(reply.scrolled)
    }
}
