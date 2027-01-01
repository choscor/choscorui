use super::transfer::{self, Payload};
use super::types::{Error, PaintTiming, Painter, ResizeEdge, TextInputState, WindowEvent};
use choscorui_core::{
    CursorShape, DisplayList, DragFormat, DragItem, DragOperations, DrawRegions, Image, Insets,
    Point, Rect, Size, WindowCommand, WindowGeometry, WindowState, WindowStyle,
};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::Instant;

pub(crate) trait Surface {
    fn show(&self);
    fn hide(&self);
    fn activate(&self);
    fn limits_changed(&self);
    fn is_minimized(&self) -> bool {
        false
    }
    fn center(&self) -> Result<(), Error> {
        Err(Error::Unsupported("placing a window"))
    }
    fn set_title(&self, title: &str);
    fn set_cursor(&self, shape: &CursorShape) -> Result<(), Error>;
    fn request_paint(&self);
    fn set_content_size(&self, size: Size);
    fn geometry(&self) -> WindowGeometry;
    fn set_geometry(&self, geometry: &WindowGeometry);
    fn text_input_changed(&self);
    fn close(&self);
    fn begin_move(&self);
    fn begin_resize(&self, edge: ResizeEdge);
    fn show_window_menu(&self, position: Point);
    fn set_frame_margin(&self, _margin: Insets, _input_area: Rect) {}
    fn is_tiled(&self) -> bool {
        false
    }
    fn set_maximized(&self, maximized: bool);
    fn minimize(&self);
    fn server_decorations(&self) -> bool;
    fn set_parent(&self, parent: &Rc<WindowShared>, modal: bool);
    fn content_origin(&self) -> Option<Point> {
        None
    }
    fn open_popup(&self, shared: Rc<WindowShared>, anchor: Rect) -> Result<Rc<dyn Surface>, Error>;
    fn begin_drag(
        &self,
        payload: Payload,
        allowed: DragOperations,
        preview: Option<&Image>,
    ) -> Result<(), Error>;
    fn simulate_pointer(&self, position: Point, button: Option<bool>) -> Result<(), Error>;
    fn simulate_key(&self, code: u32, pressed: bool) -> Result<(), Error>;
}

#[derive(Default)]
pub(crate) struct DropTarget {
    pub(crate) formats: Vec<DragFormat>,
    pub(crate) operations: DragOperations,
    pub(crate) regions: Option<Vec<Rect>>,
}

impl DropTarget {
    pub(crate) fn covers(&self, position: Point) -> bool {
        self.regions
            .as_ref()
            .is_none_or(|regions| regions.iter().any(|region| region.contains(position)))
    }
}

pub(crate) struct PaintState {
    pub(crate) list: Rc<DisplayList>,
    regions: Option<DrawRegions>,
    pub(crate) pending: Option<Rect>,
    pub(crate) last_damage: Option<Rect>,
    pub(crate) painter: Painter,
    pub(crate) paint_count: usize,
    pub(crate) first_paint: Option<PaintTiming>,
    pub(crate) last_paint: Option<PaintTiming>,
}

pub(crate) struct WindowShared {
    pub(crate) title: RefCell<String>,
    pub(crate) size: Cell<Size>,
    pub(crate) margin: Cell<Insets>,
    pub(crate) style: RefCell<WindowStyle>,
    pub(crate) scale: Cell<f64>,
    pub(crate) visible: Cell<bool>,
    pub(crate) closed: Cell<bool>,
    pub(crate) focused: Cell<bool>,
    pub(crate) cursor: RefCell<CursorShape>,
    pub(crate) text_input: RefCell<TextInputState>,
    pub(crate) events: RefCell<VecDeque<WindowEvent>>,
    pub(crate) paint: RefCell<PaintState>,
    pub(crate) drop_target: RefCell<DropTarget>,
    pub(crate) parent_handle: RefCell<Option<String>>,
    pub(crate) blocked: Cell<bool>,
    pub(crate) has_parent: Cell<bool>,
}

impl WindowShared {
    pub(crate) fn new(title: &str, size: Size, style: WindowStyle, painter: Painter) -> Rc<Self> {
        Rc::new(Self {
            title: RefCell::new(title.to_owned()),
            size: Cell::new(size),
            margin: Cell::new(Insets::default()),
            style: RefCell::new(style),
            scale: Cell::new(1.0),
            visible: Cell::new(false),
            closed: Cell::new(false),
            focused: Cell::new(false),
            cursor: RefCell::new(CursorShape::Arrow),
            text_input: RefCell::new(TextInputState::default()),
            events: RefCell::new(VecDeque::new()),
            paint: RefCell::new(PaintState {
                list: Rc::new(DisplayList::new()),
                regions: None,
                pending: None,
                last_damage: None,
                painter,
                paint_count: 0,
                first_paint: None,
                last_paint: None,
            }),
            drop_target: RefCell::new(DropTarget::default()),
            parent_handle: RefCell::new(None),
            blocked: Cell::new(false),
            has_parent: Cell::new(false),
        })
    }

