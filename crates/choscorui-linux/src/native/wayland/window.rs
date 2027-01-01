use super::shm::Buffers;
use super::{Client, Role};
use crate::ffi::wayland::{Arg, ObjectId, Proxy};
use crate::gles::{self, GlesError, GlesWindow};
use crate::native::paint::{self, Pixels};
use crate::native::types::{Error, Painter, ResizeEdge};
use crate::native::window::{Surface, WindowShared};
use crate::{FrameScheduler, FrameToken, WaylandSurface};
use choscorui_core::{CursorShape, Insets, Point, Rect, Size, WindowEvent, WindowGeometry};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Instant;

const SURFACE_ATTACH: u16 = 1;
const SURFACE_FRAME: u16 = 3;
const SURFACE_SET_INPUT_REGION: u16 = 5;
const SURFACE_COMMIT: u16 = 6;
const SURFACE_SET_BUFFER_SCALE: u16 = 8;
const SURFACE_DAMAGE_BUFFER: u16 = 9;
const COMPOSITOR_CREATE_REGION: u16 = 1;
const REGION_DESTROY: u16 = 0;
const REGION_ADD: u16 = 1;
const XDG_SURFACE_DESTROY: u16 = 0;
const XDG_SURFACE_GET_TOPLEVEL: u16 = 1;
const XDG_SURFACE_GET_POPUP: u16 = 2;
const XDG_SURFACE_SET_WINDOW_GEOMETRY: u16 = 3;
const XDG_SURFACE_ACK_CONFIGURE: u16 = 4;
const TOPLEVEL_DESTROY: u16 = 0;
const TOPLEVEL_SET_PARENT: u16 = 1;
const TOPLEVEL_SET_TITLE: u16 = 2;
const TOPLEVEL_SET_APP_ID: u16 = 3;
const TOPLEVEL_SHOW_WINDOW_MENU: u16 = 4;
const TOPLEVEL_MOVE: u16 = 5;
const TOPLEVEL_RESIZE: u16 = 6;
const TOPLEVEL_SET_MAX_SIZE: u16 = 7;
const TOPLEVEL_SET_MIN_SIZE: u16 = 8;
const TOPLEVEL_SET_MAXIMIZED: u16 = 9;
const TOPLEVEL_UNSET_MAXIMIZED: u16 = 10;
const TOPLEVEL_SET_FULLSCREEN: u16 = 11;
const TOPLEVEL_UNSET_FULLSCREEN: u16 = 12;
const TOPLEVEL_SET_MINIMIZED: u16 = 13;
const WM_BASE_CREATE_POSITIONER: u16 = 1;
const POSITIONER_DESTROY: u16 = 0;
const POSITIONER_SET_SIZE: u16 = 1;
const POSITIONER_SET_ANCHOR_RECT: u16 = 2;
const POSITIONER_SET_ANCHOR: u16 = 3;
const POSITIONER_SET_GRAVITY: u16 = 4;
const POSITIONER_SET_CONSTRAINT_ADJUSTMENT: u16 = 5;
const ANCHOR_BOTTOM_LEFT: u32 = 6;
const GRAVITY_BOTTOM_RIGHT: u32 = 8;
const ADJUST_SLIDE_FLIP_RESIZE: u32 = 1 | 2 | 4 | 8 | 16 | 32;
const POPUP_DESTROY: u16 = 0;
const POPUP_GRAB: u16 = 1;
const STATE_MAXIMIZED: u32 = 1;
const STATE_FULLSCREEN: u32 = 2;
const STATE_ACTIVATED: u32 = 4;
const STATE_TILED_LEFT: u32 = 5;
const STATE_TILED_BOTTOM: u32 = 8;
const DECORATION_DESTROY: u16 = 0;
const DECORATION_SET_MODE: u16 = 1;
const MODE_SERVER_SIDE: u32 = 2;
const WM_DIALOG_GET_XDG_DIALOG: u16 = 1;
const DIALOG_DESTROY: u16 = 0;
const EXPORTED_DESTROY: u16 = 0;
const DIALOG_SET_MODAL: u16 = 1;
const VIEWPORT_SET_DESTINATION: u16 = 2;

#[derive(Clone, Copy, Default)]
struct PendingConfigure {
    width: i32,
    height: i32,
    maximized: bool,
    full_screen: bool,
    activated: bool,
    tiled: bool,
}

pub(crate) struct Inner {
    protocol: WaylandSurface,
    frames: FrameScheduler,
    frame: Option<(Proxy, FrameToken)>,
    buffers: Buffers,
    pending: PendingConfigure,
    maximized: bool,
    full_screen: bool,
    tiled: bool,
    decoration_frame: Option<(Insets, Rect)>,
    input_region: Option<Rect>,
    pub(crate) server_side: bool,
    fractional: Option<u32>,
    integer: i32,
    outputs: Vec<ObjectId>,
    buffer_scale: i32,
    mapped: bool,
}

pub(crate) struct WaylandWindow {
    me: Weak<WaylandWindow>,
    client: Weak<Client>,
    pub(crate) shared: Rc<WindowShared>,
    gles: RefCell<Option<GlesWindow>>,
    pub(crate) surface: Rc<Proxy>,
    xdg_surface: RefCell<Option<Proxy>>,
    pub(crate) toplevel: RefCell<Option<Proxy>>,
    popup: RefCell<Option<Proxy>>,
    decoration: RefCell<Option<Proxy>>,
    fractional: RefCell<Option<Proxy>>,
    pub(crate) exported: RefCell<Option<Proxy>>,
    dialog: RefCell<Option<Proxy>>,
    viewport: RefCell<Option<Proxy>>,
    pub(crate) inner: RefCell<Inner>,
    wants_paint: Cell<bool>,
    modal: Cell<bool>,
    app_id: String,
    parent: RefCell<Weak<WaylandWindow>>,
}

