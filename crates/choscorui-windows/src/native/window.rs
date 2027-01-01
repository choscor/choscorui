use super::drag::{Outgoing, START_DRAG};
use super::paint::Picture;
use super::pointer::Seat;
use super::pump::Pump;
use super::types::{Error, Painter};
use super::{points, scale_of};
use crate::accessibility::{self, Model};
use crate::ffi::automation;
use crate::ffi::display::{Monitor, monitors};
use crate::ffi::ime::enable;
use crate::ffi::input::{
    Cursor, SystemCursor, VK_SPACE, cursor_position, release_capture, scan_code,
};
use crate::ffi::window::{
    CW_USEDEFAULT, Creation, HTCAPTION, HTCLIENT, Handler, Hwnd, MA_NOACTIVATE, Message, Order,
    POINT, RECT, SC_KEYMENU, SIZE_MINIMIZED, SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOW,
    SW_SHOWMAXIMIZED, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, WINDOWPLACEMENT, WM_CLOSE, WM_DESTROY,
    WM_DPICHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_GETOBJECT, WM_KEYDOWN, WM_KEYUP,
    WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCDESTROY,
    WM_NCLBUTTONDOWN, WM_NCRBUTTONDOWN, WM_NCRBUTTONUP, WM_PAINT, WM_SETCURSOR, WM_SETFOCUS,
    WM_SIZE, WM_SYSCOMMAND, WS_CAPTION, WS_CLIPCHILDREN, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_MAXIMIZE, WS_MAXIMIZEBOX, WS_MINIMIZE, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU,
    WS_THICKFRAME, WS_VISIBLE, create, outer_rect, system_dpi,
};
use crate::imaging::bgra;
use choscorui_core::{
    ColorScheme, CursorShape, DisplayList, DropTarget, Image, PaintTiming, Point, Rect, Size,
    TextInputState, WindowCommand, WindowEvent, WindowGeometry, WindowLevel, WindowOptions,
    WindowPaint, WindowState, WindowStyle, place_popup_window,
};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

const ORIGIN: Point = Point::new(0.0, 0.0);
const LARGEST_CURSOR: u32 = 256;
const STAY: u32 = SWP_NOACTIVATE | SWP_NOOWNERZORDER;

pub(crate) struct WindowShared {
    pub(crate) accessible: RefCell<Option<Rc<Model>>>,
    pub(crate) hwnd: Cell<Hwnd>,
    pub(super) pump: Rc<Pump>,
    title: RefCell<String>,
    size: Cell<Size>,
    style: RefCell<WindowStyle>,
    pub(crate) scale: Cell<f64>,
    pub(crate) visible: Cell<bool>,
    pub(super) revealing: Cell<bool>,
    pub(super) waited: Cell<bool>,
    minimized: Cell<bool>,
    maximize_on_show: Cell<bool>,
    pub(crate) closed: Cell<bool>,
    pub(super) focused: Cell<bool>,
    cursor: RefCell<(CursorShape, Cursor)>,
    pub(super) text_input: RefCell<TextInputState>,
    pub(super) composing: Cell<bool>,
    events: RefCell<VecDeque<WindowEvent>>,
    pub(super) paint: RefCell<WindowPaint>,
    pub(super) picture: Cell<Option<Picture>>,
    pub(super) seat: RefCell<Seat>,
    pub(super) units: RefCell<super::keyboard::Units>,
    pub(super) drop_target: RefCell<DropTarget>,
    pub(super) takes_drops: Cell<bool>,
    pub(super) drop_offered: Cell<bool>,
    pub(super) outgoing: RefCell<Option<Outgoing>>,
    blocked: Cell<bool>,
    pub(super) has_parent: Cell<bool>,
    before_full_screen: RefCell<Option<WINDOWPLACEMENT>>,
    popup: RefCell<Weak<WindowShared>>,
    is_popup: bool,
}

fn styles(style: &WindowStyle) -> u32 {
    let mut raw = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
    if style.minimizable {
        raw |= WS_MINIMIZEBOX;
    }
    if style.resizable {
        raw |= WS_THICKFRAME | WS_MAXIMIZEBOX;
    }
    raw
}