    pub(crate) fn clamp(&self, size: Size) -> Size {
        self.style.borrow().clamp(size)
    }

    pub(crate) fn limits(&self, size: Size) -> (Size, Option<Size>) {
        let style = self.style.borrow();
        if style.resizable {
            (style.minimum, style.maximum)
        } else {
            (size, Some(size))
        }
    }

    pub(crate) fn push(&self, event: WindowEvent) {
        let input = matches!(
            event,
            WindowEvent::Pointer { .. }
                | WindowEvent::Key { .. }
                | WindowEvent::Gesture { .. }
                | WindowEvent::Text { .. }
                | WindowEvent::Ime(_)
                | WindowEvent::Drag(_)
        );
        if input && self.blocked.get() {
            return;
        }
        self.events.borrow_mut().push_back(event);
    }

    pub(crate) fn bounds(&self) -> Rect {
        let (size, margin) = (self.size.get(), self.margin.get());
        Rect::from_xywh(
            -margin.left,
            -margin.top,
            size.width + margin.left + margin.right,
            size.height + margin.top + margin.bottom,
        )
    }

    pub(crate) fn origin(&self) -> Point {
        let margin = self.margin.get();
        Point::new(margin.left, margin.top)
    }

    pub(crate) fn invalidate(&self) {
        let bounds = self.bounds();
        let mut paint = self.paint.borrow_mut();
        paint.pending = Some(bounds);
    }

    pub(crate) fn take_pending(&self) -> Option<Rect> {
        self.paint.borrow_mut().pending.take()
    }

    pub(crate) fn painted(&self, start: Instant) {
        let finished = Instant::now();
        let timing = PaintTiming {
            finished,
            duration: finished.saturating_duration_since(start),
        };
        let mut paint = self.paint.borrow_mut();
        paint.paint_count += 1;
        paint.first_paint.get_or_insert(timing);
        paint.last_paint = Some(timing);
    }
}

pub(crate) fn padded(region: Rect) -> Rect {
    let x = region.origin.x.floor() - 1.0;
    let y = region.origin.y.floor() - 1.0;
    Rect::new(
        Point::new(x, y),
        Size::new(
            (region.origin.x + region.size.width).ceil() + 1.0 - x,
            (region.origin.y + region.size.height).ceil() + 1.0 - y,
        ),
    )
}

pub struct Window {
    pub(crate) shared: Rc<WindowShared>,
    pub(crate) surface: Rc<dyn Surface>,
}

impl Window {
    pub fn set_text_input_state(&self, state: TextInputState) {
        let changed = *self.shared.text_input.borrow() != state;
        if changed {
            *self.shared.text_input.borrow_mut() = state;
            self.surface.text_input_changed();
        }
    }

    pub fn painter(&self) -> Painter {
        self.shared.paint.borrow().painter
    }

    pub fn paint_count(&self) -> usize {
        self.shared.paint.borrow().paint_count
    }

    pub fn first_paint(&self) -> Option<PaintTiming> {
        self.shared.paint.borrow().first_paint
    }

    pub fn last_paint(&self) -> Option<PaintTiming> {
        self.shared.paint.borrow().last_paint
    }

    pub fn take_events(&self) -> Vec<WindowEvent> {
        self.shared.events.borrow_mut().drain(..).collect()
    }

    pub fn set_modal_parent(&self, parent: &Window) {
        self.set_parent(parent, true);
    }

    pub fn attach(&self, child: &Window) {
        child.set_parent(self, false);
    }

    fn set_parent(&self, parent: &Window, modal: bool) {
        if !self.shared.closed.get() && !parent.shared.closed.get() {
            self.surface.set_parent(&parent.shared, modal);
            self.shared.has_parent.set(true);
        }
    }

    pub fn state(&self) -> WindowState {
        let geometry = self.geometry();
        WindowState {
            frame: geometry.frame,
            content: self.content_size(),
            scale: self.backing_scale_factor(),
            focused: self.is_focused(),
            visible: self.is_visible(),
            minimized: self.surface.is_minimized(),
            zoomed: geometry.zoomed,
            full_screen: geometry.full_screen,
            title_bar_height: 0.0,
            buttons_width: 0.0,
        }
    }