struct Roles {
    xdg_surface: Proxy,
    toplevel: Proxy,
    decoration: Option<Proxy>,
}

impl Roles {
    fn request(
        wm_base: &Proxy,
        decorations: Option<&Proxy>,
        surface: &Proxy,
    ) -> Result<Self, Error> {
        let xdg_surface = wm_base
            .request(2, &[Arg::NewId, Arg::Object(Some(surface))])
            .map_err(protocol_error)?
            .ok_or(Error::MissingProtocol("xdg_surface"))?;
        let toplevel = xdg_surface
            .request(XDG_SURFACE_GET_TOPLEVEL, &[Arg::NewId])
            .map_err(protocol_error)?
            .ok_or(Error::MissingProtocol("xdg_toplevel"))?;
        let wants_client =
            std::env::var("CHOSCORUI_DECORATIONS").is_ok_and(|value| value == "client");
        let decoration = match decorations {
            Some(manager) if !wants_client => manager
                .request(1, &[Arg::NewId, Arg::Object(Some(&toplevel))])
                .map_err(protocol_error)?,
            _ => None,
        };
        if let Some(decoration) = &decoration {
            decoration
                .request(DECORATION_SET_MODE, &[Arg::Uint(MODE_SERVER_SIDE)])
                .map_err(protocol_error)?;
        }
        Ok(Self {
            xdg_surface,
            toplevel,
            decoration,
        })
    }
}

fn protocol_error(error: impl std::fmt::Display) -> Error {
    Error::Connection(error.to_string())
}

impl WaylandWindow {
    pub(crate) fn new(
        client: &Rc<Client>,
        shared: Rc<WindowShared>,
        app_id: &str,
    ) -> Result<Rc<Self>, Error> {
        let globals = client.globals.borrow();
        let protocol = client
            .connection_state
            .borrow()
            .create_toplevel()
            .map_err(|error| Error::Connection(format!("{error:?}")))?;
        let compositor = globals
            .compositor
            .as_ref()
            .ok_or(Error::MissingProtocol("wl_compositor"))?;
        let wm_base = globals
            .wm_base
            .as_ref()
            .ok_or(Error::MissingProtocol("xdg_wm_base"))?;
        let surface = compositor
            .request(0, &[Arg::NewId])
            .map_err(protocol_error)?
            .ok_or(Error::MissingProtocol("wl_surface"))?;
        let roles = Roles::request(wm_base, globals.decoration_manager.as_ref(), &surface)?;
        let fractional = match &globals.fractional_scale {
            Some(manager) if globals.viewporter.is_some() => manager
                .request(1, &[Arg::NewId, Arg::Object(Some(&surface))])
                .map_err(protocol_error)?,
            _ => None,
        };
        let viewport = match (&fractional, &globals.viewporter) {
            (Some(_), Some(viewporter)) => viewporter
                .request(1, &[Arg::NewId, Arg::Object(Some(&surface))])
                .map_err(protocol_error)?,
            _ => None,
        };
        drop(globals);
        let window = Rc::new_cyclic(|me| Self {
            me: me.clone(),
            client: Rc::downgrade(client),
            shared,
            gles: RefCell::new(None),
            surface: Rc::new(surface),
            xdg_surface: RefCell::new(None),
            toplevel: RefCell::new(None),
            popup: RefCell::new(None),
            decoration: RefCell::new(None),
            fractional: RefCell::new(fractional),
            exported: RefCell::new(None),
            dialog: RefCell::new(None),
            viewport: RefCell::new(viewport),
            inner: RefCell::new(Inner {
                protocol,
                frames: FrameScheduler::new(),
                frame: None,
                buffers: Buffers::default(),
                pending: PendingConfigure::default(),
                maximized: false,
                full_screen: false,
                tiled: false,
                decoration_frame: None,
                input_region: None,
                server_side: false,
                fractional: None,
                integer: 1,
                outputs: Vec::new(),
                buffer_scale: 1,
                mapped: false,
            }),
            wants_paint: Cell::new(true),
            modal: Cell::new(false),
            app_id: app_id.to_owned(),
            parent: RefCell::default(),
        });
        let mut routes = client.routes.borrow_mut();
        let weak = Rc::downgrade(&window);
        routes.insert(window.surface.id(), Role::Surface(weak.clone()));
        if let Some(proxy) = &*window.fractional.borrow() {
            routes.insert(proxy.id(), Role::FractionalScale(weak));
        }
        drop(routes);
        window.take_roles(client, roles);
        Ok(window)
    }

