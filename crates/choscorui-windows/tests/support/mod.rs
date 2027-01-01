use choscorui_core::Point;
use choscorui_windows::Window;

const MOVE: u32 = 1;
const LEFT_DOWN: u32 = 2;
const LEFT_UP: u32 = 4;

#[link(name = "user32")]
#[allow(unsafe_code, reason = "a real drag needs the input of the system")]
unsafe extern "system" {
    safe fn SetCursorPos(x: i32, y: i32) -> i32;
    safe fn mouse_event(flags: u32, x: u32, y: u32, data: u32, extra: usize);
}

pub struct Hand;

impl Hand {
    pub fn move_to(&self, at: Point) {
        SetCursorPos(at.x as i32, at.y as i32);
        mouse_event(MOVE, 0, 0, 0, 0);
    }

    pub fn press_at(&self, at: Point) {
        self.move_to(at);
        mouse_event(LEFT_DOWN, 0, 0, 0, 0);
    }

    pub fn release(&self) {
        mouse_event(LEFT_UP, 0, 0, 0, 0);
    }
}

pub fn center(window: &Window) -> Point {
    let (frame, scale) = (window.state().frame, window.backing_scale_factor());
    Point::new(
        (frame.origin.x + frame.size.width / 2.0) * scale,
        (frame.origin.y + frame.size.height / 2.0) * scale,
    )
}
