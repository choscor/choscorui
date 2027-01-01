use super::{Error, Pool, Window};
use crate::ffi::Obj;
use crate::ffi::appkit::{
    APPEARANCE_NAME, APPEARANCE_NAMED, EFFECTIVE_APPEARANCE, NSAppearance, NSAppearanceNameAqua,
    NSAppearanceNameDarkAqua, SET_WINDOW_APPEARANCE, SHARED_APPLICATION, SHARED_WORKSPACE,
    SHOULD_INCREASE_CONTRAST, SHOULD_REDUCE_MOTION, WINDOW_APPEARANCE,
};
use crate::ffi::foundation::string;
use choscorui_core::{AccessibilityPreferences, ColorScheme};

pub fn system_accessibility_preferences() -> Result<AccessibilityPreferences, Error> {
    let _pool = Pool::new()?;
    let workspace = SHARED_WORKSPACE
        .class_send(())?
        .ok_or(Error::AppKitUnavailable)?;
    Ok(AccessibilityPreferences {
        high_contrast: SHOULD_INCREASE_CONTRAST.send(workspace, ()),
        reduced_motion: SHOULD_REDUCE_MOTION.send(workspace, ()),
        text_scale: 1.0,
    })
}

pub fn system_prefers_dark() -> Result<bool, Error> {
    let _pool = Pool::new()?;
    let app = SHARED_APPLICATION
        .class_send(())?
        .ok_or(Error::AppKitUnavailable)?;
    let Some(appearance) = EFFECTIVE_APPEARANCE.send(app, ()) else {
        return Ok(false);
    };
    Ok(appearance_scheme(&appearance) == ColorScheme::Dark)
}

fn appearance_scheme(appearance: &Obj<NSAppearance>) -> ColorScheme {
    let name = APPEARANCE_NAME
        .send(appearance, ())
        .and_then(|name| string(&name))
        .unwrap_or_default();
    if name.contains("Dark") {
        ColorScheme::Dark
    } else {
        ColorScheme::Light
    }
}

impl Window {
    pub fn set_color_scheme(&self, scheme: ColorScheme) -> Result<(), Error> {
        let _pool = Pool::new()?;
        let name = match scheme {
            ColorScheme::Light => NSAppearanceNameAqua,
            ColorScheme::Dark => NSAppearanceNameDarkAqua,
        };
        let appearance = APPEARANCE_NAMED
            .class_send((name,))?
            .ok_or(Error::AppKitUnavailable)?;
        SET_WINDOW_APPEARANCE.send(&self.window, (Some(&appearance),));
        Ok(())
    }

    pub fn color_scheme(&self) -> ColorScheme {
        let _pool = Pool::new();
        match WINDOW_APPEARANCE.send(&self.window, ()) {
            Some(appearance) => appearance_scheme(&appearance),
            None => ColorScheme::Light,
        }
    }
}
