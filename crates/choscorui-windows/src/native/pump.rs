use super::taskbar::Taskbar;
use super::types::Error;
use crate::ffi::com::Apartment;
use crate::ffi::fiber::{self, Coroutine};
use crate::ffi::system::PreciseTimer;
use crate::ffi::window::{
    Handler, Hwnd, Message, WM_APP, WM_TIMER, create_message_window, dispatch_waiting_message,
};
use std::cell::{Cell, OnceCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

const WAKE: u32 = WM_APP + 1;
const MODAL_TIMER: usize = 1;
const MODAL_FRAME: u32 = 10;
const SLICE: Duration = Duration::from_millis(8);
const LAST_TURNS: usize = 100;

pub(super) struct Pump {
    pub(super) taskbar: Taskbar,
    timer: PreciseTimer,
    wake: Cell<Hwnd>,
    turns: OnceCell<Coroutine>,
    timeout: Cell<Duration>,
    handled: Cell<bool>,
    modal: Cell<u32>,
    dragging: Cell<bool>,
    closing: Cell<bool>,
    _apartment: Apartment,
}

struct Wakes(Weak<Pump>);

impl Handler for Wakes {
    fn message(&self, _window: Hwnd, message: &Message) -> Option<isize> {
        if message.id != WAKE {
            return None;
        }
        if let Some(pump) = self.0.upgrade() {
            pump.breathe();
        }
        Some(0)
    }
}

#[derive(Clone, Copy)]
pub(super) struct WakeHandle(Hwnd);

impl WakeHandle {
    pub(super) fn wake(self) {
        self.0.post(WAKE, 0, 0);
    }
}

impl Pump {
    pub(super) fn new() -> Result<Rc<Self>, Error> {
        let apartment = Apartment::enter();
        let pump = Rc::new(Self {
            taskbar: Taskbar::new(),
            timer: PreciseTimer::new().ok_or(Error::Window("a timer"))?,
            wake: Cell::default(),
            turns: OnceCell::new(),
            timeout: Cell::new(Duration::ZERO),
            handled: Cell::new(false),
            modal: Cell::new(0),
            dragging: Cell::new(false),
            closing: Cell::new(false),
            _apartment: apartment,
        });
        let window = create_message_window(Rc::new(Wakes(Rc::downgrade(&pump))))
            .ok_or(Error::Window("the message window"))?;
        pump.wake.set(window);
        let inner = Rc::downgrade(&pump);
        let turns = Coroutine::new(move || {
            while let Some(pump) = inner.upgrade().filter(|pump| !pump.closing.get()) {
                pump.turn();
                drop(pump);
                fiber::suspend();
            }
        })
        .ok_or(Error::Window("the event loop"))?;
        let _ = pump.turns.set(turns);
        Ok(pump)
    }

    pub(super) fn waker(&self) -> WakeHandle {
        WakeHandle(self.wake.get())
    }

    pub(super) fn window(&self) -> Hwnd {
        self.wake.get()
    }

    fn turn(&self) {
        self.timer.wait_for_message(self.timeout.get());
        let end = Instant::now() + SLICE;
        while dispatch_waiting_message() {
            self.handled.set(true);
            if self.closing.get() || Instant::now() >= end {
                break;
            }
        }
    }

    pub(super) fn run(&self, timeout: Duration) -> bool {
        self.timeout.set(timeout);
        self.handled.set(false);
        if let Some(turns) = self.turns.get() {
            turns.resume();
        }
        self.handled.get()
    }

    pub(super) fn modal<T>(&self, window: Hwnd, run: impl FnOnce() -> T) -> T {
        self.modal.set(self.modal.get() + 1);
        window.start_timer(MODAL_TIMER, MODAL_FRAME);
        let result = run();
        self.modal.set(self.modal.get() - 1);
        if self.modal.get() == 0 {
            window.stop_timer(MODAL_TIMER);
        }
        result
    }

    pub(super) fn drag(&self, window: Hwnd, run: impl FnOnce() -> u32) -> u32 {
        self.dragging.set(true);
        let effect = self.modal(window, run);
        self.dragging.set(false);
        effect
    }

    pub(super) fn is_dragging(&self) -> bool {
        self.dragging.get()
    }

    pub(super) fn is_modal(&self) -> bool {
        self.modal.get() > 0
    }

    pub(super) fn is_modal_timer(message: &Message) -> bool {
        message.id == WM_TIMER && message.wparam == MODAL_TIMER
    }

    pub(super) fn breathe(&self) {
        if self.is_modal() && !self.closing.get() {
            self.handled.set(true);
            fiber::suspend();
        }
    }

    pub(super) fn close(&self) {
        self.closing.set(true);
        self.timeout.set(Duration::ZERO);
        if let Some(turns) = self.turns.get() {
            for _ in 0..LAST_TURNS {
                if turns.is_finished() {
                    break;
                }
                turns.resume();
            }
        }
        self.wake.get().destroy();
    }
}
