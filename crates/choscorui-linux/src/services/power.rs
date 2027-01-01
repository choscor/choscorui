use super::portal;
use crate::dbus::{Connection, Error, MatchRule, Subscription, Value};
use choscorui_core::{Awake, DesktopEvent, KeepAwake, PowerState};
use std::fs;
use std::path::Path;

const SUSPEND: u32 = 4;
const IDLE: u32 = 8;
const LOGIN: &str = "org.freedesktop.login1";

fn read(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_owned())
}

pub(crate) fn state_in(sys: &Path) -> PowerState {
    let mut state = PowerState {
        low_power: read(&sys.join("firmware/acpi/platform_profile")).as_deref()
            == Some("low-power"),
        ..PowerState::default()
    };
    let mut charges = Vec::new();
    let mut online = false;
    let supplies = fs::read_dir(sys.join("class/power_supply"));
    for supply in supplies.into_iter().flatten().flatten() {
        let value = |name: &str| read(&supply.path().join(name));
        if value("type").as_deref() != Some("Battery") {
            online |= value("online").is_some_and(|online| online != "0");
            continue;
        }
        if value("scope").as_deref() == Some("Device") {
            continue;
        }
        let Some(charge) = value("capacity").and_then(|text| text.parse::<f64>().ok()) else {
            continue;
        };
        charges.push((charge / 100.0).clamp(0.0, 1.0));
        state.charging |= value("status").as_deref() == Some("Charging");
    }
    if !charges.is_empty() {
        state.charge = Some(charges.iter().sum::<f64>() / charges.len() as f64);
        state.on_battery = !online && !state.charging;
    }
    state
}

pub(crate) fn idle_time(connection: &Connection) -> Option<std::time::Duration> {
    let reply = connection
        .call_method(
            "org.gnome.Mutter.IdleMonitor",
            "/org/gnome/Mutter/IdleMonitor/Core",
            "org.gnome.Mutter.IdleMonitor",
            "GetIdletime",
            &[],
        )
        .ok()?;
    let millis = reply.first()?.as_u64()?;
    Some(std::time::Duration::from_millis(millis))
}

struct Inhibitor {
    name: &'static str,
    path: &'static str,
    interface: &'static str,
}

const SCREEN_SAVER: Inhibitor = Inhibitor {
    name: "org.freedesktop.ScreenSaver",
    path: "/org/freedesktop/ScreenSaver",
    interface: "org.freedesktop.ScreenSaver",
};
const POWER_MANAGEMENT: Inhibitor = Inhibitor {
    name: "org.freedesktop.PowerManagement",
    path: "/org/freedesktop/PowerManagement/Inhibit",
    interface: "org.freedesktop.PowerManagement.Inhibit",
};

fn through_portal(
    connection: &Connection,
    awake: Awake,
    reason: &str,
    window: &str,
) -> Option<KeepAwake> {
    let flags = match awake {
        Awake::System => SUSPEND,
        Awake::Display => SUSPEND | IDLE,
    };
    let options = Value::vardict([
        ("handle_token", Value::from(portal::token())),
        ("reason", Value::from(reason)),
    ]);
    let reply = connection
        .call_method(
            portal::DESKTOP,
            portal::PATH,
            "org.freedesktop.portal.Inhibit",
            "Inhibit",
            &[Value::from(window), Value::from(flags), options],
        )
        .ok()?;
    let handle = reply.first()?.as_str()?.to_owned();
    let connection = connection.clone();
    Some(KeepAwake::new(move || {
        let _ = connection.call_method(
            portal::DESKTOP,
            &handle,
            "org.freedesktop.portal.Request",
            "Close",
            &[],
        );
    }))
}

impl Inhibitor {
    fn hold(
        &'static self,
        connection: &Connection,
        application: &str,
        reason: &str,
    ) -> Option<KeepAwake> {
        let reply = connection
            .call_method(
                self.name,
                self.path,
                self.interface,
                "Inhibit",
                &[Value::from(application), Value::from(reason)],
            )
            .ok()?;
        let cookie = reply.first()?.as_u32()?;
        let connection = connection.clone();
        Some(KeepAwake::new(move || {
            let _ = connection.call_method(
                self.name,
                self.path,
                self.interface,
                "UnInhibit",
                &[Value::from(cookie)],
            );
        }))
    }
}

pub(crate) fn keep_awake(
    connection: &Connection,
    awake: Awake,
    reason: &str,
    window: &str,
    application: &str,
) -> Option<KeepAwake> {
    let services: &[&'static Inhibitor] = match awake {
        Awake::System => &[&POWER_MANAGEMENT, &SCREEN_SAVER],
        Awake::Display => &[&SCREEN_SAVER],
    };
    through_portal(connection, awake, reason, window).or_else(|| {
        services
            .iter()
            .find_map(|service| service.hold(connection, application, reason))
    })
}

pub(crate) struct SleepWatch {
    connection: Connection,
    signals: Subscription,
}

impl SleepWatch {
    pub(crate) fn new(system_bus: &Connection) -> Result<Self, Error> {
        let signals = system_bus.subscribe(
            MatchRule::signal()
                .sender(LOGIN)
                .path("/org/freedesktop/login1")
                .interface("org.freedesktop.login1.Manager")
                .member("PrepareForSleep"),
        )?;
        Ok(Self {
            connection: system_bus.clone(),
            signals,
        })
    }

    pub(crate) fn connection(&self) -> &Connection {
        &self.connection
    }

    pub(crate) fn take_events(&self) -> Vec<DesktopEvent> {
        self.signals
            .take()
            .iter()
            .filter_map(|signal| signal.args().ok()?.first()?.as_bool())
            .map(|sleeping| {
                if sleeping {
                    DesktopEvent::Sleeping
                } else {
                    DesktopEvent::Woke
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sys(name: &str, files: &[(&str, &str)]) -> PowerState {
        let root =
            std::env::temp_dir().join(format!("choscorui-power-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (path, text) in files {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, format!("{text}\n")).unwrap();
        }
        let state = state_in(&root);
        let _ = fs::remove_dir_all(&root);
        state
    }

    #[test]
    fn a_desktop_has_no_battery() {
        let state = sys(
            "desktop",
            &[
                ("class/power_supply/mouse/type", "Battery"),
                ("class/power_supply/mouse/scope", "Device"),
                ("class/power_supply/mouse/capacity", "15"),
            ],
        );
        assert_eq!(state, PowerState::default());
    }

    #[test]
    fn a_laptop_follows_its_adapter() {
        let laptop = |online: &str, status: &str| {
            sys(
                "laptop",
                &[
                    ("class/power_supply/AC/type", "Mains"),
                    ("class/power_supply/AC/online", online),
                    ("class/power_supply/BAT0/type", "Battery"),
                    ("class/power_supply/BAT0/capacity", "40"),
                    ("class/power_supply/BAT0/status", status),
                    ("class/power_supply/BAT1/type", "Battery"),
                    ("class/power_supply/BAT1/capacity", "80"),
                    ("class/power_supply/BAT1/status", "Not charging"),
                    ("firmware/acpi/platform_profile", "low-power"),
                ],
            )
        };
        let away = laptop("0", "Discharging");
        assert!(away.on_battery && !away.charging && away.low_power);
        assert!((away.charge.unwrap() - 0.6).abs() < 1e-9);
        let docked = laptop("1", "Charging");
        assert!(!docked.on_battery && docked.charging);
    }
}
