use crate::custom::{
    ControlContext, ControlEvent, ControlMessage, ControlValue, CustomControl, MeasureContext,
};
use crate::hosted::Reveal;
use crate::popup::{Placement, gap_anchor, place_popup};
use crate::style::{
    ControlKind, PaintContext, ResolvedStyle, Slot, StyleQuery, Styles, TextAlign, VisualState,
    content_rect,
};
use crate::text_field::TextField;
use choscorui_core::{
    DesignTokens, EventPhase, EventReply, Icon, ItemKey, Key, KeyEvent, LayoutDirection, Localizer,
    Measured, Point, PointerButton, PointerEvent, Rect, SemanticAction, SemanticNode,
    SemanticParts, SemanticRole, SemanticState, Size, TextInputInfo, TypeSpec, WheelUnit,
    fold_for_search, grapheme_boundaries,
};

const POPUP_ROWS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComboItem {
    pub key: ItemKey,
    pub text: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CompletionMode {
    Prefix,
    Contains,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ComboInput {
    Key { key: Key, alt: bool },
    Text(String),
    SetText(String),
    Press,
    Choose(usize),
    Semantic(SemanticAction, Option<String>),
    Dismiss,
    Blur,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComboChange {
    None,
    Opened,
    Closed,
    Highlighted,
    TextChanged,
    Committed(Option<ItemKey>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ComboMetrics {
    row: f64,
    inset: f64,
}

impl ComboMetrics {
    fn resolve(styles: &Styles, tokens: &DesignTokens) -> Self {
        let style = |slot| styles.resolve(tokens, StyleQuery::new(ControlKind::Combobox, slot));
        let (item, content) = (style(Slot::Item), style(Slot::Content));
        Self {
            row: item
                .min_height
                .max(item.text.line_height + item.padding.vertical()),
            inset: content.padding.block_start,
        }
    }
}

pub struct Combobox {
    name: String,
    editable: bool,
    mode: CompletionMode,
    items: Vec<ComboItem>,
    selected: Option<ItemKey>,
    editor: TextField,
    placeholder: String,
    open: bool,
    matches: Vec<usize>,
    highlighted: Option<ItemKey>,
    committed: (String, Option<ItemKey>),
    invalid: bool,
    enabled: bool,
    metrics: ComboMetrics,
    reveal: Reveal,
    motion_ms: u32,
    anchor: Rect,
    text_rect: Rect,
    chevron: Rect,
    bounds: Rect,
    first: usize,
    page: usize,
    list_width: f64,
    widest: Vec<(TypeSpec, f64)>,
}

#[deprecated(since = "0.1.0", note = "renamed to `Combobox`")]
pub type ComboBox = Combobox;

fn trigger_parts(bounds: Rect, trigger: &ResolvedStyle, rtl: bool) -> (Rect, Rect) {
    let inner = content_rect(bounds, trigger, rtl);
    let icon_width = trigger.icon_size.min(inner.size.width);
    let icon_x = if rtl {
        inner.origin.x
    } else {
        inner.max_x() - icon_width
    };
    let icon = Rect::from_xywh(icon_x, inner.origin.y, icon_width, inner.size.height);
    let mut text = inner;
    text.size.width = (inner.size.width - icon_width - trigger.gap).max(0.0);
    if rtl {
        text.origin.x = inner.max_x() - text.size.width;
    }
    (text, icon)
}

impl Combobox {
    pub fn new(name: impl Into<String>, editable: bool) -> Self {
        let name = name.into();
        Self {
            editor: TextField::new(name.clone(), "").quiet(),
            name,
            editable,
            mode: CompletionMode::Prefix,
            items: Vec::new(),
            selected: None,
            placeholder: String::new(),
            open: false,
            matches: Vec::new(),
            highlighted: None,
            committed: (String::new(), None),
            invalid: false,
            enabled: true,
            metrics: ComboMetrics::resolve(&Styles::new(), &DesignTokens::light()),
            reveal: Reveal::default(),
            motion_ms: 0,
            anchor: Rect::default(),
            list_width: 0.0,
            text_rect: Rect::default(),
            chevron: Rect::default(),
            bounds: Rect::from_xywh(0.0, 0.0, f64::MAX, f64::MAX),
            first: 0,
            page: POPUP_ROWS,
            widest: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.set_placeholder(placeholder);
        self
    }

    pub fn set_placeholder(&mut self, placeholder: impl Into<String>) {
        self.placeholder = placeholder.into();
        self.editor.set_placeholder(self.placeholder.clone());
    }

    pub fn placeholder(&self) -> &str {
        &self.placeholder
    }

    pub fn set_metrics(&mut self, styles: &Styles, tokens: &DesignTokens) {
        self.metrics = ComboMetrics::resolve(styles, tokens);
    }
    pub fn set_completion_mode(&mut self, mode: CompletionMode) {
        self.mode = mode;
        self.refilter();
    }
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        self.editor.set_enabled_state(enabled);
        if !enabled {
            self.open = false;
        }
    }

    #[must_use]
    pub fn with_invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    pub fn set_invalid(&mut self, invalid: bool) {
        self.invalid = invalid;
    }

    pub fn items(&self) -> &[ComboItem] {
        &self.items
    }
    pub fn selected(&self) -> Option<ItemKey> {
        self.selected
    }
    pub fn text(&self) -> &str {
        self.editor.value()
    }
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn highlighted(&self) -> Option<ItemKey> {
        self.highlighted
    }
    pub fn suggestions(&self) -> Vec<&ComboItem> {
        self.matches
            .iter()
            .map(|index| &self.items[*index])
            .collect()
    }

    pub fn completion_suffix(&self) -> Option<&str> {
        if !self.editable || self.mode != CompletionMode::Prefix || self.text().is_empty() {
            return None;
        }
        let item = &self.items[*self.matches.first()?];
        let typed = self.text().chars().count();
        let boundary = item.text.char_indices().nth(typed).map(|(byte, _)| byte)?;
        Some(&item.text[boundary..])
    }

    pub fn set_items(&mut self, items: Vec<ComboItem>) {
        self.items = items;
        self.widest.clear();
        let known = |key: Option<ItemKey>, items: &[ComboItem]| {
            key.filter(|key| items.iter().any(|item| item.key == *key))
        };
        self.selected = known(self.selected, &self.items);
        self.committed.1 = known(self.committed.1, &self.items);
        if !self.editable {
            let text = self
                .selected_item()
                .map(|item| item.text.clone())
                .unwrap_or_default();
            self.set_text(&text);
            self.committed = (text, self.selected);
        }
        self.refilter();
    }

    pub fn select(&mut self, key: Option<ItemKey>) {
        self.selected = key.filter(|key| self.items.iter().any(|item| item.key == *key));
        let text = self
            .selected_item()
            .map(|item| item.text.clone())
            .unwrap_or_default();
        self.set_text(&text);
        self.committed = (text, self.selected);
        self.refilter();
    }

    fn selected_item(&self) -> Option<&ComboItem> {
        let key = self.selected?;
        self.items.iter().find(|item| item.key == key)
    }

    fn set_text(&mut self, text: &str) {
        self.editor.replace_value(text);
    }

    fn find_text(&self, text: &str) -> Option<ItemKey> {
        let folded = fold_for_search(text);
        self.items
            .iter()
            .find(|item| fold_for_search(&item.text) == folded)
            .map(|item| item.key)
    }

    fn refilter(&mut self) {
        let needle = fold_for_search(self.text());
        let filtering = self.editable && !needle.is_empty();
        self.matches = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                if !filtering {
                    return true;
                }
                let hay = fold_for_search(&item.text);
                match self.mode {
                    CompletionMode::Prefix => hay.starts_with(&needle),
                    CompletionMode::Contains => hay.contains(&needle),
                }
            })
            .map(|(index, _)| index)
            .collect();
        let visible = |key: ItemKey| {
            self.matches
                .iter()
                .any(|index| self.items[*index].key == key)
        };
        if self.highlighted.is_none_or(|key| !visible(key)) {
            self.highlighted = self
                .selected
                .filter(|key| visible(*key))
                .or_else(|| self.matches.first().map(|index| self.items[*index].key));
        }
        self.reveal_highlight();
    }

    fn reveal_highlight(&mut self) {
        let page = self.page.max(1);
        let position = self.highlighted.and_then(|key| {
            self.matches
                .iter()
                .position(|index| self.items[*index].key == key)
        });
        if let Some(position) = position {
            if position < self.first {
                self.first = position;
            } else if position >= self.first + page {
                self.first = position + 1 - page;
            }
        }
        self.first = self.first.min(self.matches.len().saturating_sub(page));
    }

    fn scroll_rows(&mut self, rows: isize) -> bool {
        let last = self.matches.len().saturating_sub(self.page.max(1));
        let first = self.first.saturating_add_signed(rows).min(last);
        let changed = first != self.first;
        self.first = first;
        changed
    }

    fn rows_in(&self, popup: Rect) -> usize {
        let inner = (popup.size.height - 2.0 * self.metrics.inset).max(0.0);
        (inner / self.metrics.row).floor() as usize
    }

    fn open_popup(&mut self) -> ComboChange {
        if self.open || !self.enabled {
            return ComboChange::None;
        }
        self.open = true;
        if !self.editable {
            self.highlighted = self
                .selected
                .or_else(|| self.items.first().map(|item| item.key));
        }
        self.refilter();
        ComboChange::Opened
    }

    fn close(&mut self) -> ComboChange {
        if self.open {
            self.open = false;
            ComboChange::Closed
        } else {
            ComboChange::None
        }
    }

    fn move_highlight(&mut self, delta: isize) -> ComboChange {
        if self.matches.is_empty() {
            return ComboChange::None;
        }
        let position = self.highlighted.and_then(|key| {
            self.matches
                .iter()
                .position(|index| self.items[*index].key == key)
        });
        let last = self.matches.len() as isize - 1;
        let next = match position {
            Some(position) => (position as isize + delta).clamp(0, last),
            None if delta > 0 => 0,
            None => last,
        } as usize;
        let key = self.items[self.matches[next]].key;
        if self.highlighted == Some(key) {
            return ComboChange::None;
        }
        self.highlighted = Some(key);
        self.reveal_highlight();
        ComboChange::Highlighted
    }

    fn commit_key(&mut self, key: Option<ItemKey>) -> ComboChange {
        self.open = false;
        match key.and_then(|key| self.items.iter().find(|item| item.key == key)) {
            Some(item) => {
                self.selected = Some(item.key);
                let text = item.text.clone();
                self.set_text(&text);
            }
            None if self.editable => self.selected = self.find_text(self.text()),
            None => return ComboChange::Closed,
        }
        self.committed = (self.text().to_owned(), self.selected);
        self.refilter();
        ComboChange::Committed(self.selected)
    }

    fn revert(&mut self) -> ComboChange {
        let (text, selected) = self.committed.clone();
        let edited = text != self.text() || selected != self.selected;
        self.set_text(&text);
        self.selected = selected;
        self.refilter();
        match self.close() {
            ComboChange::None if edited => ComboChange::TextChanged,
            change => change,
        }
    }

    fn blur(&mut self) -> ComboChange {
        if !self.editable {
            return self.close();
        }
        if self.text() == self.committed.0 {
            return self.revert();
        }
        match self.find_text(self.text()) {
            Some(key) => self.commit_key(Some(key)),
            None if self.text().is_empty() => self.commit_key(None),
            None => self.revert(),
        }
    }

    pub fn handle(&mut self, input: ComboInput) -> ComboChange {
        if !self.enabled {
            return ComboChange::None;
        }
        match input {
            ComboInput::Press => {
                if self.open {
                    self.close()
                } else {
                    self.open_popup()
                }
            }
            ComboInput::Dismiss => self.close(),
            ComboInput::Blur => self.blur(),
            ComboInput::Choose(index) => match self.matches.get(index) {
                Some(index) => {
                    let key = self.items[*index].key;
                    self.commit_key(Some(key))
                }
                None => ComboChange::None,
            },
            ComboInput::Text(text) if self.editable => {
                let text = format!("{}{text}", self.text());
                self.set_text(&text);
                self.after_edit()
            }
            ComboInput::SetText(text) if self.editable => {
                self.set_text(&text);
                self.after_edit()
            }
            ComboInput::Text(_) | ComboInput::SetText(_) => ComboChange::None,
            ComboInput::Key { key, alt } => self.handle_key(key, alt),
            ComboInput::Semantic(action, value) => match action {
                SemanticAction::ShowMenu | SemanticAction::Expand => self.open_popup(),
                SemanticAction::Collapse | SemanticAction::Dismiss => self.close(),
                SemanticAction::SetValue => {
                    let Some(value) = value else {
                        return ComboChange::None;
                    };
                    let key = self.find_text(&value);
                    if key.is_none() && self.editable {
                        self.set_text(&value);
                    }
                    if key.is_some() || self.editable {
                        self.commit_key(key)
                    } else {
                        ComboChange::None
                    }
                }
                _ => ComboChange::None,
            },
        }
    }

    fn after_edit(&mut self) -> ComboChange {
        self.highlighted = None;
        self.selected = None;
        self.refilter();
        if !self.text().is_empty() {
            self.open = true;
        }
        ComboChange::TextChanged
    }

    fn handle_key(&mut self, key: Key, alt: bool) -> ComboChange {
        let edge = !self.editable && matches!(key, Key::Home | Key::End);
        match (key, self.open) {
            (Key::ArrowDown, false) if alt || self.editable => self.open_popup(),
            (Key::ArrowDown | Key::ArrowUp, false) => {
                let delta = if key == Key::ArrowDown { 1 } else { -1 };
                self.highlighted = self.selected;
                match self.move_highlight(delta) {
                    ComboChange::Highlighted => self.commit_key(self.highlighted),
                    _ => ComboChange::None,
                }
            }
            (Key::Space, false) if !self.editable => self.open_popup(),
            (Key::ArrowDown, true) => self.move_highlight(1),
            (Key::ArrowUp, true) => self.move_highlight(-1),
            (Key::PageDown, true) => self.move_highlight(self.page.max(1) as isize),
            (Key::PageUp, true) => self.move_highlight(-(self.page.max(1) as isize)),
            (Key::End, true) if edge => self.move_highlight(isize::MAX / 2),
            (Key::Home, true) if edge => self.move_highlight(-(isize::MAX / 2)),
            (Key::Enter, true) | (Key::Space, true) if !self.editable || key == Key::Enter => {
                self.commit_key(self.highlighted)
            }
            (Key::Enter, false) if self.editable => self.commit_key(None),
            (Key::Tab, true) if self.highlighted.is_some() => self.commit_key(self.highlighted),
            (Key::Escape, _) if self.editable => self.revert(),
            (Key::Escape, true) => self.close(),
            _ => ComboChange::None,
        }
    }

    pub fn visual_state(&self, host: VisualState) -> VisualState {
        host.set(VisualState::OPEN, self.open)
            .set(VisualState::DISABLED, !self.enabled)
            .set(VisualState::INVALID, host.invalid() || self.invalid)
    }

    pub fn paint(&self, cx: &mut PaintContext<'_>, host: VisualState, placeholder: &str) {
        let state = self.visual_state(host);
        let query = |slot| StyleQuery::new(ControlKind::Combobox, slot).state(state);
        let (trigger, value, muted) = (
            cx.style(query(Slot::Trigger)),
            cx.style(query(Slot::Value)),
            cx.style(query(Slot::Placeholder)),
        );
        let bounds = cx.bounds;
        cx.slot(bounds, &trigger, |_, _| {});
        let (text, icon) = trigger_parts(bounds, &trigger, cx.rtl);
        cx.icon(icon, Icon::ChevronDown, &muted);
        let placeholder = if placeholder.is_empty() {
            &self.placeholder
        } else {
            placeholder
        };
        if self.text().is_empty() && !(self.editable && state.focused()) {
            cx.label(text, placeholder, &muted, TextAlign::Start);
            return;
        }
        let typed = if self.editable {
            self.editor.paint_hosted_text(cx, text, state);
            let width = cx.measure(self.text(), &value).min(text.size.width);
            let x = if cx.rtl {
                text.max_x() - width
            } else {
                text.origin.x
            };
            Rect::from_xywh(x, text.origin.y, width, text.size.height)
        } else {
            cx.label(text, self.text(), &value, TextAlign::Start)
        };
        let at_end = self.editor.selection().is_empty()
            && self.editor.caret() + 1 >= grapheme_boundaries(self.text()).len();
        if let Some(suffix) = self
            .completion_suffix()
            .filter(|_| state.focused() && at_end)
        {
            let rest = if cx.rtl {
                Rect::from_xywh(
                    text.origin.x,
                    text.origin.y,
                    (typed.origin.x - text.origin.x).max(0.0),
                    text.size.height,
                )
            } else {
                Rect::from_xywh(
                    typed.max_x(),
                    text.origin.y,
                    (text.max_x() - typed.max_x()).max(0.0),
                    text.size.height,
                )
            };
            cx.label(rest, suffix, &muted, TextAlign::Start);
        }
    }

    pub fn popup_rect(&self, anchor: Rect, max_rows: usize, bounds: Rect) -> Rect {
        let rows = self.matches.len().clamp(1, max_rows.max(1)) as f64;
        let size = Size::new(
            anchor.size.width.max(self.list_width),
            rows * self.metrics.row + 2.0 * self.metrics.inset,
        );
        let anchor = gap_anchor(anchor, self.metrics.inset, None);
        place_popup(anchor, size, bounds, Placement::Below, LayoutDirection::Ltr).rect
    }

    pub fn suggestion_at(&self, popup: Rect, point: Point) -> Option<usize> {
        if !popup.contains(point) {
            return None;
        }
        let y = point.y - popup.origin.y - self.metrics.inset;
        let row = (y / self.metrics.row).floor();
        if row < 0.0 || row as usize >= self.rows_in(popup) {
            return None;
        }
        let index = self.first + row as usize;
        (index < self.matches.len()).then_some(index)
    }

    pub fn paint_popup(&self, cx: &mut PaintContext<'_>) {
        if self.open {
            self.paint_rows(cx);
        }
    }

    fn paint_rows(&self, cx: &mut PaintContext<'_>) {
        let popup = cx.bounds;
        let query = |slot| StyleQuery::new(ControlKind::Combobox, slot);
        let content = cx.style(query(Slot::Content));
        cx.slot(popup, &content, |_, _| {});
        let inner = content_rect(popup, &content, cx.rtl);
        let row_at = |index: usize| {
            Rect::from_xywh(
                inner.origin.x,
                inner.origin.y + index as f64 * self.metrics.row,
                inner.size.width,
                self.metrics.row,
            )
        };
        if self.matches.is_empty() {
            let style = cx.style(query(Slot::Item));
            let muted = cx.style(query(Slot::Placeholder));
            let empty = cx.strings.message("choscorui.combobox.no_results", &[]);
            cx.slot(row_at(0), &style, |cx, text| {
                cx.label(text, &empty, &muted, TextAlign::Start);
            });
            return;
        }
        let rows = self.rows_in(popup);
        let shown = self.suggestions().into_iter().skip(self.first).take(rows);
        for (index, item) in shown.enumerate() {
            let state = VisualState::NONE
                .set(VisualState::HIGHLIGHTED, self.highlighted == Some(item.key))
                .set(VisualState::SELECTED, self.selected == Some(item.key));
            let style = cx.style(query(Slot::Item).state(state));
            let indicator = cx.style(query(Slot::ItemIndicator).state(state));
            let row = row_at(index);
            cx.slot(row, &style, |cx, text| {
                cx.label(text, &item.text, &style, TextAlign::Start);
            });
            if state.selected() {
                let width = indicator.min_width;
                let x = if cx.rtl {
                    row.origin.x + style.padding.inline_start
                } else {
                    row.max_x() - style.padding.inline_start - width
                };
                let mark = Rect::from_xywh(x, row.origin.y, width, row.size.height);
                cx.icon(mark, Icon::Check, &indicator);
            }
        }
    }

    pub fn semantics(&self) -> SemanticNode {
        let mut actions = Vec::new();
        if self.enabled {
            actions.push(SemanticAction::ShowMenu);
            actions.push(SemanticAction::SetValue);
            actions.push(SemanticAction::Focus);
        }
        SemanticNode {
            role: SemanticRole::ComboBox,
            name: self.name.clone(),
            description: String::new(),
            value: Some(self.text().to_owned()),
            state: SemanticState {
                disabled: !self.enabled,
                expanded: Some(self.open),
                invalid: self.invalid,
                ..SemanticState::default()
            },
            relations: Vec::new(),
            actions,
            text: None,
        }
    }

    pub fn suggestion_parts(&self, popup: Rect, parts: &mut SemanticParts) {
        if !self.open {
            return;
        }
        parts.push(None, SemanticRole::List, &self.name, popup);
        let list = Some(parts.len() - 1);
        let rows = self.rows_in(popup);
        let shown = self.suggestions().into_iter().enumerate();
        for (row, (index, item)) in shown.skip(self.first).take(rows).enumerate() {
            let bounds = Rect::from_xywh(
                popup.origin.x,
                popup.origin.y + self.metrics.inset + row as f64 * self.metrics.row,
                popup.size.width,
                self.metrics.row,
            );
            let part = crate::hosted::pressable(
                parts,
                list,
                SemanticRole::ListItem,
                &item.text,
                bounds,
                true,
            );
            part.node.state.selected = Some(self.selected == Some(item.key));
            part.item(index);
            if self.highlighted == Some(item.key) {
                parts.set_focused(Some(parts.len() - 1));
            }
        }
    }
}

pub fn text_key(text: &str) -> ItemKey {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    ItemKey(hash)
}

pub struct FontChooser {
    combo: Combobox,
    fallback: String,
}

impl FontChooser {
    pub fn new(families: Vec<String>, current: &str, fallback: impl Into<String>) -> Self {
        let mut combo = Combobox::new("", true);
        combo.set_items(
            families
                .into_iter()
                .map(|family| ComboItem {
                    key: text_key(&family),
                    text: family,
                })
                .collect(),
        );
        combo.set_text(current);
        combo.commit_key(None);
        Self {
            combo,
            fallback: fallback.into(),
        }
    }
    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.combo.name = name.into();
        self
    }
    pub fn combo(&self) -> &Combobox {
        &self.combo
    }
    pub fn handle(&mut self, input: ComboInput) -> ComboChange {
        self.combo.handle(input)
    }
    pub fn is_missing(&self) -> bool {
        let (text, key) = &self.combo.committed;
        key.is_none() && !text.trim().is_empty()
    }
    pub fn resolved_family(&self) -> &str {
        self.combo
            .committed
            .1
            .and_then(|key| self.combo.items().iter().find(|item| item.key == key))
            .map_or(self.fallback.as_str(), |item| item.text.as_str())
    }
    pub fn semantics(&self, strings: &Localizer) -> SemanticNode {
        let mut node = self.combo.semantics();
        if node.name.is_empty() {
            node.name = strings.message("choscorui.font", &[]);
        }
        if self.is_missing() {
            node.description =
                strings.message("choscorui.font.fallback", &[("font", &self.fallback)]);
            node.state.invalid = true;
        }
        node
    }
}

impl Combobox {
    fn selected_index(&self) -> Option<usize> {
        let key = self.selected?;
        self.items.iter().position(|item| item.key == key)
    }

    fn hosted_popup(&self) -> Rect {
        self.popup_rect(self.anchor, POPUP_ROWS, self.bounds)
    }

    fn report(&mut self, cx: &mut ControlContext<'_>, before: (String, Option<ItemKey>)) {
        let (text, selected) = before;
        if self.editable && self.text() != text {
            cx.emit(ControlMessage::Changed(ControlValue::Text(
                self.text().to_owned(),
            )));
        }
        if self.selected != selected {
            cx.emit(ControlMessage::Changed(ControlValue::Index(
                self.selected_index(),
            )));
        }
        if self.reveal.open != self.open {
            self.reveal.set(self.open, cx.time());
            cx.emit(ControlMessage::OpenChanged(self.open));
        }
        cx.request_paint();
        cx.request_semantics();
    }

    fn pointer_input(
        &mut self,
        cx: &mut ControlContext<'_>,
        event: &PointerEvent,
    ) -> (Option<ComboInput>, EventReply) {
        let popup = self.hosted_popup();
        match *event {
            PointerEvent::Down {
                position,
                button: PointerButton::Primary,
            } => {
                if self.open && popup.contains(position) {
                    (None, EventReply::Stop)
                } else if self.editable && !self.chevron.contains(position) {
                    (None, EventReply::Continue)
                } else if cx.bounds().contains(position) {
                    cx.request_focus();
                    (Some(ComboInput::Press), EventReply::Stop)
                } else {
                    (None, EventReply::Continue)
                }
            }
            PointerEvent::Up { position, .. } if self.open => {
                match self.suggestion_at(popup, position) {
                    Some(index) => (Some(ComboInput::Choose(index)), EventReply::Stop),
                    None => (None, EventReply::Continue),
                }
            }
            PointerEvent::Wheel {
                position,
                delta,
                unit,
            } if self.open && popup.contains(position) => {
                let rows = match unit {
                    WheelUnit::Lines => delta.y,
                    WheelUnit::Points => delta.y / self.metrics.row,
                };
                if self.scroll_rows(rows.round() as isize) {
                    cx.request_paint();
                }
                (None, EventReply::Stop)
            }
            PointerEvent::Move { position } if self.open => {
                if let Some(index) = self.suggestion_at(popup, position) {
                    let key = self.items[self.matches[index]].key;
                    if self.highlighted != Some(key) {
                        self.highlighted = Some(key);
                        cx.request_paint();
                    }
                }
                (None, EventReply::Continue)
            }
            _ => (None, EventReply::Continue),
        }
    }

    fn edit_event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        if !self.editable || !self.enabled {
            return EventReply::Continue;
        }
        let before = (self.text().to_owned(), self.selected);
        let reply = self.editor.hosted_event(cx, event, self.text_rect);
        if self.text() != before.0 {
            self.after_edit();
            self.report(cx, before);
        }
        reply
    }

    fn widest_item(&mut self, cx: &MeasureContext<'_>, spec: TypeSpec) -> f64 {
        if let Some((_, width)) = self.widest.iter().find(|(known, _)| *known == spec) {
            return *width;
        }
        let width = self
            .items
            .iter()
            .map(|item| cx.text.width(&item.text, &spec))
            .fold(0.0, f64::max);
        self.widest.push((spec, width));
        width
    }
}

impl CustomControl for Combobox {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        let query = |slot| StyleQuery::new(ControlKind::Combobox, slot);
        let (trigger, value) = (cx.style(query(Slot::Trigger)), cx.style(query(Slot::Value)));
        let widest = self.widest_item(cx, value.text);
        let widest = widest
            .max(cx.text.width(self.text(), &value.text))
            .max(cx.text.width(&self.placeholder, &value.text));
        let width = trigger.padding.horizontal() + widest + trigger.gap + trigger.icon_size;
        let height = (value.text.line_height + trigger.padding.vertical()).max(trigger.min_height);
        Measured::new(Size::new(width.max(trigger.min_width), height))
    }

    fn arrange(&mut self, cx: &MeasureContext<'_>, bounds: Rect) {
        self.set_metrics(cx.styles, cx.tokens);
        self.anchor = bounds;
        self.bounds = cx.popup_bounds();
        let query = |slot| StyleQuery::new(ControlKind::Combobox, slot);
        let (content, item) = (cx.style(query(Slot::Content)), cx.style(query(Slot::Item)));
        let widest = self.widest_item(cx, item.text);
        self.list_width = widest + item.padding.horizontal() + content.padding.horizontal();
        let trigger = cx.style(query(Slot::Trigger));
        (self.text_rect, self.chevron) = trigger_parts(bounds, &trigger, cx.rtl());
        let full = place_popup(
            gap_anchor(bounds, self.metrics.inset, None),
            Size::new(
                bounds.size.width.max(self.list_width),
                POPUP_ROWS as f64 * self.metrics.row + 2.0 * self.metrics.inset,
            ),
            self.bounds,
            Placement::Below,
            LayoutDirection::Ltr,
        );
        self.page = self.rows_in(full.rect).clamp(1, POPUP_ROWS);
        self.reveal_highlight();
        self.motion_ms = cx
            .style(StyleQuery::new(ControlKind::Combobox, Slot::Content).state(VisualState::OPEN))
            .motion_ms;
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        if cx.phase() != EventPhase::Target {
            return EventReply::Continue;
        }
        let (input, reply) = match event {
            ControlEvent::Pointer(pointer) => self.pointer_input(cx, pointer),
            ControlEvent::Key(KeyEvent::Down { key, .. }) => {
                let input = ComboInput::Key {
                    key: *key,
                    alt: cx.modifiers().option,
                };
                (Some(input), EventReply::Continue)
            }
            ControlEvent::Dismiss | ControlEvent::FocusChanged(false) => {
                self.edit_event(cx, event);
                let input = if matches!(event, ControlEvent::Dismiss) {
                    ComboInput::Dismiss
                } else {
                    ComboInput::Blur
                };
                (Some(input), EventReply::Continue)
            }
            _ => (None, EventReply::Continue),
        };
        if let Some(input) = input {
            let before = (self.text().to_owned(), self.selected);
            let tab = matches!(input, ComboInput::Key { key: Key::Tab, .. });
            let dismiss = matches!(
                input,
                ComboInput::Dismiss
                    | ComboInput::Blur
                    | ComboInput::Key {
                        key: Key::Escape,
                        ..
                    }
            );
            let change = self.handle(input);
            if change != ComboChange::None {
                self.report(cx, before);
                if dismiss && change == ComboChange::Closed {
                    cx.emit(ControlMessage::Dismissed);
                }
                return if tab {
                    EventReply::Continue
                } else {
                    EventReply::Stop
                };
            }
        }
        if reply == EventReply::Stop || matches!(event, ControlEvent::FocusChanged(false)) {
            return reply;
        }
        self.edit_event(cx, event)
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let host = cx.state;
        Combobox::paint(self, cx, host, "");
    }

    fn overlay(&self) -> Option<Rect> {
        self.open.then(|| self.hosted_popup())
    }

    fn paint_overlay(&self, cx: &mut PaintContext<'_>) {
        let progress = self.reveal.progress(cx.tokens, self.motion_ms, cx.time);
        if progress <= 0.0 {
            return;
        }
        let popup = self.hosted_popup();
        let slide = (0.0, -cx.tokens.spacing * 2.0);
        let bounds = cx.bounds;
        cx.bounds = popup;
        Reveal::paint(cx, popup, progress, slide, |cx| self.paint_rows(cx));
        cx.bounds = bounds;
    }

    fn animating(&self, time: f64) -> bool {
        self.reveal.animating(self.motion_ms, time)
    }

    fn semantics(&self) -> SemanticNode {
        Combobox::semantics(self)
    }

    fn semantic_parts(&self, _strings: &Localizer, parts: &mut SemanticParts) {
        self.suggestion_parts(self.hosted_popup(), parts);
    }

    fn text_input(&self) -> Option<TextInputInfo> {
        self.editable
            .then(|| self.editor.hosted_text_input())
            .flatten()
    }

    fn perform(
        &mut self,
        cx: &mut ControlContext<'_>,
        action: SemanticAction,
        value: Option<&str>,
    ) -> bool {
        if action == SemanticAction::Focus {
            cx.request_focus();
            return true;
        }
        let before = (self.text().to_owned(), self.selected);
        let change = self.handle(ComboInput::Semantic(action, value.map(str::to_string)));
        if change == ComboChange::None {
            return false;
        }
        self.report(cx, before);
        true
    }

    fn set_enabled(&mut self, enabled: bool) {
        Combobox::set_enabled(self, enabled);
        if !enabled {
            self.reveal = Reveal::default();
        }
    }

    fn set_value(&mut self, value: &ControlValue) -> bool {
        match value {
            ControlValue::Index(index) => {
                let key = index
                    .and_then(|index| self.items.get(index))
                    .map(|item| item.key);
                if index.is_some() && key.is_none() {
                    return false;
                }
                self.select(key);
                true
            }
            ControlValue::Text(text) => {
                let key = self.find_text(text);
                if key.is_none() && !self.editable {
                    return false;
                }
                self.select(key);
                self.set_text(text);
                self.committed.0.clone_from(text);
                self.refilter();
                true
            }
            _ => false,
        }
    }

    fn set_open(&mut self, open: bool, time: f64) -> bool {
        if open {
            self.open_popup();
        } else {
            self.close();
        }
        self.reveal.set(self.open, time);
        self.open == open
    }
}

