pub(crate) mod effects;
mod shapes;

use crate::ffi::com::HResult;
use crate::ffi::direct_write::DWRITE_GLYPH_OFFSET;
use crate::ffi::direct2d::{
    Bitmap, BitmapUse, Brush, Canvas, D2D_RECT_F, D2D_RECT_U, D2D1_COLOR_F, Geometry, Page,
};
use crate::ffi::graphics::GraphicsDevice;
use crate::ffi::system::UntilExit;
use crate::text::{WindowsTextShaper, fonts};
use choscorui_core::{
    Color, DisplayCommand, DisplayList, FillRule, GlyphRun, Image, Paint, Path, Point, Rect, Size,
    StrokeStyle, TextRun, TextShaper, TextStyle, Transform,
};
use shapes::{Shapes, point, rect_f};
use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum PaintError {
    InvalidScale,
    InvalidBuffer,
    Device(HResult),
    TextUnavailable,
}

impl fmt::Display for PaintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidScale => f.write_str("the scale must be positive and finite"),
            Self::InvalidBuffer => f.write_str("the image is empty or too large"),
            Self::Device(code) => write!(f, "Direct2D could not paint ({code})"),
            Self::TextUnavailable => {
                f.write_str("text could not be drawn with the installed fonts")
            }
        }
    }
}

impl std::error::Error for PaintError {}

impl From<HResult> for PaintError {
    fn from(code: HResult) -> Self {
        Self::Device(code)
    }
}

pub(crate) struct Renderer {
    pub(crate) graphics: GraphicsDevice,
    pub(crate) canvas: Canvas,
    cache: effects::Cache,
}

thread_local! {
    static RENDERER: RefCell<Option<UntilExit<Rc<Renderer>>>> = const { RefCell::new(None) };
}

impl Renderer {
    pub(crate) fn current() -> Result<Rc<Self>, HResult> {
        RENDERER.with(|slot| {
            let mut slot = slot.borrow_mut();
            if let Some(renderer) = slot.as_ref().and_then(UntilExit::get)
                && !renderer.graphics.is_lost()
            {
                return Ok(Rc::clone(renderer));
            }
            let graphics = GraphicsDevice::new()?;
            let canvas = Canvas::new(&graphics)?;
            let renderer = Rc::new(Self {
                graphics,
                canvas,
                cache: effects::Cache::default(),
            });
            *slot = Some(UntilExit::new(Rc::clone(&renderer)));
            Ok(renderer)
        })
    }

    pub(crate) fn paint(
        &self,
        target: &Bitmap,
        size: (u32, u32),
        list: &DisplayList,
        scale: f64,
        damage: Option<D2D_RECT_U>,
    ) -> Result<(), PaintError> {
        self.canvas.begin(target);
        let mut painter = self.painter(Some(size), scale);
        if let Some(damage) = damage {
            painter.push(State::Damage(damage));
        }
        self.canvas.clear(D2D1_COLOR_F::default());
        let drawn = painter.draw(list);
        self.canvas.end()?;
        drawn
    }

    pub(crate) fn page(&self, list: &DisplayList, scale: f64) -> Result<Page, PaintError> {
        let page = self.canvas.begin_page()?;
        let drawn = self.painter(None, scale).draw(list);
        self.canvas.end_page(&page)?;
        drawn.map(|()| page)
    }

    fn painter(&self, pixels: Option<(u32, u32)>, scale: f64) -> Painter<'_> {
        let painter = Painter {
            renderer: self,
            shapes: Shapes {
                canvas: &self.canvas,
            },
            pixels,
            transform: Transform::scale(scale, scale),
            stack: Vec::new(),
            failed: None,
        };
        painter.set_transform();
        painter
    }
}

