use crate::ffi::x11::{
    Bytes, XCB_CLIENT_MESSAGE, XCB_INPUT_DEVICE_CLASS_TYPE_SCROLL,
    XCB_INPUT_DEVICE_CLASS_TYPE_VALUATOR, XCB_INPUT_SCROLL_TYPE_VERTICAL,
    XCB_RENDER_PICT_TYPE_DIRECT, XCB_UNMAP_NOTIFY,
};
use crate::native::types::ResizeEdge;
use crate::x11_scale::Monitor;
use choscorui_core::{Point, PointerButton, Rect, Size};
use std::collections::HashMap;

pub(crate) const POINTS_PER_SCROLL_INCREMENT: f64 = 15.0;

const US_POSITION: u32 = 1;
const US_SIZE: u32 = 2;
const P_MIN_SIZE: u32 = 16;
const P_MAX_SIZE: u32 = 32;
const P_WIN_GRAVITY: u32 = 512;
const NORTH_WEST: u32 = 1;

pub(crate) fn xft_scale(resources: &str) -> Option<f64> {
    resources
        .lines()
        .find_map(|line| line.strip_prefix("Xft.dpi:"))
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|dpi| dpi.is_finite() && *dpi > 0.0)
        .map(|dpi| dpi / 96.0)
}

pub(crate) fn monitors(reply: &Bytes) -> Vec<Monitor> {
    let count = reply.u32(12);
    let mut offset = 32;
    let mut monitors = Vec::new();
    for _ in 0..count {
        let outputs = usize::from(reply.u16(offset + 6));
        let (width, height) = (reply.u16(offset + 12), reply.u16(offset + 14));
        if width > 0 && height > 0 {
            monitors.push(Monitor {
                name: reply.u32(offset),
                rect: Rect::new(
                    Point::new(
                        f64::from(reply.i16(offset + 8)),
                        f64::from(reply.i16(offset + 10)),
                    ),
                    Size::new(f64::from(width), f64::from(height)),
                ),
                millimeters: (reply.u32(offset + 16), reply.u32(offset + 20)),
                primary: reply.u8(offset + 4) != 0,
            });
        }
        offset += 24 + outputs * 4;
    }
    monitors
}

pub(crate) fn place_popup(anchor: Rect, size: Size, monitors: &[Rect]) -> Point {
    let center = anchor.center();
    let monitor = monitors
        .iter()
        .find(|monitor| {
            (monitor.min_x()..monitor.max_x()).contains(&center.x)
                && (monitor.min_y()..monitor.max_y()).contains(&center.y)
        })
        .or_else(|| monitors.first())
        .copied();
    let x = anchor.min_x();
    let y = anchor.max_y();
    let Some(monitor) = monitor else {
        return Point::new(x, y);
    };
    let axis = |start: f64, flipped: f64, length: f64, (low, high): (f64, f64)| {
        let start = if start + length > high && flipped >= low {
            flipped
        } else {
            start
        };
        start.min(high - length).max(low)
    };
    Point::new(
        axis(
            x,
            anchor.max_x() - size.width,
            size.width,
            (monitor.min_x(), monitor.max_x()),
        ),
        axis(
            y,
            anchor.min_y() - size.height,
            size.height,
            (monitor.min_y(), monitor.max_y()),
        ),
    )
}

pub(crate) fn argb32_format(reply: &Bytes) -> Option<u32> {
    let count = reply.u32(8) as usize;
    (0..count).map(|index| 32 + index * 28).find_map(|at| {
        let direct = reply.u8(at + 4) == XCB_RENDER_PICT_TYPE_DIRECT && reply.u8(at + 5) == 32;
        let channels = [(at + 8, 16), (at + 12, 8), (at + 16, 0), (at + 20, 24)]
            .iter()
            .all(|&(offset, shift)| reply.u16(offset) == shift && reply.u16(offset + 2) == 0xff);
        (direct && channels).then(|| reply.u32(at))
    })
}

pub(crate) fn size_hints(
    minimum: (u32, u32),
    maximum: Option<(u32, u32)>,
    placed: bool,
) -> [u32; 18] {
    let mut hints = [0u32; 18];
    hints[0] = P_MIN_SIZE | P_WIN_GRAVITY | if placed { US_POSITION | US_SIZE } else { 0 };
    hints[5] = minimum.0;
    hints[6] = minimum.1;
    if let Some(maximum) = maximum {
        hints[0] |= P_MAX_SIZE;
        hints[7] = maximum.0;
        hints[8] = maximum.1;
    }
    hints[17] = NORTH_WEST;
    hints
}

