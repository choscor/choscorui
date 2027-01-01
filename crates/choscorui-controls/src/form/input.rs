use crate::custom::{
    ControlContext, ControlEvent, ControlMessage, ControlValue, CustomControl, MeasureContext,
};
use crate::style::{ControlKind, PaintContext, ResolvedStyle, Slot, StyleQuery};
use crate::text_field::{TextField, ValidationState};
use crate::text_menu::{TextMenu, TextMenuAction, TextMenuContent, TextMenuReply};
use crate::{CharClass, DateInput, InputFilter, InputMask, NumberInput, ValidationError};
use choscorui_core::{
    EventPhase, EventReply, Key, KeyEvent, Localizer, Measured, Point, Rect, SemanticAction,
    SemanticNode, SemanticParts, SemanticRole, Size, TextInputInfo,
};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum InputType {
    #[default]
    Text,
    Email,
    Url,
    Tel,
    Search,
    Number,
}

impl InputType {
    fn filter(self) -> Option<InputFilter> {
        match self {
            Self::Tel => Some(InputFilter::new().chars(CharClass::Custom(Rc::new(|ch| {
                ch.is_ascii_digit() || matches!(ch, ' ' | '+' | '-' | '(' | ')' | '.')
            })))),
            Self::Number => Some(InputFilter::new().rule(|text| {
                let digits = text.strip_prefix('-').unwrap_or(text);
                digits.chars().all(|ch| ch.is_ascii_digit() || ch == '.')
                    && digits.matches('.').count() <= 1
            })),
            Self::Text | Self::Email | Self::Url | Self::Search => None,
        }
    }

    fn check(self, text: &str) -> Option<ValidationError> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let fits = match self {
            Self::Text | Self::Search => true,
            Self::Email => text.split_once('@').is_some_and(|(local, domain)| {
                !local.is_empty()
                    && !domain.contains('@')
                    && domain.contains('.')
                    && !domain.starts_with('.')
                    && !domain.ends_with('.')
                    && !text.contains(char::is_whitespace)
            }),
            Self::Url => text.split_once("://").is_some_and(|(scheme, rest)| {
                !scheme.is_empty()
                    && scheme
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || ch == '+')
                    && !rest.is_empty()
                    && !rest.contains(char::is_whitespace)
            }),
            Self::Tel => text.chars().filter(char::is_ascii_digit).count() >= 3,
            Self::Number => text.parse::<f64>().is_ok_and(f64::is_finite),
        };
        (!fits).then_some(match self {
            Self::Email => ValidationError::Email,
            Self::Url => ValidationError::Url,
            Self::Tel => ValidationError::Tel,
            _ => ValidationError::Number(crate::NumberError::NotANumber),
        })
    }
}

#[derive(Clone, Debug)]
enum Rule {
    None,
    Number(NumberInput),
    Date(DateInput),
}

pub struct Input {
    editor: TextField,
    kind: InputType,
    rule: Rule,
    validation: ValidationState,
    own: ValidationState,
    menu: TextMenu,
}

