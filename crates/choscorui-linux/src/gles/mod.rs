mod atlas;
mod renderer;
mod shaders;

use crate::ffi::egl::{EglContext, EglDisplay, EglFailure, EglSurface};
use crate::ffi::gles::{Gl, TextureFormat};
use crate::ffi::wayland::{Connection, Proxy};
use choscorui_core::{DisplayList, Image, Point, Rect, Size};
use renderer::{Area, PaintIssue, Renderer, Target};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::fmt;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum GlesError {
    Library(crate::LoadError),
    Display(String),
    NoConfig,
    Context(String),
    Shader(String),
    Surface(String),
    Swap(String),
    InvalidScale,
    InvalidSize,
    PaintFailed,
    TextUnavailable,
}

impl fmt::Display for GlesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Library(error) => write!(f, "{error}"),
            Self::Display(reason) => write!(f, "the EGL display is not available: {reason}"),
            Self::NoConfig => f.write_str("no EGL config has RGBA8 and OpenGL ES 3.0"),
            Self::Context(reason) => write!(f, "the OpenGL ES context failed: {reason}"),
            Self::Shader(log) => write!(f, "the GLES shaders did not compile: {log}"),
            Self::Surface(reason) => write!(f, "the EGL window surface failed: {reason}"),
            Self::Swap(reason) => write!(f, "the GPU frame failed: {reason}"),
            Self::InvalidScale => f.write_str("the scale must be positive and finite"),
            Self::InvalidSize => f.write_str("the size is empty or too large for the GPU"),
            Self::PaintFailed => f.write_str("OpenGL ES could not paint the display list"),
            Self::TextUnavailable => {
                f.write_str("text could not be drawn with the installed fonts")
            }
        }
    }
}

impl std::error::Error for GlesError {}

impl From<EglFailure> for GlesError {
    fn from(failure: EglFailure) -> Self {
        let text = failure.to_string();
        match failure {
            EglFailure::Library(error) => Self::Library(error),
            EglFailure::Display(_) => Self::Display(text),
            EglFailure::NoConfig => Self::NoConfig,
            EglFailure::Context(_) | EglFailure::MakeCurrent(_) => Self::Context(text),
            EglFailure::Surface(_) => Self::Surface(text),
            EglFailure::Swap(_) => Self::Swap(text),
        }
    }
}

impl From<PaintIssue> for GlesError {
    fn from(issue: PaintIssue) -> Self {
        match issue {
            PaintIssue::Text => Self::TextUnavailable,
            PaintIssue::Gl(_) => Self::PaintFailed,
        }
    }
}

static FAILED: AtomicBool = AtomicBool::new(false);

pub(crate) fn failed() -> bool {
    FAILED.load(Ordering::Relaxed)
}

pub(crate) fn mark_failed(error: &GlesError) {
    if !FAILED.swap(true, Ordering::Relaxed) {
        eprintln!("choscorui: the GLES painter failed, so windows paint with Cairo: {error}");
    }
}

pub(crate) fn cairo_requested() -> bool {
    std::env::var("CHOSCORUI_PAINTER").is_ok_and(|value| value == "cairo")
}

pub(crate) struct Device {
    renderer: RefCell<Renderer>,
    context: EglContext,
}

impl Device {
    pub(crate) fn wayland(connection: &Connection) -> Result<Rc<Self>, GlesError> {
        let display = EglDisplay::wayland(connection)?;
        Self::new(display, true).map(Rc::new)
    }

    pub(crate) fn x11(visual: u32) -> Result<Rc<Self>, GlesError> {
        let display = EglDisplay::x11()?;
        Self::check_surfaceless(&display)?;
        let context = display.x11_context(visual)?;
        Self::with_context(context).map(Rc::new)
    }

    fn surfaceless() -> Result<Self, GlesError> {
        Self::new(EglDisplay::surfaceless()?, false)
    }

    fn new(display: EglDisplay, window: bool) -> Result<Self, GlesError> {
        Self::check_surfaceless(&display)?;
        Self::with_context(display.context(window)?)
    }

