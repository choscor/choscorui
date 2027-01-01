use super::{ContextMenu, Error, MenuCommandId, NSPoint, NSRect, NSSize, Pool, Size, Window};
use crate::ffi::Obj;
use crate::ffi::appkit::{
    CONTENT_VIEW, CURRENT_EVENT, EVENT_LEFT_MOUSE_DOWN, EVENT_LEFT_MOUSE_DRAGGED, EVENT_TYPE,
    IS_ZOOMED, NSScreen, NSWindow, POP_UP_MENU, SCREEN_FRAME, SCREEN_VISIBLE_FRAME, SCREENS,
    SET_FRAME_DISPLAY, SHARED_APPLICATION, STYLE_MASK, TOGGLE_FULL_SCREEN, WINDOW_FRAME,
    WINDOW_STYLE_FULL_SCREEN, ZOOM,
};
use crate::ffi::foundation::{FILE_URL_WITH_PATH, array_items, ns_string, string};
use crate::ffi::window::{
    ADD_CHILD_WINDOW, CENTER_WINDOW, DEMINIATURIZE, IS_DOCUMENT_EDITED, IS_KEY_WINDOW,
    IS_MINIATURIZED, MINIATURIZE, MOUSE_LOCATION, ORDER_ABOVE, ORDER_OUT, PARENT_WINDOW,
    PERFORM_WINDOW_DRAG, REMOVE_CHILD_WINDOW, SCREEN_NAME, SCREEN_SCALE, SET_DOCUMENT_EDITED,
    SET_REPRESENTED_URL,
};
use crate::window_style;
use choscorui_core::{Point, Rect, Screen, WindowCommand, WindowGeometry, WindowState};
use std::path::Path;

fn screen_frames(frame: impl Fn(&Obj<NSScreen>) -> NSRect) -> Vec<NSRect> {
    let Ok(Some(screens)) = SCREENS.class_send(()) else {
        return Vec::new();
    };
    array_items(&screens)
        .filter_map(|screen| screen.downcast::<NSScreen>())
        .map(frame)
        .collect()
}

fn main_screen_height() -> Option<f64> {
    let frames = screen_frames(|screen| SCREEN_FRAME.send(screen, ()));
    frames.first().map(|frame| frame.size.height)
}

fn flip(rect: NSRect, main_height: f64) -> Rect {
    Rect::new(
        Point::new(
            rect.origin.x,
            main_height - rect.origin.y - rect.size.height,
        ),
        Size::new(rect.size.width, rect.size.height),
    )
}

pub(crate) fn from_screen(rect: NSRect) -> Rect {
    flip(
        rect,
        main_screen_height().unwrap_or(rect.origin.y + rect.size.height),
    )
}

pub(crate) fn frame(window: &Obj<NSWindow>) -> Rect {
    from_screen(WINDOW_FRAME.send(window, ()))
}

pub fn screens() -> Vec<Screen> {
    let Ok(_pool) = Pool::new() else {
        return Vec::new();
    };
    let Ok(Some(natives)) = SCREENS.class_send(()) else {
        return Vec::new();
    };
    array_items(&natives)
        .filter_map(|screen| screen.downcast::<NSScreen>())
        .enumerate()
        .map(|(index, screen)| Screen {
            name: SCREEN_NAME
                .send(screen, ())
                .and_then(|name| string(&name))
                .unwrap_or_default(),
            frame: from_screen(SCREEN_FRAME.send(screen, ())),
            usable: from_screen(SCREEN_VISIBLE_FRAME.send(screen, ())),
            scale: SCREEN_SCALE.send(screen, ()),
            primary: index == 0,
        })
        .collect()
}

pub fn pointer_position() -> Option<Point> {
    let _pool = Pool::new().ok()?;
    let at = MOUSE_LOCATION.class_send(()).ok()?;
    Some(Point::new(at.x, main_screen_height()? - at.y))
}

pub fn screen_visible_frames() -> Result<Vec<Rect>, Error> {
    let _pool = Pool::new()?;
    let Some(main_height) = main_screen_height() else {
        return Ok(Vec::new());
    };
    Ok(
        screen_frames(|screen| SCREEN_VISIBLE_FRAME.send(screen, ()))
            .into_iter()
            .map(|frame| flip(frame, main_height))
            .collect(),
    )
}

impl Window {
    pub fn geometry(&self) -> WindowGeometry {
        let _pool = Pool::new();
        let window = self.ns_window();
        WindowGeometry {
            frame: frame(window),
            zoomed: IS_ZOOMED.send(window, ()),
            full_screen: STYLE_MASK.send(window, ()) & WINDOW_STYLE_FULL_SCREEN != 0,
        }
    }

    pub fn set_geometry(&mut self, geometry: &WindowGeometry) -> Result<(), Error> {
        let frame = geometry.frame;
        if !(frame.origin.x.is_finite()
            && frame.origin.y.is_finite()
            && frame.size.width.is_finite()
            && frame.size.height.is_finite())
            || frame.size.width <= 0.0
            || frame.size.height <= 0.0
        {
            return Err(Error::InvalidSize);
        }
        let _pool = Pool::new()?;
        let window = self.ns_window();
        let main_height = main_screen_height().unwrap_or(frame.max_y());
        let native = NSRect {
            origin: NSPoint {
                x: frame.origin.x,
                y: main_height - frame.origin.y - frame.size.height,
            },
            size: NSSize {
                width: frame.size.width,
                height: frame.size.height,
            },
        };
        SET_FRAME_DISPLAY.send(window, (native, true));
        if IS_ZOOMED.send(window, ()) != geometry.zoomed {
            ZOOM.send(window, (None,));
        }
        let full_screen = STYLE_MASK.send(window, ()) & WINDOW_STYLE_FULL_SCREEN != 0;
        if full_screen != geometry.full_screen {
            TOGGLE_FULL_SCREEN.send(window, (None,));
        }
        Ok(())
    }

