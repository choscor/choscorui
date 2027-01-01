use crate::custom::{ControlContext, ControlEvent, MeasureContext};
use crate::form::measured::{paint_wrapped, wrapped_height};
use crate::hosted::Parts;
use crate::style::{
    ButtonVariant, ControlKind, ControlSize, PaintContext, Slot, StyleQuery, TextAlign, VisualState,
};
use choscorui_core::{
    EventPhase, EventReply, Key, KeyEvent, Point, PointerButton, PointerEvent, Rect, SemanticParts,
    SemanticRole,
};

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PanelText {
    pub title: String,
    pub description: String,
    pub title_end: f64,
}

impl PanelText {
    pub fn new(title: impl Into<String>, description: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: description.into(),
            title_end: 0.0,
        }
    }

    pub fn joined(&self) -> String {
        [self.title.as_str(), self.description.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn height(&self, cx: &MeasureContext<'_>, query: StyleQuery, width: f64) -> f64 {
        let title = cx.style(query.slot(Slot::Title));
        let description = cx.style(query.slot(Slot::Description));
        let header = cx.style(query.slot(Slot::Header));
        let title_width = (width - self.title_end).max(0.0);
        let title_height = wrapped_height(&self.title, &title.text, title_width, cx.text);
        let description_height =
            wrapped_height(&self.description, &description.text, width, cx.text);
        let gap = if title_height > 0.0 && description_height > 0.0 {
            header.gap
        } else {
            0.0
        };
        title_height + gap + description_height
    }

    pub fn paint(
        &self,
        cx: &mut PaintContext<'_>,
        query: StyleQuery,
        rect: Rect,
        align: TextAlign,
    ) {
        let title = cx.style(query.slot(Slot::Title));
        let description = cx.style(query.slot(Slot::Description));
        let header = cx.style(query.slot(Slot::Header));
        let width = rect.size.width;
        let title_width = (width - self.title_end).max(0.0);
        let title_height = wrapped_height(&self.title, &title.text, title_width, cx.text);
        let title_x = if cx.rtl {
            rect.max_x() - title_width
        } else {
            rect.origin.x
        };
        let title_rect = Rect::from_xywh(title_x, rect.origin.y, title_width, title_height);
        paint_wrapped(cx, title_rect, &self.title, &title, align);
        let top = if title_height > 0.0 {
            title_rect.max_y() + header.gap
        } else {
            rect.origin.y
        };
        let height = wrapped_height(&self.description, &description.text, width, cx.text);
        let description_rect = Rect::from_xywh(rect.origin.x, top, width, height);
        paint_wrapped(cx, description_rect, &self.description, &description, align);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PanelButton {
    pub label: String,
    pub variant: ButtonVariant,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Buttons {
    pub buttons: Vec<PanelButton>,
    pub rects: Vec<Rect>,
    pub size: ControlSize,
}

impl Buttons {
    fn query(&self, variant: ButtonVariant, state: VisualState) -> StyleQuery {
        StyleQuery::new(ControlKind::Button, Slot::Root)
            .variant(variant)
            .size(self.size)
            .state(state)
    }

    pub fn width(cx: &MeasureContext<'_>, button: &PanelButton) -> f64 {
        Self::default().button_width(cx, button)
    }

    pub fn button_height(cx: &MeasureContext<'_>) -> f64 {
        Self::default().one_height(cx)
    }

    pub fn button_width(&self, cx: &MeasureContext<'_>, button: &PanelButton) -> f64 {
        let style = cx.style(self.query(button.variant, VisualState::NONE));
        (cx.text.width(&button.label, &style.text) + style.padding.horizontal())
            .max(style.min_width)
    }

    pub fn one_height(&self, cx: &MeasureContext<'_>) -> f64 {
        cx.style(self.query(ButtonVariant::Default, VisualState::NONE))
            .min_height
    }

    pub fn wrap(&self, cx: &MeasureContext<'_>, rect: Rect, gap: f64, centered: bool) -> Vec<Rect> {
        let height = self.one_height(cx);
        let room = rect.size.width.max(0.0);
        let widths: Vec<f64> = self
            .buttons
            .iter()
            .map(|button| self.button_width(cx, button).min(room))
            .collect();
        let rtl = cx.rtl();
        let mut rects = Vec::with_capacity(widths.len());
        let (mut start, mut y) = (0, rect.origin.y);
        while start < widths.len() {
            let (mut end, mut used) = (start + 1, widths[start]);
            while end < widths.len() && used + gap + widths[end] <= room {
                used += gap + widths[end];
                end += 1;
            }
            let free = room - used;
            let mut offset = if centered { free / 2.0 } else { free };
            for width in &widths[start..end] {
                let x = if rtl {
                    rect.max_x() - offset - width
                } else {
                    rect.origin.x + offset
                };
                rects.push(Rect::from_xywh(x, y, *width, height));
                offset += width + gap;
            }
            y += height + gap;
            start = end;
        }
        rects
    }

    pub fn wrapped_height(&self, cx: &MeasureContext<'_>, width: f64, gap: f64) -> f64 {
        let rect = Rect::from_xywh(0.0, 0.0, width, 0.0);
        self.wrap(cx, rect, gap, false)
            .last()
            .map_or(0.0, |last| last.max_y())
    }

    pub fn height(&self, cx: &MeasureContext<'_>, stacked: bool, gap: f64) -> f64 {
        let count = self.buttons.len();
        if count == 0 {
            return 0.0;
        }
        let one = self.one_height(cx);
        if stacked {
            one * count as f64 + gap * (count - 1) as f64
        } else {
            one
        }
    }

    pub fn place_row(&mut self, cx: &MeasureContext<'_>, rect: Rect, gap: f64) {
        let height = self.one_height(cx);
        let widths: Vec<f64> = self
            .buttons
            .iter()
            .map(|button| self.button_width(cx, button))
            .collect();
        let total = widths.iter().sum::<f64>() + gap * widths.len().saturating_sub(1) as f64;
        let rtl = cx.rtl();
        let mut x = if rtl {
            rect.origin.x + total
        } else {
            rect.max_x() - total
        };
        self.rects = widths
            .iter()
            .map(|width| {
                let origin = if rtl { x - width } else { x };
                let button = Rect::from_xywh(origin, rect.origin.y, *width, height);
                x = if rtl {
                    x - width - gap
                } else {
                    x + width + gap
                };
                button
            })
            .collect();
    }

    pub fn place_column(&mut self, cx: &MeasureContext<'_>, rect: Rect, gap: f64) {
        let height = self.one_height(cx);
        self.rects = (0..self.buttons.len())
            .map(|index| {
                let y = rect.origin.y + index as f64 * (height + gap);
                Rect::from_xywh(rect.origin.x, y, rect.size.width, height)
            })
            .collect();
    }

    pub fn semantic_parts(
        &self,
        focused: Option<usize>,
        enabled: bool,
        parent: Option<usize>,
        parts: &mut SemanticParts,
    ) {
        for (index, (button, rect)) in self.buttons.iter().zip(&self.rects).enumerate() {
            let role = SemanticRole::Button;
            crate::hosted::pressable(parts, parent, role, &button.label, *rect, enabled);
            if focused == Some(index) {
                parts.set_focused(Some(parts.len() - 1));
            }
        }
    }

    pub fn hit(&self, point: Point) -> Option<usize> {
        crate::hosted::hit(&self.rects, point)
    }

    pub fn paint(
        &self,
        cx: &mut PaintContext<'_>,
        focused: Option<usize>,
        parts: &Parts,
        focus_visible: bool,
    ) {
        let host = cx.state;
        for (index, (button, rect)) in self.buttons.iter().zip(&self.rects).enumerate() {
            let state = parts.state(index, host).set(
                VisualState::FOCUS_VISIBLE,
                focus_visible && focused == Some(index),
            );
            let style = cx.style(self.query(button.variant, state));
            cx.slot(*rect, &style, |cx, inner| {
                cx.label(inner, &button.label, &style, TextAlign::Center);
            });
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct ButtonStops {
    pub focus: usize,
    pub parts: Parts,
}

impl ButtonStops {
    pub fn event(
        &mut self,
        cx: &mut ControlContext<'_>,
        event: &ControlEvent,
        buttons: &Buttons,
    ) -> (EventReply, Option<usize>) {
        if cx.phase() != EventPhase::Target {
            return (EventReply::Continue, None);
        }
        let pressed = self.parts.pressed;
        self.parts.track(cx, event, |point| buttons.hit(point));
        let count = buttons.buttons.len();
        match event {
            ControlEvent::Pointer(PointerEvent::Down {
                button: PointerButton::Primary,
                ..
            }) => match self.parts.pressed {
                Some(index) => {
                    self.focus = index;
                    cx.request_focus();
                    (EventReply::Stop, None)
                }
                None => (EventReply::Continue, None),
            },
            ControlEvent::Pointer(PointerEvent::Up { .. }) if pressed.is_some() => {
                let activated = pressed.filter(|index| self.parts.hovered == Some(*index));
                (EventReply::Stop, activated)
            }
            ControlEvent::Key(KeyEvent::Down { key: Key::Tab, .. }) => {
                match crate::hosted::tab_stop(self.focus, count, cx.modifiers().shift) {
                    Some(next) => {
                        self.focus = next;
                        cx.request_paint();
                        cx.request_semantics();
                        (EventReply::Stop, None)
                    }
                    None => (EventReply::Continue, None),
                }
            }
            ControlEvent::Key(KeyEvent::Down {
                key: Key::Enter | Key::Space,
                repeat: false,
            }) if self.focus < count => (EventReply::Stop, Some(self.focus)),
            ControlEvent::FocusChanged(focused) => {
                if *focused {
                    self.focus = if cx.modifiers().shift {
                        count.saturating_sub(1)
                    } else {
                        0
                    };
                }
                cx.request_paint();
                cx.request_semantics();
                (EventReply::Continue, None)
            }
            _ => (EventReply::Continue, None),
        }
    }
}
