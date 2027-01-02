use crate::backend::desktop::{WindowChrome, menus::bar};
use choscorui_compose::view::{AnyView, Dynamic, TitleBar, ViewExt, ViewHost};
use choscorui_compose::{Property, Runtime};
use choscorui_controls::{
    EstimatedText, PaintContext, ResizeEdge as FrameEdge, TitleBarHandle, TitleBarRequest,
    WindowFrame, WindowRegion,
};
use choscorui_core::{
    CursorShape, DesignTokens, DisplayList, Insets, Point, PointerButton, PointerEvent, Rect,
};
use choscorui_linux::{ResizeEdge, Window};

pub(super) struct DrawnTitleBar {
    handle: TitleBarHandle,
    hover: Option<ResizeEdge>,
    active: bool,
    drawn: Property<bool>,
}

impl DrawnTitleBar {
    pub(super) fn for_window(
        window: &Window,
        runtime: &Runtime,
    ) -> Option<(Box<dyn WindowChrome>, AnyView)> {
        if window.has_server_decorations() {
            return None;
        }
        let handle = TitleBarHandle::new();
        handle.set_title(window.title());
        let drawn = runtime.property(true);
        let (shown, shown_handle) = (drawn.clone(), handle.clone());
        let view = Dynamic::new(move || {
            let handle = shown_handle.clone();
            (shown.get()).then(|| TitleBar::new(handle.title(), handle).frame(bar()))
        });
        let chrome = Self {
            handle,
            hover: None,
            active: true,
            drawn,
        };
        Some((Box::new(chrome), AnyView::new(view)))
    }
}

fn window_frame(window: &Window, tokens: &DesignTokens) -> WindowFrame {
    let geometry = window.geometry();
    let attached = geometry.zoomed || geometry.full_screen || window.is_tiled();
    WindowFrame::new(
        Rect::new(Point::new(0.0, 0.0), window.content_size()),
        Rect::default(),
        Vec::new(),
    )
    .with_theme_edges(tokens)
    .with_maximized(attached)
}

impl WindowChrome for DrawnTitleBar {
    fn is_drawn(&self, window: &Window) -> bool {
        !window.has_server_decorations()
    }

    fn pointer(&mut self, window: &Window, host: &ViewHost, event: PointerEvent) -> bool {
        if !self.is_drawn(window) {
            self.hover = None;
            return false;
        }
        let frame = window_frame(window, &host.themes().application());
        self.hover = match frame.region(event.position()) {
            WindowRegion::Resize(edge) => Some(native_edge(edge)),
            _ => None,
        };
        match (self.hover, event) {
            (
                Some(edge),
                PointerEvent::Down {
                    button: PointerButton::Primary,
                    ..
                },
            ) => {
                window.begin_resize(edge);
                true
            }
            _ => false,
        }
    }

    fn set_active(&mut self, active: bool) {
        self.active = active;
    }

    fn sync(&self, window: &Window, host: &ViewHost) -> bool {
        let drawn = self.is_drawn(window);
        if Runtime::untracked(|| self.drawn.get()) != drawn {
            self.drawn.set(drawn);
        }
        if !drawn {
            let content = Rect::new(Point::new(0.0, 0.0), window.content_size());
            window.set_frame_margin(Insets::default(), content);
            return false;
        }
        let handle = &self.handle;
        let tokens = host.themes().application();
        let frame = window_frame(window, &tokens);
        window.set_frame_margin(frame.margin(host.styles(), &tokens), frame.input_area());
        let mut closing = false;
        for request in handle.take_requests() {
            match request {
                TitleBarRequest::Move => window.begin_move(),
                TitleBarRequest::Resize(edge) => window.begin_resize(native_edge(edge)),
                TitleBarRequest::Minimize => window.minimize(),
                TitleBarRequest::ToggleMaximize => {
                    window.set_maximized(!window.geometry().zoomed);
                }
                TitleBarRequest::Close => closing = true,
                TitleBarRequest::ShowWindowMenu(position) => window.show_window_menu(position),
            }
        }
        handle.set_title(window.title());
        handle.set_maximized(window.geometry().zoomed);
        handle.set_active(self.active);
        closing
    }

    fn paint(&self, window: &Window, host: &ViewHost, list: &mut DisplayList) {
        let tokens = host.themes().application();
        let frame = window_frame(window, &tokens);
        let mut cx = PaintContext::new(list, frame.frame, &tokens, host.styles(), &EstimatedText);
        frame.paint(&mut cx, self.active);
    }

    fn cursor(&self, shape: CursorShape) -> CursorShape {
        match self.hover {
            Some(ResizeEdge::Left | ResizeEdge::Right) => CursorShape::ResizeLeftRight,
            Some(ResizeEdge::Top | ResizeEdge::Bottom) => CursorShape::ResizeUpDown,
            Some(ResizeEdge::TopLeft | ResizeEdge::BottomRight) => {
                CursorShape::ResizeNorthWestSouthEast
            }
            Some(ResizeEdge::TopRight | ResizeEdge::BottomLeft) => {
                CursorShape::ResizeNorthEastSouthWest
            }
            None => shape,
        }
    }
}

fn native_edge(edge: FrameEdge) -> ResizeEdge {
    match edge {
        FrameEdge::Top => ResizeEdge::Top,
        FrameEdge::Bottom => ResizeEdge::Bottom,
        FrameEdge::Left => ResizeEdge::Left,
        FrameEdge::Right => ResizeEdge::Right,
        FrameEdge::TopLeft => ResizeEdge::TopLeft,
        FrameEdge::TopRight => ResizeEdge::TopRight,
        FrameEdge::BottomLeft => ResizeEdge::BottomLeft,
        FrameEdge::BottomRight => ResizeEdge::BottomRight,
    }
}
