use super::portal;
use crate::dbus::{Connection, Error, MatchRule, Subscription, Value};
use choscorui_core::{AccessibilityPreferences, Color};
use std::cell::{Cell, RefCell};

const INTERFACE: &str = "org.freedesktop.portal.Settings";
const APPEARANCE: &str = "org.freedesktop.appearance";
const GNOME: &str = "org.gnome.desktop.interface";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SystemAppearance {
    pub prefers_dark: bool,
    pub accessibility: AccessibilityPreferences,
    pub font_name: Option<String>,
    pub accent: Option<Color>,
}

fn accent(value: &Value) -> Option<Color> {
    let channels = value.as_struct()?;
    let channel = |index: usize| {
        let value = channels.get(index)?.as_f64()?;
        (0.0..=1.0)
            .contains(&value)
            .then_some((value * 255.0).round() as u8)
    };
    Some(Color::rgb8(channel(0)?, channel(1)?, channel(2)?))
}

impl SystemAppearance {
    fn apply(&mut self, namespace: &str, key: &str, value: &Value) {
        match (namespace, key) {
            (APPEARANCE, "color-scheme") => {
                self.prefers_dark = value.as_u32() == Some(1);
            }
            (APPEARANCE, "contrast") => {
                self.accessibility.high_contrast = value.as_u32() == Some(1);
            }
            (APPEARANCE, "accent-color") => self.accent = accent(value),
            (GNOME, "enable-animations") => {
                self.accessibility.reduced_motion = value.as_bool() == Some(false);
            }
            (GNOME, "text-scaling-factor") => {
                self.accessibility.text_scale = value
                    .as_f64()
                    .filter(|scale| scale.is_finite() && *scale > 0.0)
                    .unwrap_or(1.0);
            }
            (GNOME, "font-name") => {
                self.font_name = value
                    .as_str()
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned);
            }
            _ => {}
        }
    }
}

fn read_all(connection: &Connection) -> Option<SystemAppearance> {
    let reply = connection
        .call_method(
            portal::DESKTOP,
            portal::PATH,
            INTERFACE,
            "ReadAll",
            &[Value::strings([APPEARANCE, GNOME])],
        )
        .ok()?;
    let mut current = SystemAppearance::default();
    let namespaces = reply.first().and_then(Value::as_dict).unwrap_or_default();
    for (namespace, settings) in namespaces {
        let Some(namespace) = namespace.as_str() else {
            continue;
        };
        for (key, value) in settings.as_dict().unwrap_or_default() {
            if let Some(key) = key.as_str() {
                current.apply(namespace, key, value.unvariant());
            }
        }
    }
    Some(current)
}

pub struct AppearanceWatch {
    current: RefCell<SystemAppearance>,
    changed: Cell<bool>,
    signals: Subscription,
}

impl AppearanceWatch {
    pub fn new(connection: &Connection) -> Result<Option<Self>, Error> {
        if !connection.name_available(portal::DESKTOP)? {
            return Ok(None);
        }
        let signals = connection.subscribe(
            MatchRule::signal()
                .sender(portal::DESKTOP)
                .path(portal::PATH)
                .interface(INTERFACE)
                .member("SettingChanged"),
        )?;
        let Some(current) = read_all(connection) else {
            return Ok(None);
        };
        Ok(Some(Self {
            current: RefCell::new(current),
            changed: Cell::new(false),
            signals,
        }))
    }

    pub fn reload(&self, connection: &Connection) {
        self.update();
        if let Some(fresh) = read_all(connection) {
            let changed = *self.current.borrow() != fresh;
            if changed {
                *self.current.borrow_mut() = fresh;
                self.changed.set(true);
            }
        }
    }

    fn update(&self) {
        for signal in self.signals.take() {
            let Ok(args) = signal.args() else {
                continue;
            };
            if let (Some(namespace), Some(key), Some(value)) = (
                args.first().and_then(Value::as_str),
                args.get(1).and_then(Value::as_str),
                args.get(2),
            ) {
                let before = self.current.borrow().clone();
                self.current
                    .borrow_mut()
                    .apply(namespace, key, value.unvariant());
                if *self.current.borrow() != before {
                    self.changed.set(true);
                }
            }
        }
    }

    pub fn current(&self) -> SystemAppearance {
        self.update();
        self.current.borrow().clone()
    }

    pub fn take_changed(&self) -> bool {
        self.update();
        self.changed.replace(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_accent_outside_the_unit_range_means_no_accent() {
        let color =
            |red: f64| Value::Struct(vec![Value::from(red), Value::from(0.5), Value::from(1.0)]);
        let mut appearance = SystemAppearance::default();
        appearance.apply(APPEARANCE, "accent-color", &color(0.2));
        assert_eq!(appearance.accent, Some(Color::rgb8(51, 128, 255)));
        appearance.apply(APPEARANCE, "accent-color", &color(-1.0));
        assert_eq!(appearance.accent, None);
    }

    #[test]
    fn settings_map_to_the_appearance() {
        let mut appearance = SystemAppearance::default();
        appearance.apply(APPEARANCE, "color-scheme", &Value::from(1u32));
        appearance.apply(APPEARANCE, "contrast", &Value::from(1u32));
        appearance.apply(GNOME, "enable-animations", &Value::from(false));
        appearance.apply(GNOME, "text-scaling-factor", &Value::from(1.25));
        appearance.apply(GNOME, "font-name", &Value::from("Inter 10"));
        assert!(appearance.prefers_dark);
        assert_eq!(
            appearance.accessibility,
            AccessibilityPreferences {
                high_contrast: true,
                reduced_motion: true,
                text_scale: 1.25,
            }
        );
        assert_eq!(appearance.font_name.as_deref(), Some("Inter 10"));
        appearance.apply(APPEARANCE, "color-scheme", &Value::from(2u32));
        appearance.apply(GNOME, "text-scaling-factor", &Value::from(-1.0));
        assert!(!appearance.prefers_dark);
        assert_eq!(appearance.accessibility.text_scale, 1.0);
    }
}