    pub(crate) fn new_popup(
        client: &Rc<Client>,
        shared: Rc<WindowShared>,
        parent: &WaylandWindow,
        anchor: Rect,
        serial: Option<u32>,
    ) -> Result<Rc<Self>, Error> {
        let globals = client.globals.borrow();
        let protocol = client
            .connection_state
            .borrow()
            .create_toplevel()
            .map_err(|error| Error::Connection(format!("{error:?}")))?;
        let compositor = globals
            .compositor
            .as_ref()
            .ok_or(Error::MissingProtocol("wl_compositor"))?;
        let wm_base = globals
            .wm_base
            .as_ref()
            .ok_or(Error::MissingProtocol("xdg_wm_base"))?;
        let parent_xdg = parent.xdg_surface.borrow();
        let parent_xdg = parent_xdg.as_ref().ok_or(Error::Closed)?;
        let surface = compositor
            .request(0, &[Arg::NewId])
            .map_err(protocol_error)?
            .ok_or(Error::MissingProtocol("wl_surface"))?;
        let xdg_surface = wm_base
            .request(2, &[Arg::NewId, Arg::Object(Some(&surface))])
            .map_err(protocol_error)?
            .ok_or(Error::MissingProtocol("xdg_surface"))?;
        let positioner = wm_base
            .request(WM_BASE_CREATE_POSITIONER, &[Arg::NewId])
            .map_err(protocol_error)?
            .ok_or(Error::MissingProtocol("xdg_positioner"))?;
        let size = shared.size.get();
        let requests = [
            (
                POSITIONER_SET_SIZE,
                vec![
                    Arg::Int((size.width.round() as i32).max(1)),
                    Arg::Int((size.height.round() as i32).max(1)),
                ],
            ),
            (
                POSITIONER_SET_ANCHOR_RECT,
                vec![
                    Arg::Int(anchor.origin.x.round() as i32),
                    Arg::Int(anchor.origin.y.round() as i32),
                    Arg::Int((anchor.size.width.round() as i32).max(1)),
                    Arg::Int((anchor.size.height.round() as i32).max(1)),
                ],
            ),
            (POSITIONER_SET_ANCHOR, vec![Arg::Uint(ANCHOR_BOTTOM_LEFT)]),
            (
                POSITIONER_SET_GRAVITY,
                vec![Arg::Uint(GRAVITY_BOTTOM_RIGHT)],
            ),
            (
                POSITIONER_SET_CONSTRAINT_ADJUSTMENT,
                vec![Arg::Uint(ADJUST_SLIDE_FLIP_RESIZE)],
            ),
        ];
        for (opcode, args) in &requests {
            positioner.request(*opcode, args).map_err(protocol_error)?;
        }
        let popup = xdg_surface
            .request(
                XDG_SURFACE_GET_POPUP,
                &[
                    Arg::NewId,
                    Arg::Object(Some(parent_xdg)),
                    Arg::Object(Some(&positioner)),
                ],
            )
            .map_err(protocol_error)?
            .ok_or(Error::MissingProtocol("xdg_popup"))?;
        positioner
            .destroy(POSITIONER_DESTROY, &[])
            .map_err(protocol_error)?;
        if let (Some(serial), Some(seat)) = (serial, &globals.seat) {
            popup
                .request(POPUP_GRAB, &[Arg::Object(Some(seat)), Arg::Uint(serial)])
                .map_err(protocol_error)?;
        }
        drop(globals);
        let integer = parent.inner.borrow().integer;
        let window = Rc::new_cyclic(|me| Self {
            me: me.clone(),
            client: Rc::downgrade(client),
            shared,
            surface: Rc::new(surface),
            xdg_surface: RefCell::new(Some(xdg_surface)),
            toplevel: RefCell::new(None),
            popup: RefCell::new(Some(popup)),
            gles: RefCell::new(None),
            exported: RefCell::new(None),
            dialog: RefCell::new(None),
            decoration: RefCell::new(None),
            fractional: RefCell::new(None),
            viewport: RefCell::new(None),
            inner: RefCell::new(Inner {
                protocol,
                frames: FrameScheduler::new(),
                frame: None,
                buffers: Buffers::default(),
                pending: PendingConfigure::default(),
                maximized: false,
                full_screen: false,
                tiled: false,
                decoration_frame: None,
                input_region: None,
                server_side: true,
                fractional: None,
                integer,
                outputs: Vec::new(),
                buffer_scale: 1,
                mapped: false,
            }),
            wants_paint: Cell::new(true),
            modal: Cell::new(false),
            app_id: String::new(),
            parent: RefCell::default(),
        });
        let mut routes = client.routes.borrow_mut();
        let weak = Rc::downgrade(&window);
        routes.insert(window.surface.id(), Role::Surface(weak.clone()));
        if let Some(proxy) = &*window.xdg_surface.borrow() {
            routes.insert(proxy.id(), Role::XdgSurface(weak.clone()));
        }
        if let Some(proxy) = &*window.popup.borrow() {
            routes.insert(proxy.id(), Role::Popup(weak));
        }
        Ok(window)
    }

    pub(crate) fn content_point(&self, surface: Point) -> Point {
        let origin = self.shared.origin();
        Point::new(surface.x - origin.x, surface.y - origin.y)
    }

    pub(crate) fn is_popup(&self) -> bool {
        self.popup.borrow().is_some()
    }

    pub(crate) fn popup_configure(&self, width: i32, height: i32) {
        self.inner.borrow_mut().pending = PendingConfigure {
            width,
            height,
            ..PendingConfigure::default()
        };
    }

    pub(crate) fn scale(&self) -> f64 {
        let inner = self.inner.borrow();
        match inner.fractional {
            Some(scale) => f64::from(scale) / 120.0,
            None => f64::from(inner.integer.max(1)),
        }
    }

