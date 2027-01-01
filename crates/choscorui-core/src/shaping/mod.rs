mod bidi;
mod breaks;

use crate::{
    CaretStop, GlyphRun, LayoutLine, Point, Rect, Size, TextLayout, TextLayoutError, TextStyle,
    grapheme_boundaries,
};
use breaks::is_space;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

const UNAVAILABLE: TextLayoutError = TextLayoutError::Unavailable;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LineMetrics {
    pub ascent: f64,
    pub descent: f64,
    pub leading: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapedGlyph {
    pub glyph: u32,
    pub cluster: usize,
    pub x_advance: f64,
    pub x_offset: f64,
    pub y_offset: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShapeRequest<'a> {
    pub text: &'a str,
    pub item: Range<usize>,
    pub right_to_left: bool,
    pub language: Option<&'a str>,
}

pub trait ShapingFonts {
    type Font;

    fn primary(&self) -> Rc<Self::Font>;
    fn font_for(&self, grapheme: &str) -> Rc<Self::Font>;
    fn covers(&self, font: &Self::Font, grapheme: &str) -> bool;
    fn name<'a>(&self, font: &'a Self::Font) -> &'a str;
    fn metrics(&self, font: &Self::Font) -> Option<LineMetrics>;
    fn shape(&mut self, font: &Self::Font, request: &ShapeRequest<'_>) -> Option<Vec<ShapedGlyph>>;
}

pub fn shape_text<F: ShapingFonts>(
    fonts: &mut F,
    text: &str,
    style: &TextStyle,
    max_width: Option<f64>,
) -> Result<TextLayout, TextLayoutError> {
    style.validate()?;
    if max_width.is_some_and(|w| !w.is_finite() || w <= 0.0) {
        return Err(TextLayoutError::InvalidWidth);
    }
    let source = grapheme_boundaries(text);
    let mut lines = Vec::new();
    let mut top = 0.0;
    let mut paragraph_start = 0usize;
    for raw in text.split('\n') {
        let start = paragraph_start;
        paragraph_start += raw.len() + 1;
        let paragraph = raw.strip_suffix('\r').unwrap_or(raw);
        let first = source.binary_search(&start).map_err(|_| UNAVAILABLE)?;
        let mut shaper = Paragraph {
            text: paragraph,
            byte_start: start,
            grapheme_start: first,
            fonts,
            style,
        };
        shaper.shape(max_width, &mut top, &mut lines)?;
    }
    TextLayout::from_lines(text, style.clone(), max_width, lines)
}

struct Item<T> {
    font: Rc<T>,
    metrics: LineMetrics,
    level: u8,
    graphemes: Range<usize>,
    glyphs: Vec<ShapedGlyph>,
}

impl<T> Item<T> {
    fn right_to_left(&self) -> bool {
        self.level % 2 == 1
    }
}

struct Cluster {
    glyphs: Range<usize>,
    graphemes: Range<usize>,
}

struct Paragraph<'a, F> {
    text: &'a str,
    byte_start: usize,
    grapheme_start: usize,
    fonts: &'a mut F,
    style: &'a TextStyle,
}

