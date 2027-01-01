use super::{TitleBarButton, TitleBarRequest};
use crate::style::{ControlKind, PaintContext, Slot, StyleQuery, Styles, VisualState};
use choscorui_core::{DesignTokens, Insets, Point, Rect};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ResizeEdge {
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowRegion {
    Outside,
    Resize(ResizeEdge),
    TitleBar,
    Button(TitleBarButton),
    Client,
}

impl WindowRegion {
    pub fn press_request(self) -> Option<TitleBarRequest> {
        match self {
            Self::Resize(edge) => Some(TitleBarRequest::Resize(edge)),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WindowFrame {
    pub frame: Rect,
    pub title_bar: Rect,
    pub buttons: Vec<(TitleBarButton, Rect)>,
    pub outer_edge: f64,
    pub inner_edge: f64,
    pub maximized: bool,
}

impl WindowFrame {
    pub fn new(frame: Rect, title_bar: Rect, buttons: Vec<(TitleBarButton, Rect)>) -> Self {
        Self {
            frame,
            title_bar,
            buttons,
            outer_edge: 0.0,
            inner_edge: 0.0,
            maximized: false,
        }
    }

    #[must_use]
    pub fn with_resize_edges(mut self, outer: f64, inner: f64) -> Self {
        self.outer_edge = outer.max(0.0);
        self.inner_edge = inner.max(0.0);
        self
    }

    #[must_use]
    pub fn with_theme_edges(self, tokens: &DesignTokens) -> Self {
        self.with_resize_edges(tokens.space(2.0), tokens.space(1.0))
    }

    #[must_use]
    pub fn with_maximized(mut self, maximized: bool) -> Self {
        self.maximized = maximized;
        self
    }

    pub fn region(&self, point: Point) -> WindowRegion {
        let band = if self.maximized {
            0.0
        } else {
            self.outer_edge + self.inner_edge
        };
        let frame = self.frame;
        if band > 0.0 {
            let outer = grow(frame, self.outer_edge);
            if !outer.contains(point) {
                return WindowRegion::Outside;
            }
            let inside = frame.inset(self.inner_edge);
            if !inside.contains(point) {
                return WindowRegion::Resize(edge_at(frame, point, self.inner_edge, band));
            }
        } else if !frame.contains(point) {
            return WindowRegion::Outside;
        }
        if let Some((button, _)) = self.buttons.iter().find(|(_, rect)| rect.contains(point)) {
            return WindowRegion::Button(*button);
        }
        if self.title_bar.contains(point) {
            WindowRegion::TitleBar
        } else {
            WindowRegion::Client
        }
    }

    pub fn input_area(&self) -> Rect {
        if self.maximized {
            self.frame
        } else {
            grow(self.frame, self.outer_edge)
        }
    }

    pub fn margin(&self, styles: &Styles, tokens: &DesignTokens) -> Insets {
        if self.maximized {
            return Insets::default();
        }
        let frame = self.frame;
        let mut margin = Insets::all(self.outer_edge);
        for active in [true, false] {
            let state = VisualState::NONE.set(VisualState::FOCUSED, active);
            let query = StyleQuery::new(ControlKind::TitleBar, Slot::Panel).state(state);
            let style = styles.resolve(tokens, query);
            for shadow in style.shadow.iter().filter(|shadow| !shadow.inset) {
                let area = shadow.bounds(frame);
                margin.left = margin.left.max(frame.min_x() - area.min_x());
                margin.top = margin.top.max(frame.min_y() - area.min_y());
                margin.right = margin.right.max(area.max_x() - frame.max_x());
                margin.bottom = margin.bottom.max(area.max_y() - frame.max_y());
            }
        }
        Insets {
            left: margin.left.ceil(),
            top: margin.top.ceil(),
            right: margin.right.ceil(),
            bottom: margin.bottom.ceil(),
        }
    }

    pub fn paint(&self, cx: &mut PaintContext<'_>, active: bool) {
        let state = VisualState::NONE
            .set(VisualState::FOCUSED, active)
            .set(VisualState::CHECKED, self.maximized);
        let style = cx.style(StyleQuery::new(ControlKind::TitleBar, Slot::Panel).state(state));
        cx.slot(self.frame, &style, |_, _| {});
    }
}

fn grow(rect: Rect, amount: f64) -> Rect {
    Rect::from_xywh(
        rect.origin.x - amount,
        rect.origin.y - amount,
        rect.size.width + 2.0 * amount,
        rect.size.height + 2.0 * amount,
    )
}

fn edge_at(frame: Rect, point: Point, inner: f64, band: f64) -> ResizeEdge {
    let mut left = point.x < frame.min_x() + inner;
    let mut right = point.x >= frame.max_x() - inner;
    let mut top = point.y < frame.min_y() + inner;
    let mut bottom = point.y >= frame.max_y() - inner;
    if top || bottom {
        left |= point.x < frame.min_x() + band;
        right |= point.x >= frame.max_x() - band;
    }
    if left || right {
        top |= point.y < frame.min_y() + band;
        bottom |= point.y >= frame.max_y() - band;
    }
    match (top, bottom, left, right) {
        (true, _, true, _) => ResizeEdge::TopLeft,
        (true, _, _, true) => ResizeEdge::TopRight,
        (_, true, true, _) => ResizeEdge::BottomLeft,
        (_, true, _, true) => ResizeEdge::BottomRight,
        (true, ..) => ResizeEdge::Top,
        (_, true, ..) => ResizeEdge::Bottom,
        (_, _, true, _) => ResizeEdge::Left,
        _ => ResizeEdge::Right,
    }
}
