use std::collections::HashMap;

use crate::style::{
    PaintContext, ResolvedStyle, TextAlign, TextLine, TextMeasure, TextOverflow, draw_text,
};
use choscorui_core::{CaretStop, LayoutLine, Rect, TextLayout, TypeSpec, grapheme_boundaries};

pub(crate) fn measured_layout(
    text: &str,
    spec: &TypeSpec,
    width: f64,
    measure: &dyn TextMeasure,
) -> TextLayout {
    let boundaries = grapheme_boundaries(text);
    let graphemes: Vec<&str> = boundaries
        .windows(2)
        .map(|pair| &text[pair[0]..pair[1]])
        .collect();
    let mut widths: HashMap<&str, f64> = HashMap::from([("\n", 0.0)]);
    let advances: Vec<f64> = graphemes
        .iter()
        .map(|g| *widths.entry(g).or_insert_with(|| measure.width(g, spec)))
        .collect();
    let mut lines = Vec::new();
    let mut start = 0;
    let push = |lines: &mut Vec<LayoutLine>, from: usize, to: usize| {
        let mut x = 0.0;
        let mut carets = vec![CaretStop {
            primary: 0.0,
            secondary: 0.0,
        }];
        let mut extents = Vec::new();
        for advance in &advances[from..to] {
            extents.push((x, x + advance));
            x += advance;
            carets.push(CaretStop {
                primary: x,
                secondary: x,
            });
        }
        let trailing: f64 = graphemes[from..to]
            .iter()
            .rev()
            .take_while(|g| g.trim().is_empty())
            .zip(advances[from..to].iter().rev())
            .map(|(_, advance)| advance)
            .sum();
        let top = lines.len() as f64 * spec.line_height;
        lines.push(LayoutLine {
            bytes: boundaries[from]..boundaries[to],
            graphemes: from..to,
            baseline: top + spec.baseline(),
            ascent: spec.size * 0.95,
            descent: spec.size * 0.25,
            leading: 0.0,
            width: x - trailing,
            offset_x: 0.0,
            right_to_left: false,
            runs: Vec::new(),
            carets,
            extents,
        });
    };
    let mut x = 0.0;
    let mut last_space: Option<usize> = None;
    let mut index = 0;
    while index < graphemes.len() {
        if graphemes[index] == "\n" {
            push(&mut lines, start, index);
            start = index + 1;
            index += 1;
            x = 0.0;
            last_space = None;
            continue;
        }
        if x + advances[index] > width && index > start {
            let end = last_space.map_or(index, |space| space + 1);
            push(&mut lines, start, end);
            start = end;
            x = advances[start..index].iter().sum();
            last_space = None;
        }
        if graphemes[index].trim().is_empty() {
            last_space = Some(index);
        }
        x += advances[index];
        index += 1;
    }
    push(&mut lines, start, graphemes.len());
    let mut style = spec.text_style();
    style.line_height = spec.line_height / (spec.size * 1.2);
    TextLayout::from_lines(text, style, Some(width.max(1.0)), lines)
        .expect("measured lines cover the text in order")
}

pub fn wrapped_height(text: &str, spec: &TypeSpec, width: f64, measure: &dyn TextMeasure) -> f64 {
    if text.is_empty() {
        return 0.0;
    }
    let lines = measured_layout(text, spec, width.max(1.0), measure)
        .lines()
        .len()
        .max(1);
    lines as f64 * spec.line_height
}

pub fn paint_wrapped(
    cx: &mut PaintContext<'_>,
    rect: Rect,
    text: &str,
    style: &ResolvedStyle,
    align: TextAlign,
) {
    let layout = measured_layout(text, &style.text, rect.size.width.max(1.0), cx.text);
    for line in layout.lines() {
        let line_rect = Rect::from_xywh(
            rect.origin.x,
            rect.origin.y + line.baseline - style.text.baseline(),
            rect.size.width,
            style.text.line_height,
        );
        let part = text[line.bytes.clone()].trim_end();
        let label = TextLine::new(part, style, cx.rtl)
            .align(align)
            .overflow(TextOverflow::Clip);
        let _ = draw_text(cx.list, line_rect, &label, cx.text);
    }
}
