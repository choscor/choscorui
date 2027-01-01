use crate::ffi::system::{SPI_GETCLIENTAREAANIMATION, high_contrast, parameter, user_setting};
use choscorui_core::{AccessibilityPreferences, Color, ColorScheme, SystemAppearance};

const THEME: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
const COMPOSITOR: &str = "Software\\Microsoft\\Windows\\DWM";
const ACCESSIBILITY: &str = "Software\\Microsoft\\Accessibility";

fn accent(value: u32) -> Color {
    let [red, green, blue, _] = value.to_le_bytes();
    Color::rgb8(red, green, blue)
}

fn text_scale(percent: Option<u32>) -> f64 {
    percent
        .filter(|percent| (100..=225).contains(percent))
        .map_or(1.0, |percent| f64::from(percent) / 100.0)
}

pub(super) fn current() -> SystemAppearance {
    let light = user_setting(THEME, "AppsUseLightTheme") != Some(0);
    SystemAppearance {
        scheme: if light {
            ColorScheme::Light
        } else {
            ColorScheme::Dark
        },
        accessibility: AccessibilityPreferences {
            high_contrast: high_contrast(),
            reduced_motion: parameter(SPI_GETCLIENTAREAANIMATION) == Some(0),
            text_scale: text_scale(user_setting(ACCESSIBILITY, "TextScaleFactor")),
        },
        accent: user_setting(COMPOSITOR, "AccentColor").map(accent),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_numbers_become_an_appearance() {
        assert_eq!(accent(0xFFD7_7800), Color::rgb8(0, 120, 215));
        assert_eq!(text_scale(Some(150)), 1.5);
        assert_eq!(text_scale(Some(9000)), 1.0);
        assert_eq!(text_scale(None), 1.0);
    }
}