    pub(crate) fn toplevel_configure(&self, width: i32, height: i32, states: &[u8]) {
        let mut pending = PendingConfigure {
            width,
            height,
            ..PendingConfigure::default()
        };
        for state in states.as_chunks::<4>().0 {
            match u32::from_ne_bytes(*state) {
                STATE_MAXIMIZED => pending.maximized = true,
                STATE_FULLSCREEN => pending.full_screen = true,
                STATE_ACTIVATED => pending.activated = true,
                STATE_TILED_LEFT..=STATE_TILED_BOTTOM => pending.tiled = true,
                _ => {}
            }
        }
        self.inner.borrow_mut().pending = pending;
    }

    pub(crate) fn surface_configure(&self, serial: u32) {
        let shared = &self.shared;
        let current = shared.size.get();
        let mut inner = self.inner.borrow_mut();
        let pending = inner.pending;
        let width = if pending.width > 0 {
            f64::from(pending.width)
        } else {
            current.width
        };
        let height = if pending.height > 0 {
            f64::from(pending.height)
        } else {
            current.height
        };
        let minimum = shared.limits(current).0;
        let size = Size::new(
            width.max(minimum.width).max(1.0),
            height.max(minimum.height).max(1.0),
        );
        let integer = u32::try_from(inner.integer.max(1)).unwrap_or(1);
        let accepted = inner
            .protocol
            .receive_configure(serial, size.width as u32, size.height as u32, integer)
            .and_then(|()| inner.protocol.ack_configure(serial));
        if accepted.is_err() {
            return;
        }
        inner.maximized = pending.maximized;
        inner.full_screen = pending.full_screen;
        inner.tiled = pending.tiled;
        let first = !inner.mapped;
        inner.mapped = true;
        drop(inner);
        self.apply_margin();
        if let Some(xdg_surface) = &*self.xdg_surface.borrow() {
            let _ = xdg_surface.request(XDG_SURFACE_ACK_CONFIGURE, &[Arg::Uint(serial)]);
        }
        if first || size != current {
            shared.size.set(size);
            shared.push(WindowEvent::Resized {
                size,
                scale: self.scale(),
            });
            shared.invalidate();
        }
        if shared.focused.get() != pending.activated {
            shared.focused.set(pending.activated);
            shared.push(WindowEvent::Focused(pending.activated));
        }
        self.wants_paint.set(true);
    }

    fn apply_margin(&self) {
        let margin = {
            let inner = self.inner.borrow();
            let attached = inner.maximized || inner.full_screen || inner.tiled;
            match inner.decoration_frame {
                Some((margin, _)) if !attached => margin,
                _ => Insets::default(),
            }
        };
        if self.shared.margin.replace(margin) != margin {
            self.shared.invalidate();
            self.wants_paint.set(true);
        }
    }

    fn wanted_input_region(&self, inner: &Inner) -> Option<Rect> {
        if self.shared.margin.get() == Insets::default() {
            return None;
        }
        let origin = self.shared.origin();
        inner
            .decoration_frame
            .map(|(_, area)| area.translate(origin.x, origin.y))
    }

    fn update_input_region(&self, client: &Client, inner: &mut Inner) {
        let wanted = self.wanted_input_region(inner);
        if wanted == inner.input_region {
            return;
        }
        let globals = client.globals.borrow();
        let region = match (wanted, &globals.compositor) {
            (Some(area), Some(compositor)) => {
                let Ok(Some(region)) = compositor.request(COMPOSITOR_CREATE_REGION, &[Arg::NewId])
                else {
                    return;
                };
                let x = area.origin.x.floor() as i32;
                let y = area.origin.y.floor() as i32;
                let _ = region.request(
                    REGION_ADD,
                    &[
                        Arg::Int(x),
                        Arg::Int(y),
                        Arg::Int(area.max_x().ceil() as i32 - x),
                        Arg::Int(area.max_y().ceil() as i32 - y),
                    ],
                );
                Some(region)
            }
            (Some(_), None) => return,
            (None, _) => None,
        };
        let _ = self
            .surface
            .request(SURFACE_SET_INPUT_REGION, &[Arg::Object(region.as_ref())]);
        if let Some(region) = region {
            let _ = region.destroy(REGION_DESTROY, &[]);
        }
        inner.input_region = wanted;
    }

    pub(crate) fn decoration_mode(&self, mode: u32) {
        self.inner.borrow_mut().server_side = mode == MODE_SERVER_SIDE;
    }

    pub(crate) fn fractional_scale(&self, scale: u32) {
        if scale == 0 {
            return;
        }
        let changed = self.inner.borrow_mut().fractional.replace(scale) != Some(scale);
        if changed {
            self.scale_changed();
        }
    }

    pub(crate) fn preferred_buffer_scale(&self, scale: i32) {
        let changed = {
            let mut inner = self.inner.borrow_mut();
            let old = std::mem::replace(&mut inner.integer, scale.max(1));
            old != inner.integer && inner.fractional.is_none()
        };
        if changed {
            self.scale_changed();
        }
    }

    pub(crate) fn output_changed(&self, output: ObjectId, entered: bool, client: &Client) {
        let changed = {
            let mut inner = self.inner.borrow_mut();
            if entered {
                inner.outputs.push(output);
            } else {
                inner.outputs.retain(|&id| id != output);
            }
            if self.surface.version() >= 6 {
                return;
            }
            let scale = inner
                .outputs
                .iter()
                .filter_map(|&id| client.output_scale(id))
                .max()
                .unwrap_or(1);
            let old = std::mem::replace(&mut inner.integer, scale);
            old != scale && inner.fractional.is_none()
        };
        if changed {
            self.scale_changed();
        }
    }