impl CustomControl for FontChooser {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        CustomControl::measure(&mut self.combo, cx)
    }

    fn arrange(&mut self, cx: &MeasureContext<'_>, bounds: Rect) {
        CustomControl::arrange(&mut self.combo, cx, bounds);
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        self.combo.event(cx, event)
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let host = cx.state.set(
            VisualState::INVALID,
            cx.state.invalid() || self.is_missing(),
        );
        self.combo.paint(cx, host, "");
    }

    fn overlay(&self) -> Option<Rect> {
        self.combo.overlay()
    }

    fn paint_overlay(&self, cx: &mut PaintContext<'_>) {
        self.combo.paint_overlay(cx);
    }

    fn animating(&self, time: f64) -> bool {
        self.combo.animating(time)
    }

    fn semantics(&self) -> SemanticNode {
        self.semantics_in(Localizer::builtin())
    }

    fn semantics_in(&self, strings: &Localizer) -> SemanticNode {
        FontChooser::semantics(self, strings)
    }

    fn semantic_parts(&self, strings: &Localizer, parts: &mut SemanticParts) {
        self.combo.semantic_parts(strings, parts);
    }

    fn text_input(&self) -> Option<TextInputInfo> {
        self.combo.text_input()
    }

    fn perform(
        &mut self,
        cx: &mut ControlContext<'_>,
        action: SemanticAction,
        value: Option<&str>,
    ) -> bool {
        self.combo.perform(cx, action, value)
    }

    fn set_enabled(&mut self, enabled: bool) {
        CustomControl::set_enabled(&mut self.combo, enabled);
    }

    fn set_value(&mut self, value: &ControlValue) -> bool {
        CustomControl::set_value(&mut self.combo, value)
    }

    fn set_open(&mut self, open: bool, time: f64) -> bool {
        self.combo.set_open(open, time)
    }
}