pub fn render_offscreen(list: &DisplayList, size: Size, scale: f64) -> Result<Image, PaintError> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err(PaintError::InvalidScale);
    }
    let pixels = |points: f64| {
        let value = (points * scale).ceil();
        (value.is_finite() && value >= 1.0 && value <= f64::from(Image::MAX_SIDE))
            .then_some(value as u32)
            .ok_or(PaintError::InvalidBuffer)
    };
    let size = (pixels(size.width)?, pixels(size.height)?);
    let renderer = Renderer::current()?;
    let target = renderer.canvas.bitmap(size, None, BitmapUse::Target)?;
    renderer.paint(&target, size, list, scale, None)?;
    let copy = renderer.canvas.bitmap(size, None, BitmapUse::Read)?;
    let mut pixels = copy.read(&target, size)?;
    for pixel in pixels.as_chunks_mut::<4>().0 {
        *pixel = straight_rgba(*pixel);
    }
    Image::from_rgba8(size.0, size.1, pixels).map_err(|_| PaintError::InvalidBuffer)
}

fn straight_rgba([b, g, r, a]: [u8; 4]) -> [u8; 4] {
    if a == 0 {
        return [0; 4];
    }
    let un = |c: u8| ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8;
    [un(r), un(g), un(b), a]
}

pub(crate) fn text_runs(
    baseline: Point,
    text: &str,
    run: &TextRun<'_>,
) -> Option<Vec<(Point, std::sync::Arc<GlyphRun>)>> {
    let style = TextStyle::new(run.family, run.size)
        .with_weight(run.weight)
        .with_slant(run.slant)
        .with_tracking(run.tracking);
    let layout = WindowsTextShaper.shape(text, &style, None).ok()?;
    let top = baseline.y - layout.first_baseline();
    let runs = layout.lines().iter().flat_map(|line| {
        let origin = Point::new(baseline.x + line.offset_x, top + line.baseline);
        line.runs.iter().map(move |run| (origin, run.clone()))
    });
    Some(runs.collect())
}

enum State {
    Damage(D2D_RECT_U),
    Clip(Rect, Transform),
    Layer(Option<Geometry>, f32, Transform),
    Transform(Transform),
}

struct Painter<'a> {
    renderer: &'a Renderer,
    shapes: Shapes<'a>,
    pixels: Option<(u32, u32)>,
    transform: Transform,
    stack: Vec<State>,
    failed: Option<PaintError>,
}

fn matrix(t: Transform) -> [f32; 6] {
    [t.a, t.b, t.c, t.d, t.tx, t.ty].map(|value| value as f32)
}

pub(crate) fn color_f(color: Color) -> D2D1_COLOR_F {
    let [r, g, b, a] =
        [color.red, color.green, color.blue, color.alpha].map(|c| f32::from(c) / 255.0);
    D2D1_COLOR_F { r, g, b, a }
}