    pub fn state(&self) -> WindowState {
        let _pool = Pool::new();
        let geometry = self.geometry();
        let window = self.ns_window();
        let (title_bar_height, buttons_width) = window_style::title_bar_space(window);
        WindowState {
            frame: geometry.frame,
            content: self.content_size(),
            scale: self.backing_scale_factor(),
            focused: IS_KEY_WINDOW.send(window, ()),
            visible: self.is_visible(),
            minimized: IS_MINIATURIZED.send(window, ()),
            zoomed: geometry.zoomed,
            full_screen: geometry.full_screen,
            title_bar_height,
            buttons_width,
        }
    }

    pub fn run(&mut self, command: &WindowCommand) -> Result<(), Error> {
        let _pool = Pool::new()?;
        match command {
            WindowCommand::Restyle(style) => return self.set_style(style),
            WindowCommand::SetFrame(frame) => {
                let geometry = self.geometry();
                return self.set_geometry(&WindowGeometry {
                    frame: *frame,
                    ..geometry
                });
            }
            WindowCommand::SetContentSize(size) => return self.set_content_size(*size),
            WindowCommand::SetFullScreen(full_screen) => {
                if self.geometry().full_screen != *full_screen {
                    TOGGLE_FULL_SCREEN.send(self.ns_window(), (None,));
                }
            }
            WindowCommand::Show | WindowCommand::Focus => {
                if IS_MINIATURIZED.send(self.ns_window(), ()) {
                    DEMINIATURIZE.send(self.ns_window(), (None,));
                }
                self.show();
            }
            WindowCommand::Hide => ORDER_OUT.send(self.ns_window(), (None,)),
            WindowCommand::Center => CENTER_WINDOW.send(self.ns_window(), ()),
            WindowCommand::Minimize => MINIATURIZE.send(self.ns_window(), (None,)),
            WindowCommand::Restore => DEMINIATURIZE.send(self.ns_window(), (None,)),
            WindowCommand::Zoom => ZOOM.send(self.ns_window(), (None,)),
            WindowCommand::SetEdited(edited) => {
                SET_DOCUMENT_EDITED.send(self.ns_window(), (*edited,));
            }
            WindowCommand::SetDocument(path) => self.set_document(path.as_deref())?,
            WindowCommand::BeginDrag => self.move_with_pointer()?,
        }
        Ok(())
    }

    pub fn is_edited(&self) -> bool {
        let _pool = Pool::new();
        IS_DOCUMENT_EDITED.send(self.ns_window(), ())
    }

    fn set_document(&self, path: Option<&Path>) -> Result<(), Error> {
        let url = match path {
            Some(path) => {
                let text = ns_string(path.to_str().ok_or(Error::InvalidTitle)?)?;
                FILE_URL_WITH_PATH.class_send((&text,))?
            }
            None => None,
        };
        SET_REPRESENTED_URL.send(self.ns_window(), (url.as_deref(),));
        Ok(())
    }

    fn move_with_pointer(&self) -> Result<(), Error> {
        let window = self.ns_window();
        let app = SHARED_APPLICATION
            .class_send(())?
            .ok_or(Error::AppKitUnavailable)?;
        let event = CURRENT_EVENT
            .send(app, ())
            .filter(|event| {
                matches!(
                    EVENT_TYPE.send(event, ()),
                    EVENT_LEFT_MOUSE_DOWN | EVENT_LEFT_MOUSE_DRAGGED
                )
            })
            .ok_or(Error::NoDragEvent)?;
        PERFORM_WINDOW_DRAG.send(window, (event,));
        Ok(())
    }

    pub fn attach(&self, child: &Self) {
        let _pool = Pool::new();
        child.leave_parent();
        *child.parent.borrow_mut() = Some(self.window.clone());
        if child.is_visible() {
            child.join_parent();
        }
    }

    pub(crate) fn join_parent(&self) {
        if let Some(parent) = &*self.parent.borrow()
            && PARENT_WINDOW.send(self.ns_window(), ()).is_none()
        {
            ADD_CHILD_WINDOW.send(parent, (self.ns_window(), ORDER_ABOVE));
        }
    }

    pub fn is_attached(&self) -> bool {
        let _pool = Pool::new();
        PARENT_WINDOW.send(self.ns_window(), ()).is_some()
    }

    pub(crate) fn leave_parent(&self) {
        self.parent.borrow_mut().take();
        if let Some(parent) = PARENT_WINDOW.send(self.ns_window(), ()) {
            REMOVE_CHILD_WINDOW.send(parent, (self.ns_window(),));
        }
    }

    pub fn show_context_menu(&self, menu: &ContextMenu, at: Point) -> Option<MenuCommandId> {
        let _pool = Pool::new();
        menu.take_activations();
        let view = CONTENT_VIEW.send(self.ns_window(), ())?;
        POP_UP_MENU.send(
            menu.menu(),
            (None, NSPoint { x: at.x, y: at.y }, Some(view)),
        );
        menu.take_activations().into_iter().next()
    }
}
