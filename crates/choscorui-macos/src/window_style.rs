use crate::ffi::Obj;
use crate::ffi::appkit::{
    CONTENT_VIEW, INIT_WITH_FRAME, NSWindow, STYLE_MASK, VIEW_FRAME, WINDOW_FRAME,
    WINDOW_STYLE_CLOSABLE, WINDOW_STYLE_FULL_SCREEN, WINDOW_STYLE_MINIATURIZABLE,
    WINDOW_STYLE_RESIZABLE, WINDOW_STYLE_TITLED,
};
use crate::ffi::foundation::ns_string;
use crate::ffi::geometry::{NSPoint, NSRect, NSSize};
use crate::ffi::retained::{Retained, alloc};
use crate::ffi::window::{
    ADD_SUBVIEW_POSITIONED, CLEAR_COLOR, CLOSE_BUTTON, CONTENT_LAYOUT_RECT, FLOATING_LEVEL,
    FULL_SCREEN_AUXILIARY, JOIN_ALL_SPACES, MATERIAL_HEADER, MATERIAL_HUD, MATERIAL_MENU,
    MATERIAL_POPOVER, MATERIAL_SIDEBAR, MATERIAL_UNDER_WINDOW, MINIATURIZE_BUTTON, NORMAL_LEVEL,
    NSVisualEffectView, ORDER_BELOW, POP_UP_MENU_LEVEL, REMOVE_FROM_SUPERVIEW, SET_ALPHA_VALUE,
    SET_AUTORESIZING_MASK, SET_BACKGROUND_COLOR, SET_COLLECTION_BEHAVIOR, SET_CONTENT_ASPECT_RATIO,
    SET_CONTENT_MAX_SIZE, SET_CONTENT_MIN_SIZE, SET_CONTENT_RESIZE_INCREMENTS, SET_FRAME_ORIGIN,
    SET_HAS_SHADOW, SET_HIDDEN, SET_IGNORES_MOUSE_EVENTS, SET_LEVEL, SET_MATERIAL, SET_MOVABLE,
    SET_OPAQUE, SET_SHARING_TYPE, SET_STYLE_MASK, SET_TABBING_IDENTIFIER, SET_TABBING_MODE,
    SET_TITLE_VISIBILITY, SET_TITLEBAR_TRANSPARENT, SET_VIEW_FRAME, SHARING_NONE,
    SHARING_READ_ONLY, STANDARD_WINDOW_BUTTON, STYLE_FULL_SIZE_CONTENT, SUPERVIEW,
    TABBING_AUTOMATIC, TABBING_PREFERRED, TITLE_HIDDEN, TITLE_VISIBLE, VIEW_FILLS_PARENT,
    WINDOW_BACKGROUND_COLOR, ZOOM_BUTTON, window_level,
};
use crate::{Error, Pool, Window};
use choscorui_core::{Point, TitleBar, WindowBackdrop, WindowLevel, WindowMaterial, WindowStyle};
use std::cell::RefCell;
use std::collections::HashMap;

const BUTTONS: [usize; 3] = [CLOSE_BUTTON, MINIATURIZE_BUTTON, ZOOM_BUTTON];
const UNLIMITED: f64 = 1e6;
const BUTTON_MARGIN: f64 = 12.0;

pub(crate) type Backdrop = Retained<NSVisualEffectView>;

thread_local! {
    static BUTTONS_AT: RefCell<HashMap<usize, Point>> = RefCell::new(HashMap::new());
}

pub(crate) fn mask(style: &WindowStyle) -> usize {
    [
        (true, WINDOW_STYLE_TITLED),
        (style.closable, WINDOW_STYLE_CLOSABLE),
        (style.minimizable, WINDOW_STYLE_MINIATURIZABLE),
        (style.resizable, WINDOW_STYLE_RESIZABLE),
        (
            style.title_bar != TitleBar::Standard,
            STYLE_FULL_SIZE_CONTENT,
        ),
    ]
    .into_iter()
    .filter(|(wanted, _)| *wanted)
    .fold(0, |mask, (_, flag)| mask | flag)
}

fn level(level: WindowLevel) -> isize {
    match level {
        WindowLevel::Behind => window_level(NORMAL_LEVEL) - 1,
        WindowLevel::Normal => window_level(NORMAL_LEVEL),
        WindowLevel::Floating => window_level(FLOATING_LEVEL),
        WindowLevel::Topmost => window_level(POP_UP_MENU_LEVEL),
    }
}

