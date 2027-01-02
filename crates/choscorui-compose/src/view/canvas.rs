use super::View;
use super::host::Cx;
use choscorui_controls::{
    CanvasInput, CanvasView, ControlContext, ControlEvent, CustomControl, MeasureContext,
    PaintContext,
};
use choscorui_core::{
    DesignTokens, Dirty, DisplayList, EventPhase, EventReply, KeyEvent, Measured, Point,
    PointerButton, PointerEvent, Rect, Scene, SemanticAction, SemanticNode, SemanticRole,
    SemanticState, Size, WheelUnit,
};
use std::borrow::Cow;
use std::rc::Rc;

const WHEEL_LINE: f64 = 20.0;

pub struct CanvasContext<'a> {
    pub list: &'a mut DisplayList,
    pub bounds: Rect,
    pub tokens: &'a DesignTokens,
    pub rtl: bool,
    pub zoom: f64,
}

type Draw = Rc<dyn Fn(&mut CanvasContext<'_>, Size)>;

struct CanvasLeaf {
    draw: Draw,
    view: CanvasView,
    scene: Scene,
    zoomable: bool,
    drag: Option<Point>,
}

impl CanvasLeaf {
    fn end_drag(&mut self, cx: &mut ControlContext<'_>) {
        if self.drag.take().is_some() {
            cx.capture_pointer(false);
        }
    }
}

impl CustomControl for CanvasLeaf {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        let max = cx.constraints.max;
        let min = cx.constraints.min;
        Measured::new(Size::new(
            if max.width.is_finite() {
                max.width
            } else {
                min.width
            },
            if max.height.is_finite() {
                max.height
            } else {
                min.height
            },
        ))
    }

    fn arrange(&mut self, _cx: &MeasureContext<'_>, bounds: Rect) {
        self.view.set_viewport(bounds);
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        if !self.zoomable || cx.phase() != EventPhase::Target {
            return EventReply::Continue;
        }
        let modifiers = cx.modifiers();
        let input = match event {
            ControlEvent::Pointer(PointerEvent::Down {
                position,
                button: PointerButton::Primary,
            }) => {
                self.drag = Some(*position);
                cx.capture_pointer(true);
                return EventReply::Stop;
            }
            ControlEvent::Pointer(PointerEvent::Move { position }) => {
                let Some(last) = self.drag.replace(*position) else {
                    return EventReply::Continue;
                };
                if self.view.pan(last.x - position.x, last.y - position.y) {
                    cx.request_paint();
                }
                return EventReply::Stop;
            }
            ControlEvent::Pointer(PointerEvent::Up { .. }) if self.drag.is_some() => {
                self.end_drag(cx);
                return EventReply::Stop;
            }
            ControlEvent::Pointer(PointerEvent::Wheel {
                position,
                delta,
                unit,
            }) => {
                let scale = match unit {
                    WheelUnit::Points => 1.0,
                    WheelUnit::Lines => WHEEL_LINE,
                };
                CanvasInput::Wheel {
                    dx: delta.x * scale,
                    dy: delta.y * scale,
                    at: *position,
                    zoom: modifiers.command,
                }
            }
            ControlEvent::Key(KeyEvent::Down { key, .. }) => CanvasInput::Key {
                key: *key,
                shift: modifiers.shift,
            },
            ControlEvent::FocusChanged(false) | ControlEvent::Dismiss => {
                self.end_drag(cx);
                return EventReply::Continue;
            }
            _ => return EventReply::Continue,
        };
        if self.view.handle(&mut self.scene, input).repaint {
            cx.request_paint();
            EventReply::Stop
        } else {
            EventReply::Continue
        }
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let view = if self.view.viewport() == cx.bounds {
            Cow::Borrowed(&self.view)
        } else {
            let mut view = self.view.clone();
            view.set_viewport(cx.bounds);
            Cow::Owned(view)
        };
        if cx.list.push_transform(view.transform()).is_err() {
            return;
        }
        let mut canvas = CanvasContext {
            list: cx.list,
            bounds: view.visible_scene_rect(),
            tokens: cx.tokens,
            rtl: cx.rtl,
            zoom: view.zoom(),
        };
        (self.draw)(&mut canvas, cx.bounds.size);
        let _ = cx.list.pop_transform();
        cx.focus_ring(cx.bounds, 0.0);
    }

    fn semantics(&self) -> SemanticNode {
        SemanticNode {
            role: SemanticRole::Image,
            name: self.view.name.clone(),
            description: String::new(),
            value: None,
            state: SemanticState::default(),
            relations: Vec::new(),
            actions: if self.zoomable {
                vec![SemanticAction::Focus]
            } else {
                Vec::new()
            },
            text: None,
        }
    }

    fn perform(
        &mut self,
        cx: &mut ControlContext<'_>,
        action: SemanticAction,
        _value: Option<&str>,
    ) -> bool {
        if !self.zoomable || action != SemanticAction::Focus {
            return false;
        }
        cx.request_focus();
        true
    }

    fn focusable(&self) -> bool {
        self.zoomable
    }

    fn set_enabled(&mut self, enabled: bool) {
        if !enabled {
            self.drag = None;
        }
    }
}

pub struct Canvas {
    draw: Draw,
    label: String,
    zoomable: bool,
    watched: Option<Rc<dyn Fn()>>,
}

impl Canvas {
    pub fn new(draw: impl Fn(&mut CanvasContext<'_>, Size) + 'static) -> Self {
        Self {
            draw: Rc::new(draw),
            label: String::new(),
            zoomable: false,
            watched: None,
        }
    }

    #[must_use]
    pub fn redraw_after(mut self, read: impl Fn() + 'static) -> Self {
        self.watched = Some(Rc::new(read));
        self
    }

    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    #[must_use]
    pub fn zoomable(mut self, zoomable: bool) -> Self {
        self.zoomable = zoomable;
        self
    }
}

impl View for Canvas {
    fn mount(self, cx: &mut Cx) {
        let hidden = self.label.is_empty();
        let node = cx.control(Box::new(CanvasLeaf {
            draw: self.draw,
            view: CanvasView::new(self.label, Rect::default()),
            scene: Scene::new(),
            zoomable: self.zoomable,
            drag: None,
        }));
        if let Some(read) = self.watched {
            cx.react(move |inner| {
                read();
                inner.touch(node, Dirty::PAINT);
            });
        }
        if hidden {
            cx.inner.data(node).access.hidden = true;
        }
    }
}
