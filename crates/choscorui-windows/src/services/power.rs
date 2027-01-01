use crate::ffi::power::{
    PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND, SYSTEM_POWER_STATUS, SleepNotices, WM_POWERBROADCAST,
};
use crate::ffi::window::{Handler, Hwnd, Message, create_message_window};
use choscorui_core::{DesktopEvent, PowerState};
use std::cell::RefCell;
use std::rc::Rc;

const ON_BATTERY: u8 = 0;
const CHARGING: u8 = 8;
const NO_BATTERY: u8 = 128;
const UNKNOWN: u8 = 255;
const SAVER: u8 = 1;

pub(super) fn state(status: &SYSTEM_POWER_STATUS) -> PowerState {
    let battery = status.BatteryFlag == UNKNOWN || status.BatteryFlag & NO_BATTERY == 0;
    PowerState {
        on_battery: battery && status.ACLineStatus == ON_BATTERY,
        charge: (battery && status.BatteryLifePercent <= 100)
            .then(|| f64::from(status.BatteryLifePercent) / 100.0),
        charging: status.BatteryFlag != UNKNOWN && status.BatteryFlag & CHARGING != 0,
        low_power: status.SystemStatusFlag & SAVER != 0,
    }
}

type Events = Rc<RefCell<Vec<DesktopEvent>>>;

struct Receiver(Events);

impl Handler for Receiver {
    fn message(&self, _window: Hwnd, message: &Message) -> Option<isize> {
        if message.id != WM_POWERBROADCAST {
            return None;
        }
        match message.wparam {
            PBT_APMSUSPEND => self.0.borrow_mut().push(DesktopEvent::Sleeping),
            PBT_APMRESUMEAUTOMATIC => self.0.borrow_mut().push(DesktopEvent::Woke),
            _ => {}
        }
        Some(1)
    }
}

pub(super) struct SleepWatch {
    window: Hwnd,
    notices: Option<SleepNotices>,
}

impl SleepWatch {
    pub(super) fn new(events: &Events) -> Option<Self> {
        let window = create_message_window(Rc::new(Receiver(Rc::clone(events))))?;
        Some(Self {
            window,
            notices: SleepNotices::new(window),
        })
    }
}

impl Drop for SleepWatch {
    fn drop(&mut self) {
        self.notices = None;
        self.window.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi::window::dispatch_waiting_message;

    #[test]
    fn the_power_state_follows_the_battery() {
        let status = |line, flag, percent, saver| SYSTEM_POWER_STATUS {
            ACLineStatus: line,
            BatteryFlag: flag,
            BatteryLifePercent: percent,
            SystemStatusFlag: saver,
            ..SYSTEM_POWER_STATUS::default()
        };
        let desktop = state(&status(1, NO_BATTERY, UNKNOWN, 0));
        assert_eq!(desktop, PowerState::default());
        let unplugged = state(&status(0, 2, 20, 1));
        assert_eq!(
            unplugged,
            PowerState {
                on_battery: true,
                charge: Some(0.2),
                charging: false,
                low_power: true,
            }
        );
        assert!(state(&status(1, CHARGING, 90, 0)).charging);
        assert_eq!(
            state(&status(UNKNOWN, UNKNOWN, UNKNOWN, 0)),
            PowerState::default()
        );
    }

    #[test]
    fn sleep_messages_become_events() {
        let events = Events::default();
        let watch = SleepWatch::new(&events).unwrap();
        for change in [PBT_APMSUSPEND, 0xA, PBT_APMRESUMEAUTOMATIC] {
            assert!(watch.window.post(WM_POWERBROADCAST, change, 0));
        }
        while dispatch_waiting_message() {}
        assert_eq!(
            *events.borrow(),
            [DesktopEvent::Sleeping, DesktopEvent::Woke]
        );
    }
}
