use crate::{DisplayList, DrawRegions, Point, Rect, Size};
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PaintTiming {
    pub finished: Instant,
    pub duration: Duration,
}

#[derive(Clone, Debug, Default)]
pub struct WindowPaint {
    pub list: Rc<DisplayList>,
    pub pending: Option<Rect>,
    regions: Option<DrawRegions>,
    last_damage: Option<Rect>,
    count: usize,
    first: Option<PaintTiming>,
    last: Option<PaintTiming>,
}

impl WindowPaint {
    pub fn set_list(&mut self, list: DisplayList) -> bool {
        if *self.list == list {
            return false;
        }
        let regions = list.sorted_draw_regions();
        let previous = self
            .regions
            .take()
            .unwrap_or_else(|| self.list.sorted_draw_regions());
        let damage = previous.damage(&regions);
        self.list = Rc::new(list);
        self.regions = Some(regions);
        let Some(region) = damage else {
            return false;
        };
        self.last_damage = Some(region);
        let region = padded(region);
        self.pending = Some(match self.pending {
            Some(pending) => pending.union(region),
            None => region,
        });
        true
    }

    pub fn painted(&mut self, start: Instant) {
        let finished = Instant::now();
        let timing = PaintTiming {
            finished,
            duration: finished.saturating_duration_since(start),
        };
        self.count += 1;
        self.first.get_or_insert(timing);
        self.last = Some(timing);
    }

    pub fn last_damage(&self) -> Option<Rect> {
        self.last_damage
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn first(&self) -> Option<PaintTiming> {
        self.first
    }

    pub fn last(&self) -> Option<PaintTiming> {
        self.last
    }
}

fn padded(region: Rect) -> Rect {
    let x = region.origin.x.floor() - 1.0;
    let y = region.origin.y.floor() - 1.0;
    Rect::new(
        Point::new(x, y),
        Size::new(
            (region.origin.x + region.size.width).ceil() + 1.0 - x,
            (region.origin.y + region.size.height).ceil() + 1.0 - y,
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Color;

    fn square(x: f64) -> DisplayList {
        let mut list = DisplayList::new();
        list.fill_rect(Rect::from_xywh(x, 0.5, 10.0, 10.0), Color::BLACK);
        list
    }

    #[test]
    fn a_new_list_adds_whole_points_around_its_change_to_the_pending_paint() {
        let mut paint = WindowPaint::default();
        assert!(paint.set_list(square(0.5)));
        assert_eq!(paint.pending, Some(Rect::from_xywh(-1.0, -1.0, 13.0, 13.0)));
        assert!(!paint.set_list(square(0.5)), "the list did not change");
        paint.pending = None;
        assert!(paint.set_list(square(20.0)));
        assert_eq!(
            paint.last_damage(),
            Some(Rect::from_xywh(0.5, 0.5, 29.5, 10.0)),
            "the old and the new place"
        );
        paint.painted(Instant::now());
        paint.painted(Instant::now());
        assert_eq!(paint.count(), 2);
        assert!(paint.first().unwrap().finished <= paint.last().unwrap().finished);
    }
}
