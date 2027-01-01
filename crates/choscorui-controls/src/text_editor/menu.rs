use super::{TextEditor, TextEditorChange, TextEditorInput};
use crate::custom::{ControlContext, ControlEvent};
use crate::style::PaintContext;
use crate::text_menu::{Misspelling, TextMenu, TextMenuAction, TextMenuContent, TextMenuReply};
use choscorui_core::{
    ColorRole, EventReply, Path, Point, Rect, SemanticAction, StrokeStyle, TextLayout,
};

const SUGGESTIONS: usize = 6;
const MARK_WIDTH: f64 = 2.0;

impl TextEditor {
    pub fn set_spell_check(&mut self, enabled: bool) {
        self.spelling.set_enabled(enabled);
    }

    pub(crate) fn menu(&self) -> &TextMenu {
        &self.menu
    }

    pub(crate) fn menu_mut(&mut self) -> &mut TextMenu {
        &mut self.menu
    }

    pub(super) fn after_input(
        &mut self,
        cx: &mut ControlContext<'_>,
        change: TextEditorChange,
        typed: bool,
    ) {
        match change {
            TextEditorChange::Edited => {
                self.spelling.set_typing(typed);
                self.spelling.refresh(cx, &self.buffer);
            }
            TextEditorChange::Selection => self.spelling.set_typing(false),
            TextEditorChange::None | TextEditorChange::Composition => {}
        }
    }

    pub(super) fn check_spelling(&mut self, cx: &ControlContext<'_>) {
        self.spelling.refresh(cx, &self.buffer);
    }

    pub(crate) fn menu_event(
        &mut self,
        cx: &mut ControlContext<'_>,
        event: &ControlEvent,
        layout: &TextLayout,
        to_layout: impl Fn(Point) -> Point,
    ) -> Option<EventReply> {
        if !self.is_enabled() {
            return None;
        }
        match self.menu.event(cx, event) {
            TextMenuReply::Ignored => None,
            TextMenuReply::Handled => Some(EventReply::Stop),
            TextMenuReply::Opens { at, keyboard } => {
                if !keyboard {
                    self.select_for_menu(layout.hit_test(to_layout(at)));
                }
                self.open_menu(cx, at, keyboard);
                Some(EventReply::Stop)
            }
            TextMenuReply::Chosen(action) => {
                self.choose(cx, layout, action);
                Some(EventReply::Stop)
            }
        }
    }

    pub(crate) fn perform_menu(
        &mut self,
        cx: &mut ControlContext<'_>,
        action: SemanticAction,
    ) -> bool {
        if action != SemanticAction::ShowMenu || !self.is_enabled() {
            return false;
        }
        cx.request_focus();
        let at = cx.bounds().center();
        self.open_menu(cx, at, true);
        true
    }

    fn select_for_menu(&mut self, index: usize) {
        let index = index.min(self.buffer.grapheme_count());
        let selection = self.buffer.selection();
        if !selection.is_empty() && (selection.start..=selection.end).contains(&index) {
            return;
        }
        let word = self
            .spelling
            .at(index)
            .unwrap_or_else(|| self.buffer.word_range(index));
        let _ = self.buffer.set_selection(word.start, word.end);
        if self.buffer.selected_text().trim().is_empty() {
            let _ = self.buffer.set_caret(index, false);
        }
    }

    fn open_menu(&mut self, cx: &mut ControlContext<'_>, at: Point, keyboard: bool) {
        let selection = self.buffer.selection();
        let marked = self
            .spelling
            .at(self.buffer.caret())
            .filter(|mark| selection.is_empty() || *mark == selection);
        let misspelling = marked.filter(|_| !self.read_only).map(|mark| {
            let _ = self.buffer.set_selection(mark.start, mark.end);
            let word = self.buffer.selected_text().to_owned();
            let mut suggestions = cx
                .services()
                .spelling_suggestions(&word)
                .unwrap_or_default();
            suggestions.truncate(SUGGESTIONS);
            Misspelling { word, suggestions }
        });
        let content = TextMenuContent {
            misspelling,
            selected: !self.buffer.selected_text().is_empty(),
            editable: !self.read_only,
        };
        self.menu.open(cx, (at, keyboard), content);
    }

    fn choose(&mut self, cx: &mut ControlContext<'_>, layout: &TextLayout, action: TextMenuAction) {
        match action {
            TextMenuAction::Replace(word) => {
                self.apply_in(cx, layout, TextEditorInput::Paste(word));
            }
            TextMenuAction::Learn(word) => {
                if cx.services().learn_spelling(&word).is_ok() {
                    self.spelling.forget();
                    self.check_spelling(cx);
                }
            }
            TextMenuAction::Edit(command) => {
                if let Some(input) = self.edit_input(cx, command) {
                    self.apply_in(cx, layout, input);
                }
            }
        }
        cx.request_paint();
        cx.request_semantics();
    }

    pub(crate) fn paint_spelling(
        &self,
        cx: &mut PaintContext<'_>,
        layout: &TextLayout,
        place: impl Fn(Rect) -> Rect,
        shown: Rect,
    ) {
        if self.composition.is_some() {
            return;
        }
        let color = cx.tokens.color(ColorRole::Destructive);
        for mark in self.spelling.shown(self.buffer.caret()) {
            for rect in layout.selection_rects(mark.clone()) {
                let rect = place(rect);
                if !shown.intersects(rect) {
                    continue;
                }
                let y = rect.max_y() - MARK_WIDTH / 2.0;
                let dots = Path::line(Point::new(rect.origin.x, y), Point::new(rect.max_x(), y));
                let stroke = StrokeStyle {
                    dash: vec![MARK_WIDTH; 2],
                    ..StrokeStyle::new(MARK_WIDTH)
                };
                let _ = cx.list.stroke_path(dots, color.into(), stroke);
            }
        }
    }
}
