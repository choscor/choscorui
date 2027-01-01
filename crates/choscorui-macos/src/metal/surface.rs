use super::encode::{Targets, clear, encode};
use super::plan;
use super::{COLOR_FORMAT, Gpu, gpu};
use crate::address_map::AddressMap;
use crate::ffi::Obj;
use crate::ffi::Pool;
use crate::ffi::appkit::{
    BACKING_SCALE_FACTOR, BOUNDS, CONTENT_VIEW, ChoscoruiV2ContentView, IN_LIVE_RESIZE,
    IS_WINDOW_VISIBLE, NSView, NSWindow, OCCLUSION_STATE, OCCLUSION_STATE_VISIBLE,
    SET_NEEDS_DISPLAY, VIEW_WINDOW,
};
use crate::ffi::block::{GlobalBlock, ObjectHandler};
use crate::ffi::foundation::{MAIN_RUN_LOOP, NSRunLoopCommonModes};
use crate::ffi::geometry::NSSize;
use crate::ffi::graphics::srgb;
use crate::ffi::metal::{
    ADD_COMPLETED_HANDLER, ADD_PRESENTED_HANDLER, BLIT_ENCODER, COMMAND_BUFFER,
    COMMAND_BUFFER_STATUS, COMMAND_BUFFER_STATUS_ERROR, COMMIT, COPY_TEXTURE_TO_BUFFER,
    CommandBufferArgs, DrawableArgs, END_BLIT_ENCODING, GPU_END_TIME, MTLCommandBuffer,
    MTLDrawable, MTLOrigin, MTLSize, NEW_BUFFER_WITH_LENGTH, PRESENT, PRESENT_DRAWABLE,
    PRESENTED_TIME, RESOURCE_STORAGE_SHARED, WAIT_UNTIL_COMPLETED, WAIT_UNTIL_SCHEDULED,
    completed_block, presented_block, read_buffer,
};
use crate::ffi::quartz::{
    ADD_TO_RUN_LOOP, CACurrentMediaTime, CADisplayLink, CAFrameRateRange, CAMetalLayer,
    CONTENTS_ARE_FLIPPED, DRAWABLE_TEXTURE, INVALIDATE_LINK, NEXT_DRAWABLE, SET_CONTENTS_GRAVITY,
    SET_CONTENTS_SCALE, SET_DRAWABLE_SIZE, SET_FRAMEBUFFER_ONLY, SET_LAYER_COLORSPACE,
    SET_LAYER_DEVICE, SET_LAYER_OPAQUE, SET_LAYER_PIXEL_FORMAT, SET_LINK_PAUSED,
    SET_MASKS_TO_BOUNDS, SET_MAXIMUM_DRAWABLE_COUNT, SET_PREFERRED_FRAME_RATE_RANGE,
    SET_PRESENTS_WITH_TRANSACTION, SET_VIEW_LAYER, SET_WANTS_LAYER, kCAGravityBottomLeft,
    kCAGravityTopLeft, view_display_link,
};
use crate::ffi::retained::{Retained, alloc_init};
use crate::{PaintHandle, PaintTiming, Poster};
use choscorui_core::{Image, ImageError};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Painter {
    Metal,
    CoreGraphics,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct MetalUsage {
    pub surfaces: usize,
    pub textures: usize,
    pub presented_pixels: usize,
    pub orphaned_frames: usize,
}

pub(super) const IN_FLIGHT: usize = 2;

const DRAWABLES: usize = 3;

const STALLED: Duration = Duration::from_millis(200);

struct Shared {
    window: usize,
    in_flight: AtomicUsize,
    unpresented: AtomicUsize,
    failed: AtomicBool,
    poster: Poster,
}

struct Surface {
    view: Retained<NSView>,
    layer: Retained<CAMetalLayer>,
    link: Option<Retained<CADisplayLink>>,
    paint: PaintHandle,
    shared: Arc<Shared>,
    targets: Targets,
    pending: bool,
    resized: bool,
    occlusion_reported: bool,
    presented_once: bool,
    committed: Option<Instant>,
    transaction: bool,
    drawable: (usize, usize),
    frame: (usize, usize),
    scale: f64,
    presented: (usize, usize),
}

thread_local! {
    static SURFACES: RefCell<AddressMap<Surface>> = RefCell::new(AddressMap::default());
}

struct Presentation {
    paint: PaintHandle,
    shared: Arc<Shared>,
}

struct Submitted {
    paint: PaintHandle,
    shared: Arc<Shared>,
    started: Instant,
}

static PRESENTATIONS: LazyLock<Mutex<AddressMap<Presentation>>> =
    LazyLock::new(|| Mutex::new(AddressMap::default()));
static COMMANDS: LazyLock<Mutex<AddressMap<Submitted>>> =
    LazyLock::new(|| Mutex::new(AddressMap::default()));

static PRESENTED: LazyLock<GlobalBlock<DrawableArgs>> = LazyLock::new(presented_block::<Presented>);
static COMPLETED: LazyLock<GlobalBlock<CommandBufferArgs>> =
    LazyLock::new(completed_block::<Completed>);

fn host_instant(host: f64) -> Instant {
    let now = Instant::now();
    let age = (CACurrentMediaTime() - host).max(0.0);
    now.checked_sub(Duration::from_secs_f64(age)).unwrap_or(now)
}

struct Presented;

impl ObjectHandler<MTLDrawable> for Presented {
    const BOUNDARY: &'static str = "the Metal presented handler";

    fn call(drawable: Option<&Obj<MTLDrawable>>) {
        let Some(drawable) = drawable else {
            return;
        };
        let presentation = PRESENTATIONS.lock().unwrap().remove(&drawable.addr());
        let Some(presentation) = presentation else {
            return;
        };
        presentation
            .shared
            .unpresented
            .fetch_sub(1, Ordering::AcqRel);
        let presented = PRESENTED_TIME.send(drawable, ());
        if presented > 0.0 {
            let mut paint = presentation.paint.lock().unwrap();
            paint.displays += 1;
            paint.last_display = Some(host_instant(presented));
        }
    }
}

struct Completed;

impl ObjectHandler<MTLCommandBuffer> for Completed {
    const BOUNDARY: &'static str = "the Metal completed handler";

    fn call(buffer: Option<&Obj<MTLCommandBuffer>>) {
        let Some(buffer) = buffer else {
            return;
        };
        let submitted = COMMANDS.lock().unwrap().remove(&buffer.addr());
        let Some(Submitted {
            paint,
            shared,
            started,
        }) = submitted
        else {
            return;
        };
        shared.in_flight.fetch_sub(1, Ordering::AcqRel);
        let failed = COMMAND_BUFFER_STATUS.send(buffer, ()) == COMMAND_BUFFER_STATUS_ERROR;
        if failed {
            super::lose();
            if !shared.failed.swap(true, Ordering::AcqRel) {
                let window = shared.window;
                let _ = shared.poster.post(move || fall_back(window));
            }
            return;
        }
        let end = GPU_END_TIME.send(buffer, ());
        let finished = if end > 0.0 {
            host_instant(end)
        } else {
            Instant::now()
        };
        paint.lock().unwrap().record_paint(PaintTiming {
            finished,
            duration: finished.saturating_duration_since(started),
        });
    }
}

pub(crate) fn attach(window: &Obj<NSWindow>, paint: PaintHandle, poster: Poster) -> bool {
    let Some(gpu) = gpu() else {
        return false;
    };
    let Some(view) = CONTENT_VIEW.send(window, ()) else {
        return false;
    };
    let Ok(layer) = alloc_init::<CAMetalLayer>() else {
        return false;
    };
    SET_LAYER_DEVICE.send(&layer, (Some(&*gpu.device),));
    SET_LAYER_PIXEL_FORMAT.send(&layer, (COLOR_FORMAT,));
    if let Some(space) = srgb() {
        SET_LAYER_COLORSPACE.send(&layer, (space,));
    }
    SET_FRAMEBUFFER_ONLY.send(&layer, (true,));
    SET_MAXIMUM_DRAWABLE_COUNT.send(&layer, (DRAWABLES,));
    SET_LAYER_OPAQUE.send(&layer, (false,));
    SET_MASKS_TO_BOUNDS.send(&layer, (true,));
    SET_PRESENTS_WITH_TRANSACTION.send(&layer, (true,));
    SET_VIEW_LAYER.send(view, (Some(layer.upcast()),));
    SET_WANTS_LAYER.send(view, (true,));
    let link = view_display_link(view);
    if let Some(link) = &link {
        SET_PREFERRED_FRAME_RATE_RANGE.send(
            link,
            (CAFrameRateRange {
                minimum: 80.0,
                maximum: 120.0,
                preferred: 120.0,
            },),
        );
        SET_LINK_PAUSED.send(link, (true,));
        if let Ok(Some(run_loop)) = MAIN_RUN_LOOP.class_send(()) {
            ADD_TO_RUN_LOOP.send(link, (run_loop, NSRunLoopCommonModes));
        }
    }
    let shared = Arc::new(Shared {
        window: window.addr(),
        in_flight: AtomicUsize::new(0),
        unpresented: AtomicUsize::new(0),
        failed: AtomicBool::new(false),
        poster,
    });
    let surface = Surface {
        view: view.retain(),
        layer,
        link,
        paint,
        shared,
        targets: Targets::default(),
        pending: true,
        resized: true,
        occlusion_reported: false,
        presented_once: false,
        committed: None,
        transaction: true,
        drawable: (0, 0),
        frame: (0, 0),
        scale: 0.0,
        presented: (0, 0),
    };
    SURFACES.with(|surfaces| surfaces.borrow_mut().insert(window.addr(), surface));
    true
}

pub(crate) fn painter(window: usize) -> Painter {
    if SURFACES.with(|surfaces| surfaces.borrow().contains_key(&window)) {
        Painter::Metal
    } else {
        Painter::CoreGraphics
    }
}

pub(crate) fn retire(window: usize) {
    SURFACES.with(|surfaces| {
        let mut surfaces = surfaces.borrow_mut();
        let Some(surface) = surfaces.get_mut(&window) else {
            return;
        };
        let _pool = Pool::new();
        if let Some(gpu) = gpu() {
            present_blank(gpu, surface);
        }
        forget_presentations(&surface.shared);
        surface.targets = Targets::default();
        surface.pending = false;
    });
}

pub(crate) fn detach(window: usize) {
    remove(window);
}

fn remove(window: usize) -> Option<Surface> {
    let surface = SURFACES.with(|surfaces| surfaces.borrow_mut().remove(&window))?;
    if let Some(link) = &surface.link {
        INVALIDATE_LINK.send(link, ());
    }
    forget_presentations(&surface.shared);
    Some(surface)
}

pub(crate) fn usage(window: Option<usize>) -> MetalUsage {
    SURFACES.with(|surfaces| {
        let surfaces = surfaces.borrow();
        let orphaned = |shared: &Shared| {
            window.is_none_or(|window| window == shared.window)
                && !surfaces.contains_key(&shared.window)
        };
        let selected = || {
            surfaces
                .iter()
                .filter(|(key, _)| window.is_none_or(|window| window == **key))
                .map(|(_, surface)| surface)
        };
        let presentations = PRESENTATIONS
            .lock()
            .unwrap()
            .values()
            .filter(|presentation| orphaned(&presentation.shared))
            .count();
        let commands = COMMANDS
            .lock()
            .unwrap()
            .values()
            .filter(|submitted| orphaned(&submitted.shared))
            .count();
        MetalUsage {
            surfaces: selected().count(),
            textures: selected().map(|surface| surface.targets.count()).sum(),
            presented_pixels: selected()
                .map(|surface| surface.presented.0 * surface.presented.1)
                .sum(),
            orphaned_frames: presentations + commands,
        }
    })
}

fn present_blank(gpu: &Gpu, surface: &mut Surface) {
    if surface.presented == (0, 0)
        || surface.shared.unpresented.load(Ordering::Acquire) >= DRAWABLES
    {
        return;
    }
    SET_PRESENTS_WITH_TRANSACTION.send(&surface.layer, (false,));
    surface.transaction = false;
    SET_DRAWABLE_SIZE.send(
        &surface.layer,
        (NSSize {
            width: 1.0,
            height: 1.0,
        },),
    );
    surface.drawable = (1, 1);
    surface.frame = (1, 1);
    let Some(drawable) = NEXT_DRAWABLE.send(&surface.layer, ()) else {
        return;
    };
    let Some(texture) = DRAWABLE_TEXTURE.send(&drawable, ()) else {
        return;
    };
    let Some(command_buffer) = COMMAND_BUFFER.send(&gpu.queue, ()) else {
        return;
    };
    if clear(&command_buffer, texture, (1, 1)).is_none() {
        return;
    }
    PRESENT_DRAWABLE.send(&command_buffer, (drawable.as_drawable(),));
    COMMIT.send(&command_buffer, ());
    WAIT_UNTIL_SCHEDULED.send(&command_buffer, ());
    surface.presented = (1, 1);
    surface.presented_once = false;
}

fn fall_back(window: usize) {
    let _pool = Pool::new();
    let Some(surface) = remove(window) else {
        return;
    };
    SET_VIEW_LAYER.send(&surface.view, (None,));
    SET_NEEDS_DISPLAY.send(&surface.view, (true,));
}

pub(crate) fn request_frame(window: usize) -> bool {
    let attached = SURFACES.with(|surfaces| {
        let mut surfaces = surfaces.borrow_mut();
        let Some(surface) = surfaces.get_mut(&window) else {
            return false;
        };
        surface.pending = true;
        true
    });
    if attached {
        drive(window);
    }
    attached
}

pub(crate) fn window_changed(window: usize) {
    let link = SURFACES.with(|surfaces| {
        let mut surfaces = surfaces.borrow_mut();
        let surface = surfaces.get_mut(&window)?;
        surface.pending = true;
        surface.resized = true;
        let blank = !surface.presented_once && surface.presented != (0, 0);
        Some(surface.link.clone().filter(|_| !blank))
    });
    match link {
        Some(Some(link)) => SET_LINK_PAUSED.send(&link, (false,)),
        Some(None) => drive(window),
        None => {}
    }
}

pub(crate) fn redraws_all(window: usize) -> bool {
    SURFACES.with(|surfaces| {
        surfaces
            .borrow()
            .get(&window)
            .is_some_and(|surface| surface.pending && surface.resized)
    })
}

pub(crate) fn occlusion_changed(window: usize) {
    SURFACES.with(|surfaces| {
        if let Some(surface) = surfaces.borrow_mut().get_mut(&window) {
            surface.occlusion_reported = true;
        }
    });
    drive(window);
}

pub(crate) fn display_link_fired(
    view: &Obj<ChoscoruiV2ContentView>,
    _: Option<&Obj<CADisplayLink>>,
) {
    if let Some(window) = VIEW_WINDOW.send(view, ()) {
        drive(window.addr());
    }
}

fn drive(window: usize) {
    let Some(gpu) = gpu() else {
        fall_back(window);
        return;
    };
    let failed = SURFACES.with(|surfaces| {
        let mut surfaces = surfaces.borrow_mut();
        let Some(surface) = surfaces.get_mut(&window) else {
            return false;
        };
        let _pool = Pool::new();
        let visible = VIEW_WINDOW.send(&surface.view, ()).is_some_and(|window| {
            if surface.occlusion_reported && surface.presented_once {
                OCCLUSION_STATE.send(window, ()) & OCCLUSION_STATE_VISIBLE != 0
            } else {
                IS_WINDOW_VISIBLE.send(window, ())
            }
        });
        let mut wait = false;
        let stalled = visible
            && surface.shared.in_flight.load(Ordering::Acquire) == 0
            && surface.shared.unpresented.load(Ordering::Acquire) > 0
            && surface
                .committed
                .is_some_and(|committed| committed.elapsed() >= STALLED);
        if stalled {
            forget_presentations(&surface.shared);
            surface.pending = true;
        }
        if surface.pending && visible {
            if surface.shared.in_flight.load(Ordering::Acquire) >= IN_FLIGHT {
                wait = true;
            } else {
                match render(gpu, surface) {
                    Frame::Presented => {
                        surface.pending = false;
                        surface.resized = false;
                    }
                    Frame::NoDrawable => wait = true,
                    Frame::Failed => return true,
                }
            }
        }
        if let Some(link) = &surface.link {
            let showing = surface.shared.unpresented.load(Ordering::Acquire) > 0;
            SET_LINK_PAUSED.send(link, (!wait && !showing,));
        }
        false
    });
    if failed {
        fall_back(window);
    }
}

fn forget_presentations(shared: &Arc<Shared>) {
    let mut presentations = PRESENTATIONS.lock().unwrap();
    let before = presentations.len();
    presentations.retain(|_, presentation| !Arc::ptr_eq(&presentation.shared, shared));
    let forgotten = before - presentations.len();
    shared.unpresented.fetch_sub(forgotten, Ordering::AcqRel);
}

enum Frame {
    Presented,
    NoDrawable,
    Failed,
}

fn backing_size(view: &Obj<NSView>) -> Option<((usize, usize), f64)> {
    let window = VIEW_WINDOW.send(view, ())?;
    view_size(view, BACKING_SCALE_FACTOR.send(window, ()))
}

fn view_size(view: &Obj<NSView>, scale: f64) -> Option<((usize, usize), f64)> {
    let bounds = BOUNDS.send(view, ());
    let width = (bounds.size.width * scale).round();
    let height = (bounds.size.height * scale).round();
    (width >= 1.0 && height >= 1.0 && scale > 0.0)
        .then_some(((width as usize, height as usize), scale))
}

pub(super) fn drawable_size(
    current: (usize, usize),
    last: (usize, usize),
    frame: (usize, usize),
) -> (usize, usize) {
    if frame == last {
        frame
    } else {
        (current.0.max(frame.0), current.1.max(frame.1))
    }
}

fn render(gpu: &Gpu, surface: &mut Surface) -> Frame {
    let Some((size, scale)) = backing_size(&surface.view) else {
        return Frame::Presented;
    };
    let drawable = if scale == surface.scale {
        drawable_size(surface.drawable, surface.frame, size)
    } else {
        size
    };
    if drawable != surface.drawable || scale != surface.scale {
        SET_CONTENTS_SCALE.send(&surface.layer, (scale,));
        SET_DRAWABLE_SIZE.send(
            &surface.layer,
            (NSSize {
                width: drawable.0 as f64,
                height: drawable.1 as f64,
            },),
        );
        let gravity = if CONTENTS_ARE_FLIPPED.send(&surface.layer, ()) {
            kCAGravityBottomLeft
        } else {
            kCAGravityTopLeft
        };
        SET_CONTENTS_GRAVITY.send(&surface.layer, (gravity,));
        surface.drawable = drawable;
        surface.scale = scale;
    }
    surface.frame = size;
    let transaction = !surface.presented_once || IN_LIVE_RESIZE.send(&surface.view, ());
    if transaction != surface.transaction {
        SET_PRESENTS_WITH_TRANSACTION.send(&surface.layer, (transaction,));
        surface.transaction = transaction;
    }
    if surface.shared.unpresented.load(Ordering::Acquire) >= DRAWABLES {
        return Frame::NoDrawable;
    }
    let started = Instant::now();
    let list = Arc::clone(&surface.paint.lock().unwrap().list);
    let Some(drawable) = NEXT_DRAWABLE.send(&surface.layer, ()) else {
        return Frame::NoDrawable;
    };
    let Some(texture) = DRAWABLE_TEXTURE.send(&drawable, ()) else {
        return Frame::NoDrawable;
    };
    let plan = plan::build(gpu, &list, size.0, size.1, scale);
    let Some(command_buffer) = COMMAND_BUFFER.send(&gpu.queue, ()) else {
        return Frame::Failed;
    };
    let encoded = encode(gpu, &mut surface.targets, &plan, &command_buffer, texture);
    plan::recycle(plan);
    if encoded.is_none() {
        return Frame::Failed;
    }
    let drawable = drawable.as_drawable();
    PRESENTATIONS.lock().unwrap().insert(
        drawable.addr(),
        Presentation {
            paint: Arc::clone(&surface.paint),
            shared: Arc::clone(&surface.shared),
        },
    );
    ADD_PRESENTED_HANDLER.send(drawable, (PRESENTED.as_block(),));
    COMMANDS.lock().unwrap().insert(
        command_buffer.addr(),
        Submitted {
            paint: Arc::clone(&surface.paint),
            shared: Arc::clone(&surface.shared),
            started,
        },
    );
    ADD_COMPLETED_HANDLER.send(&command_buffer, (COMPLETED.as_block(),));
    surface.shared.in_flight.fetch_add(1, Ordering::AcqRel);
    surface.shared.unpresented.fetch_add(1, Ordering::AcqRel);
    if transaction {
        COMMIT.send(&command_buffer, ());
        WAIT_UNTIL_SCHEDULED.send(&command_buffer, ());
        PRESENT.send(drawable, ());
    } else {
        PRESENT_DRAWABLE.send(&command_buffer, (drawable,));
        COMMIT.send(&command_buffer, ());
    }
    surface.presented_once = true;
    surface.presented = size;
    surface.committed = Some(Instant::now());
    Frame::Presented
}

pub(crate) fn capture(window: usize, scale: Option<f64>) -> Option<Result<Image, ImageError>> {
    let gpu = gpu()?;
    SURFACES.with(|surfaces| {
        let mut surfaces = surfaces.borrow_mut();
        let surface = surfaces.get_mut(&window)?;
        Some(read_back(gpu, surface, scale).ok_or(ImageError::DecodeFailed))
    })
}

fn read_back(gpu: &Gpu, surface: &mut Surface, scale: Option<f64>) -> Option<Image> {
    let _pool = Pool::new().ok()?;
    let ((width, height), scale) = match scale {
        Some(scale) => view_size(&surface.view, scale)?,
        None => backing_size(&surface.view)?,
    };
    let list = Arc::clone(&surface.paint.lock().unwrap().list);
    let plan = plan::build(gpu, &list, width, height, scale);
    let texture = gpu.target_texture(COLOR_FORMAT, width, height)?;
    let command_buffer = COMMAND_BUFFER.send(&gpu.queue, ())?;
    let encoded = encode(gpu, &mut surface.targets, &plan, &command_buffer, &texture);
    plan::recycle(plan);
    encoded?;
    let row = width * 4;
    let length = row * height;
    let buffer = NEW_BUFFER_WITH_LENGTH.send(&gpu.device, (length, RESOURCE_STORAGE_SHARED))?;
    let blit = BLIT_ENCODER.send(&command_buffer, ())?;
    COPY_TEXTURE_TO_BUFFER.send(
        &blit,
        (
            &texture,
            0,
            0,
            MTLOrigin::new(0, 0),
            MTLSize::new(width, height),
            &buffer,
            0,
            row,
            length,
        ),
    );
    END_BLIT_ENCODING.send(&blit, ());
    COMMIT.send(&command_buffer, ());
    WAIT_UNTIL_COMPLETED.send(&command_buffer, ());
    if COMMAND_BUFFER_STATUS.send(&command_buffer, ()) == COMMAND_BUFFER_STATUS_ERROR {
        return None;
    }
    let bgra = read_buffer(&buffer, length)?;
    let pixels = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| {
            let alpha = pixel[3];
            let straight = |channel: u8| {
                if alpha == 0 {
                    0
                } else {
                    let value =
                        (u16::from(channel) * 255 + u16::from(alpha) / 2) / u16::from(alpha);
                    value.min(255) as u8
                }
            };
            [
                straight(pixel[2]),
                straight(pixel[1]),
                straight(pixel[0]),
                alpha,
            ]
        })
        .collect();
    Image::from_rgba8(width as u32, height as u32, pixels).ok()
}