    fn scale_changed(&self) {
        let scale = self.scale();
        let shared = &self.shared;
        shared.scale.set(scale);
        shared.push(WindowEvent::ScaleChanged { scale });
        shared.push(WindowEvent::Resized {
            size: shared.size.get(),
            scale,
        });
        shared.invalidate();
        self.wants_paint.set(true);
    }

    pub(crate) fn frame_done(&self, callback: ObjectId) {
        let mut inner = self.inner.borrow_mut();
        if let Some((proxy, token)) = inner.frame.take() {
            if proxy.id() == callback {
                let _ = inner.frames.presented(token);
            } else {
                inner.frame = Some((proxy, token));
            }
        }
    }

    pub(crate) fn buffer_released(&self, buffer: ObjectId) -> bool {
        self.inner.borrow_mut().buffers.release(buffer)
    }

    pub(crate) fn paint_if_ready(&self, client: &Client) -> bool {
        if self.shared.closed.get() {
            return false;
        }
        let device = match self.shared.painter.get() {
            Painter::Gles => client.gles(),
            Painter::Cairo => None,
        };
        if device.is_none() && self.shared.painter.get() == Painter::Gles {
            self.use_cairo();
        }
        {
            let inner = self.inner.borrow();
            let buffer_free = device.is_some() || inner.buffers.has_free();
            if !inner.mapped || inner.frames.is_pending() || !buffer_free {
                return false;
            }
        }
        let wants = self.wants_paint.get() || self.shared.paint.borrow().pending.is_some();
        if !wants {
            return false;
        }
        let Some(region) = self.shared.take_pending() else {
            self.wants_paint.set(false);
            return self.commit_without_paint();
        };
        self.wants_paint.set(false);
        match device {
            Some(device) => self.paint_gles(client, &device, region),
            None => self.paint(client, region),
        }
    }

    fn commit_without_paint(&self) -> bool {
        let mut inner = self.inner.borrow_mut();
        if inner.protocol.commit_buffer().is_err() {
            return false;
        }
        drop(inner);
        let _ = self.surface.request(SURFACE_COMMIT, &[]);
        true
    }

    fn pixel_size(&self) -> (u32, u32) {
        let (scale, size) = (self.scale(), self.shared.bounds().size);
        if self.viewport.borrow().is_none() {
            return (
                (size.width.round().max(1.0) * scale) as u32,
                (size.height.round().max(1.0) * scale) as u32,
            );
        }
        (
            (size.width * scale).round().max(1.0) as u32,
            (size.height * scale).round().max(1.0) as u32,
        )
    }

    fn use_cairo(&self) {
        self.gles.borrow_mut().take();
        self.shared.painter.set(Painter::Cairo);
        let mut inner = self.inner.borrow_mut();
        if let Some((_, token)) = inner.frame.take() {
            let _ = inner.frames.presented(token);
        }
        drop(inner);
        self.shared.invalidate();
        self.wants_paint.set(true);
    }

    fn paint_gles(&self, client: &Client, device: &gles::Device, region: Rect) -> bool {
        let start = Instant::now();
        let (width, height) = self.pixel_size();
        if self.inner.borrow_mut().protocol.commit_buffer().is_err() {
            self.shared.paint.borrow_mut().pending = Some(region);
            return false;
        }
        let bounds = self.shared.bounds();
        let region = region.intersection(bounds).unwrap_or(bounds);
        let list = Rc::clone(&self.shared.paint.borrow().list);
        let mut slot = self.gles.borrow_mut();
        if slot.is_none() {
            match device.window(&self.surface, width, height) {
                Ok(window) => *slot = Some(window),
                Err(error) => {
                    drop(slot);
                    gles::mark_failed(&error);
                    self.use_cairo();
                    return false;
                }
            }
        }
        let Some(window) = slot.as_mut() else {
            return false;
        };
        let size = self.shared.size.get();
        let origin = self.shared.origin();
        let scale = (self.scale(), origin);
        let result = device.paint_window_at(window, &list, scale, (width, height), region, || {
            self.frame_requests(client, &mut self.inner.borrow_mut(), size)
        });
        drop(slot);
        match result {
            Ok(()) => {}
            Err(GlesError::TextUnavailable) => {
                eprintln!("choscorui: painting failed: {}", GlesError::TextUnavailable);
            }
            Err(_) => {
                self.use_cairo();
                return false;
            }
        }
        self.appeared(client);
        self.shared.paint.borrow_mut().painted(start);
        true
    }

    fn frame_requests(&self, client: &Client, inner: &mut Inner, size: Size) {
        let surface = self.shared.bounds().size;
        let origin = self.shared.origin();
        match &*self.viewport.borrow() {
            Some(viewport) => {
                let _ = viewport.request(
                    VIEWPORT_SET_DESTINATION,
                    &[
                        Arg::Int(surface.width.round() as i32),
                        Arg::Int(surface.height.round() as i32),
                    ],
                );
            }
            None => {
                let scale = inner.integer.max(1);
                if scale != inner.buffer_scale {
                    inner.buffer_scale = scale;
                    let _ = self
                        .surface
                        .request(SURFACE_SET_BUFFER_SCALE, &[Arg::Int(scale)]);
                }
            }
        }
        if let Some(xdg_surface) = &*self.xdg_surface.borrow() {
            let _ = xdg_surface.request(
                XDG_SURFACE_SET_WINDOW_GEOMETRY,
                &[
                    Arg::Int(origin.x.round() as i32),
                    Arg::Int(origin.y.round() as i32),
                    Arg::Int(size.width.round() as i32),
                    Arg::Int(size.height.round() as i32),
                ],
            );
        }
        self.update_input_region(client, inner);
        if let Ok(token) = inner.frames.request() {
            match self.surface.request(SURFACE_FRAME, &[Arg::NewId]) {
                Ok(Some(callback)) => {
                    client
                        .routes
                        .borrow_mut()
                        .insert(callback.id(), Role::Frame(self.me.clone()));
                    inner.frame = Some((callback, token));
                }
                _ => {
                    let _ = inner.frames.presented(token);
                }
            }
        }
    }