    pub fn set_style(&self, style: &WindowStyle) -> Result<(), Error> {
        if !style.is_valid() {
            return Err(Error::InvalidSize);
        }
        *self.shared.style.borrow_mut() = style.clone();
        let size = self.content_size();
        if self.shared.clamp(size) == size {
            self.surface.limits_changed();
        } else {
            self.surface.set_content_size(size);
        }
        Ok(())
    }

    pub fn run(&self, command: &WindowCommand) -> Result<(), Error> {
        if self.shared.closed.get() {
            return Err(Error::Closed);
        }
        let geometry = || self.geometry();
        match command {
            WindowCommand::Restyle(style) => return self.set_style(style),
            WindowCommand::SetFrame(frame) => {
                return self.set_geometry(&WindowGeometry {
                    frame: *frame,
                    ..geometry()
                });
            }
            WindowCommand::SetContentSize(size) => return self.set_content_size(*size),
            WindowCommand::Center => return self.surface.center(),
            WindowCommand::Show => self.show(),
            WindowCommand::Hide => self.surface.hide(),
            WindowCommand::Focus | WindowCommand::Restore => self.surface.activate(),
            WindowCommand::Minimize => self.minimize(),
            WindowCommand::Zoom => self.set_maximized(!geometry().zoomed),
            WindowCommand::SetFullScreen(full_screen) => {
                let geometry = geometry();
                if geometry.full_screen != *full_screen {
                    return self.set_geometry(&WindowGeometry {
                        full_screen: *full_screen,
                        ..geometry
                    });
                }
            }
            WindowCommand::BeginDrag => self.begin_move(),
            WindowCommand::SetEdited(_) => return Err(Error::Unsupported("the edited mark")),
            WindowCommand::SetDocument(_) => return Err(Error::Unsupported("the document icon")),
        }
        Ok(())
    }

    pub fn show(&self) {
        if self.shared.closed.get() {
            return;
        }
        self.surface.show();
    }

    pub fn set_title(&self, title: &str) -> Result<(), Error> {
        if title.contains('\0') {
            return Err(Error::InvalidTitle);
        }
        if self.shared.closed.get() {
            return Err(Error::Closed);
        }
        *self.shared.title.borrow_mut() = title.to_owned();
        self.surface.set_title(title);
        Ok(())
    }

    pub fn title(&self) -> String {
        self.shared.title.borrow().clone()
    }

    pub fn is_visible(&self) -> bool {
        self.shared.visible.get() && !self.shared.closed.get()
    }

    pub fn is_focused(&self) -> bool {
        self.shared.focused.get()
    }

    pub fn content_size(&self) -> Size {
        self.shared.size.get()
    }

    pub fn set_content_size(&self, size: Size) -> Result<(), Error> {
        if !(size.width.is_finite() && size.height.is_finite())
            || size.width <= 0.0
            || size.height <= 0.0
        {
            return Err(Error::InvalidSize);
        }
        self.surface.set_content_size(size);
        Ok(())
    }

    pub fn backing_scale_factor(&self) -> f64 {
        self.shared.scale.get()
    }

    pub fn close(&self) {
        if self.shared.closed.replace(true) {
            return;
        }
        self.shared.visible.set(false);
        self.surface.close();
    }

    pub fn is_closed(&self) -> bool {
        self.shared.closed.get()
    }

    pub fn set_display_list(&self, list: DisplayList) {
        let mut paint = self.shared.paint.borrow_mut();
        if *paint.list == list {
            return;
        }
        let regions = list.sorted_draw_regions();
        let previous = paint
            .regions
            .take()
            .unwrap_or_else(|| paint.list.sorted_draw_regions());
        let damage = previous.damage(&regions);
        paint.list = Rc::new(list);
        paint.regions = Some(regions);
        let Some(region) = damage else {
            return;
        };
        paint.last_damage = Some(region);
        let region = padded(region);
        paint.pending = Some(match paint.pending {
            Some(pending) => pending.union(region),
            None => region,
        });
        drop(paint);
        self.surface.request_paint();
    }

    pub fn capture(&self) -> Result<Image, Error> {
        if self.shared.closed.get() {
            return Err(Error::Closed);
        }
        let list = Rc::clone(&self.shared.paint.borrow().list);
        crate::render_offscreen(&list, self.shared.size.get(), self.shared.scale.get())
            .map_err(Error::Capture)
    }

    pub fn last_damage(&self) -> Option<Rect> {
        self.shared.paint.borrow().last_damage
    }

