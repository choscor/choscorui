use choscorui_core::{Point, PointerButton, PointerEvent};

#[derive(Debug, Default)]
pub(crate) struct TouchPointer {
    primary: Option<(u32, Point)>,
}

impl TouchPointer {
    pub(crate) fn down(&mut self, id: u32, position: Point) -> Option<PointerEvent> {
        if self.primary.is_some() {
            return None;
        }
        self.primary = Some((id, position));
        Some(PointerEvent::Down {
            position,
            button: PointerButton::Primary,
        })
    }

    pub(crate) fn motion(&mut self, id: u32, position: Point) -> Option<PointerEvent> {
        let (primary, latest) = self.primary.as_mut()?;
        if *primary != id || *latest == position {
            return None;
        }
        *latest = position;
        Some(PointerEvent::Move { position })
    }

    pub(crate) fn up(&mut self, id: u32) -> Option<PointerEvent> {
        match self.primary {
            Some((primary, position)) if primary == id => {
                self.primary = None;
                Some(PointerEvent::Up {
                    position,
                    button: PointerButton::Primary,
                })
            }
            _ => None,
        }
    }

    pub(crate) fn cancel(&mut self) -> Option<PointerEvent> {
        self.primary.take()?;
        Some(PointerEvent::Up {
            position: cancelled_position(),
            button: PointerButton::Primary,
        })
    }

    pub(crate) fn is_down(&self) -> bool {
        self.primary.is_some()
    }
}

fn cancelled_position() -> Point {
    Point::new(-1.0e9, -1.0e9)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRIMARY: PointerButton = PointerButton::Primary;

    fn at(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn a_touch_sequence_is_a_press_a_drag_and_a_release() {
        let mut touch = TouchPointer::default();
        assert_eq!(
            touch.down(7, at(10.0, 20.0)),
            Some(PointerEvent::Down {
                position: at(10.0, 20.0),
                button: PRIMARY,
            })
        );
        assert!(touch.is_down());
        assert_eq!(
            touch.motion(7, at(12.0, 21.0)),
            Some(PointerEvent::Move {
                position: at(12.0, 21.0),
            })
        );
        assert_eq!(touch.motion(7, at(12.0, 21.0)), None, "no change");
        assert_eq!(
            touch.up(7),
            Some(PointerEvent::Up {
                position: at(12.0, 21.0),
                button: PRIMARY,
            })
        );
        assert!(!touch.is_down());
        assert_eq!(touch.up(7), None, "the sequence ended");
        assert_eq!(touch.motion(7, at(1.0, 1.0)), None);
    }

    #[test]
    fn only_the_first_touch_point_drives_the_pointer() {
        let mut touch = TouchPointer::default();
        assert!(touch.down(1, at(5.0, 5.0)).is_some());
        assert_eq!(touch.down(2, at(50.0, 50.0)), None, "a second finger");
        assert_eq!(touch.motion(2, at(60.0, 60.0)), None);
        assert_eq!(touch.up(2), None);
        assert_eq!(
            touch.up(1),
            Some(PointerEvent::Up {
                position: at(5.0, 5.0),
                button: PRIMARY,
            })
        );
        assert_eq!(touch.motion(2, at(70.0, 70.0)), None);
        assert!(
            touch.down(3, at(8.0, 8.0)).is_some(),
            "a new touch point after the release is primary"
        );
    }

    #[test]
    fn a_cancel_releases_the_primary_touch_point_outside_the_window() {
        let mut touch = TouchPointer::default();
        assert_eq!(touch.cancel(), None, "nothing is down");
        assert!(touch.down(4, at(3.0, 4.0)).is_some());
        assert!(touch.motion(4, at(6.0, 8.0)).is_some());
        assert_eq!(
            touch.cancel(),
            Some(PointerEvent::Up {
                position: at(-1.0e9, -1.0e9),
                button: PRIMARY,
            }),
            "the release hits no control, so nothing activates"
        );
        assert!(!touch.is_down());
        assert_eq!(touch.up(4), None, "the cancel ended the sequence");
    }
}