impl Input {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self::with_editor(TextField::new(name, value))
    }

    pub fn password(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self::with_editor(TextField::password(name, value))
    }

    fn with_editor(editor: TextField) -> Self {
        Self {
            editor,
            kind: InputType::Text,
            rule: Rule::None,
            validation: ValidationState::Valid,
            own: ValidationState::Valid,
            menu: TextMenu::default(),
        }
    }

    #[must_use]
    pub fn with_placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.editor = self.editor.with_placeholder(placeholder);
        self
    }

    #[must_use]
    pub fn with_filter(mut self, filter: InputFilter) -> Self {
        self.editor.set_filter(filter);
        self
    }

    #[must_use]
    pub fn max_length(self, length: usize) -> Self {
        let filter = self.editor.filter().clone().max_length(length);
        self.with_filter(filter)
    }

    #[must_use]
    pub fn filter(self, class: CharClass) -> Self {
        let filter = self.editor.filter().clone().chars(class);
        self.with_filter(filter)
    }

    #[must_use]
    pub fn masked(self, mask: InputMask) -> Self {
        let value = mask.apply(self.value()).display;
        let mut input = self.with_filter(InputFilter::masked(mask));
        input.editor.replace_value(&value);
        input
    }

    #[must_use]
    pub fn with_type(mut self, kind: InputType) -> Self {
        self.kind = kind;
        match kind.filter() {
            Some(filter) => self.with_filter(filter),
            None => self,
        }
    }

    #[must_use]
    pub fn with_number(mut self, rule: NumberInput) -> Self {
        self.own = rule.validate(self.value()).0;
        let filter = rule.filter();
        self.rule = Rule::Number(rule);
        self.sync();
        self.with_filter(filter)
    }

    #[must_use]
    pub fn with_date(mut self, rule: DateInput) -> Self {
        self.own = rule.validate(self.value()).0;
        let filter = rule.filter();
        self.rule = Rule::Date(rule);
        self.sync();
        self.with_filter(filter)
    }

    pub fn field(&self) -> &TextField {
        &self.editor
    }

    pub fn value(&self) -> &str {
        self.editor.value()
    }

    pub fn set_validation(&mut self, validation: ValidationState) {
        self.validation = validation;
        self.sync();
    }

    pub fn validation(&self) -> ValidationState {
        match (&self.validation, &self.own) {
            (ValidationState::Invalid(_), _) | (_, ValidationState::Valid) => {
                self.validation.clone()
            }
            (_, own) => own.clone(),
        }
    }

    fn sync(&mut self) {
        let validation = self.validation();
        self.editor.set_validation_state(validation);
    }

    fn typed(&self) -> ValidationState {
        let text = self.value();
        match &self.rule {
            Rule::Number(rule) => rule.validate(text).0,
            Rule::Date(rule) => rule.validate(text).0,
            Rule::None => ValidationState::Valid,
        }
    }

    fn commit(&mut self, cx: &mut ControlContext<'_>) -> bool {
        let text = self.value().to_owned();
        let (state, formatted) = match &self.rule {
            Rule::Number(rule) => {
                let (state, value) = rule.commit(&text);
                (state, value.map(|value| rule.format(value)))
            }
            Rule::Date(rule) => {
                let (state, date) = rule.commit(&text);
                (state, date.map(|(_, text)| text))
            }
            Rule::None => match self.kind.check(&text) {
                Some(error) => (ValidationState::Invalid(error), None),
                None => (ValidationState::Valid, None),
            },
        };
        if let Some(formatted) = formatted.filter(|formatted| *formatted != text) {
            self.editor.replace_value(&formatted);
            cx.emit(ControlMessage::Changed(ControlValue::Text(formatted)));
        }
        let valid = state == ValidationState::Valid;
        if state != self.own {
            self.own = state;
            self.sync();
            cx.request_paint();
            cx.request_semantics();
        }
        valid
    }

    fn checks(&self) -> bool {
        !matches!(self.rule, Rule::None) || self.kind != InputType::Text
    }

    fn edited(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        let before = self.value().to_owned();
        let bounds = cx.bounds();
        let reply = self.editor.hosted_event(cx, event, bounds);
        if self.checks() && self.value() != before {
            self.own = self.typed();
            self.sync();
        }
        reply
    }

    fn open_menu(&mut self, cx: &mut ControlContext<'_>, at: Point, keyboard: bool) {
        let content = TextMenuContent {
            selected: !self.editor.selected_text().is_empty(),
            editable: true,
            ..TextMenuContent::default()
        };
        self.menu.open(cx, (at, keyboard), content);
    }

    fn style(&self, style: impl Fn(StyleQuery) -> ResolvedStyle) -> ResolvedStyle {
        style(StyleQuery::new(ControlKind::Input, Slot::Root))
    }
}

pub(crate) fn default_width(cx: &MeasureContext<'_>, style: &ResolvedStyle) -> f64 {
    let natural = (cx.tokens.spacing * 60.0).max(style.min_width);
    let max = cx.constraints.max.width;
    if max.is_finite() {
        max.max(style.min_width)
    } else {
        natural
    }
}