    fn paint(&self, client: &Client, region: Rect) -> bool {
        let start = Instant::now();
        let scale = self.scale();
        let size = self.shared.size.get();
        let (width, height) = self.pixel_size();
        let globals = client.globals.borrow();
        let Some(shm) = globals.shm.as_ref() else {
            return false;
        };
        let bounds = self.shared.bounds();
        let mut inner = self.inner.borrow_mut();
        if inner.protocol.commit_buffer().is_err() {
            drop(inner);
            self.shared.paint.borrow_mut().pending = Some(region);
            return false;
        }
        let inner = &mut *inner;
        let Some(buffer) = inner.buffers.acquire(shm, width, height, bounds) else {
            self.shared.paint.borrow_mut().pending = Some(region);
            return false;
        };
        let region = match buffer.stale.take() {
            Some(stale) => stale.union(region),
            None => region,
        };
        let region = region.intersection(bounds).unwrap_or(bounds);
        let list = std::rc::Rc::clone(&self.shared.paint.borrow().list);
        let stride = buffer.stride();
        let mut pixels = Pixels {
            bytes: buffer.memory.bytes_mut(),
            width,
            height,
            stride,
        };
        let origin = self.shared.origin();
        paint::paint_at(&list, &mut pixels, scale, region, origin);
        buffer.busy = true;
        let id = buffer.proxy.id();
        let _ = self.surface.request(
            SURFACE_ATTACH,
            &[Arg::Object(Some(&buffer.proxy)), Arg::Int(0), Arg::Int(0)],
        );
        inner.buffers.mark_stale(region, id);
        let surface = region.translate(origin.x, origin.y);
        let x = (surface.origin.x * scale).floor() as i32;
        let y = (surface.origin.y * scale).floor() as i32;
        let right = (surface.max_x() * scale).ceil() as i32;
        let bottom = (surface.max_y() * scale).ceil() as i32;
        let _ = self.surface.request(
            SURFACE_DAMAGE_BUFFER,
            &[
                Arg::Int(x),
                Arg::Int(y),
                Arg::Int(right - x),
                Arg::Int(bottom - y),
            ],
        );
        self.frame_requests(client, inner, size);
        drop(globals);
        let _ = self.surface.request(SURFACE_COMMIT, &[]);
        self.appeared(client);
        self.shared.paint.borrow_mut().painted(start);
        true
    }

    fn send_parent(&self) {
        if let Some(parent) = self.parent.borrow().upgrade()
            && let Some(parent) = &*parent.toplevel.borrow()
            && let Some(toplevel) = &*self.toplevel.borrow()
        {
            let _ = toplevel.request(TOPLEVEL_SET_PARENT, &[Arg::Object(Some(parent))]);
        }
    }

    fn send_modal(&self) {
        let Some(client) = self.client.upgrade() else {
            return;
        };
        let toplevel = self.toplevel.borrow();
        let Some(toplevel) = toplevel.as_ref().filter(|_| self.modal.get()) else {
            return;
        };
        let globals = client.globals.borrow();
        let mut dialog = self.dialog.borrow_mut();
        if let (Some(manager), None) = (&globals.wm_dialog, dialog.as_ref()) {
            *dialog = manager
                .request(
                    WM_DIALOG_GET_XDG_DIALOG,
                    &[Arg::NewId, Arg::Object(Some(toplevel))],
                )
                .ok()
                .flatten();
            if let Some(dialog) = dialog.as_ref() {
                let _ = dialog.request(DIALOG_SET_MODAL, &[]);
            }
        }
    }

    fn appeared(&self, client: &Client) {
        if self.shared.visible.replace(true) {
            return;
        }
        for window in client.windows.borrow().iter() {
            if window.parent.borrow().ptr_eq(&self.me) {
                window.send_parent();
            }
        }
    }

    fn take_roles(&self, client: &Client, roles: Roles) {
        let mut routes = client.routes.borrow_mut();
        routes.insert(roles.xdg_surface.id(), Role::XdgSurface(self.me.clone()));
        routes.insert(roles.toplevel.id(), Role::Toplevel(self.me.clone()));
        if let Some(decoration) = &roles.decoration {
            routes.insert(decoration.id(), Role::Decoration(self.me.clone()));
        }
        drop(routes);
        *self.xdg_surface.borrow_mut() = Some(roles.xdg_surface);
        *self.toplevel.borrow_mut() = Some(roles.toplevel);
        *self.decoration.borrow_mut() = roles.decoration;
        self.describe();
    }