fn order(level: WindowLevel) -> Order {
    match level {
        WindowLevel::Behind => Order::Bottom,
        WindowLevel::Normal => Order::Normal,
        WindowLevel::Floating | WindowLevel::Topmost => Order::Topmost,
    }
}

fn pixels(points: f64, scale: f64) -> i32 {
    (points * scale).round() as i32
}

fn pixel_rect(frame: Rect, scale: f64) -> RECT {
    let (left, top) = (pixels(frame.origin.x, scale), pixels(frame.origin.y, scale));
    RECT {
        left,
        top,
        right: left + pixels(frame.size.width, scale).max(1),
        bottom: top + pixels(frame.size.height, scale).max(1),
    }
}

fn is_size(size: Size) -> bool {
    size.width.is_finite() && size.height.is_finite() && size.width > 0.0 && size.height > 0.0
}

fn overlap(a: Rect, b: Rect) -> f64 {
    let side = |low: f64, high: f64| (high - low).max(0.0);
    side(a.min_x().max(b.min_x()), a.max_x().min(b.max_x()))
        * side(a.min_y().max(b.min_y()), a.max_y().min(b.max_y()))
}

fn monitor_for(frame: Rect, monitors: &[Monitor]) -> Option<&Monitor> {
    let covered = |monitor: &Monitor| overlap(points(monitor.frame, scale_of(monitor.dpi)), frame);
    monitors.iter().reduce(|best, monitor| {
        if covered(monitor) > covered(best) {
            monitor
        } else {
            best
        }
    })
}

fn system_cursor(shape: &CursorShape) -> SystemCursor {
    match shape {
        CursorShape::Arrow | CursorShape::Custom { .. } => SystemCursor::Arrow,
        CursorShape::IBeam => SystemCursor::IBeam,
        CursorShape::PointingHand | CursorShape::OpenHand => SystemCursor::Hand,
        CursorShape::ClosedHand => SystemCursor::EachDirection,
        CursorShape::Crosshair => SystemCursor::Cross,
        CursorShape::NotAllowed => SystemCursor::No,
        CursorShape::ResizeLeftRight => SystemCursor::WestEast,
        CursorShape::ResizeUpDown => SystemCursor::NorthSouth,
        CursorShape::ResizeNorthWestSouthEast => SystemCursor::NorthWestSouthEast,
        CursorShape::ResizeNorthEastSouthWest => SystemCursor::NorthEastSouthWest,
    }
}

fn cursor(shape: &CursorShape) -> Option<Cursor> {
    let CursorShape::Custom { image, hotspot } = shape else {
        return Some(Cursor::system(system_cursor(shape)));
    };
    let size = (image.width(), image.height());
    let inside = |at: f64, side: u32| (0.0..=f64::from(side)).contains(&at);
    let valid = [size.0, size.1]
        .iter()
        .all(|side| (1..=LARGEST_CURSOR).contains(side))
        && inside(hotspot.x, size.0)
        && inside(hotspot.y, size.1);
    valid
        .then(|| Cursor::from_bgra(size, &bgra(image), (hotspot.x as u32, hotspot.y as u32)))
        .flatten()
}