impl CustomControl for Input {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        let style = self.style(|query| cx.style(query));
        let height = (style.text.line_height + style.padding.vertical()).max(style.min_height);
        Measured {
            size: Size::new(default_width(cx, &style), height),
            baseline: None,
        }
    }

    fn arrange(&mut self, cx: &MeasureContext<'_>, _bounds: Rect) {
        self.menu.arrange(cx);
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        if cx.phase() != EventPhase::Target {
            return EventReply::Continue;
        }
        if self.editor.is_enabled() {
            match self.menu.event(cx, event) {
                TextMenuReply::Ignored => {}
                TextMenuReply::Chosen(TextMenuAction::Edit(command)) => {
                    return self.edited(cx, &ControlEvent::Edit(command));
                }
                TextMenuReply::Opens { at, keyboard } => {
                    self.open_menu(cx, at, keyboard);
                    return EventReply::Stop;
                }
                TextMenuReply::Handled | TextMenuReply::Chosen(_) => return EventReply::Stop,
            }
        }
        let checks = self.checks();
        match event {
            ControlEvent::Key(KeyEvent::Down {
                key: Key::Enter, ..
            }) if checks && cx.is_focused() => {
                if self.commit(cx) && self.validation == ValidationState::Valid {
                    cx.emit(ControlMessage::Activated);
                }
                return EventReply::Continue;
            }
            ControlEvent::FocusChanged(false) if checks => {
                self.commit(cx);
            }
            _ => {}
        }
        self.edited(cx, event)
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let state = self.editor.hosted_state(cx.state);
        let style = cx.style(StyleQuery::new(ControlKind::Input, Slot::Root).state(state));
        let bounds = cx.bounds;
        let editor = &self.editor;
        cx.slot(bounds, &style, |cx, inner| {
            editor.paint_hosted_text(cx, inner, state)
        });
    }

    fn semantics(&self) -> SemanticNode {
        self.semantics_in(Localizer::builtin())
    }

    fn semantics_in(&self, strings: &Localizer) -> SemanticNode {
        let mut node = self.editor.hosted_semantics(strings);
        if self.kind == InputType::Search && node.role == SemanticRole::TextField {
            node.role = SemanticRole::SearchField;
        }
        if self.editor.is_enabled() {
            node.actions.push(SemanticAction::ShowMenu);
        }
        node
    }

    fn overlay(&self) -> Option<Rect> {
        self.menu.overlay()
    }

    fn paint_overlay(&self, cx: &mut PaintContext<'_>) {
        self.menu.paint(cx);
    }

    fn animating(&self, time: f64) -> bool {
        self.menu.animating(time)
    }

    fn semantic_parts(&self, _strings: &Localizer, parts: &mut SemanticParts) {
        self.menu.semantic_parts(parts);
    }

    fn text_input(&self) -> Option<TextInputInfo> {
        self.editor.hosted_text_input()
    }

    fn perform(
        &mut self,
        cx: &mut ControlContext<'_>,
        action: SemanticAction,
        value: Option<&str>,
    ) -> bool {
        match action {
            SemanticAction::SetValue => {
                let before = self.value().to_owned();
                let set = self.editor.hosted_set_value(cx, value.unwrap_or_default());
                if self.value() != before {
                    self.own = self.typed();
                    self.sync();
                }
                set
            }
            SemanticAction::Focus => {
                cx.request_focus();
                true
            }
            SemanticAction::ShowMenu if self.editor.is_enabled() => {
                cx.request_focus();
                let at = cx.bounds().center();
                self.open_menu(cx, at, true);
                true
            }
            _ => false,
        }
    }

    fn set_enabled(&mut self, enabled: bool) {
        self.editor.set_enabled_state(enabled);
    }

    fn set_value(&mut self, value: &ControlValue) -> bool {
        let taken = self.editor.take_text(value);
        if taken && !matches!(self.rule, Rule::None) {
            self.own = self.typed();
            self.sync();
        }
        taken
    }
}