impl Painter<'_> {
    fn draw(mut self, list: &DisplayList) -> Result<(), PaintError> {
        for command in list.commands() {
            self.execute(command);
        }
        while self.pop() {}
        self.failed.map_or(Ok(()), Err)
    }

    fn canvas(&self) -> &Canvas {
        self.shapes.canvas
    }

    fn set_transform(&self) {
        self.canvas().set_transform(matrix(self.transform));
    }

    fn check<T>(&mut self, result: Result<T, HResult>) -> Option<T> {
        result
            .map_err(|code| {
                self.failed.get_or_insert(PaintError::Device(code));
            })
            .ok()
    }

    fn solid(&mut self, color: Color) -> Option<Brush> {
        let brush = self.canvas().solid_brush(color_f(color));
        self.check(brush)
    }

    fn brush(&mut self, paint: &Paint) -> Option<Brush> {
        let brush = self.shapes.brush(paint);
        self.check(brush)
    }

    fn fill_path(&mut self, path: &Path, paint: &Paint, rule: FillRule) {
        let geometry = self.shapes.geometry(path, rule, self.scale());
        if let (Some(geometry), Some(brush)) = (self.check(geometry), self.brush(paint)) {
            self.canvas().fill(&geometry, &brush);
        }
    }

    fn stroke_path(&mut self, path: &Path, paint: &Paint, style: &StrokeStyle) {
        let geometry = self.shapes.outline(path, self.scale());
        let stroke = self.shapes.stroke(style);
        if let (Some(geometry), Some(stroke), Some(brush)) =
            (self.check(geometry), self.check(stroke), self.brush(paint))
        {
            self.canvas()
                .stroke(&geometry, &brush, style.width as f32, &stroke);
        }
    }

    fn execute(&mut self, command: &DisplayCommand) {
        match command {
            DisplayCommand::FillRect { rect, color } => {
                if let Some(brush) = self.solid(*color) {
                    self.canvas().fill_rect(rect_f(*rect), &brush);
                }
            }
            DisplayCommand::StrokeRect { rect, color, width } => {
                if let Some(brush) = self.solid(*color) {
                    self.canvas()
                        .stroke_rect(rect_f(*rect), &brush, *width as f32);
                }
            }
            DisplayCommand::FillRoundedRect {
                rect,
                radius,
                color,
            } => {
                let path = Path::rounded_rect(*rect, *radius);
                self.fill_path(&path, &Paint::Solid(*color), FillRule::NonZero);
            }
            DisplayCommand::StrokeRoundedRect {
                rect,
                radius,
                color,
                width,
            } => {
                let path = Path::rounded_rect(*rect, *radius);
                self.stroke_path(&path, &Paint::Solid(*color), &StrokeStyle::new(*width));
            }
            DisplayCommand::FillPath { path, paint, rule } => self.fill_path(path, paint, *rule),
            DisplayCommand::StrokePath { path, paint, style } => {
                self.stroke_path(path, paint, style);
            }
            DisplayCommand::DrawImage {
                image,
                rect,
                sampling,
            } => {
                let drawn = self.renderer.draw_image(image, *rect, *sampling);
                self.check(drawn);
            }
            DisplayCommand::DrawShadow {
                rect,
                radius,
                shadow,
            } => {
                let drawn = self
                    .renderer
                    .draw_shadow(*rect, [*radius; 4], *shadow, self.scale());
                self.check(drawn);
            }
            DisplayCommand::DrawShadowCorners {
                rect,
                radii,
                shadow,
            } => {
                let drawn = self
                    .renderer
                    .draw_shadow(*rect, *radii, *shadow, self.scale());
                self.check(drawn);
            }
            DisplayCommand::BackdropBlur { rect, radius, blur } => {
                self.backdrop_blur(*rect, [*radius; 4], *blur);
            }
            DisplayCommand::BackdropBlurCorners { rect, radii, blur } => {
                self.backdrop_blur(*rect, *radii, *blur);
            }
            DisplayCommand::DrawText {
                baseline,
                text,
                font_family,
                font_size,
                font_weight,
                font_slant,
                tracking,
                color,
            } => {
                let run = TextRun {
                    family: font_family,
                    size: *font_size,
                    weight: *font_weight,
                    slant: *font_slant,
                    tracking: *tracking,
                };
                match text_runs(*baseline, text, &run) {
                    Some(runs) => {
                        for (origin, run) in &runs {
                            self.draw_run(*origin, run, *color);
                        }
                    }
                    None => self.failed = Some(PaintError::TextUnavailable),
                }
            }
            DisplayCommand::DrawGlyphs { origin, run, color } => {
                self.draw_run(*origin, run, *color);
            }
            DisplayCommand::PushClip(rect) => {
                let upright = self.transform.b == 0.0 && self.transform.c == 0.0;
                if upright {
                    self.push(State::Clip(*rect, self.transform));
                } else {
                    self.push_mask(&Path::rect(*rect));
                }
            }
            DisplayCommand::PushClipPath(path) => self.push_mask(path),
            DisplayCommand::PushOpacity(opacity) => {
                self.push(State::Layer(None, *opacity as f32, self.transform));
            }
            DisplayCommand::PushTransform(transform) => {
                self.stack.push(State::Transform(self.transform));
                self.transform = transform.then(self.transform);
                self.set_transform();
            }
            DisplayCommand::PopClip | DisplayCommand::PopOpacity | DisplayCommand::PopTransform => {
                self.pop();
            }
        }
    }

    fn scale(&self) -> f64 {
        let t = self.transform;
        (t.a * t.d - t.b * t.c).abs().sqrt()
    }

    fn push_mask(&mut self, path: &Path) {
        let geometry = self.shapes.geometry(path, FillRule::NonZero, self.scale());
        let geometry = self.check(geometry);
        self.push(State::Layer(geometry, 1.0, self.transform));
    }

    fn push(&mut self, state: State) {
        self.enter(&state);
        self.stack.push(state);
    }

    fn enter(&self, state: &State) {
        let canvas = self.canvas();
        match state {
            State::Damage(rect) => {
                canvas.set_transform(matrix(Transform::IDENTITY));
                let [left, top, right, bottom] =
                    [rect.left, rect.top, rect.right, rect.bottom].map(|side| side as f32);
                canvas.push_clip(
                    D2D_RECT_F {
                        left,
                        top,
                        right,
                        bottom,
                    },
                    false,
                );
            }
            State::Clip(rect, transform) => {
                canvas.set_transform(matrix(*transform));
                canvas.push_clip(rect_f(*rect), true);
            }
            State::Layer(mask, opacity, transform) => {
                canvas.set_transform(matrix(*transform));
                canvas.push_layer(mask.as_ref(), *opacity);
            }
            State::Transform(_) => {}
        }
        self.set_transform();
    }

    fn leave(&self, state: &State) {
        match state {
            State::Damage(_) | State::Clip(..) => self.canvas().pop_clip(),
            State::Layer(..) => self.canvas().pop_layer(),
            State::Transform(_) => {}
        }
    }

    fn pop(&mut self) -> bool {
        let Some(state) = self.stack.pop() else {
            return false;
        };
        self.leave(&state);
        if let State::Transform(before) = state {
            self.transform = before;
            self.set_transform();
        }
        true
    }

    fn backdrop_blur(&mut self, rect: Rect, radii: [f64; 4], blur: f64) {
        let Some(pixels) = self.pixels else {
            return;
        };
        for state in self.stack.iter().rev() {
            self.leave(state);
        }
        let deviation = blur * self.scale();
        let bounds = self.transform.apply_rect(rect);
        let copied = self.renderer.copy_region(bounds, deviation, pixels);
        for state in &self.stack {
            self.enter(state);
        }
        let Some(Some((bitmap, at))) = self.check(copied) else {
            return;
        };
        self.push_mask(&Path::rounded_rect_corners(rect, radii));
        self.canvas().set_transform(matrix(Transform::IDENTITY));
        let drawn = self.canvas().draw_blurred(&bitmap, at, deviation as f32);
        self.check(drawn);
        self.pop();
        self.set_transform();
    }

    fn draw_run(&mut self, origin: Point, run: &GlyphRun, color: Color) {
        if run.glyphs.is_empty() {
            return;
        }
        let (Some(face), Some(writer)) = (fonts::face_named(&run.font), fonts::writer()) else {
            self.failed = Some(PaintError::TextUnavailable);
            return;
        };
        let Some(brush) = self.solid(color) else {
            return;
        };
        let offsets: Vec<DWRITE_GLYPH_OFFSET> = run
            .positions
            .iter()
            .map(|position| DWRITE_GLYPH_OFFSET {
                advanceOffset: position.x as f32,
                ascenderOffset: -position.y as f32,
            })
            .collect();
        self.canvas().draw_glyphs(
            &writer,
            (&face.face, run.size as f32, face.has_color),
            (&run.glyphs, &offsets),
            point(origin),
            &brush,
        );
    }
}