impl Handler for WindowShared {
    fn message(&self, window: Hwnd, message: &Message) -> Option<isize> {
        if Pump::is_modal_timer(message) {
            self.pump.breathe();
            return Some(0);
        }
        if self.pump.taskbar.is_created(message.id) {
            self.pump.taskbar.apply(window);
            return None;
        }
        match message.id {
            WM_SIZE => {
                self.resized(window, message.wparam as u32 == SIZE_MINIMIZED);
                Some(0)
            }
            WM_DPICHANGED => {
                let scale = scale_of(Message::low_word(message.wparam));
                self.scale.set(scale);
                self.push(WindowEvent::ScaleChanged { scale });
                if let Some(rect) = message.suggested_rect() {
                    window.place(rect, Order::Keep, SWP_NOACTIVATE);
                }
                self.resized(window, window.is_minimized());
                Some(0)
            }
            WM_GETMINMAXINFO => {
                self.limit(window, message);
                Some(0)
            }
            WM_GETOBJECT => {
                let model = self.accessible.borrow().clone();
                automation::answer(window, message, &accessibility::root(&model?))
            }
            WM_ERASEBKGND => Some(1),
            WM_PAINT => {
                self.invalidate();
                None
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                let focused = message.id == WM_SETFOCUS;
                self.focused.set(focused);
                if !focused {
                    self.dismiss_popup();
                }
                self.push(WindowEvent::Focused(focused));
                Some(0)
            }
            WM_MOUSEACTIVATE => self.is_popup.then_some(MA_NOACTIVATE),
            WM_SETCURSOR => {
                let area = Message::low_word(message.lparam as usize) as isize;
                (area == HTCLIENT).then(|| {
                    self.cursor.borrow().1.apply();
                    1
                })
            }
            WM_CLOSE => {
                self.push(WindowEvent::CloseRequested);
                Some(0)
            }
            WM_DESTROY => {
                self.stop_drops();
                Some(0)
            }
            START_DRAG => {
                self.run_drag();
                Some(0)
            }
            WM_NCDESTROY => {
                self.focused.set(false);
                self.visible.set(false);
                self.picture.take();
                if !self.closed.replace(true) {
                    self.push(WindowEvent::Closing);
                }
                None
            }
            WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN | WM_NCRBUTTONUP | WM_SYSCOMMAND => {
                self.system_command(window, message)
            }
            _ => self
                .keyboard(message)
                .or_else(|| self.input_method(window, message))
                .or_else(|| self.pointer(window, message)),
        }
    }
}

impl WindowShared {
    fn system_command(&self, window: Hwnd, message: &Message) -> Option<isize> {
        const FAMILY: usize = 0xFFF0;
        let command = message.id == WM_SYSCOMMAND;
        let by_key = command && message.wparam & FAMILY == SC_KEYMENU as usize;
        if by_key && message.lparam != VK_SPACE as isize {
            return Some(0);
        }
        self.dismiss_popup();
        if message.id == WM_NCLBUTTONDOWN && message.wparam == HTCAPTION as usize {
            let at = window.to_client(message.point());
            window.post(WM_MOUSEMOVE, 0, packed(at));
        }
        Some(self.pump.modal(window, || window.default(message)))
    }

    fn resized(&self, window: Hwnd, minimized: bool) {
        if self.minimized.replace(minimized) != minimized {
            self.push(WindowEvent::Occluded(minimized));
        }
        if !minimized {
            let scale = self.scale.get();
            let (width, height) = window.client_size();
            let size = Size::new(f64::from(width) / scale, f64::from(height) / scale);
            self.size.set(size);
            self.invalidate();
            self.push(WindowEvent::Resized { size, scale });
        }
        self.pump.breathe();
    }

    fn outer_size(&self, window: Hwnd, size: Size) -> (i32, i32) {
        let scale = self.scale.get();
        let client = pixel_rect(Rect::new(ORIGIN, size), scale);
        let dpi = (scale * 96.0).round() as u32;
        let outer = outer_rect(client, window.style(), window.extended_style(), dpi);
        (outer.width(), outer.height())
    }

    fn limit(&self, window: Hwnd, message: &Message) {
        if self.is_popup || self.is_full_screen() {
            return;
        }
        let (minimum, maximum) = {
            let style = self.style.borrow();
            (style.minimum, style.maximum)
        };
        message.change_limits(|limits| {
            if minimum != Size::ZERO {
                let (x, y) = self.outer_size(window, minimum);
                limits.ptMinTrackSize = POINT { x, y };
            }
            if let Some(maximum) = maximum {
                let (x, y) = self.outer_size(window, maximum);
                limits.ptMaxTrackSize = POINT { x, y };
            }
        });
    }

    pub(super) fn push(&self, event: WindowEvent) {
        let input = matches!(
            event,
            WindowEvent::Pointer { .. }
                | WindowEvent::Key { .. }
                | WindowEvent::Gesture { .. }
                | WindowEvent::Text { .. }
                | WindowEvent::Ime(_)
                | WindowEvent::Drag(_)
        );
        if !(input && self.blocked.get()) {
            self.events.borrow_mut().push_back(event);
        }
    }

    pub(super) fn set_blocked(&self, blocked: bool) -> bool {
        self.hwnd.get().set_enabled(!blocked);
        self.blocked.replace(blocked)
    }

    pub(super) fn paint_with_popup(&self) {
        self.paint_now();
        let popup = self.popup.borrow().upgrade();
        if let Some(popup) = popup {
            popup.paint_with_popup();
        }
    }

