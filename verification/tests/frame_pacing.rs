#[path = "../../crates/choscorui-macos/src/address_map.rs"]
mod address_map;
#[path = "../../crates/choscorui-macos/src/metal/pacing.rs"]
mod pacing;

use choscorui_verification::traces;
use pacing::{DRAWABLES, DisplayLink, Frame, FrameTable, STALLED, WindowFrames};
use std::collections::BTreeSet;
use std::time::Duration;

const WINDOW: usize = 1;
const OTHER_WINDOW: usize = 2;
const OTHER_ADDRESS: usize = 99;

struct Display {
    submitted: FrameTable<usize>,
    unpresented: FrameTable<usize>,
    held: BTreeSet<usize>,
    pending: bool,
    visible: bool,
    link: DisplayLink,
    since_commit: Option<Duration>,
    wanted: usize,
    committed: usize,
}

impl Display {
    fn new() -> Self {
        let display = Self {
            submitted: FrameTable::default(),
            unpresented: FrameTable::default(),
            held: BTreeSet::new(),
            pending: true,
            visible: false,
            link: DisplayLink::Paused,
            since_commit: None,
            wanted: 1,
            committed: 0,
        };
        display.submitted.insert(OTHER_ADDRESS, OTHER_WINDOW, 0);
        display.unpresented.insert(OTHER_ADDRESS, OTHER_WINDOW, 0);
        display
    }

    fn drive(&mut self, address: usize) {
        let frames = WindowFrames {
            owner: WINDOW,
            submitted: &self.submitted,
            unpresented: &self.unpresented,
        };
        let mut drawn = false;
        let render = || {
            if frames.holds_every_drawable() || self.held.len() >= DRAWABLES {
                return Frame::NoDrawable;
            }
            drawn = true;
            self.held.insert(address);
            self.submitted.insert(address, WINDOW, self.wanted);
            self.unpresented.insert(address, WINDOW, self.wanted);
            Frame::Presented
        };
        self.link = frames
            .drive(&mut self.pending, self.visible, self.since_commit, render)
            .expect("no frame fails");
        assert_eq!(
            drawn,
            address != 0,
            "the model and the code disagree on drawing"
        );
        if drawn {
            self.committed = self.wanted;
            self.since_commit = Some(Duration::ZERO);
        }
    }

    fn apply(&mut self, action: &str, address: usize) {
        match action {
            "request" => {
                self.wanted += 1;
                self.pending = true;
                self.drive(address);
            }
            "refresh" => self.drive(address),
            "show" => {
                self.visible = true;
                self.drive(address);
            }
            "hide" => {
                self.visible = false;
                self.drive(address);
            }
            "complete" => assert!(self.submitted.take(address).is_some()),
            "present" => {
                self.held.remove(&address);
                self.unpresented.take(address);
            }
            "lose" => {
                self.held.remove(&address);
            }
            "stall" => self.since_commit = Some(STALLED),
            _ => panic!("unknown action {action}"),
        }
    }

    fn observe(&self) -> String {
        let flag = |value| if value { "TRUE" } else { "FALSE" };
        let others = 1;
        format!(
            "{} {} {} {} {}",
            flag(self.pending),
            flag(self.link == DisplayLink::Running),
            self.submitted.count(|_| true) - others,
            self.unpresented.count(|_| true) - others,
            self.committed
        )
    }
}

#[test]
fn metal_frame_pacing_follows_the_tla_model() {
    let mut replayed = 0;
    for line in traces("frame_pacing.txt") {
        let mut display = Display::new();
        for step in line.split_terminator(';') {
            let mut words = step.splitn(3, ' ');
            let action = words.next().unwrap();
            let address = words.next().unwrap().parse().unwrap();
            display.apply(action, address);
            assert_eq!(display.observe(), words.next().unwrap(), "{line}");
        }
        replayed += 1;
    }
    assert!(replayed > 100_000, "only {replayed} traces");
}

#[test]
fn a_failed_frame_gives_up_the_metal_window() {
    let display = Display::new();
    let frames = WindowFrames {
        owner: WINDOW,
        submitted: &display.submitted,
        unpresented: &display.unpresented,
    };
    let mut pending = true;
    let link = frames.drive(&mut pending, true, None, || Frame::Failed);
    assert_eq!(link, None);
}