pub(crate) fn client_message(window: u32, kind: u32, data: [u32; 5]) -> [u8; 32] {
    let mut event = [0u8; 32];
    event[0] = XCB_CLIENT_MESSAGE;
    event[1] = 32;
    event[4..8].copy_from_slice(&window.to_ne_bytes());
    event[8..12].copy_from_slice(&kind.to_ne_bytes());
    for (index, value) in data.iter().enumerate() {
        let at = 12 + index * 4;
        event[at..at + 4].copy_from_slice(&value.to_ne_bytes());
    }
    event
}

pub(crate) fn unmapped(root: u32, window: u32) -> [u8; 32] {
    let mut event = [0u8; 32];
    event[0] = XCB_UNMAP_NOTIFY;
    event[4..8].copy_from_slice(&root.to_ne_bytes());
    event[8..12].copy_from_slice(&window.to_ne_bytes());
    event
}

pub(crate) fn moveresize_direction(edge: ResizeEdge) -> u32 {
    match edge {
        ResizeEdge::TopLeft => 0,
        ResizeEdge::Top => 1,
        ResizeEdge::TopRight => 2,
        ResizeEdge::Right => 3,
        ResizeEdge::BottomRight => 4,
        ResizeEdge::Bottom => 5,
        ResizeEdge::BottomLeft => 6,
        ResizeEdge::Left => 7,
    }
}

pub(crate) const MOVERESIZE_MOVE: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Button {
    Press(PointerButton),
    Wheel(Point),
}