impl<F: ShapingFonts> Paragraph<'_, F> {
    fn shape(
        &mut self,
        max_width: Option<f64>,
        top: &mut f64,
        lines: &mut Vec<LayoutLine>,
    ) -> Result<(), TextLayoutError> {
        let rtl = self.style.direction.is_rtl_for(self.text);
        let primary = self.fonts.primary();
        let primary = self.fonts.metrics(&primary).ok_or(UNAVAILABLE)?;
        if self.text.is_empty() {
            let line = self.empty_line(primary, rtl, max_width, *top);
            *top += line.height() * self.style.line_height;
            lines.push(line);
            return Ok(());
        }
        let bounds = grapheme_boundaries(self.text);
        let graphemes: Vec<&str> = bounds
            .windows(2)
            .map(|pair| &self.text[pair[0]..pair[1]])
            .collect();
        let faces = self.faces(&graphemes);
        let levels = bidi::levels(&graphemes, rtl);
        let items = self.items(&bounds, 0..graphemes.len(), &faces, &levels, None)?;
        let ends = match max_width {
            None => vec![graphemes.len()],
            Some(width) => {
                let advances = self.advances(&items, graphemes.len(), &bounds);
                breaks::line_ends(&graphemes, &advances, width)
            }
        };
        let mut start = 0;
        for end in ends {
            let mut line_levels = levels[start..end].to_vec();
            bidi::reset_trailing_whitespace(&mut line_levels, &graphemes[start..end], rtl);
            let whole = start == 0 && end == graphemes.len() && line_levels == levels;
            let line_items = if whole {
                None
            } else {
                let mut all_levels = levels.clone();
                all_levels[start..end].copy_from_slice(&line_levels);
                let context = bounds[start]..bounds[end];
                Some(self.items(&bounds, start..end, &faces, &all_levels, Some(context))?)
            };
            let line = self.build_line(
                line_items.as_deref().unwrap_or(&items),
                &bounds,
                &graphemes,
                start..end,
                primary,
                rtl,
                max_width,
                *top,
            );
            *top += line.height() * self.style.line_height;
            lines.push(line);
            start = end;
        }
        Ok(())
    }

    fn empty_line(
        &self,
        primary: LineMetrics,
        rtl: bool,
        max_width: Option<f64>,
        top: f64,
    ) -> LayoutLine {
        let start = self.byte_start;
        LayoutLine {
            bytes: start..start,
            graphemes: self.grapheme_start..self.grapheme_start,
            baseline: top + primary.ascent,
            ascent: primary.ascent,
            descent: primary.descent,
            leading: primary.leading,
            width: 0.0,
            offset_x: if rtl { max_width.unwrap_or(0.0) } else { 0.0 },
            right_to_left: rtl,
            runs: Vec::new(),
            carets: vec![CaretStop {
                primary: 0.0,
                secondary: 0.0,
            }],
            extents: Vec::new(),
        }
    }

    fn faces(&self, graphemes: &[&str]) -> Vec<Rc<F::Font>> {
        let mut faces: Vec<Rc<F::Font>> = Vec::with_capacity(graphemes.len());
        for grapheme in graphemes {
            let neutral = crate::first_strong_is_rtl(grapheme).is_none();
            let face = match faces.last() {
                Some(previous) if neutral && self.fonts.covers(previous, grapheme) => {
                    Rc::clone(previous)
                }
                _ => self.fonts.font_for(grapheme),
            };
            faces.push(face);
        }
        faces
    }

    fn items(
        &mut self,
        bounds: &[usize],
        range: Range<usize>,
        faces: &[Rc<F::Font>],
        levels: &[u8],
        context: Option<Range<usize>>,
    ) -> Result<Vec<Item<F::Font>>, TextLayoutError> {
        let context = context.unwrap_or(0..self.text.len());
        let mut items = Vec::new();
        let mut start = range.start;
        while start < range.end {
            let mut end = start + 1;
            while end < range.end
                && levels[end] == levels[start]
                && Rc::ptr_eq(&faces[end], &faces[start])
            {
                end += 1;
            }
            let font = Rc::clone(&faces[start]);
            let metrics = self.fonts.metrics(&font).ok_or(UNAVAILABLE)?;
            let request = ShapeRequest {
                text: &self.text[context.clone()],
                item: bounds[start] - context.start..bounds[end] - context.start,
                right_to_left: levels[start] % 2 == 1,
                language: self.style.locale.as_deref(),
            };
            let mut glyphs = self.fonts.shape(&font, &request).ok_or(UNAVAILABLE)?;
            for glyph in &mut glyphs {
                glyph.cluster += context.start;
            }
            items.push(Item {
                font,
                metrics,
                level: levels[start],
                graphemes: start..end,
                glyphs,
            });
            start = end;
        }
        Ok(items)
    }

    fn advances(&self, items: &[Item<F::Font>], count: usize, bounds: &[usize]) -> Vec<f64> {
        let mut advances = vec![0.0; count];
        for item in items {
            for cluster in clusters(item, bounds) {
                let width: f64 = item.glyphs[cluster.glyphs.clone()]
                    .iter()
                    .map(|glyph| glyph.x_advance)
                    .sum();
                let share = width / cluster.graphemes.len() as f64;
                for grapheme in cluster.graphemes {
                    advances[grapheme] = share + self.style.tracking;
                }
            }
        }
        advances
    }

    #[allow(clippy::too_many_arguments, reason = "the parts of one line, all read")]
    fn build_line(
        &self,
        items: &[Item<F::Font>],
        bounds: &[usize],
        graphemes: &[&str],
        range: Range<usize>,
        primary: LineMetrics,
        rtl: bool,
        max_width: Option<f64>,
        top: f64,
    ) -> LayoutLine {
        let (mut ascent, mut descent, mut leading) =
            (primary.ascent, primary.descent, primary.leading);
        let line_items: Vec<&Item<F::Font>> = items
            .iter()
            .filter(|item| item.graphemes.start < range.end && item.graphemes.end > range.start)
            .collect();
        let levels: Vec<u8> = line_items.iter().map(|item| item.level).collect();
        let mut extents: Vec<Option<(f64, f64)>> = vec![None; range.len()];
        let mut directions = vec![false; range.len()];
        let mut runs = Vec::new();
        let mut pen = 0.0;
        for index in bidi::visual_order(&levels) {
            let item = line_items[index];
            ascent = f64::max(ascent, item.metrics.ascent);
            descent = f64::max(descent, item.metrics.descent);
            leading = f64::max(leading, item.metrics.leading);
            for grapheme in item.graphemes.clone() {
                if range.contains(&grapheme) {
                    directions[grapheme - range.start] = item.right_to_left();
                }
            }
            let placed = self.place(item, bounds, &range, &mut pen, &mut extents);
            if let Some(run) = placed {
                runs.push(Arc::new(run));
            }
        }
        let extents: Vec<(f64, f64)> = extents
            .into_iter()
            .map(|extent| extent.unwrap_or((pen, pen)))
            .collect();
        let carets = carets(&extents, &directions);
        let trailing: f64 = graphemes[range.clone()]
            .iter()
            .zip(&extents)
            .rev()
            .take_while(|(grapheme, _)| is_space(grapheme))
            .map(|(_, (left, right))| right - left)
            .sum();
        let width = (pen - trailing).max(0.0);
        let offset_x = match max_width {
            Some(w) if rtl => {
                let right = graphemes[range.clone()]
                    .iter()
                    .zip(&extents)
                    .filter(|(grapheme, _)| !is_space(grapheme))
                    .map(|(_, extent)| extent.1)
                    .fold(0.0, f64::max);
                w - right
            }
            _ => 0.0,
        };
        LayoutLine {
            bytes: self.byte_start + bounds[range.start]..self.byte_start + bounds[range.end],
            graphemes: self.grapheme_start + range.start..self.grapheme_start + range.end,
            baseline: top + ascent,
            ascent,
            descent,
            leading,
            width,
            offset_x,
            right_to_left: rtl,
            runs,
            carets,
            extents,
        }
    }

    fn place(
        &self,
        item: &Item<F::Font>,
        bounds: &[usize],
        range: &Range<usize>,
        pen: &mut f64,
        extents: &mut [Option<(f64, f64)>],
    ) -> Option<GlyphRun> {
        let left = *pen;
        let mut glyphs = Vec::new();
        let mut positions = Vec::new();
        let (mut first, mut last) = (usize::MAX, 0);
        for cluster in clusters(item, bounds) {
            if !range.contains(&cluster.graphemes.start) {
                continue;
            }
            let start = *pen;
            for glyph in &item.glyphs[cluster.glyphs.clone()] {
                glyphs.push(u16::try_from(glyph.glyph).unwrap_or(0));
                positions.push(Point::new(*pen + glyph.x_offset, -glyph.y_offset));
                *pen += glyph.x_advance;
            }
            let span = cluster.graphemes.len();
            *pen += self.style.tracking * span as f64;
            let share = (*pen - start) / span as f64;
            for (offset, grapheme) in cluster.graphemes.clone().enumerate() {
                let Some(slot) = grapheme
                    .checked_sub(range.start)
                    .and_then(|local| extents.get_mut(local))
                else {
                    continue;
                };
                let step = offset as f64 * share;
                *slot = Some(if item.right_to_left() {
                    (*pen - step - share, *pen - step)
                } else {
                    (start + step, start + step + share)
                });
            }
            first = first.min(cluster.graphemes.start);
            last = last.max(cluster.graphemes.end);
        }
        if glyphs.is_empty() {
            return None;
        }
        let last = last.min(range.end);
        Some(GlyphRun {
            font: self.fonts.name(&item.font).to_owned(),
            size: self.style.size,
            glyphs,
            positions,
            text: self.byte_start + bounds[first]..self.byte_start + bounds[last],
            right_to_left: item.right_to_left(),
            bounds: Rect::new(
                Point::new(left, -item.metrics.ascent),
                Size::new(*pen - left, item.metrics.ascent + item.metrics.descent),
            ),
        })
    }
}

