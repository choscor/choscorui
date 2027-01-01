use crate::desktop::{app_delegate, push_event};
use crate::ffi::Obj;
use crate::ffi::appkit::{
    BOUNDS, BUTTON_TITLE, CONVERT_RECT_TO_SCREEN, CONVERT_RECT_TO_VIEW, ChoscoruiV2AppDelegate,
    IS_STATUS_ITEM_VISIBLE, NSButton, NSStatusItem, REMOVE_STATUS_ITEM, SET_BUTTON_TITLE,
    SET_STATUS_ITEM_MENU, SET_STATUS_ITEM_VISIBLE, SET_TOOL_TIP, STATUS_ITEM_BUTTON,
    STATUS_ITEM_WITH_LENGTH, SYSTEM_STATUS_BAR, VIEW_WINDOW,
};
use crate::ffi::foundation::{NSObject, ns_string, string};
use crate::ffi::geometry::NSSize;
use crate::ffi::retained::Retained;
use crate::ffi::window::{
    IMAGE_LEADING, IMAGE_ONLY, PERFORM_CLICK, SET_CONTROL_ACTION, SET_CONTROL_TARGET, SET_IMAGE,
    SET_IMAGE_POSITION, SET_IMAGE_SIZE, SET_TEMPLATE, STATUS_ITEM_CLICKED,
};
use crate::imaging::ns_image;
use crate::window_state::from_screen;
use crate::{AppEvent, ContextMenu, Error, Pool};
use choscorui_core::Image;
use std::cell::RefCell;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::rc::Rc;

const IMAGE_HEIGHT: f64 = 18.0;

thread_local! {
    static NAMES: RefCell<HashMap<usize, String>> = RefCell::new(HashMap::new());
}

pub(crate) fn clicked(_: &Obj<ChoscoruiV2AppDelegate>, sender: Option<&Obj<NSObject>>) {
    let Some(button) = sender.and_then(|sender| sender.downcast::<NSButton>()) else {
        return;
    };
    let name = NAMES.with(|names| names.borrow().get(&button.addr()).cloned());
    let Some(identifier) = name else {
        return;
    };
    let bounds = BOUNDS.send(button, ());
    let frame = VIEW_WINDOW
        .send(button, ())
        .map(|window| {
            let inside = CONVERT_RECT_TO_VIEW.send(button, (bounds, None));
            from_screen(CONVERT_RECT_TO_SCREEN.send(window, (inside,)))
        })
        .unwrap_or_default();
    push_event(AppEvent::StatusClicked { identifier, frame });
}

pub struct StatusItem {
    item: Retained<NSStatusItem>,
    menu: Option<ContextMenu>,
    image: Option<(Image, bool)>,
    _main_thread: PhantomData<Rc<()>>,
}

impl StatusItem {
    pub fn new(title: &str) -> Result<Self, Error> {
        let _pool = Pool::new()?;
        let bar = SYSTEM_STATUS_BAR
            .class_send(())?
            .ok_or(Error::AppKitUnavailable)?;
        let item = STATUS_ITEM_WITH_LENGTH
            .send(bar, (-1.0,))
            .ok_or(Error::AppKitUnavailable)?;
        let status = Self {
            item,
            menu: None,
            image: None,
            _main_thread: PhantomData,
        };
        status.set_title(title)?;
        status.listen(title)?;
        Ok(status)
    }

    pub fn set_title(&self, title: &str) -> Result<(), Error> {
        let _pool = Pool::new()?;
        let title = ns_string(title)?;
        if let Some(button) = STATUS_ITEM_BUTTON.send(&self.item, ()) {
            SET_BUTTON_TITLE.send(button, (&title,));
        }
        Ok(())
    }