fn material(material: WindowMaterial) -> isize {
    match material {
        WindowMaterial::Window => MATERIAL_UNDER_WINDOW,
        WindowMaterial::Sidebar => MATERIAL_SIDEBAR,
        WindowMaterial::Header => MATERIAL_HEADER,
        WindowMaterial::Menu => MATERIAL_MENU,
        WindowMaterial::Popover => MATERIAL_POPOVER,
        WindowMaterial::Hud => MATERIAL_HUD,
    }
}

pub(crate) fn join_tabs(window: &Obj<NSWindow>, group: Option<&str>) -> Result<(), Error> {
    let Some(group) = group else {
        SET_TABBING_MODE.send(window, (TABBING_AUTOMATIC,));
        return Ok(());
    };
    SET_TABBING_IDENTIFIER.send(window, (&*ns_string(group)?,));
    SET_TABBING_MODE.send(window, (TABBING_PREFERRED,));
    Ok(())
}

pub(crate) fn apply(
    window: &Obj<NSWindow>,
    style: &WindowStyle,
    backdrop: &RefCell<Option<Backdrop>>,
) -> Result<(), Error> {
    if !style.is_valid() {
        return Err(Error::InvalidSize);
    }
    let _pool = Pool::new()?;
    let current = STYLE_MASK.send(window, ());
    let wanted = mask(style) | current & WINDOW_STYLE_FULL_SCREEN;
    if current != wanted {
        SET_STYLE_MASK.send(window, (wanted,));
    }
    let custom = style.title_bar != TitleBar::Standard;
    SET_TITLEBAR_TRANSPARENT.send(window, (custom,));
    SET_TITLE_VISIBILITY.send(window, (if custom { TITLE_HIDDEN } else { TITLE_VISIBLE },));
    for button in BUTTONS {
        if let Some(button) = STANDARD_WINDOW_BUTTON.send(window, (button,)) {
            SET_HIDDEN.send(button, (style.title_bar == TitleBar::Hidden,));
        }
    }
    limit_size(window, style);
    SET_MOVABLE.send(window, (style.movable,));
    SET_LEVEL.send(window, (level(style.level),));
    SET_ALPHA_VALUE.send(window, (style.opacity,));
    SET_HAS_SHADOW.send(window, (style.shadow,));
    let spaces = if style.every_desktop {
        JOIN_ALL_SPACES | FULL_SCREEN_AUXILIARY
    } else {
        0
    };
    SET_COLLECTION_BEHAVIOR.send(window, (spaces,));
    SET_IGNORES_MOUSE_EVENTS.send(window, (style.click_through,));
    let sharing = if style.private {
        SHARING_NONE
    } else {
        SHARING_READ_ONLY
    };
    SET_SHARING_TYPE.send(window, (sharing,));
    set_backdrop(window, style.backdrop, backdrop)?;
    BUTTONS_AT.with(|places| {
        let mut places = places.borrow_mut();
        match style
            .buttons_at
            .filter(|_| style.title_bar == TitleBar::Overlay)
        {
            Some(at) => places.insert(window.addr(), at),
            None => places.remove(&window.addr()),
        };
    });
    place_buttons(window);
    Ok(())
}

fn limit_size(window: &Obj<NSWindow>, style: &WindowStyle) {
    let maximum = style.maximum.map_or(
        NSSize {
            width: UNLIMITED,
            height: UNLIMITED,
        },
        |maximum| NSSize {
            width: maximum.width,
            height: maximum.height,
        },
    );
    SET_CONTENT_MIN_SIZE.send(
        window,
        (NSSize {
            width: style.minimum.width,
            height: style.minimum.height,
        },),
    );
    SET_CONTENT_MAX_SIZE.send(window, (maximum,));
    let unit = |width| NSSize { width, height: 1.0 };
    match style.aspect_ratio {
        Some(ratio) => SET_CONTENT_ASPECT_RATIO.send(window, (unit(ratio),)),
        None => SET_CONTENT_RESIZE_INCREMENTS.send(window, (unit(1.0),)),
    }
}