    fn dismiss_popup(&self) {
        let popup = self.popup.borrow().upgrade();
        if let Some(popup) = popup {
            popup.push(WindowEvent::Closing);
        }
    }

    pub(crate) fn bounds(&self) -> Rect {
        Rect::new(ORIGIN, self.size.get())
    }

    pub(super) fn invalidate(&self) {
        let bounds = self.bounds();
        self.paint.borrow_mut().pending = Some(bounds);
    }

    pub(super) fn set_parent(&self, parent: &Self) {
        self.hwnd.get().set_owner(Some(parent.hwnd.get()));
        self.has_parent.set(true);
    }

    pub(super) fn is_full_screen(&self) -> bool {
        self.before_full_screen.borrow().is_some()
    }

    fn begin_move(&self) {
        let window = self.hwnd.get();
        release_capture();
        let at = packed(cursor_position());
        window.post(WM_NCLBUTTONDOWN, HTCAPTION as usize, at);
    }

    pub(super) fn minimize(&self) {
        self.hwnd.get().show(SW_MINIMIZE);
    }

    pub(super) fn is_maximized(&self) -> bool {
        self.maximize_on_show.get() || self.hwnd.get().is_maximized()
    }

    pub(super) fn set_maximized(&self, maximized: bool) {
        let window = self.hwnd.get();
        if self.is_maximized() == maximized {
            return;
        }
        if self.is_shown() {
            window.show(if maximized {
                SW_SHOWMAXIMIZED
            } else {
                SW_RESTORE
            });
        } else {
            self.maximize_on_show.set(maximized);
        }
    }

    fn is_shown(&self) -> bool {
        self.visible.get() && !self.revealing.get()
    }

    pub(super) fn set_full_screen(&self, full_screen: bool) {
        if full_screen == self.is_full_screen() {
            return;
        }
        let window = self.hwnd.get();
        let shown = window.style() & (WS_VISIBLE | WS_MAXIMIZE | WS_MINIMIZE);
        if full_screen {
            let Some(monitor) = window.monitor() else {
                return;
            };
            *self.before_full_screen.borrow_mut() = Some(window.placement());
            let kept = shown & !WS_MAXIMIZE;
            window.set_styles(WS_POPUP | WS_CLIPCHILDREN | kept, window.extended_style());
            window.place(monitor.frame, Order::Keep, STAY | SWP_FRAMECHANGED);
        } else {
            let before = self.before_full_screen.borrow_mut().take();
            let style = styles(&self.style.borrow());
            window.set_styles(style | shown, window.extended_style());
            if let Some(mut placement) = before {
                if !window.is_visible() {
                    placement.showCmd = SW_HIDE;
                }
                window.set_placement(&placement);
            }
        }
    }

    fn normal_rect(&self) -> RECT {
        let window = self.hwnd.get();
        let saved = *self.before_full_screen.borrow();
        let placement = match saved {
            Some(placement) => placement,
            None if window.is_maximized() || window.is_minimized() => window.placement(),
            None => return window.rect(),
        };
        let (x, y) = workspace_offset(window);
        placement.rcNormalPosition.moved(x, y)
    }

    fn geometry(&self) -> WindowGeometry {
        WindowGeometry {
            frame: points(self.normal_rect(), self.scale.get()),
            zoomed: self.is_maximized(),
            full_screen: self.is_full_screen(),
        }
    }

    fn set_geometry(&self, geometry: &WindowGeometry) {
        if !geometry.full_screen {
            self.set_full_screen(false);
        }
        if !geometry.zoomed {
            self.set_maximized(false);
        }
        let monitors = monitors();
        let scale = monitor_for(geometry.frame, &monitors)
            .map_or(self.scale.get(), |monitor| scale_of(monitor.dpi));
        self.place_normal(pixel_rect(geometry.frame, scale));
        self.set_maximized(geometry.zoomed);
        self.set_full_screen(geometry.full_screen);
    }