    fn listen(&self, identifier: &str) -> Result<(), Error> {
        if let Some(button) = STATUS_ITEM_BUTTON.send(&self.item, ()) {
            SET_CONTROL_TARGET.send(button, (Some(app_delegate()?),));
            SET_CONTROL_ACTION.send(button, (Some(STATUS_ITEM_CLICKED.selector()),));
            NAMES.with(|names| {
                names
                    .borrow_mut()
                    .insert(button.addr(), identifier.to_owned())
            });
        }
        Ok(())
    }

    pub fn set_identifier(&self, identifier: &str) -> Result<(), Error> {
        let _pool = Pool::new()?;
        self.listen(identifier)
    }

    pub fn set_image(&mut self, image: Option<&Image>, template: bool) -> Result<(), Error> {
        let wanted = image.map(|image| (image.clone(), template));
        if self.image == wanted {
            return Ok(());
        }
        let _pool = Pool::new()?;
        let Some(button) = STATUS_ITEM_BUTTON.send(&self.item, ()) else {
            return Ok(());
        };
        let native = match image {
            Some(image) => Some(ns_image(image).ok_or(Error::UnsupportedFormat)?),
            None => None,
        };
        if let (Some(native), Some(image)) = (&native, image) {
            let size = NSSize {
                width: IMAGE_HEIGHT * f64::from(image.width()) / f64::from(image.height()),
                height: IMAGE_HEIGHT,
            };
            SET_IMAGE_SIZE.send(native, (size,));
            SET_TEMPLATE.send(native, (template,));
        }
        let position = if self.title().is_empty() {
            IMAGE_ONLY
        } else {
            IMAGE_LEADING
        };
        SET_IMAGE.send(button, (native.as_deref(),));
        SET_IMAGE_POSITION.send(button, (position,));
        self.image = wanted;
        Ok(())
    }

    #[doc(hidden)]
    pub fn simulate_click(&self) {
        let _pool = Pool::new();
        if let Some(button) = STATUS_ITEM_BUTTON.send(&self.item, ()) {
            PERFORM_CLICK.send(button, (None,));
        }
    }

    pub fn title(&self) -> String {
        let _pool = Pool::new();
        STATUS_ITEM_BUTTON
            .send(&self.item, ())
            .and_then(|button| BUTTON_TITLE.send(button, ()))
            .and_then(|title| string(&title))
            .unwrap_or_default()
    }

    pub fn set_tooltip(&self, tooltip: &str) -> Result<(), Error> {
        let _pool = Pool::new()?;
        let tooltip = ns_string(tooltip)?;
        if let Some(button) = STATUS_ITEM_BUTTON.send(&self.item, ()) {
            SET_TOOL_TIP.send(button, (Some(&tooltip),));
        }
        Ok(())
    }

    pub fn set_visible(&self, visible: bool) {
        let _pool = Pool::new();
        SET_STATUS_ITEM_VISIBLE.send(&self.item, (visible,));
    }

    pub fn is_visible(&self) -> bool {
        let _pool = Pool::new();
        IS_STATUS_ITEM_VISIBLE.send(&self.item, ())
    }

    pub fn set_menu(&mut self, menu: Option<ContextMenu>) {
        let _pool = Pool::new();
        SET_STATUS_ITEM_MENU.send(&self.item, (menu.as_ref().map(ContextMenu::menu),));
        self.menu = menu;
    }

    pub fn menu(&self) -> Option<&ContextMenu> {
        self.menu.as_ref()
    }
}

impl Drop for StatusItem {
    fn drop(&mut self) {
        if let Some(button) = STATUS_ITEM_BUTTON.send(&self.item, ()) {
            SET_CONTROL_TARGET.send(button, (None,));
            NAMES.with(|names| names.borrow_mut().remove(&button.addr()));
        }
        SET_STATUS_ITEM_MENU.send(&self.item, (None,));
        if let Ok(Some(bar)) = SYSTEM_STATUS_BAR.class_send(()) {
            REMOVE_STATUS_ITEM.send(bar, (&self.item,));
        }
    }
}
