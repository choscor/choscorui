use super::host::{Inner, ViewHost};
use choscorui_controls::ShortcutModifiers;
use choscorui_core::{
    Axis, Color, DesignTokens, DisplayList, DisplayListError, Key, KeyEvent, LayoutKind, LogLevel,
    LogRecord, NodeId, Point, PointerButton, PointerEvent, Rect, Size, TextPreset,
};
use std::collections::VecDeque;
use std::time::Duration;

const HIGHLIGHT: Color = Color::rgba8(38, 132, 255, 255);
const PANEL: Color = Color::rgba8(20, 22, 26, 235);
const INK: Color = Color::rgba8(245, 246, 248, 255);
const SLOW: Color = Color::rgba8(255, 120, 90, 255);
const FRAMES_KEPT: usize = 60;
const FRAME_BUDGET: Duration = Duration::from_micros(16_667);
const MARGIN: f64 = 8.0;
const CHART_HEIGHT: f64 = 24.0;
const BAR: f64 = 2.0;
const TOGGLE: ShortcutModifiers = ShortcutModifiers {
    command: true,
    control: false,
    option: true,
    shift: false,
};

#[derive(Clone, Debug, PartialEq)]
pub struct ViewInfo {
    pub node: NodeId,
    pub depth: usize,
    pub kind: String,
    pub name: String,
    pub bounds: Rect,
}

#[derive(Default)]
pub(crate) struct Inspector {
    allowed: bool,
    open: bool,
    pointed: Option<NodeId>,
    frames: VecDeque<Duration>,
}

impl ViewHost {
    pub fn allow_inspector(&mut self, allowed: bool) {
        self.inner.inspector.allowed = allowed;
        if !allowed {
            self.set_inspecting(false);
        }
    }

    pub fn is_inspecting(&self) -> bool {
        self.inner.inspector.open
    }

    pub fn set_inspecting(&mut self, open: bool) {
        let inspector = &mut self.inner.inspector;
        if inspector.open != open {
            inspector.open = open;
            inspector.pointed = None;
            self.inner.needs_paint = true;
        }
    }

    pub fn record_frame(&mut self, work: Duration) {
        let frames = &mut self.inner.inspector.frames;
        if frames.len() == FRAMES_KEPT {
            frames.pop_front();
        }
        frames.push_back(work);
    }

    pub fn views(&self) -> Vec<ViewInfo> {
        let mut views = Vec::new();
        let mut waiting = vec![(self.inner.tree.root(), 0)];
        while let Some((node, depth)) = waiting.pop() {
            views.extend(self.view_info(node, depth));
            let children = self.inner.tree.children(node).unwrap_or_default();
            waiting.extend(children.iter().rev().map(|child| (*child, depth + 1)));
        }
        views
    }

    fn view_info(&self, node: NodeId, depth: usize) -> Option<ViewInfo> {
        Some(ViewInfo {
            node,
            depth,
            kind: self.inner.kind_name(node),
            name: self
                .own_semantics(node)
                .map(|semantic| semantic.name)
                .unwrap_or_default(),
            bounds: self.inner.tree.window_bounds(node)?,
        })
    }

    pub(super) fn inspector_key(&mut self, event: KeyEvent, modifiers: ShortcutModifiers) -> bool {
        let toggles = self.inner.inspector.allowed
            && modifiers == TOGGLE
            && matches!(
                event,
                KeyEvent::Down {
                    key: Key::Character('i' | 'I'),
                    ..
                }
            );
        if toggles {
            self.set_inspecting(!self.is_inspecting());
        }
        toggles
    }

    pub(super) fn inspector_pointer(&mut self, event: PointerEvent) -> bool {
        if !self.is_inspecting() {
            return false;
        }
        match event {
            PointerEvent::Move { position } => {
                let pointed = self.inner.tree.hit_test(position);
                self.inner.needs_paint |= pointed != self.inner.inspector.pointed;
                self.inner.inspector.pointed = pointed;
                true
            }
            PointerEvent::Down {
                position,
                button: PointerButton::Primary,
            } => {
                self.report_view(position);
                true
            }
            PointerEvent::Up { .. } => true,
            _ => false,
        }
    }

    fn report_view(&self, position: Point) {
        let Some(node) = self.inner.tree.hit_test(position) else {
            return;
        };
        let Some(view) = self.view_info(node, 0) else {
            return;
        };
        let mut path: Vec<String> =
            std::iter::successors(Some(node), |node| self.inner.tree.parent(*node))
                .map(|node| self.inner.kind_name(node))
                .collect();
        path.reverse();
        self.env().log().write(
            &LogRecord::new(LogLevel::Info, "choscorui.inspector", "a view was picked")
                .field("kind", view.kind)
                .field("name", view.name)
                .field("path", path.join(" > "))
                .field("x", view.bounds.min_x())
                .field("y", view.bounds.min_y())
                .field("width", view.bounds.size.width)
                .field("height", view.bounds.size.height),
        );
    }