    fn place_normal(&self, rect: RECT) {
        let window = self.hwnd.get();
        let (x, y) = workspace_offset(window);
        let workspace = rect.moved(-x, -y);
        if let Some(placement) = &mut *self.before_full_screen.borrow_mut() {
            placement.rcNormalPosition = workspace;
            return;
        }
        if window.is_maximized() || window.is_minimized() {
            let mut placement = window.placement();
            placement.rcNormalPosition = workspace;
            window.set_placement(&placement);
            return;
        }
        window.place(rect, Order::Keep, STAY);
        if window.rect() != rect {
            window.place(rect, Order::Keep, STAY);
        }
    }

    fn set_content_size(&self, size: Size) {
        let window = self.hwnd.get();
        let size = self.style.borrow().clamp(size);
        let (width, height) = self.outer_size(window, size);
        let rect = self.normal_rect();
        self.place_normal(RECT {
            right: rect.left + width,
            bottom: rect.top + height,
            ..rect
        });
    }

    fn center(&self) -> Result<(), Error> {
        let window = self.hwnd.get();
        let monitor = window.monitor().ok_or(Error::Window("a place"))?;
        let (rect, work) = (self.normal_rect(), monitor.work);
        let middle = |low: i32, room: i32, side: i32| low + ((room - side) / 2).max(0);
        let x = middle(work.left, work.width(), rect.width()) - rect.left;
        let y = middle(work.top, work.height(), rect.height()) - rect.top;
        self.place_normal(rect.moved(x, y));
        Ok(())
    }

    fn apply_style(&self) {
        let window = self.hwnd.get();
        let style = self.style.borrow().clone();
        if !self.is_full_screen() {
            let kept = window.style() & (WS_VISIBLE | WS_MAXIMIZE | WS_MINIMIZE);
            window.set_styles(styles(&style) | kept, window.extended_style());
        }
        window.place(
            RECT::default(),
            order(style.level),
            STAY | SWP_NOMOVE | SWP_NOSIZE,
        );
        window.set_closable(style.closable);
        window.set_private(style.private);
    }

    fn show(&self) {
        if !self.visible.replace(true) {
            self.revealing.set(true);
            self.waited.set(false);
            self.invalidate();
        }
    }

    pub(super) fn reveal(&self) {
        let maximized = self.maximize_on_show.replace(false);
        self.hwnd.get().show(if self.is_popup {
            SW_SHOWNOACTIVATE
        } else if self.is_full_screen() {
            SW_SHOW
        } else if maximized {
            SW_SHOWMAXIMIZED
        } else {
            SW_SHOWNORMAL
        });
    }

    fn hide(&self) {
        self.visible.set(false);
        self.revealing.set(false);
        self.hwnd.get().show(SW_HIDE);
    }

    fn activate(&self) {
        let window = self.hwnd.get();
        self.show();
        if window.is_minimized() {
            window.show(SW_RESTORE);
        }
        window.activate();
    }

    fn close(&self) {
        if self.closed.replace(true) {
            return;
        }
        let window = self.hwnd.get();
        self.visible.set(false);
        self.picture.take();
        if self.pump.is_modal() {
            window.cancel_mode();
        }
        window.destroy();
    }