fn set_backdrop(
    window: &Obj<NSWindow>,
    wanted: WindowBackdrop,
    shown: &RefCell<Option<Backdrop>>,
) -> Result<(), Error> {
    let opaque = wanted == WindowBackdrop::Opaque;
    let color = if opaque {
        &WINDOW_BACKGROUND_COLOR
    } else {
        &CLEAR_COLOR
    };
    SET_BACKGROUND_COLOR.send(window, (color.class_send(())?.as_deref(),));
    SET_OPAQUE.send(window, (opaque,));
    let mut shown = shown.borrow_mut();
    let WindowBackdrop::Material(wanted) = wanted else {
        if let Some(view) = shown.take() {
            REMOVE_FROM_SUPERVIEW.send(&view, ());
        }
        return Ok(());
    };
    if let Some(view) = &*shown {
        SET_MATERIAL.send(view, (material(wanted),));
        return Ok(());
    }
    let content = CONTENT_VIEW
        .send(window, ())
        .ok_or(Error::AppKitUnavailable)?;
    let frame_view = SUPERVIEW
        .send(content, ())
        .ok_or(Error::AppKitUnavailable)?;
    let view = INIT_WITH_FRAME
        .init(
            alloc::<NSVisualEffectView>()?,
            (VIEW_FRAME.send(content, ()),),
        )
        .ok_or(Error::AppKitUnavailable)?;
    SET_AUTORESIZING_MASK.send(&view, (VIEW_FILLS_PARENT,));
    SET_MATERIAL.send(&view, (material(wanted),));
    ADD_SUBVIEW_POSITIONED.send(frame_view, (&view, ORDER_BELOW, Some(content)));
    *shown = Some(view);
    Ok(())
}

pub(crate) fn place_buttons(window: &Obj<NSWindow>) {
    let at = BUTTONS_AT.with(|places| places.borrow().get(&window.addr()).copied());
    let Some(at) = at else {
        return;
    };
    let buttons = BUTTONS.map(|button| STANDARD_WINDOW_BUTTON.send(window, (button,)));
    let [Some(close), Some(minimize), Some(zoom)] = buttons else {
        return;
    };
    let bar = SUPERVIEW
        .send(close, ())
        .and_then(|bar| SUPERVIEW.send(bar, ()));
    let Some(bar) = bar else {
        return;
    };
    let first = VIEW_FRAME.send(close, ());
    let step = VIEW_FRAME.send(minimize, ()).origin.x - first.origin.x;
    let height = first.size.height + 2.0 * at.y;
    let mut frame = VIEW_FRAME.send(bar, ());
    frame.size.height = height;
    frame.origin.y = WINDOW_FRAME.send(window, ()).size.height - height;
    SET_VIEW_FRAME.send(bar, (frame,));
    for (index, button) in [close, minimize, zoom].into_iter().enumerate() {
        SET_FRAME_ORIGIN.send(
            button,
            (NSPoint {
                x: at.x + step * index as f64,
                y: at.y,
            },),
        );
    }
}

pub(crate) fn forget(window: &Obj<NSWindow>) {
    BUTTONS_AT.with(|places| places.borrow_mut().remove(&window.addr()));
}

pub(crate) fn title_bar_space(window: &Obj<NSWindow>) -> (f64, f64) {
    let mask = STYLE_MASK.send(window, ());
    if mask & STYLE_FULL_SIZE_CONTENT == 0 || mask & WINDOW_STYLE_FULL_SCREEN != 0 {
        return (0.0, 0.0);
    }
    let zoom = STANDARD_WINDOW_BUTTON
        .send(window, (ZOOM_BUTTON,))
        .filter(|button| !crate::ffi::window::IS_HIDDEN.send(button, ()));
    let Some(zoom) = zoom else {
        return (0.0, 0.0);
    };
    let button: NSRect = VIEW_FRAME.send(zoom, ());
    let content = CONTENT_VIEW
        .send(window, ())
        .map_or(0.0, |view| VIEW_FRAME.send(view, ()).size.height);
    let layout = CONTENT_LAYOUT_RECT.send(window, ());
    let placed = BUTTONS_AT.with(|places| places.borrow().get(&window.addr()).copied());
    let height = placed.map_or(content - layout.size.height, |at| {
        button.size.height + 2.0 * at.y
    });
    (
        height.max(0.0),
        button.origin.x + button.size.width + BUTTON_MARGIN,
    )
}

impl Window {
    pub fn set_style(&self, style: &WindowStyle) -> Result<(), Error> {
        apply(self.ns_window(), style, &self.backdrop)
    }
}