    pub(super) fn paint_inspector(&self, list: &mut DisplayList) {
        if self.is_inspecting() {
            let _ = self.draw_inspector(list);
        }
    }

    fn draw_inspector(&self, list: &mut DisplayList) -> Result<(), DisplayListError> {
        let tokens = self.inner.themes.application();
        let window = self.size();
        let pointed = self.inner.inspector.pointed;
        if let Some(view) = pointed.and_then(|node| self.view_info(node, 0)) {
            list.fill_rect(view.bounds, HIGHLIGHT.with_alpha(0.2));
            list.stroke_rect(view.bounds, HIGHLIGHT, 1.0)?;
            let name = if view.name.is_empty() {
                String::new()
            } else {
                format!(" “{}”", view.name)
            };
            let size = view.bounds.size;
            let text = format!(
                "{}{name}  {:.0} × {:.0}",
                view.kind, size.width, size.height
            );
            let wanted = Point::new(view.bounds.min_x(), view.bounds.max_y() + MARGIN / 2.0);
            self.plate(list, &tokens, &text, wanted, 0.0, window)?;
        }
        self.draw_frames(list, &tokens, window)
    }

    fn draw_frames(
        &self,
        list: &mut DisplayList,
        tokens: &DesignTokens,
        window: Size,
    ) -> Result<(), DisplayListError> {
        let frames = &self.inner.inspector.frames;
        let Some(last) = frames.back() else {
            return Ok(());
        };
        let longest = frames.iter().max().copied().unwrap_or_default();
        let text = format!(
            "Frame {:.1} ms, longest {:.1} ms",
            last.as_secs_f64() * 1e3,
            longest.as_secs_f64() * 1e3
        );
        let corner = Point::new(MARGIN, MARGIN);
        let plate = self.plate(list, tokens, &text, corner, CHART_HEIGHT, window)?;
        let scale = CHART_HEIGHT / longest.max(FRAME_BUDGET).as_secs_f64();
        for (index, frame) in frames.iter().enumerate() {
            let height = (frame.as_secs_f64() * scale).max(1.0);
            let color = if *frame > FRAME_BUDGET {
                SLOW
            } else {
                HIGHLIGHT
            };
            list.fill_rect(
                Rect::from_xywh(
                    plate.min_x() + MARGIN + index as f64 * BAR,
                    plate.max_y() - MARGIN / 2.0 - height,
                    BAR - 0.5,
                    height,
                ),
                color,
            );
        }
        Ok(())
    }

    fn plate(
        &self,
        list: &mut DisplayList,
        tokens: &DesignTokens,
        text: &str,
        wanted: Point,
        extra: f64,
        window: Size,
    ) -> Result<Rect, DisplayListError> {
        let spec = tokens.preset(TextPreset::Muted);
        let size = Size::new(
            (self.inner.text.width(text, &spec) + MARGIN * 2.0).max(FRAMES_KEPT as f64 * BAR),
            spec.line_height + MARGIN + extra,
        );
        let plate = Rect::new(
            Point::new(
                wanted.x.min(window.width - size.width).max(0.0),
                wanted.y.min(window.height - size.height).max(0.0),
            ),
            size,
        );
        list.fill_rounded_rect(plate, MARGIN / 2.0, PANEL)?;
        list.draw_text_run(
            Point::new(
                plate.min_x() + MARGIN,
                plate.min_y() + MARGIN / 2.0 + spec.line_height * 0.75,
            ),
            text,
            &choscorui_core::TextRun {
                family: spec.family.name(),
                size: spec.size,
                weight: spec.weight,
                slant: spec.slant,
                tracking: spec.tracking,
            },
            INK,
        )?;
        Ok(plate)
    }
}

impl Inner {
    fn kind_name(&self, node: NodeId) -> String {
        let data = self.nodes.get(&node);
        if let Some(kind) = data.and_then(|data| data.kind) {
            return format!("{kind:?}");
        }
        if data.is_some_and(|data| data.text) {
            return "Text".to_owned();
        }
        let name = match self.engine.style(node).map(|style| &style.kind) {
            Some(LayoutKind::Scroll { .. }) => "ScrollView",
            Some(LayoutKind::Stack {
                axis: Axis::Vertical,
                ..
            }) => "VStack",
            Some(LayoutKind::Stack { .. }) => "HStack",
            Some(LayoutKind::Grid { .. }) => "Grid",
            Some(LayoutKind::Overlay) => "ZStack",
            Some(LayoutKind::Custom(_)) => "Layout",
            _ => "View",
        };
        name.to_owned()
    }
}
