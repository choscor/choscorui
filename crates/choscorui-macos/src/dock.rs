use crate::desktop::{app_delegate, ns_string, shared_application};
use crate::ffi::Obj;
use crate::ffi::appkit::{
    ACTIVATION_POLICY_REGULAR, ChoscoruiV2AppDelegate, INIT_WITH_FRAME, NSApplication, NSMenu,
    SET_ACTIVATION_POLICY,
};
use crate::ffi::foundation::string;
use crate::ffi::geometry::{NSPoint, NSRect, NSSize};
use crate::ffi::retained::{Retained, alloc};
use crate::ffi::window::{
    ACTIVATION_POLICY_ACCESSORY, ADD_SUBVIEW, APPLICATION_ICON, ATTENTION_ONCE,
    ATTENTION_UNTIL_ACTIVE, BADGE_LABEL, DISPLAY_DOCK_TILE, DOCK_TILE, DOCK_TILE_SIZE, IMAGE_VIEW,
    NSDockTile, NSProgressIndicator, REQUEST_ATTENTION, SET_BADGE_LABEL, SET_DOCK_VIEW,
    SET_DOUBLE_VALUE, SET_INDETERMINATE, SET_MAX_VALUE,
};
use crate::{ContextMenu, DesktopError, Error, MenuCommandId, Pool};
use choscorui_core::Attention;
use std::cell::RefCell;

const BAR_HEIGHT: f64 = 16.0;

thread_local! {
    static PROGRESS: RefCell<Option<Retained<NSProgressIndicator>>> = const { RefCell::new(None) };
    static MENU: RefCell<Option<ContextMenu>> = const { RefCell::new(None) };
}

fn tile(application: &Obj<NSApplication>) -> Result<&Obj<NSDockTile>, DesktopError> {
    DOCK_TILE
        .send(application, ())
        .ok_or(DesktopError::AppKitUnavailable)
}

pub fn set_badge(text: Option<&str>) -> Result<(), DesktopError> {
    let _pool = Pool::new()?;
    let text = text.map(ns_string).transpose()?;
    SET_BADGE_LABEL.send(tile(shared_application()?)?, (text.as_deref(),));
    Ok(())
}

pub fn badge() -> Result<Option<String>, DesktopError> {
    let _pool = Pool::new()?;
    let text = BADGE_LABEL.send(tile(shared_application()?)?, ());
    Ok(text.and_then(|text| string(&text)))
}

pub fn set_progress(fraction: Option<f64>) -> Result<(), DesktopError> {
    let _pool = Pool::new()?;
    let application = shared_application()?;
    let tile = tile(application)?;
    PROGRESS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(fraction) = fraction else {
            if slot.take().is_some() {
                SET_DOCK_VIEW.send(tile, (None,));
                DISPLAY_DOCK_TILE.send(tile, ());
            }
            return Ok(());
        };
        let bar = match slot.take() {
            Some(bar) => bar,
            None => progress_bar(application, tile)?,
        };
        SET_DOUBLE_VALUE.send(&bar, (fraction,));
        DISPLAY_DOCK_TILE.send(tile, ());
        *slot = Some(bar);
        Ok(())
    })
}

fn progress_bar(
    application: &Obj<NSApplication>,
    tile: &Obj<NSDockTile>,
) -> Result<Retained<NSProgressIndicator>, DesktopError> {
    let icon = APPLICATION_ICON
        .send(application, ())
        .ok_or(DesktopError::AppKitUnavailable)?;
    let view = IMAGE_VIEW
        .class_send((icon,))?
        .ok_or(DesktopError::AppKitUnavailable)?;
    let width = DOCK_TILE_SIZE.send(tile, ()).width;
    let frame = NSRect {
        origin: NSPoint { x: 0.0, y: 0.0 },
        size: NSSize {
            width,
            height: BAR_HEIGHT,
        },
    };
    let bar = INIT_WITH_FRAME
        .init(alloc::<NSProgressIndicator>()?, (frame,))
        .ok_or(DesktopError::AppKitUnavailable)?;
    SET_INDETERMINATE.send(&bar, (false,));
    SET_MAX_VALUE.send(&bar, (1.0,));
    ADD_SUBVIEW.send(&view, (bar.upcast(),));
    SET_DOCK_VIEW.send(tile, (Some(view.upcast()),));
    Ok(bar)
}

pub fn request_attention(attention: Attention) -> Result<(), DesktopError> {
    let _pool = Pool::new()?;
    let kind = match attention {
        Attention::Once => ATTENTION_ONCE,
        Attention::UntilActive => ATTENTION_UNTIL_ACTIVE,
    };
    REQUEST_ATTENTION.send(shared_application()?, (kind,));
    Ok(())
}

pub fn set_dock_visible(visible: bool) -> Result<(), DesktopError> {
    let _pool = Pool::new()?;
    let policy = if visible {
        ACTIVATION_POLICY_REGULAR
    } else {
        ACTIVATION_POLICY_ACCESSORY
    };
    if SET_ACTIVATION_POLICY.send(shared_application()?, (policy,)) {
        Ok(())
    } else {
        Err(DesktopError::AppKitUnavailable)
    }
}

pub fn set_dock_menu(menu: Option<ContextMenu>) -> Result<(), Error> {
    app_delegate()?;
    MENU.with(|slot| slot.replace(menu));
    Ok(())
}

pub(crate) fn take_menu_choices() -> Vec<MenuCommandId> {
    MENU.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(ContextMenu::take_activations)
            .unwrap_or_default()
    })
}

pub(crate) fn menu(
    _: &Obj<ChoscoruiV2AppDelegate>,
    _: Option<&Obj<NSApplication>>,
) -> Option<Retained<NSMenu>> {
    MENU.with(|slot| slot.borrow().as_ref().map(|menu| menu.menu().retain()))
}