    fn new(
        pump: &Rc<Pump>,
        options: &WindowOptions,
        popup: Option<(&Self, RECT)>,
    ) -> Result<Rc<Self>, Error> {
        let style = options.style().clone();
        let size = style.clamp(Size::new(options.width(), options.height()));
        let scale = popup.map_or(scale_of(system_dpi()), |(parent, _)| parent.scale.get());
        let shared = Rc::new(Self {
            hwnd: Cell::default(),
            pump: Rc::clone(pump),
            accessible: RefCell::default(),
            title: RefCell::new(options.title().to_owned()),
            size: Cell::new(size),
            style: RefCell::new(style.clone()),
            scale: Cell::new(scale),
            visible: Cell::new(false),
            revealing: Cell::new(false),
            waited: Cell::new(false),
            minimized: Cell::new(false),
            maximize_on_show: Cell::new(false),
            closed: Cell::new(false),
            focused: Cell::new(false),
            cursor: RefCell::new((CursorShape::Arrow, Cursor::system(SystemCursor::Arrow))),
            text_input: RefCell::default(),
            composing: Cell::new(false),
            events: RefCell::default(),
            paint: RefCell::default(),
            picture: Cell::new(None),
            seat: RefCell::default(),
            units: RefCell::default(),
            drop_target: RefCell::default(),
            takes_drops: Cell::new(false),
            drop_offered: Cell::new(false),
            outgoing: RefCell::default(),
            blocked: Cell::new(false),
            has_parent: Cell::new(popup.is_some()),
            before_full_screen: RefCell::new(None),
            popup: RefCell::default(),
            is_popup: popup.is_some(),
        });
        let creation = match popup {
            Some((parent, frame)) => Creation {
                title: "",
                style: WS_POPUP | WS_CLIPCHILDREN,
                extended: WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                frame,
                parent: Some(parent.hwnd.get()),
            },
            None => {
                let style = styles(&style);
                let client = pixel_rect(Rect::new(ORIGIN, size), scale);
                let outer = outer_rect(client, style, 0, system_dpi());
                Creation {
                    title: options.title(),
                    style,
                    extended: 0,
                    frame: RECT {
                        left: CW_USEDEFAULT,
                        top: CW_USEDEFAULT,
                        right: CW_USEDEFAULT + outer.width(),
                        bottom: CW_USEDEFAULT + outer.height(),
                    },
                    parent: None,
                }
            }
        };
        let handler: Rc<dyn Handler> = shared.clone();
        let window = create(&creation, handler).ok_or(Error::Window("the window"))?;
        shared.hwnd.set(window);
        shared.scale.set(scale_of(window.dpi()));
        enable(window, false);
        if popup.is_none() {
            shared.apply_style();
            shared.set_content_size(size);
        }
        shared.resized(window, false);
        Ok(shared)
    }
}

fn workspace_offset(window: Hwnd) -> (i32, i32) {
    window.monitor().map_or((0, 0), |monitor| {
        (
            monitor.work.left - monitor.frame.left,
            monitor.work.top - monitor.frame.top,
        )
    })
}

fn packed(point: POINT) -> isize {
    let low = u32::from(point.x as u16);
    let high = u32::from(point.y as u16);
    (high << 16 | low) as i32 as isize
}

pub struct Window {
    pub(crate) shared: Rc<WindowShared>,
}

impl Window {
    pub(super) fn create(pump: &Rc<Pump>, options: &WindowOptions) -> Result<Self, Error> {
        if !options.is_valid() {
            return Err(Error::InvalidSize);
        }
        if options.title().contains('\0') {
            return Err(Error::InvalidTitle);
        }
        WindowShared::new(pump, options, None).map(|shared| Self { shared })
    }

    pub(super) fn open(&self) -> Result<&WindowShared, Error> {
        if self.shared.closed.get() {
            return Err(Error::Closed);
        }
        Ok(&self.shared)
    }

    pub fn open_popup(&self, anchor: Rect, size: Size) -> Result<Self, Error> {
        let parent = self.open()?;
        if !is_size(size) {
            return Err(Error::InvalidSize);
        }
        let scale = parent.scale.get();
        let corner = pixel_rect(anchor, scale);
        let at = parent.hwnd.get().to_screen(POINT {
            x: corner.left,
            y: corner.top,
        });
        let anchor = points(corner.moved(at.x - corner.left, at.y - corner.top), 1.0);
        let pixels = points(pixel_rect(Rect::new(ORIGIN, size), scale), 1.0).size;
        let monitors: Vec<Rect> = monitors()
            .iter()
            .map(|monitor| points(monitor.work, 1.0))
            .collect();
        let origin = place_popup_window(anchor, pixels, &monitors);
        let frame = pixel_rect(Rect::new(origin, pixels), 1.0);
        let options = WindowOptions::new("", size.width, size.height);
        let shared = WindowShared::new(&parent.pump, &options, Some((parent, frame)))?;
        *parent.popup.borrow_mut() = Rc::downgrade(&shared);
        Ok(Self { shared })
    }

    pub fn set_text_input_state(&self, state: TextInputState) {
        if !self.is_closed() {
            self.shared.set_text_input(state);
        }
    }

    pub fn painter(&self) -> Option<Painter> {
        super::painter()
    }

    pub fn paint_count(&self) -> usize {
        self.shared.paint.borrow().count()
    }

    pub fn first_paint(&self) -> Option<PaintTiming> {
        self.shared.paint.borrow().first()
    }