    fn check_surfaceless(display: &EglDisplay) -> Result<(), GlesError> {
        if display.has_extension("EGL_KHR_surfaceless_context") {
            Ok(())
        } else {
            Err(GlesError::Context(
                "EGL_KHR_surfaceless_context is missing".to_owned(),
            ))
        }
    }

    fn with_context(context: EglContext) -> Result<Self, GlesError> {
        context.make_current(None)?;
        let gl = Gl::get().map_err(GlesError::Library)?;
        let renderer = Renderer::new(gl).map_err(GlesError::Shader)?;
        Ok(Self {
            renderer: RefCell::new(renderer),
            context,
        })
    }

    pub(crate) fn window(
        &self,
        surface: &Rc<Proxy>,
        width: u32,
        height: u32,
    ) -> Result<GlesWindow, GlesError> {
        let surface = EglSurface::wayland(&self.context, surface, width, height)?;
        self.window_of(surface, width, height)
    }

    pub(crate) fn x11_window(
        &self,
        window: u32,
        width: u32,
        height: u32,
    ) -> Result<GlesWindow, GlesError> {
        let surface = EglSurface::x11(&self.context, window)?;
        self.window_of(surface, width, height)
    }

    fn window_of(
        &self,
        surface: EglSurface,
        width: u32,
        height: u32,
    ) -> Result<GlesWindow, GlesError> {
        self.context.make_current(Some(&surface))?;
        self.context.set_swap_interval(0);
        Ok(GlesWindow {
            surface,
            size: (width, height),
            history: VecDeque::new(),
        })
    }

    pub(crate) fn paint_window(
        &self,
        window: &mut GlesWindow,
        list: &DisplayList,
        scale: f64,
        size: (u32, u32),
        region: Rect,
        commit: impl FnOnce(),
    ) -> Result<(), GlesError> {
        let origin = Point::new(0.0, 0.0);
        self.paint_window_at(window, list, (scale, origin), size, region, commit)
    }

    pub(crate) fn paint_window_at(
        &self,
        window: &mut GlesWindow,
        list: &DisplayList,
        (scale, origin): (f64, Point),
        (width, height): (u32, u32),
        region: Rect,
        commit: impl FnOnce(),
    ) -> Result<(), GlesError> {
        let region = region.translate(origin.x, origin.y);
        let result = self.try_paint_window(
            window,
            list,
            (scale, origin),
            (width, height),
            region,
            commit,
        );
        match &result {
            Err(GlesError::TextUnavailable) => {}
            Err(error) => mark_failed(error),
            Ok(()) => {}
        }
        result
    }

    fn try_paint_window(
        &self,
        window: &mut GlesWindow,
        list: &DisplayList,
        (scale, origin): (f64, Point),
        (width, height): (u32, u32),
        region: Rect,
        commit: impl FnOnce(),
    ) -> Result<(), GlesError> {
        if window.size != (width, height) {
            window.surface.resize(width, height);
            window.size = (width, height);
            window.history.clear();
        }
        self.context.make_current(Some(&window.surface))?;
        let full: Area = [
            0,
            0,
            i32::try_from(width).unwrap_or(i32::MAX),
            i32::try_from(height).unwrap_or(i32::MAX),
        ];
        let damage = device_area(region, scale, full);
        let area = match window.surface.buffer_age() {
            Some(age) if age >= 1 && (age as usize) <= window.history.len() + 1 => window
                .history
                .iter()
                .take(age as usize - 1)
                .fold(damage, |area, &past| union(area, past)),
            _ => full,
        };
        let target = Target {
            framebuffer: None,
            width,
            height,
        };
        let painted = self
            .renderer
            .borrow_mut()
            .paint_at(list, target, scale, origin, Some(area));
        if let Err(PaintIssue::Gl(_)) = painted {
            return Err(GlesError::PaintFailed);
        }
        commit();
        let [x0, y0, x1, y1] = damage;
        window
            .surface
            .swap(&[[x0, full[3] - y1, x1 - x0, y1 - y0]])
            .map_err(|failure| {
                if failure.context_lost() {
                    GlesError::Swap("the GPU context was lost".to_owned())
                } else {
                    GlesError::from(failure)
                }
            })?;
        window.history.push_front(damage);
        window.history.truncate(HISTORY);
        painted.map_err(GlesError::from)
    }
}