    fn renew_roles(&self, client: &Client) -> Result<(), Error> {
        if self.is_popup() || self.toplevel.borrow().is_some() {
            return Ok(());
        }
        let globals = client.globals.borrow();
        let wm_base = globals
            .wm_base
            .as_ref()
            .ok_or(Error::MissingProtocol("xdg_wm_base"))?;
        let decorations = globals.decoration_manager.as_ref();
        let roles = Roles::request(wm_base, decorations, &self.surface)?;
        drop(globals);
        self.take_roles(client, roles);
        Ok(())
    }

    fn destroy_roles(&self) {
        let roles = [
            (&self.decoration, DECORATION_DESTROY),
            (&self.dialog, DIALOG_DESTROY),
            (&self.exported, EXPORTED_DESTROY),
            (&self.toplevel, TOPLEVEL_DESTROY),
            (&self.popup, POPUP_DESTROY),
            (&self.xdg_surface, XDG_SURFACE_DESTROY),
        ];
        let client = self.client.upgrade();
        for (role, opcode) in roles {
            let Some(proxy) = role.borrow_mut().take() else {
                continue;
            };
            if let Some(client) = &client {
                client.routes.borrow_mut().remove(&proxy.id());
            }
            let _ = proxy.destroy(opcode, &[]);
        }
        self.shared.parent_handle.borrow_mut().take();
        let _ = self.surface.request(
            SURFACE_ATTACH,
            &[Arg::Object(None), Arg::Int(0), Arg::Int(0)],
        );
        let _ = self.surface.request(SURFACE_COMMIT, &[]);
    }

    fn describe(&self) {
        self.set_title(&self.shared.title.borrow());
        if !self.app_id.is_empty()
            && let Some(toplevel) = &*self.toplevel.borrow()
        {
            let _ = toplevel.request(TOPLEVEL_SET_APP_ID, &[Arg::Str(Some(&self.app_id))]);
        }
        self.limits_changed();
        self.send_parent();
        self.send_modal();
    }

    fn press_serial(&self) -> Option<(u32, Rc<Client>)> {
        let client = self.client.upgrade()?;
        let serial = client.last_press_serial()?;
        Some((serial, client))
    }

    fn destroy(&self) {
        if let Some(client) = self.client.upgrade() {
            client.forget_window(self.surface.id());
        }
        self.gles.borrow_mut().take();
        self.inner.borrow_mut().frame = None;
        self.viewport.borrow_mut().take();
        self.fractional.borrow_mut().take();
        self.destroy_roles();
        self.inner.borrow_mut().buffers.clear();
        if let Some(client) = self.client.upgrade() {
            let _ = client.connection.flush();
        }
    }
}

impl Surface for WaylandWindow {
    fn show(&self) {
        let Some(client) = self.client.upgrade() else {
            return;
        };
        if self.inner.borrow().protocol.initial_commit_sent()
            || self.renew_roles(&client).is_err()
            || self.inner.borrow_mut().protocol.commit_initial().is_err()
        {
            return;
        }
        let _ = self.surface.request(SURFACE_COMMIT, &[]);
        if !self.is_popup() {
            client.activate_window(self);
            client.export_window(self);
        }
    }

    fn hide(&self) {
        if self.is_popup() || !self.inner.borrow().protocol.initial_commit_sent() {
            return;
        }
        {
            let mut inner = self.inner.borrow_mut();
            inner.frame = None;
            inner.frames = FrameScheduler::new();
            inner.protocol = WaylandSurface::new();
            inner.pending = PendingConfigure::default();
            inner.mapped = false;
            inner.maximized = false;
            inner.full_screen = false;
            inner.tiled = false;
        }
        self.gles.borrow_mut().take();
        self.destroy_roles();
        self.shared.visible.set(false);
    }

    fn activate(&self) {
        if !self.inner.borrow().protocol.initial_commit_sent() {
            self.show();
        } else if let Some(client) = self.client.upgrade() {
            client.activate_window(self);
        }
    }

    fn limits_changed(&self) {
        let (minimum, maximum) = self.shared.limits(self.shared.size.get());
        let maximum = maximum.unwrap_or(Size::ZERO);
        if let Some(toplevel) = &*self.toplevel.borrow() {
            for (opcode, size) in [
                (TOPLEVEL_SET_MIN_SIZE, minimum),
                (TOPLEVEL_SET_MAX_SIZE, maximum),
            ] {
                let size = [size.width, size.height].map(|side| Arg::Int(side.ceil() as i32));
                let _ = toplevel.request(opcode, &size);
            }
        }
    }

    fn set_title(&self, title: &str) {
        if let Some(toplevel) = &*self.toplevel.borrow() {
            let _ = toplevel.request(TOPLEVEL_SET_TITLE, &[Arg::Str(Some(title))]);
        }
    }

    fn set_cursor(&self, shape: &CursorShape) -> Result<(), Error> {
        match self.client.upgrade() {
            Some(client) => client.set_cursor(self.surface.id(), shape),
            None => Err(Error::Closed),
        }
    }

    fn request_paint(&self) {
        self.wants_paint.set(true);
    }

    fn set_content_size(&self, size: Size) {
        let shared = &self.shared;
        let size = shared.clamp(size);
        if shared.size.get() == size {
            return;
        }
        shared.size.set(size);
        self.limits_changed();
        shared.push(WindowEvent::Resized {
            size,
            scale: self.scale(),
        });
        shared.invalidate();
        self.wants_paint.set(true);
    }

    fn geometry(&self) -> WindowGeometry {
        let inner = self.inner.borrow();
        WindowGeometry {
            frame: Rect::new(Point::new(0.0, 0.0), self.shared.size.get()),
            zoomed: inner.maximized,
            full_screen: inner.full_screen,
        }
    }