    pub fn last_paint(&self) -> Option<PaintTiming> {
        self.shared.paint.borrow().last()
    }

    pub fn last_damage(&self) -> Option<Rect> {
        self.shared.paint.borrow().last_damage()
    }

    pub fn take_events(&self) -> Vec<WindowEvent> {
        self.shared.events.borrow_mut().drain(..).collect()
    }

    pub fn set_modal_parent(&self, parent: &Self) {
        parent.attach(self);
    }

    pub fn attach(&self, child: &Self) {
        if !self.is_closed() && !child.is_closed() {
            child.shared.set_parent(&self.shared);
        }
    }

    pub fn state(&self) -> WindowState {
        let window = self.shared.hwnd.get();
        WindowState {
            frame: points(window.rect(), self.shared.scale.get()),
            content: self.content_size(),
            scale: self.backing_scale_factor(),
            focused: self.is_focused(),
            visible: self.is_visible(),
            minimized: window.is_minimized(),
            zoomed: self.shared.is_maximized(),
            full_screen: self.shared.is_full_screen(),
            title_bar_height: 0.0,
            buttons_width: 0.0,
        }
    }

    pub fn set_style(&self, style: &WindowStyle) -> Result<(), Error> {
        let shared = self.open()?;
        if !style.is_valid() {
            return Err(Error::InvalidSize);
        }
        *shared.style.borrow_mut() = style.clone();
        shared.apply_style();
        let size = self.content_size();
        if style.clamp(size) != size {
            shared.set_content_size(size);
        }
        Ok(())
    }

    pub fn run(&self, command: &WindowCommand) -> Result<(), Error> {
        let shared = self.open()?;
        match command {
            WindowCommand::Restyle(style) => return self.set_style(style),
            WindowCommand::SetFrame(frame) => {
                return self.set_geometry(&WindowGeometry {
                    frame: *frame,
                    ..self.geometry()
                });
            }
            WindowCommand::SetContentSize(size) => return self.set_content_size(*size),
            WindowCommand::Center => return shared.center(),
            WindowCommand::Show => shared.show(),
            WindowCommand::Hide => shared.hide(),
            WindowCommand::Focus | WindowCommand::Restore => shared.activate(),
            WindowCommand::Minimize => shared.minimize(),
            WindowCommand::Zoom => shared.set_maximized(!shared.is_maximized()),
            WindowCommand::SetFullScreen(full_screen) => shared.set_full_screen(*full_screen),
            WindowCommand::BeginDrag => shared.begin_move(),
            WindowCommand::SetEdited(_) => return Err(Error::Unsupported("the edited mark")),
            WindowCommand::SetDocument(_) => return Err(Error::Unsupported("the document icon")),
        }
        Ok(())
    }

    pub fn show(&self) {
        if !self.is_closed() {
            self.shared.show();
        }
    }

    pub fn set_title(&self, title: &str) -> Result<(), Error> {
        if title.contains('\0') {
            return Err(Error::InvalidTitle);
        }
        let shared = self.open()?;
        title.clone_into(&mut shared.title.borrow_mut());
        shared.hwnd.get().set_title(title);
        Ok(())
    }

    pub fn title(&self) -> String {
        self.shared.title.borrow().clone()
    }

    pub fn set_color_scheme(&self, scheme: ColorScheme) {
        self.shared
            .hwnd
            .get()
            .set_dark_title_bar(scheme == ColorScheme::Dark);
    }

    pub fn is_visible(&self) -> bool {
        self.shared.visible.get() && !self.is_closed()
    }

    pub fn is_focused(&self) -> bool {
        self.shared.focused.get()
    }

    pub fn content_size(&self) -> Size {
        self.shared.size.get()
    }

    pub fn set_content_size(&self, size: Size) -> Result<(), Error> {
        if !is_size(size) {
            return Err(Error::InvalidSize);
        }
        self.open()?.set_content_size(size);
        Ok(())
    }

    pub fn backing_scale_factor(&self) -> f64 {
        self.shared.scale.get()
    }

    pub fn close(&self) {
        self.shared.close();
    }

    pub fn is_closed(&self) -> bool {
        self.shared.closed.get()
    }

    pub fn set_display_list(&self, list: DisplayList) {
        self.shared.paint.borrow_mut().set_list(list);
    }