const HISTORY: usize = 4;

pub(crate) struct GlesWindow {
    surface: EglSurface,
    size: (u32, u32),
    history: VecDeque<Area>,
}

fn union(a: Area, b: Area) -> Area {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn device_area(region: Rect, scale: f64, full: Area) -> Area {
    let pixel = |value: f64| value.clamp(-1.0e7, 1.0e7) as i32;
    let area = [
        pixel((region.min_x() * scale).floor()),
        pixel((region.min_y() * scale).floor()),
        pixel((region.max_x() * scale).ceil()),
        pixel((region.max_y() * scale).ceil()),
    ];
    [
        area[0].max(full[0]),
        area[1].max(full[1]),
        area[2].min(full[2]),
        area[3].min(full[3]),
    ]
}

fn straight([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    if a == 0 {
        return [0; 4];
    }
    let un = |c: u8| ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8;
    [un(r), un(g), un(b), a]
}

thread_local! {
    static OFFSCREEN: RefCell<Option<Result<Device, GlesError>>> = const { RefCell::new(None) };
}

pub fn render_offscreen_gles(
    list: &DisplayList,
    size: Size,
    scale: f64,
) -> Result<Image, GlesError> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err(GlesError::InvalidScale);
    }
    let pixels = |points: f64| {
        let value = (points * scale).ceil();
        (value.is_finite() && value >= 1.0 && value <= f64::from(Image::MAX_SIDE))
            .then_some(value as u32)
    };
    let (Some(width), Some(height)) = (pixels(size.width), pixels(size.height)) else {
        return Err(GlesError::InvalidSize);
    };
    OFFSCREEN.with(|cell| {
        let mut slot = cell.borrow_mut();
        let device = slot.get_or_insert_with(Device::surfaceless);
        match device {
            Ok(device) => device.render(list, width, height, scale),
            Err(error) => Err(error.clone()),
        }
    })
}

impl Device {
    fn render(
        &self,
        list: &DisplayList,
        width: u32,
        height: u32,
        scale: f64,
    ) -> Result<Image, GlesError> {
        self.context.make_current(None)?;
        let mut renderer = self.renderer.borrow_mut();
        if width > renderer.max_texture() || height > renderer.max_texture() {
            return Err(GlesError::InvalidSize);
        }
        let gl = renderer.gl();
        let texture = gl
            .texture(TextureFormat::Rgba8, width, height, None, false)
            .ok_or(GlesError::PaintFailed)?;
        let Some(framebuffer) = gl.framebuffer(texture) else {
            gl.delete_texture(texture);
            return Err(GlesError::PaintFailed);
        };
        let target = Target {
            framebuffer: Some(framebuffer),
            width,
            height,
        };
        let painted = renderer.paint(list, target, scale, None);
        let mut pixels = Vec::new();
        gl.bind_framebuffer(Some(framebuffer));
        gl.read_pixels([0, 0, width, height], &mut pixels);
        gl.bind_framebuffer(None);
        gl.delete_framebuffer(framebuffer);
        gl.delete_texture(texture);
        painted?;
        let row = width as usize * 4;
        if pixels.len() != row * height as usize {
            return Err(GlesError::PaintFailed);
        }
        let rgba = pixels
            .chunks_exact(row)
            .rev()
            .flat_map(|line| line.as_chunks::<4>().0)
            .flat_map(|pixel| straight(*pixel))
            .collect();
        Image::from_rgba8(width, height, rgba).map_err(|_| GlesError::InvalidSize)
    }
}