    pub fn set_cursor(&self, shape: CursorShape) -> Result<(), Error> {
        if let CursorShape::Custom { image, hotspot } = &shape {
            let (width, height) = (f64::from(image.width()), f64::from(image.height()));
            let valid = image.width() > 0
                && image.height() > 0
                && width <= 256.0
                && height <= 256.0
                && (0.0..=width).contains(&hotspot.x)
                && (0.0..=height).contains(&hotspot.y);
            if !valid {
                return Err(Error::InvalidCursor);
            }
        }
        if *self.shared.cursor.borrow() == shape {
            return Ok(());
        }
        self.surface.set_cursor(&shape)?;
        *self.shared.cursor.borrow_mut() = shape;
        Ok(())
    }

    pub fn geometry(&self) -> WindowGeometry {
        self.surface.geometry()
    }

    pub fn set_geometry(&self, geometry: &WindowGeometry) -> Result<(), Error> {
        let size = geometry.frame.size;
        if !(size.width.is_finite() && size.height.is_finite())
            || size.width <= 0.0
            || size.height <= 0.0
        {
            return Err(Error::InvalidSize);
        }
        self.surface.set_geometry(geometry);
        Ok(())
    }

    pub fn has_server_decorations(&self) -> bool {
        self.surface.server_decorations()
    }

    pub fn begin_move(&self) {
        self.surface.begin_move();
    }

    pub fn begin_resize(&self, edge: ResizeEdge) {
        if self.shared.style.borrow().resizable {
            self.surface.begin_resize(edge);
        }
    }

    pub fn set_frame_margin(&self, margin: Insets, input_area: Rect) {
        let valid = [margin.left, margin.top, margin.right, margin.bottom]
            .into_iter()
            .all(|side| side.is_finite() && side >= 0.0);
        if valid && !self.shared.closed.get() {
            self.surface.set_frame_margin(margin, input_area);
        }
    }

    pub fn frame_margin(&self) -> Insets {
        self.shared.margin.get()
    }

    pub fn is_tiled(&self) -> bool {
        self.surface.is_tiled()
    }

    pub fn show_window_menu(&self, position: Point) {
        self.surface.show_window_menu(position);
    }

    pub fn set_maximized(&self, maximized: bool) {
        self.surface.set_maximized(maximized);
    }

    pub fn minimize(&self) {
        self.surface.minimize();
    }

    pub fn open_popup(&self, anchor: Rect, size: Size) -> Result<Window, Error> {
        if !(size.width.is_finite() && size.height.is_finite())
            || size.width <= 0.0
            || size.height <= 0.0
        {
            return Err(Error::InvalidSize);
        }
        if self.shared.closed.get() {
            return Err(Error::Closed);
        }
        let painter = self.shared.paint.borrow().painter;
        let shared = WindowShared::new("", size, WindowStyle::default(), painter);
        shared.scale.set(self.shared.scale.get());
        let surface = self.surface.open_popup(Rc::clone(&shared), anchor)?;
        Ok(Window { shared, surface })
    }

    pub fn accept_drops(
        &self,
        formats: &[DragFormat],
        operations: DragOperations,
    ) -> Result<(), Error> {
        if !formats.iter().all(transfer::supported) {
            return Err(Error::UnsupportedFormat);
        }
        *self.shared.drop_target.borrow_mut() = super::window::DropTarget {
            formats: formats.to_vec(),
            operations,
            regions: None,
        };
        Ok(())
    }

    pub fn set_drop_regions(&self, regions: Vec<Rect>) {
        self.shared.drop_target.borrow_mut().regions = Some(regions);
    }

    pub fn capture_region(&self, region: Rect) -> Result<Image, Error> {
        let list = Rc::clone(&self.shared.paint.borrow().list);
        crate::render_offscreen(&list, self.shared.size.get(), 1.0)
            .map_err(Error::Capture)?
            .crop(region, 1.0)
            .map_err(|_| Error::InvalidSize)
    }

    pub fn begin_drag(
        &self,
        items: &[DragItem],
        allowed: DragOperations,
        preview: Option<&Image>,
    ) -> Result<(), Error> {
        if items.is_empty() || allowed.is_empty() {
            return Err(Error::UnsupportedFormat);
        }
        let payload = transfer::encode(items)?;
        self.surface.begin_drag(payload, allowed, preview)
    }

    #[doc(hidden)]
    pub fn simulate_pointer(&self, position: Point, button: Option<bool>) -> Result<(), Error> {
        if self.shared.closed.get() {
            return Err(Error::Closed);
        }
        self.surface.simulate_pointer(position, button)
    }

    #[doc(hidden)]
    pub fn simulate_key(&self, code: u32, pressed: bool) -> Result<(), Error> {
        if self.shared.closed.get() {
            return Err(Error::Closed);
        }
        self.surface.simulate_key(code, pressed)
    }
}