    pub fn capture(&self) -> Result<Image, Error> {
        let shared = self.open()?;
        let list = Rc::clone(&shared.paint.borrow().list);
        crate::render_offscreen(&list, shared.size.get(), shared.scale.get())
            .map_err(Error::Capture)
    }

    pub fn capture_region(&self, region: Rect) -> Result<Image, Error> {
        let list = Rc::clone(&self.open()?.paint.borrow().list);
        let scale = self.backing_scale_factor();
        crate::render_offscreen(&list, self.content_size(), scale)
            .map_err(Error::Capture)?
            .crop(region, scale)
            .map_err(|_| Error::InvalidSize)
    }

    pub fn set_cursor(&self, shape: CursorShape) -> Result<(), Error> {
        if self.shared.cursor.borrow().0 == shape {
            return Ok(());
        }
        let cursor = cursor(&shape).ok_or(Error::InvalidCursor)?;
        if self.shared.seat.borrow().is_inside() {
            cursor.apply();
        }
        *self.shared.cursor.borrow_mut() = (shape, cursor);
        Ok(())
    }

    pub fn geometry(&self) -> WindowGeometry {
        self.shared.geometry()
    }

    pub fn set_geometry(&self, geometry: &WindowGeometry) -> Result<(), Error> {
        if !is_size(geometry.frame.size) {
            return Err(Error::InvalidSize);
        }
        self.open()?.set_geometry(geometry);
        Ok(())
    }

    #[doc(hidden)]
    pub fn simulate_pointer(&self, position: Point, button: Option<bool>) -> Result<(), Error> {
        let shared = self.open()?;
        let scale = shared.scale.get();
        let at = packed(POINT {
            x: pixels(position.x, scale),
            y: pixels(position.y, scale),
        });
        let message = match button {
            Some(true) => WM_LBUTTONDOWN,
            Some(false) => WM_LBUTTONUP,
            None => WM_MOUSEMOVE,
        };
        shared.hwnd.get().post(message, 0, at);
        Ok(())
    }

    #[doc(hidden)]
    pub fn simulate_key(&self, code: u32, pressed: bool) -> Result<(), Error> {
        let (message, released) = if pressed {
            (WM_KEYDOWN, 0)
        } else {
            (WM_KEYUP, 0xC000_0000)
        };
        let details = 1 | scan_code(code) << 16 | released;
        let window = self.open()?.hwnd.get();
        window.post(message, code as usize, details as i32 as isize);
        Ok(())
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(left: i32, width: i32, dpi: u32) -> Monitor {
        let frame = RECT {
            left,
            top: 0,
            right: left + width,
            bottom: 1080,
        };
        Monitor {
            name: String::new(),
            frame,
            work: frame,
            dpi,
            primary: left == 0,
        }
    }

    #[test]
    fn a_frame_uses_the_scale_of_the_monitor_that_shows_most_of_it() {
        let monitors = [monitor(0, 1920, 96), monitor(1920, 3840, 192)];
        let dpi = |x| {
            let frame = Rect::from_xywh(x, 10.0, 400.0, 300.0);
            monitor_for(frame, &monitors).map(|monitor| monitor.dpi)
        };
        assert_eq!(dpi(100.0), Some(96));
        assert_eq!(dpi(1900.0), Some(192));
        assert_eq!(dpi(-9000.0), Some(96), "a lost window goes to the first");
        assert!(monitor_for(Rect::default(), &[]).is_none());
    }

    #[test]
    fn coordinates_survive_the_message_format() {
        for point in [POINT { x: 12, y: 700 }, POINT { x: -5, y: -1080 }] {
            let message = Message {
                id: WM_MOUSEMOVE,
                wparam: 0,
                lparam: packed(point),
            };
            assert_eq!(message.point(), point);
        }
    }

    #[test]
    fn a_fixed_window_has_no_resize_border() {
        let fixed = WindowStyle {
            resizable: false,
            minimizable: false,
            ..WindowStyle::default()
        };
        let removed = WS_THICKFRAME | WS_MAXIMIZEBOX | WS_MINIMIZEBOX;
        assert_eq!(styles(&fixed) & removed, 0);
        assert_eq!(styles(&WindowStyle::default()) & removed, removed);
    }
}