    fn set_geometry(&self, geometry: &WindowGeometry) {
        self.set_content_size(geometry.frame.size);
        let (maximized, full_screen) = {
            let inner = self.inner.borrow();
            (inner.maximized, inner.full_screen)
        };
        if let Some(toplevel) = &*self.toplevel.borrow() {
            if geometry.zoomed != maximized {
                let opcode = if geometry.zoomed {
                    TOPLEVEL_SET_MAXIMIZED
                } else {
                    TOPLEVEL_UNSET_MAXIMIZED
                };
                let _ = toplevel.request(opcode, &[]);
            }
            if geometry.full_screen != full_screen {
                let _ = if geometry.full_screen {
                    toplevel.request(TOPLEVEL_SET_FULLSCREEN, &[Arg::Object(None)])
                } else {
                    toplevel.request(TOPLEVEL_UNSET_FULLSCREEN, &[])
                };
            }
        }
    }

    fn text_input_changed(&self) {
        if let Some(client) = self.client.upgrade() {
            client.text_input_changed(self.surface.id());
        }
    }

    fn close(&self) {
        self.destroy();
    }

    fn begin_move(&self) {
        let Some((serial, client)) = self.press_serial() else {
            return;
        };
        let seat = client.globals.borrow();
        if let (Some(toplevel), Some(seat)) = (&*self.toplevel.borrow(), &seat.seat) {
            let _ = toplevel.request(TOPLEVEL_MOVE, &[Arg::Object(Some(seat)), Arg::Uint(serial)]);
        }
    }

    fn begin_resize(&self, edge: ResizeEdge) {
        let Some((serial, client)) = self.press_serial() else {
            return;
        };
        let seat = client.globals.borrow();
        if let (Some(toplevel), Some(seat)) = (&*self.toplevel.borrow(), &seat.seat) {
            let _ = toplevel.request(
                TOPLEVEL_RESIZE,
                &[
                    Arg::Object(Some(seat)),
                    Arg::Uint(serial),
                    Arg::Uint(edge as u32),
                ],
            );
        }
    }

    fn show_window_menu(&self, position: Point) {
        let Some((serial, client)) = self.press_serial() else {
            return;
        };
        let origin = self.shared.origin();
        let position = Point::new(position.x + origin.x, position.y + origin.y);
        let seat = client.globals.borrow();
        if let (Some(toplevel), Some(seat)) = (&*self.toplevel.borrow(), &seat.seat) {
            let _ = toplevel.request(
                TOPLEVEL_SHOW_WINDOW_MENU,
                &[
                    Arg::Object(Some(seat)),
                    Arg::Uint(serial),
                    Arg::Int(position.x.round() as i32),
                    Arg::Int(position.y.round() as i32),
                ],
            );
        }
    }

    fn set_maximized(&self, maximized: bool) {
        if let Some(toplevel) = &*self.toplevel.borrow() {
            let opcode = if maximized {
                TOPLEVEL_SET_MAXIMIZED
            } else {
                TOPLEVEL_UNSET_MAXIMIZED
            };
            let _ = toplevel.request(opcode, &[]);
        }
    }

    fn minimize(&self) {
        if let Some(toplevel) = &*self.toplevel.borrow() {
            let _ = toplevel.request(TOPLEVEL_SET_MINIMIZED, &[]);
        }
    }

    fn server_decorations(&self) -> bool {
        self.inner.borrow().server_side
    }

    fn set_frame_margin(&self, margin: Insets, input_area: Rect) {
        if self.is_popup() {
            return;
        }
        let frame = Some((margin, input_area));
        let changed = {
            let mut inner = self.inner.borrow_mut();
            std::mem::replace(&mut inner.decoration_frame, frame) != frame
        };
        if changed {
            self.apply_margin();
            self.shared.invalidate();
            self.wants_paint.set(true);
        }
    }

    fn is_tiled(&self) -> bool {
        self.inner.borrow().tiled
    }

    fn set_parent(&self, parent: &Rc<WindowShared>, modal: bool) {
        let Some(client) = self.client.upgrade() else {
            return;
        };
        let parent = client
            .windows
            .borrow()
            .iter()
            .find(|window| Rc::ptr_eq(&window.shared, parent))
            .cloned();
        *self.parent.borrow_mut() = parent.as_ref().map_or_else(Weak::new, Rc::downgrade);
        self.send_parent();
        if modal {
            self.modal.set(true);
            self.send_modal();
        }
    }

    fn open_popup(&self, shared: Rc<WindowShared>, anchor: Rect) -> Result<Rc<dyn Surface>, Error> {
        let client = self.client.upgrade().ok_or(Error::Closed)?;
        let popup = client.create_popup(shared, self, anchor)?;
        Ok(popup)
    }

    fn begin_drag(
        &self,
        payload: crate::native::transfer::Payload,
        allowed: choscorui_core::DragOperations,
        preview: Option<&choscorui_core::Image>,
    ) -> Result<(), Error> {
        let client = self.client.upgrade().ok_or(Error::Closed)?;
        client.begin_drag(self, payload, allowed, preview)
    }

    fn simulate_pointer(&self, _position: Point, _button: Option<bool>) -> Result<(), Error> {
        Err(Error::MissingProtocol("fake pointer input"))
    }

    fn simulate_key(&self, _code: u32, _pressed: bool) -> Result<(), Error> {
        Err(Error::MissingProtocol("fake key input"))
    }
}