pub(crate) fn button(number: u32) -> Button {
    match number {
        1 => Button::Press(PointerButton::Primary),
        2 => Button::Press(PointerButton::Middle),
        3 => Button::Press(PointerButton::Secondary),
        4 => Button::Wheel(Point::new(0.0, -1.0)),
        5 => Button::Wheel(Point::new(0.0, 1.0)),
        6 => Button::Wheel(Point::new(-1.0, 0.0)),
        7 => Button::Wheel(Point::new(1.0, 0.0)),
        number => Button::Press(PointerButton::Other(
            usize::try_from(number - 5).unwrap_or(3),
        )),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ScrollClass {
    number: u16,
    vertical: bool,
    increment: f64,
}

#[derive(Debug, Default)]
pub(crate) struct Scrolling {
    classes: HashMap<u16, Vec<ScrollClass>>,
    values: HashMap<(u16, u16), f64>,
}

impl Scrolling {
    pub(crate) fn from_reply(reply: &Bytes) -> Self {
        let mut scrolling = Self::default();
        let count = reply.u16(8);
        let mut at = 32;
        for _ in 0..count {
            let device = reply.u16(at);
            let classes = reply.u16(at + 6);
            let name = usize::from(reply.u16(at + 8));
            at += 12 + name.div_ceil(4) * 4;
            let mut values = Vec::new();
            for _ in 0..classes {
                let kind = reply.u16(at);
                let length = usize::from(reply.u16(at + 2)) * 4;
                if length == 0 {
                    return scrolling;
                }
                let number = reply.u16(at + 6);
                if kind == XCB_INPUT_DEVICE_CLASS_TYPE_SCROLL {
                    let increment = reply.fp3232(at + 16);
                    if increment != 0.0 {
                        scrolling
                            .classes
                            .entry(device)
                            .or_default()
                            .push(ScrollClass {
                                number,
                                vertical: reply.u16(at + 8) == XCB_INPUT_SCROLL_TYPE_VERTICAL,
                                increment,
                            });
                    }
                } else if kind == XCB_INPUT_DEVICE_CLASS_TYPE_VALUATOR {
                    values.push((number, reply.fp3232(at + 28)));
                }
                at += length;
            }
            for (number, value) in values {
                scrolling.values.insert((device, number), value);
            }
        }
        scrolling
    }

    pub(crate) fn motion(&mut self, device: u16, valuators: &[(u16, f64)]) -> Option<Point> {
        let classes = self.classes.get(&device)?;
        let mut delta = Point::new(0.0, 0.0);
        for &(number, value) in valuators {
            let Some(class) = classes.iter().find(|class| class.number == number) else {
                continue;
            };
            if let Some(last) = self.values.insert((device, number), value) {
                let steps = (value - last) / class.increment;
                if class.vertical {
                    delta.y += steps;
                } else {
                    delta.x += steps;
                }
            }
        }
        (delta.x != 0.0 || delta.y != 0.0).then_some(delta)
    }
}

pub(crate) fn valuators(event: &Bytes) -> Vec<(u16, f64)> {
    let buttons = usize::from(event.u16(48)) * 4;
    let words = usize::from(event.u16(50));
    let mask = 80 + buttons;
    let mut values = mask + words * 4;
    let mut result = Vec::new();
    for word in 0..words {
        let bits = event.u32(mask + word * 4);
        for bit in 0..32 {
            if bits & (1 << bit) != 0 {
                let number = u16::try_from(word * 32 + bit).unwrap_or(u16::MAX);
                result.push((number, event.fp3232(values)));
                values += 8;
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(bytes: &mut Vec<u8>, at: usize, value: &[u8]) {
        if bytes.len() < at + value.len() {
            bytes.resize(at + value.len(), 0);
        }
        bytes[at..at + value.len()].copy_from_slice(value);
    }

    #[test]
    fn xft_dpi_sets_the_scale() {
        assert_eq!(xft_scale("Xft.antialias:\t1\nXft.dpi:\t144\n"), Some(1.5));
        assert_eq!(xft_scale("Xft.dpi: none"), None);
        assert_eq!(xft_scale("Xft.dpi: 0"), None);
        assert_eq!(xft_scale(""), None);
    }

    #[test]
    fn monitors_skip_their_outputs() {
        let mut reply = vec![0u8; 32];
        put(&mut reply, 12, &2u32.to_ne_bytes());
        put(&mut reply, 32 + 6, &1u16.to_ne_bytes());
        put(&mut reply, 32 + 12, &1280u16.to_ne_bytes());
        put(&mut reply, 32 + 14, &800u16.to_ne_bytes());
        put(&mut reply, 32 + 16, &339u32.to_ne_bytes());
        put(&mut reply, 32 + 20, &212u32.to_ne_bytes());
        put(&mut reply, 32 + 4, &[1]);
        put(&mut reply, 60 + 8, &1280i16.to_ne_bytes());
        put(&mut reply, 60 + 12, &640u16.to_ne_bytes());
        put(&mut reply, 60 + 14, &480u16.to_ne_bytes());
        put(&mut reply, 60 + 23, &[0]);
        assert_eq!(
            monitors(&Bytes::from(reply)),
            vec![
                Monitor {
                    name: 0,
                    rect: Rect::new(Point::new(0.0, 0.0), Size::new(1280.0, 800.0)),
                    millimeters: (339, 212),
                    primary: true,
                },
                Monitor {
                    name: 0,
                    rect: Rect::new(Point::new(1280.0, 0.0), Size::new(640.0, 480.0)),
                    millimeters: (0, 0),
                    primary: false,
                },
            ]
        );
    }

    #[test]
    fn popups_open_below_the_anchor_then_flip_and_slide() {
        let screens = [
            Rect::from_xywh(0.0, 0.0, 1280.0, 800.0),
            Rect::from_xywh(1280.0, 0.0, 640.0, 480.0),
        ];
        let size = Size::new(200.0, 300.0);
        let anchor = |x, y| Rect::from_xywh(x, y, 1.0, 1.0);
        assert_eq!(
            place_popup(anchor(100.0, 50.0), size, &screens),
            Point::new(100.0, 51.0)
        );
        assert_eq!(
            place_popup(anchor(100.0, 700.0), size, &screens),
            Point::new(100.0, 400.0)
        );
        assert_eq!(
            place_popup(anchor(1200.0, 50.0), size, &screens),
            Point::new(1001.0, 51.0)
        );
        assert_eq!(
            place_popup(anchor(1300.0, 250.0), size, &screens),
            Point::new(1300.0, 180.0)
        );
        assert_eq!(
            place_popup(anchor(50.0, 50.0), Size::new(1300.0, 10.0), &screens),
            Point::new(0.0, 51.0)
        );
        assert_eq!(
            place_popup(anchor(5.0, 6.0), size, &[]),
            Point::new(5.0, 7.0)
        );
    }

    #[test]
    fn the_argb32_format_is_found_by_its_channels() {
        let mut reply = vec![0u8; 32];
        put(&mut reply, 8, &2u32.to_ne_bytes());
        put(&mut reply, 32, &7u32.to_ne_bytes());
        put(&mut reply, 36, &[1, 24]);
        let at = 60;
        put(&mut reply, at, &9u32.to_ne_bytes());
        put(&mut reply, at + 4, &[1, 32]);
        for (offset, shift) in [(8, 16u16), (12, 8), (16, 0), (20, 24)] {
            put(&mut reply, at + offset, &shift.to_ne_bytes());
            put(&mut reply, at + offset + 2, &0xffu16.to_ne_bytes());
        }
        put(&mut reply, at + 27, &[0]);
        assert_eq!(argb32_format(&Bytes::from(reply)), Some(9));
    }

    #[test]
    fn hints_hold_the_limits_and_the_gravity() {
        let hints = size_hints((200, 100), None, false);
        assert_eq!(hints[0], P_MIN_SIZE | P_WIN_GRAVITY);
        assert_eq!((hints[5], hints[6], hints[17]), (200, 100, NORTH_WEST));
        let hints = size_hints((1, 1), Some((300, 200)), true);
        assert_eq!(hints[0] & US_POSITION, US_POSITION);
        assert_eq!(hints[0] & P_MAX_SIZE, P_MAX_SIZE);
        assert_eq!((hints[7], hints[8]), (300, 200));
    }

    #[test]
    fn buttons_map_to_presses_and_wheel_lines() {
        assert_eq!(button(1), Button::Press(PointerButton::Primary));
        assert_eq!(button(2), Button::Press(PointerButton::Middle));
        assert_eq!(button(3), Button::Press(PointerButton::Secondary));
        assert_eq!(button(5), Button::Wheel(Point::new(0.0, 1.0)));
        assert_eq!(button(8), Button::Press(PointerButton::Other(3)));
    }

    #[test]
    fn client_messages_hold_their_data() {
        let event = client_message(5, 7, [1, 2, 3, 4, 5]);
        let bytes = Bytes::from(event.to_vec());
        assert_eq!((bytes.u8(0), bytes.u8(1)), (XCB_CLIENT_MESSAGE, 32));
        assert_eq!((bytes.u32(4), bytes.u32(8), bytes.u32(28)), (5, 7, 5));
    }

    fn device_reply() -> Bytes {
        let mut reply = vec![0u8; 32];
        put(&mut reply, 8, &1u16.to_ne_bytes());
        let at = 32;
        put(&mut reply, at, &2u16.to_ne_bytes());
        put(&mut reply, at + 6, &2u16.to_ne_bytes());
        put(&mut reply, at + 8, &5u16.to_ne_bytes());
        put(&mut reply, at + 12, b"mouse\0\0\0");
        let valuator = at + 20;
        put(
            &mut reply,
            valuator,
            &XCB_INPUT_DEVICE_CLASS_TYPE_VALUATOR.to_ne_bytes(),
        );
        put(&mut reply, valuator + 2, &11u16.to_ne_bytes());
        put(&mut reply, valuator + 6, &3u16.to_ne_bytes());
        put(&mut reply, valuator + 28, &240i32.to_ne_bytes());
        let scroll = valuator + 44;
        put(
            &mut reply,
            scroll,
            &XCB_INPUT_DEVICE_CLASS_TYPE_SCROLL.to_ne_bytes(),
        );
        put(&mut reply, scroll + 2, &6u16.to_ne_bytes());
        put(&mut reply, scroll + 6, &3u16.to_ne_bytes());
        put(
            &mut reply,
            scroll + 8,
            &XCB_INPUT_SCROLL_TYPE_VERTICAL.to_ne_bytes(),
        );
        put(&mut reply, scroll + 16, &120i32.to_ne_bytes());
        put(&mut reply, scroll + 23, &[0]);
        Bytes::from(reply)
    }

    #[test]
    fn scroll_valuators_turn_into_increments() {
        let mut scrolling = Scrolling::from_reply(&device_reply());
        assert_eq!(scrolling.motion(3, &[(3, 360.0)]), None);
        assert_eq!(
            scrolling.motion(2, &[(3, 360.0)]),
            Some(Point::new(0.0, 1.0))
        );
        assert_eq!(
            scrolling.motion(2, &[(3, 300.0)]),
            Some(Point::new(0.0, -0.5))
        );
        assert_eq!(scrolling.motion(2, &[(0, 10.0)]), None);
    }

    #[test]
    fn valuators_follow_the_mask() {
        let mut event = vec![0u8; 80];
        put(&mut event, 48, &1u16.to_ne_bytes());
        put(&mut event, 50, &1u16.to_ne_bytes());
        put(&mut event, 84, &0b1010u32.to_ne_bytes());
        put(&mut event, 88, &5i32.to_ne_bytes());
        put(&mut event, 92, &0x8000_0000u32.to_ne_bytes());
        put(&mut event, 96, &(-2i32).to_ne_bytes());
        put(&mut event, 100, &0u32.to_ne_bytes());
        assert_eq!(valuators(&Bytes::from(event)), vec![(1, 5.5), (3, -2.0)]);
    }
}
