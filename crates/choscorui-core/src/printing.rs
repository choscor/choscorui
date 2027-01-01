use crate::display::{DisplayCommand, DisplayList, DisplayListError, draw_bounds};
use crate::{Insets, Point, Rect, Size, Transform};
use std::ops::Range;

const ASCENT: f64 = 0.8;
const DESCENT: f64 = 0.25;
const LARGEST_SIDE: f64 = 14_400.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageSetup {
    pub size: Size,
    pub margins: Insets,
}

impl PageSetup {
    pub const A4: Self = Self::paper(595.0, 842.0);
    pub const LETTER: Self = Self::paper(612.0, 792.0);

    const fn paper(width: f64, height: f64) -> Self {
        Self {
            size: Size { width, height },
            margins: Insets::all(54.0),
        }
    }

    #[must_use]
    pub fn landscape(self) -> Self {
        Self {
            size: Size::new(
                self.size.width.max(self.size.height),
                self.size.width.min(self.size.height),
            ),
            ..self
        }
    }

    #[must_use]
    pub fn margins(self, margins: Insets) -> Self {
        Self { margins, ..self }
    }

    pub fn content(&self) -> Option<Rect> {
        let Insets {
            left,
            top,
            right,
            bottom,
        } = self.margins;
        let size = Size::new(
            self.size.width - left - right,
            self.size.height - top - bottom,
        );
        let valid = [left, top, right, bottom]
            .iter()
            .all(|margin| margin.is_finite() && *margin >= 0.0)
            && [self.size.width, self.size.height]
                .iter()
                .all(|side| side.is_finite() && *side <= LARGEST_SIDE)
            && size.width >= 1.0
            && size.height >= 1.0;
        valid.then(|| Rect::new(Point::new(left, top), size))
    }
}

impl Default for PageSetup {
    fn default() -> Self {
        Self::A4
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PrintJob {
    pub title: String,
    pub size: Size,
    pub pages: Vec<DisplayList>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageRules {
    pub whole: Vec<Range<f64>>,
    pub breaks: Vec<f64>,
}

impl PageRules {
    pub fn slices(&self, list: &DisplayList, end: f64, height: f64) -> Vec<Range<f64>> {
        let mut whole: Vec<Range<f64>> = self
            .whole
            .iter()
            .cloned()
            .chain(text_lines(list))
            .filter(|span| span.end - span.start <= height)
            .collect();
        whole.sort_by(|a, b| a.start.total_cmp(&b.start));
        let mut breaks = self.breaks.clone();
        breaks.sort_by(f64::total_cmp);

        let mut slices = Vec::new();
        let mut start = 0.0;
        while start < end && height > 0.0 {
            let limit = (start + height).min(end);
            let forced = breaks.iter().find(|at| **at > start && **at < limit);
            let stop = match forced {
                Some(at) => *at,
                None if limit >= end => end,
                None => settle(&whole, start, limit),
            };
            slices.push(start..stop);
            start = stop;
        }
        slices
    }
}

fn settle(whole: &[Range<f64>], start: f64, limit: f64) -> f64 {
    let mut stop = limit;
    for span in whole[..whole.partition_point(|span| span.start < limit)]
        .iter()
        .rev()
    {
        if span.start <= start {
            break;
        }
        if span.start < stop && span.end > stop {
            stop = span.start;
        }
    }
    stop
}

fn placed(list: &DisplayList) -> impl Iterator<Item = (&DisplayCommand, Option<Rect>)> {
    let mut transforms = vec![Transform::IDENTITY];
    list.commands().iter().map(move |command| {
        let current = transforms.last().copied().unwrap_or_default();
        match command {
            DisplayCommand::PushTransform(next) => transforms.push(next.then(current)),
            DisplayCommand::PopTransform => {
                transforms.pop();
            }
            _ => {}
        }
        (
            command,
            extent(command).map(|bounds| current.apply_rect(bounds)),
        )
    })
}

fn text_line(command: &DisplayCommand) -> Option<(f64, f64)> {
    match command {
        DisplayCommand::DrawText {
            baseline,
            font_size,
            ..
        } => Some((baseline.y, *font_size)),
        DisplayCommand::DrawGlyphs { origin, run, .. } => Some((origin.y, run.size)),
        _ => None,
    }
}

fn extent(command: &DisplayCommand) -> Option<Rect> {
    let bounds = draw_bounds(command)?;
    Some(text_line(command).map_or(bounds, |(baseline, size)| {
        Rect::from_xywh(
            bounds.min_x(),
            baseline - size * ASCENT,
            bounds.size.width,
            size * (ASCENT + DESCENT),
        )
    }))
}

fn text_lines(list: &DisplayList) -> impl Iterator<Item = Range<f64>> {
    placed(list).filter_map(|(command, bounds)| {
        let bounds = bounds.filter(|_| text_line(command).is_some())?;
        Some(bounds.min_y()..bounds.max_y())
    })
}

impl DisplayList {
    pub fn page(
        &self,
        slice: &Range<f64>,
        setup: &PageSetup,
    ) -> Result<DisplayList, DisplayListError> {
        let content = setup.content().ok_or(DisplayListError::InvalidGeometry)?;
        let band = Rect::from_xywh(
            -content.origin.x,
            slice.start,
            setup.size.width,
            slice.end - slice.start,
        );
        let mut page = DisplayList::new();
        page.push_transform(Transform::translate(
            content.origin.x,
            content.origin.y - slice.start,
        ))?;
        page.push_clip(band);
        let mut waiting: Vec<&DisplayCommand> = Vec::new();
        for (command, bounds) in placed(self) {
            match command {
                DisplayCommand::PushClip(_)
                | DisplayCommand::PushClipPath(_)
                | DisplayCommand::PushOpacity(_)
                | DisplayCommand::PushTransform(_) => waiting.push(command),
                DisplayCommand::PopClip
                | DisplayCommand::PopOpacity
                | DisplayCommand::PopTransform => {
                    if waiting.pop().is_none() {
                        page.repeat(command)?;
                    }
                }
                draw => {
                    if bounds.is_some_and(|bounds| bounds.intersects(band)) {
                        for state in waiting.drain(..) {
                            page.repeat(state)?;
                        }
                        page.repeat(draw)?;
                    }
                }
            }
        }
        page.pop_clip()?;
        page.pop_transform()?;
        Ok(page)
    }

    pub fn draws(&self) -> bool {
        self.commands()
            .iter()
            .any(|command| draw_bounds(command).is_some())
    }
}