fn grapheme_at(bounds: &[usize], byte: usize) -> usize {
    let count = bounds.len().saturating_sub(1);
    match bounds.binary_search(&byte) {
        Ok(index) => index.min(count.saturating_sub(1)),
        Err(index) => index.saturating_sub(1),
    }
}

fn clusters<T>(item: &Item<T>, bounds: &[usize]) -> Vec<Cluster> {
    let mut clusters: Vec<Cluster> = Vec::new();
    for (index, glyph) in item.glyphs.iter().enumerate() {
        let grapheme = grapheme_at(bounds, glyph.cluster);
        match clusters.last_mut() {
            Some(cluster) if cluster.graphemes.start == grapheme => cluster.glyphs.end = index + 1,
            _ => clusters.push(Cluster {
                glyphs: index..index + 1,
                graphemes: grapheme..grapheme + 1,
            }),
        }
    }
    let mut starts: Vec<usize> = clusters.iter().map(|c| c.graphemes.start).collect();
    starts.sort_unstable();
    starts.dedup();
    for cluster in &mut clusters {
        let next = starts
            .iter()
            .copied()
            .find(|start| *start > cluster.graphemes.start)
            .unwrap_or(item.graphemes.end);
        cluster.graphemes.end = next.max(cluster.graphemes.start + 1);
    }
    clusters
}

fn carets(extents: &[(f64, f64)], right_to_left: &[bool]) -> Vec<CaretStop> {
    let leading = |index: usize| {
        let (left, right) = extents[index];
        if right_to_left[index] { right } else { left }
    };
    let trailing = |index: usize| {
        let (left, right) = extents[index];
        if right_to_left[index] { left } else { right }
    };
    (0..=extents.len())
        .map(|boundary| {
            let primary = if boundary < extents.len() {
                leading(boundary)
            } else if boundary > 0 {
                trailing(boundary - 1)
            } else {
                0.0
            };
            let secondary = if boundary > 0 {
                trailing(boundary - 1)
            } else {
                primary
            };
            CaretStop { primary, secondary }
        })
        .collect()
}
