use crate::calendar_caption::{CaptionContext, CaptionDropdowns, CaptionPart, CaptionReply};
use crate::custom::{
    ControlContext, ControlEvent, ControlMessage, ControlValue, CustomControl, MeasureContext,
};
use crate::editing::{ValueEdit, value_edit};
use crate::hosted::Parts;
use crate::input_text::InputText;
use crate::range_controls::paint_stepper_box;
use crate::style::{
    CalendarDay, ControlKind, PaintContext, Slot, StyleQuery, Styles, TextAlign, VisualState,
    content_rect,
};
use crate::{STEPPER_WIDTH, ValidationState};
use choscorui_core::{
    CivilDate, CivilDateTime, CivilTime, DateOrder, DesignTokens, EventPhase, EventReply, Icon,
    Key, KeyEvent, LayoutDirection, Locale, Localizer, Measured, Point, PointerButton,
    PointerEvent, Rect, SemanticAction, SemanticNode, SemanticParts, SemanticRole, SemanticState,
    Size, days_in_month, month_grid, month_name, weekday_short_name,
};
use std::ops::Range;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DateTimeField {
    Day,
    Month,
    Year,
    Hour,
    Minute,
    Second,
    Meridiem,
}

impl DateTimeField {
    fn message_id(self) -> &'static str {
        match self {
            Self::Day => "choscorui.field.day",
            Self::Month => "choscorui.field.month",
            Self::Year => "choscorui.field.year",
            Self::Hour => "choscorui.field.hour",
            Self::Minute => "choscorui.field.minute",
            Self::Second => "choscorui.field.second",
            Self::Meridiem => "choscorui.field.meridiem",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DateTimeKind {
    Date,
    Time,
    DateTime,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DateTimeEdit {
    name: String,
    locale: Locale,
    kind: DateTimeKind,
    value: CivilDateTime,
    minimum: Option<CivilDateTime>,
    maximum: Option<CivilDateTime>,
    fields: Vec<DateTimeField>,
    focused: usize,
    typed: Option<String>,
    before: Option<CivilDateTime>,
    rtl: bool,
    text_box: Rect,
    edges: Vec<f64>,
}

impl DateTimeEdit {
    pub fn new(
        name: impl Into<String>,
        locale: Locale,
        kind: DateTimeKind,
        value: CivilDateTime,
    ) -> Self {
        let mut edit = Self {
            name: name.into(),
            locale,
            kind,
            value,
            minimum: None,
            maximum: None,
            fields: Vec::new(),
            focused: 0,
            typed: None,
            before: None,
            rtl: false,
            text_box: Rect::default(),
            edges: Vec::new(),
        };
        edit.fields = edit.field_order();
        edit
    }

    fn hour12(&self) -> bool {
        !self.locale.data().hour_cycle_24
    }

    fn field_order(&self) -> Vec<DateTimeField> {
        let date = match self.locale.data().date_order {
            DateOrder::DayMonthYear => [
                DateTimeField::Day,
                DateTimeField::Month,
                DateTimeField::Year,
            ],
            DateOrder::MonthDayYear => [
                DateTimeField::Month,
                DateTimeField::Day,
                DateTimeField::Year,
            ],
            DateOrder::YearMonthDay => [
                DateTimeField::Year,
                DateTimeField::Month,
                DateTimeField::Day,
            ],
        };
        let mut time = vec![DateTimeField::Hour, DateTimeField::Minute];
        if self.hour12() {
            time.push(DateTimeField::Meridiem);
        }
        match self.kind {
            DateTimeKind::Date => date.to_vec(),
            DateTimeKind::Time => time,
            DateTimeKind::DateTime => date.into_iter().chain(time).collect(),
        }
    }

    pub fn set_range(&mut self, minimum: Option<CivilDateTime>, maximum: Option<CivilDateTime>) {
        self.minimum = minimum;
        self.maximum = maximum;
        self.value = self.clamped(self.value);
    }
    pub fn value(&self) -> CivilDateTime {
        self.value
    }
    pub fn fields(&self) -> &[DateTimeField] {
        &self.fields
    }
    pub fn focused_field(&self) -> DateTimeField {
        self.fields[self.focused]
    }
    pub fn set_locale(&mut self, locale: Locale) {
        let field = self.focused_field();
        self.locale = locale;
        self.fields = self.field_order();
        self.typed = None;
        self.focused = self.fields.iter().position(|f| *f == field).unwrap_or(0);
    }

    fn clamped(&self, value: CivilDateTime) -> CivilDateTime {
        let mut value = value;
        if let Some(minimum) = self.minimum {
            value = value.max(minimum);
        }
        if let Some(maximum) = self.maximum {
            value = value.min(maximum);
        }
        value
    }

    pub fn validation(&self) -> ValidationState {
        if self.clamped(self.value) != self.value {
            ValidationState::Intermediate
        } else {
            ValidationState::Valid
        }
    }

    fn field_value(&self, field: DateTimeField) -> i64 {
        let date = self.value.date;
        let hour = i64::from(self.value.time.hour());
        match field {
            DateTimeField::Day => i64::from(date.day()),
            DateTimeField::Month => i64::from(date.month()),
            DateTimeField::Year => i64::from(date.year()),
            DateTimeField::Hour if self.hour12() => (hour + 11) % 12 + 1,
            DateTimeField::Hour => hour,
            DateTimeField::Minute => i64::from(self.value.time.minute()),
            DateTimeField::Second => i64::from(self.value.time.second()),
            DateTimeField::Meridiem => hour / 12,
        }
    }

    fn with_field(&self, field: DateTimeField, value: i64) -> Option<CivilDateTime> {
        let date = self.value.date;
        let time = self.value.time;
        let (low, high) = self.field_bounds(field);
        let value = value.clamp(low, high);
        let (mut year, mut month, mut day) = (date.year(), date.month(), date.day());
        let (mut hour, mut minute, mut second) = (time.hour(), time.minute(), time.second());
        let small = value as u8;
        match field {
            DateTimeField::Day => day = small,
            DateTimeField::Month => month = small,
            DateTimeField::Year => year = value as i32,
            DateTimeField::Hour if self.hour12() => hour = small % 12 + hour / 12 * 12,
            DateTimeField::Hour => hour = small,
            DateTimeField::Minute => minute = small,
            DateTimeField::Second => second = small,
            DateTimeField::Meridiem => hour = hour % 12 + small * 12,
        }
        Some(CivilDateTime {
            date: CivilDate::new(year, month, day.min(days_in_month(year, month))).ok()?,
            time: CivilTime::new(hour, minute, second).ok()?,
        })
    }

    fn field_bounds(&self, field: DateTimeField) -> (i64, i64) {
        match field {
            DateTimeField::Day => (
                1,
                i64::from(days_in_month(
                    self.value.date.year(),
                    self.value.date.month(),
                )),
            ),
            DateTimeField::Month => (1, 12),
            DateTimeField::Year => (1, 9999),
            DateTimeField::Hour if self.hour12() => (1, 12),
            DateTimeField::Hour => (0, 23),
            DateTimeField::Minute | DateTimeField::Second => (0, 59),
            DateTimeField::Meridiem => (0, 1),
        }
    }

    fn step(&mut self, delta: i64) -> bool {
        let field = self.focused_field();
        let (low, high) = self.field_bounds(field);
        let span = high - low + 1;
        let current = self.field_value(field);
        let next = if field == DateTimeField::Year {
            (current + delta).clamp(low, high)
        } else {
            low + (current - low + delta).rem_euclid(span)
        };
        self.typed = None;
        self.set(field, next, true)
    }

    fn set(&mut self, field: DateTimeField, value: i64, limit: bool) -> bool {
        let Some(next) = self.with_field(field, value) else {
            return false;
        };
        let next = if limit { self.clamped(next) } else { next };
        let changed = next != self.value;
        self.value = next;
        changed
    }

    fn move_to(&mut self, index: usize) -> bool {
        let changed = self.apply_typed();
        self.focused = index.min(self.fields.len() - 1);
        changed
    }

    fn apply_typed(&mut self) -> bool {
        let field = self.focused_field();
        match self
            .typed
            .take()
            .and_then(|typed| typed.parse::<i64>().ok())
        {
            Some(number) if number >= self.field_bounds(field).0 => self.set(field, number, false),
            _ => false,
        }
    }

    fn type_digit(&mut self, digit: char) -> bool {
        let field = self.focused_field();
        if field == DateTimeField::Meridiem {
            return false;
        }
        let width = if field == DateTimeField::Year { 4 } else { 2 };
        let typed = self.typed.get_or_insert_with(String::new);
        typed.push(digit);
        let length = typed.len();
        let number: i64 = typed.parse().unwrap_or(0);
        let (low, high) = self.field_bounds(field);
        let changed = if (field == DateTimeField::Year && length < width) || number < low {
            false
        } else {
            self.set(field, number, false)
        };
        if length >= width || number * 10 > high {
            self.typed = None;
            if self.focused + 1 < self.fields.len() {
                self.focused += 1;
            }
        }
        changed
    }

    fn backspace(&mut self) {
        match &mut self.typed {
            Some(typed) if !typed.is_empty() => {
                typed.pop();
            }
            _ => self.typed = Some(String::new()),
        }
    }

    pub fn handle_key(&mut self, key: Key) -> bool {
        let field = self.focused_field();
        match key {
            Key::ArrowUp => self.step(1),
            Key::ArrowDown => self.step(-1),
            Key::PageUp => self.step(10),
            Key::PageDown => self.step(-10),
            Key::ArrowLeft => self.move_to(self.focused.saturating_sub(1)),
            Key::ArrowRight => self.move_to(self.focused + 1),
            Key::Home | Key::End => {
                self.typed = None;
                let (low, high) = self.field_bounds(field);
                self.set(field, if key == Key::Home { low } else { high }, true)
            }
            Key::Backspace | Key::Delete => {
                self.backspace();
                false
            }
            Key::Character(character) if character.is_ascii_digit() => self.type_digit(character),
            Key::Character(character @ ('a' | 'A' | 'p' | 'P'))
                if field == DateTimeField::Meridiem =>
            {
                self.typed = None;
                let pm = character.eq_ignore_ascii_case(&'p');
                self.set(field, i64::from(pm), false)
            }
            Key::Character(character)
                if character == self.locale.data().date_separator
                    || matches!(character, '/' | '.' | '-' | ':' | ' ') =>
            {
                self.move_to(self.focused + 1)
            }
            Key::Enter => self.commit(),
            _ => false,
        }
    }

    pub fn commit(&mut self) -> bool {
        let typed = self.apply_typed();
        let clamped = self.clamped(self.value);
        let changed = typed || clamped != self.value;
        self.value = clamped;
        changed
    }

    fn sections(&self, pending: bool) -> (String, Vec<Range<usize>>) {
        let separator = self.locale.data().date_separator;
        let mut text = String::new();
        let mut ranges = Vec::with_capacity(self.fields.len());
        for (index, field) in self.fields.iter().enumerate() {
            if index > 0 {
                text.push(match field {
                    DateTimeField::Day | DateTimeField::Month | DateTimeField::Year => separator,
                    DateTimeField::Minute | DateTimeField::Second => ':',
                    DateTimeField::Hour | DateTimeField::Meridiem => ' ',
                });
            }
            let start = text.chars().count();
            let value = self.field_value(*field);
            let typed = (pending && index == self.focused)
                .then_some(self.typed.as_deref())
                .flatten();
            match (typed, field) {
                (Some(""), DateTimeField::Year) => text.push_str("----"),
                (Some(""), _) => text.push_str("--"),
                (Some(digits), _) => text.push_str(digits),
                (None, DateTimeField::Year) => text.push_str(&format!("{value:04}")),
                (None, DateTimeField::Meridiem) => {
                    text.push_str(if value == 0 { "AM" } else { "PM" });
                }
                (None, DateTimeField::Hour) if self.hour12() => text.push_str(&value.to_string()),
                (None, _) => text.push_str(&format!("{value:02}")),
            }
            ranges.push(start..text.chars().count());
        }
        (text, ranges)
    }

    pub fn text(&self) -> String {
        self.sections(false).0
    }

    pub fn visual_state(&self, host: VisualState) -> VisualState {
        host.set(
            VisualState::INVALID,
            host.invalid() || self.validation() != ValidationState::Valid,
        )
    }

    pub fn paint(&self, cx: &mut PaintContext<'_>, host: VisualState) {
        let steppers = Self::steppers(cx.bounds, cx.rtl);
        let state = self.visual_state(host);
        let (text, ranges) = self.sections(true);
        let selection = ranges[self.focused].clone();
        let arrow = VisualState::NONE.set(VisualState::DISABLED, state.disabled());
        paint_stepper_box(cx, state, steppers, [arrow; 2], |cx, rect| {
            let line = InputText {
                text: &text,
                selection,
                ..InputText::default()
            };
            line.paint_text(cx, rect, state);
        });
    }

    pub fn semantics(&self, strings: &Localizer) -> SemanticNode {
        SemanticNode {
            role: SemanticRole::SpinButton,
            name: self.name.clone(),
            description: strings.message(self.focused_field().message_id(), &[]),
            value: Some(match self.kind {
                DateTimeKind::Time => self.text(),
                _ => {
                    let long = self.value.date.format_long(&self.locale);
                    if self.kind == DateTimeKind::DateTime {
                        format!("{long} {}", self.value.time.format_short(&self.locale))
                    } else {
                        long
                    }
                }
            }),
            state: SemanticState {
                invalid: self.validation() != ValidationState::Valid,
                ..SemanticState::default()
            },
            relations: Vec::new(),
            actions: vec![
                SemanticAction::Increment,
                SemanticAction::Decrement,
                SemanticAction::Focus,
            ],
            text: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Calendar {
    locale: Locale,
    selected: CivilDate,
    shown: (i32, u8),
    minimum: Option<CivilDate>,
    maximum: Option<CivilDate>,
    mode: CalendarMode,
    chosen: Vec<CivilDate>,
    name: String,
    today: Option<CivilDate>,
    layout: Option<CalendarLayout>,
    caption: Option<CaptionDropdowns>,
    focus: CalendarFocus,
    pub(crate) parts: Parts<CalendarPart>,
    rtl: bool,
    disabled: Option<DisabledDays>,
}

#[derive(Clone)]
struct DisabledDays(Rc<dyn Fn(CivilDate) -> bool>);

impl std::fmt::Debug for DisabledDays {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DisabledDays")
    }
}

impl PartialEq for DisabledDays {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CalendarPart {
    Previous,
    Next,
    Day(usize),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CalendarMode {
    #[default]
    Single,
    Multiple,
    Range,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CalendarLayout {
    pub caption: Rect,
    pub previous: Rect,
    pub next: Rect,
    pub weekdays: Vec<Rect>,
    pub days: Vec<Rect>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CalendarFocus {
    #[default]
    None,
    Previous,
    Next,
    Grid,
    Month,
    Year,
}

impl CalendarFocus {
    fn caption_part(self) -> Option<CaptionPart> {
        match self {
            Self::Month => Some(CaptionPart::Month),
            Self::Year => Some(CaptionPart::Year),
            _ => None,
        }
    }

    pub(crate) fn from_part(part: CaptionPart) -> Self {
        match part {
            CaptionPart::Month => Self::Month,
            CaptionPart::Year => Self::Year,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CalendarCell {
    pub date: CivilDate,
    pub in_month: bool,
    pub selected: bool,
    pub enabled: bool,
}

impl Calendar {
    pub fn new(locale: Locale, selected: CivilDate) -> Self {
        Self {
            locale,
            selected,
            shown: (selected.year(), selected.month()),
            minimum: None,
            maximum: None,
            mode: CalendarMode::Single,
            chosen: vec![selected],
            name: String::new(),
            today: None,
            layout: None,
            parts: Parts::default(),
            caption: None,
            focus: CalendarFocus::None,
            rtl: false,
            disabled: None,
        }
    }

    pub fn set_direction(&mut self, direction: LayoutDirection) {
        self.rtl = direction == LayoutDirection::Rtl;
    }

    #[must_use]
    pub fn with_dropdown_caption(mut self, first_year: i32, last_year: i32) -> Self {
        self.caption = Some(CaptionDropdowns::new(&self.locale, first_year, last_year));
        self
    }

    pub fn has_dropdown_caption(&self) -> bool {
        self.caption.is_some()
    }

    pub fn show(&mut self, year: i32, month: u8) {
        let cursor = CivilDate::clamped(year, month, self.selected.day());
        self.shown = (cursor.year(), cursor.month());
        self.selected = self.clamp(cursor);
    }

    fn clamp(&self, date: CivilDate) -> CivilDate {
        let date = self.minimum.map_or(date, |minimum| date.max(minimum));
        self.maximum.map_or(date, |maximum| date.min(maximum))
    }

    pub fn can_show_month(&self, delta: i32) -> bool {
        let month = |year: i32, month: u8| year * 12 + i32::from(month) - 1;
        let target = month(self.shown.0, self.shown.1) + delta;
        (month(1, 1)..=month(9999, 12)).contains(&target)
            && (self.minimum).is_none_or(|day| month(day.year(), day.month()) <= target)
            && (self.maximum).is_none_or(|day| month(day.year(), day.month()) >= target)
    }

    #[must_use]
    pub fn with_mode(mut self, mode: CalendarMode) -> Self {
        self.mode = mode;
        self.chosen = match mode {
            CalendarMode::Single => vec![self.selected],
            _ => Vec::new(),
        };
        self
    }

    pub fn mode(&self) -> CalendarMode {
        self.mode
    }

    pub fn dates(&self) -> Vec<CivilDate> {
        self.chosen.clone()
    }

    pub fn activate(&mut self, date: CivilDate) -> bool {
        if !self.allowed(date) {
            return false;
        }
        self.selected = date;
        self.shown = (date.year(), date.month());
        let chosen = match (self.mode, self.chosen.as_slice()) {
            (CalendarMode::Single, _) => vec![date],
            (CalendarMode::Multiple, days) => {
                let mut days = days.to_vec();
                match days.iter().position(|day| *day == date) {
                    Some(index) => {
                        days.remove(index);
                    }
                    None => {
                        days.push(date);
                        crate::order::sort_by(&mut days, Ord::cmp);
                    }
                }
                days
            }
            (CalendarMode::Range, [start]) if date != *start => {
                vec![date.min(*start), date.max(*start)]
            }
            (CalendarMode::Range, [start, end]) if date < *start => vec![date, *end],
            (CalendarMode::Range, [start, end]) if date > *end => vec![*start, date],
            (CalendarMode::Range, _) => vec![date],
        };
        let changed = chosen != self.chosen;
        self.chosen = chosen;
        changed
    }

    pub fn set_dates(&mut self, dates: &[CivilDate]) {
        let mut dates: Vec<CivilDate> =
            dates.iter().copied().filter(|d| self.allowed(*d)).collect();
        if self.mode == CalendarMode::Single {
            dates.truncate(1);
            if let Some(date) = dates.first() {
                self.select(*date);
            }
        }
        crate::order::sort_by(&mut dates, Ord::cmp);
        dates.dedup();
        if self.mode == CalendarMode::Range && dates.len() > 2 {
            dates = vec![dates[0], dates[dates.len() - 1]];
        }
        self.chosen = dates;
    }

    fn is_chosen(&self, date: CivilDate) -> bool {
        match self.mode {
            CalendarMode::Single | CalendarMode::Multiple => self.chosen.contains(&date),
            CalendarMode::Range => match self.chosen.as_slice() {
                [start] => date == *start,
                [start, end] => date >= *start && date <= *end,
                _ => false,
            },
        }
    }

    fn range_day(&self, date: CivilDate) -> Option<CalendarDay> {
        if self.mode != CalendarMode::Range {
            return None;
        }
        match self.chosen.as_slice() {
            [start] | [start, _] if date == *start => Some(CalendarDay::RangeStart),
            [_, end] if date == *end => Some(CalendarDay::RangeEnd),
            [start, end] if date > *start && date < *end => Some(CalendarDay::RangeMiddle),
            _ => None,
        }
    }
    pub fn set_range(&mut self, minimum: Option<CivilDate>, maximum: Option<CivilDate>) {
        self.minimum = minimum;
        self.maximum = maximum;
    }
    pub fn selected(&self) -> CivilDate {
        self.selected
    }
    pub fn shown_month(&self) -> (i32, u8) {
        self.shown
    }
    fn in_range(&self, date: CivilDate) -> bool {
        self.minimum.is_none_or(|minimum| date >= minimum)
            && self.maximum.is_none_or(|maximum| date <= maximum)
    }

    fn allowed(&self, date: CivilDate) -> bool {
        self.in_range(date) && !self.disabled.as_ref().is_some_and(|days| (days.0)(date))
    }

    #[must_use]
    pub fn with_disabled_days(mut self, disabled: impl Fn(CivilDate) -> bool + 'static) -> Self {
        self.disabled = Some(DisabledDays(Rc::new(disabled)));
        self
    }

    pub fn select(&mut self, date: CivilDate) -> bool {
        if !self.in_range(date) || date == self.selected {
            return false;
        }
        self.selected = date;
        self.shown = (date.year(), date.month());
        true
    }

    pub fn cells(&self) -> Vec<CalendarCell> {
        let Ok(grid) = month_grid(self.shown.0, self.shown.1, &self.locale) else {
            return Vec::new();
        };
        grid.iter()
            .map(|date| CalendarCell {
                date: *date,
                in_month: date.month() == self.shown.1,
                selected: self.is_chosen(*date),
                enabled: self.allowed(*date),
            })
            .collect()
    }

    pub fn title(&self) -> String {
        format!(
            "{} {}",
            month_name(&self.locale, self.shown.1),
            self.shown.0
        )
    }

    pub fn weekday_headers(&self) -> Vec<&'static str> {
        self.cells()
            .iter()
            .take(7)
            .map(|cell| weekday_short_name(&self.locale, cell.date.weekday()))
            .collect()
    }

    pub fn handle_key(&mut self, key: Key) -> bool {
        let target = match key.in_reading_order(self.rtl) {
            Key::ArrowLeft => self.selected.add_days(-1),
            Key::ArrowRight => self.selected.add_days(1),
            Key::ArrowUp => self.selected.add_days(-7),
            Key::ArrowDown => self.selected.add_days(7),
            Key::PageUp => self.selected.add_months(-1),
            Key::PageDown => self.selected.add_months(1),
            Key::Enter | Key::Space => return self.activate(self.selected),
            Key::Home | Key::End => {
                let first = i64::from(self.locale.data().first_weekday);
                let weekday = i64::from(self.selected.weekday().0);
                let back = (weekday - first).rem_euclid(7);
                if key == Key::Home {
                    self.selected.add_days(-back)
                } else {
                    self.selected.add_days(6 - back)
                }
            }
            _ => return false,
        };
        match target {
            Ok(date) => self.select(date),
            Err(_) => false,
        }
    }

    pub fn show_month(&mut self, delta: i32) -> bool {
        if !self.can_show_month(delta) {
            return false;
        }
        let total = self.shown.0 * 12 + i32::from(self.shown.1) - 1 + delta;
        self.show(total.div_euclid(12), (total.rem_euclid(12) + 1) as u8);
        true
    }

    pub fn cell_size(styles: &Styles, tokens: &DesignTokens) -> f64 {
        styles
            .resolve(tokens, StyleQuery::new(ControlKind::Calendar, Slot::Day))
            .min_width
    }

    pub fn size(styles: &Styles, tokens: &DesignTokens) -> Size {
        let cell = Self::cell_size(styles, tokens);
        Size::new(cell * 7.0, cell * 8.0)
    }

    pub fn layout(
        origin: Point,
        styles: &Styles,
        tokens: &DesignTokens,
        rtl: bool,
    ) -> CalendarLayout {
        let cell = Self::cell_size(styles, tokens);
        let column = |index: usize| {
            let slot = if rtl { 6 - index } else { index };
            origin.x + slot as f64 * cell
        };
        let at = |index: usize, row: usize| {
            Rect::from_xywh(column(index), origin.y + row as f64 * cell, cell, cell)
        };
        CalendarLayout {
            caption: Rect::from_xywh(origin.x + cell, origin.y, cell * 5.0, cell),
            previous: at(0, 0),
            next: at(6, 0),
            weekdays: (0..7).map(|index| at(index, 1)).collect(),
            days: (0..42).map(|index| at(index % 7, 2 + index / 7)).collect(),
        }
    }

    pub fn paint(
        &self,
        cx: &mut PaintContext<'_>,
        layout: &CalendarLayout,
        today: Option<CivilDate>,
        focus: CalendarFocus,
    ) {
        let query = |slot| StyleQuery::new(ControlKind::Calendar, slot);
        match &self.caption {
            Some(dropdowns) => dropdowns.paint_triggers(cx, self.shown, focus.caption_part()),
            None => {
                let caption = cx.style(query(Slot::Caption));
                cx.label(layout.caption, &self.title(), &caption, TextAlign::Center);
            }
        }
        let (back, forward) = if cx.rtl {
            (Icon::ChevronRight, Icon::ChevronLeft)
        } else {
            (Icon::ChevronLeft, Icon::ChevronRight)
        };
        let host = cx.state;
        for (rect, slot, icon, part, hit, delta) in [
            (
                layout.previous,
                Slot::Previous,
                back,
                CalendarFocus::Previous,
                CalendarPart::Previous,
                -1,
            ),
            (
                layout.next,
                Slot::Next,
                forward,
                CalendarFocus::Next,
                CalendarPart::Next,
                1,
            ),
        ] {
            let state = self
                .parts
                .state(hit, host)
                .set(VisualState::FOCUS_VISIBLE, focus == part)
                .set(
                    VisualState::DISABLED,
                    host.disabled() || !self.can_show_month(delta),
                );
            let style = cx.style(query(slot).state(state));
            cx.slot(rect, &style, |cx, inner| cx.icon(inner, icon, &style));
        }
        let weekday = cx.style(query(Slot::Weekday));
        for (name, rect) in self.weekday_headers().iter().zip(&layout.weekdays) {
            cx.label(*rect, name, &weekday, TextAlign::Center);
        }
        let band = cx.style(query(Slot::Range));
        let ranged = matches!(self.chosen.as_slice(), [_, _]);
        for (index, (cell, rect)) in self.cells().iter().zip(&layout.days).enumerate() {
            let range = self.range_day(cell.date);
            let variant = if let Some(range) = range {
                range
            } else if !cell.in_month {
                CalendarDay::Outside
            } else if Some(cell.date) == today {
                CalendarDay::Today
            } else {
                CalendarDay::Default
            };
            let half = rect.size.width / 2.0;
            let trailing = (range == Some(CalendarDay::RangeStart)) != cx.rtl;
            if ranged && matches!(range, Some(CalendarDay::RangeStart | CalendarDay::RangeEnd)) {
                let x = if trailing {
                    rect.origin.x + half
                } else {
                    rect.origin.x
                };
                let mut fill = band.clone();
                fill.radius = crate::style::Corners::ZERO;
                cx.slot(
                    Rect::from_xywh(x, rect.origin.y, half, rect.size.height),
                    &fill,
                    |_, _| {},
                );
            }
            let cursor = cell.date == self.selected;
            let state = self
                .parts
                .state(CalendarPart::Day(index), host)
                .set(
                    VisualState::SELECTED,
                    cell.selected && range != Some(CalendarDay::RangeMiddle),
                )
                .set(VisualState::DISABLED, host.disabled() || !cell.enabled)
                .set(
                    VisualState::FOCUS_VISIBLE,
                    cursor && focus == CalendarFocus::Grid,
                );
            let style = cx.style(query(Slot::Day).variant(variant).state(state));
            let day = cell.date.day().to_string();
            cx.slot(*rect, &style, |cx, inner| {
                cx.label(inner, &day, &style, TextAlign::Center);
            });
        }
    }

    pub fn value_text(&self) -> String {
        let dates = self.dates();
        let long: Vec<String> = dates.iter().map(|d| d.format_long(&self.locale)).collect();
        match self.mode {
            CalendarMode::Range => long.join(" – "),
            _ => long.join(", "),
        }
    }

    pub fn semantics(&self, name: &str) -> SemanticNode {
        SemanticNode {
            role: SemanticRole::Table,
            name: name.to_owned(),
            description: self.title(),
            value: Some(self.value_text()),
            state: SemanticState::default(),
            relations: Vec::new(),
            actions: vec![SemanticAction::Focus],
            text: None,
        }
    }

    pub fn cell_semantics(&self, cell: &CalendarCell) -> SemanticNode {
        SemanticNode {
            role: SemanticRole::Cell,
            name: cell.date.format_long(&self.locale),
            description: String::new(),
            value: Some(cell.date.day().to_string()),
            state: SemanticState {
                selected: Some(cell.selected),
                disabled: !cell.enabled,
                hidden: false,
                ..SemanticState::default()
            },
            relations: Vec::new(),
            actions: if cell.enabled {
                vec![SemanticAction::Activate]
            } else {
                Vec::new()
            },
            text: None,
        }
    }
}

fn time_iso(time: CivilTime) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        time.hour(),
        time.minute(),
        time.second()
    )
}

impl DateTimeEdit {
    fn hosted_value(&self) -> ControlValue {
        match self.kind {
            DateTimeKind::Date => ControlValue::Date(Some(self.value.date)),
            DateTimeKind::Time => ControlValue::Text(time_iso(self.value.time)),
            DateTimeKind::DateTime => ControlValue::Text(format!(
                "{}T{}",
                self.value.date.iso(),
                time_iso(self.value.time)
            )),
        }
    }

    fn hosted_keys(
        &mut self,
        cx: &mut ControlContext<'_>,
        keys: impl IntoIterator<Item = Key>,
    ) -> bool {
        let old = self.value;
        let mut changed = false;
        for key in keys {
            changed |= self.handle_key(key);
        }
        self.report(cx, old, changed);
        changed
    }

    fn report(&mut self, cx: &mut ControlContext<'_>, old: CivilDateTime, changed: bool) {
        if changed {
            self.before.get_or_insert(old);
            cx.emit(ControlMessage::Changed(self.hosted_value()));
            cx.request_layout();
        }
        cx.request_paint();
        cx.request_semantics();
    }

    fn hosted_commit(&mut self, cx: &mut ControlContext<'_>) -> bool {
        let pending = self.typed.is_some();
        let changed = self.hosted_keys(cx, [Key::Enter]);
        self.before = None;
        changed || pending
    }

    fn revert(&mut self, cx: &mut ControlContext<'_>) -> bool {
        let pending = self.typed.take().is_some();
        let Some(before) = self.before.take() else {
            cx.request_paint();
            return pending;
        };
        let changed = before != self.value;
        let old = self.value;
        self.value = before;
        self.report(cx, old, changed);
        self.before = None;
        true
    }

    fn section_at(&self, bounds: Rect, position: Point) -> usize {
        let start = bounds.origin.x + self.text_box.origin.x;
        let offset = if self.rtl {
            start + self.text_box.size.width - position.x
        } else {
            position.x - start
        };
        self.edges
            .iter()
            .position(|edge| offset < *edge)
            .unwrap_or(self.fields.len() - 1)
    }

    fn steppers(bounds: Rect, rtl: bool) -> Rect {
        let width = STEPPER_WIDTH.min(bounds.size.width);
        let x = if rtl {
            bounds.origin.x
        } else {
            bounds.max_x() - width
        };
        Rect::from_xywh(x, bounds.origin.y, width, bounds.size.height)
    }
}

impl CustomControl for DateTimeEdit {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        let style = cx.style(StyleQuery::new(ControlKind::Input, Slot::Root));
        let width =
            cx.text.width(&self.text(), &style.text) + style.padding.horizontal() + STEPPER_WIDTH;
        let height = style
            .min_height
            .max(style.text.line_height + style.padding.vertical());
        Measured::new(cx.constraints.constrain(Size::new(width, height)))
    }

    fn arrange(&mut self, cx: &MeasureContext<'_>, bounds: Rect) {
        self.rtl = cx.rtl();
        let style = cx.style(StyleQuery::new(ControlKind::Input, Slot::Root));
        let inner = content_rect(bounds, &style, self.rtl);
        self.text_box = inner.translate(-bounds.origin.x, -bounds.origin.y);
        let (text, ranges) = self.sections(false);
        self.edges = ranges
            .iter()
            .map(|range| {
                let end = text
                    .char_indices()
                    .nth(range.end)
                    .map_or(text.len(), |(at, _)| at);
                cx.text.width(&text[..end], &style.text)
            })
            .collect();
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        if cx.phase() != EventPhase::Target {
            return EventReply::Continue;
        }
        match event {
            ControlEvent::Pointer(PointerEvent::Down {
                position,
                button: PointerButton::Primary,
            }) if cx.bounds().contains(*position) => {
                let steppers = Self::steppers(cx.bounds(), self.rtl);
                if steppers.contains(*position) {
                    let key = if position.y < steppers.center().y {
                        Key::ArrowUp
                    } else {
                        Key::ArrowDown
                    };
                    self.hosted_keys(cx, [key]);
                } else {
                    let old = self.value;
                    let changed = self.move_to(self.section_at(cx.bounds(), *position));
                    self.report(cx, old, changed);
                }
                EventReply::Stop
            }
            ControlEvent::Key(KeyEvent::Down {
                key: Key::Escape, ..
            }) => {
                if self.revert(cx) {
                    EventReply::Stop
                } else {
                    EventReply::Continue
                }
            }
            ControlEvent::Key(KeyEvent::Down {
                key: Key::Enter, ..
            }) => {
                if self.hosted_commit(cx) {
                    EventReply::Stop
                } else {
                    EventReply::Continue
                }
            }
            ControlEvent::Key(KeyEvent::Down { key, .. })
                if matches!(
                    key,
                    Key::ArrowUp
                        | Key::ArrowDown
                        | Key::ArrowLeft
                        | Key::ArrowRight
                        | Key::PageUp
                        | Key::PageDown
                        | Key::Home
                        | Key::End
                        | Key::Backspace
                        | Key::Delete
                ) =>
            {
                self.hosted_keys(cx, [*key]);
                EventReply::Stop
            }
            ControlEvent::Text(text) => {
                self.hosted_keys(cx, text.chars().map(Key::Character));
                EventReply::Stop
            }
            ControlEvent::Edit(command) => {
                let value = self.text();
                if let Some(ValueEdit::Paste(text)) = value_edit(cx, *command, &value, false) {
                    self.hosted_keys(cx, text.chars().map(Key::Character));
                }
                EventReply::Stop
            }
            ControlEvent::FocusChanged(focused) => {
                if !focused {
                    self.hosted_commit(cx);
                }
                self.before = None;
                cx.request_paint();
                EventReply::Continue
            }
            _ => EventReply::Continue,
        }
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let state = cx.state;
        DateTimeEdit::paint(self, cx, state);
    }

    fn semantics(&self) -> SemanticNode {
        self.semantics_in(Localizer::builtin())
    }

    fn semantics_in(&self, strings: &Localizer) -> SemanticNode {
        DateTimeEdit::semantics(self, strings)
    }

    fn perform(
        &mut self,
        cx: &mut ControlContext<'_>,
        action: SemanticAction,
        _value: Option<&str>,
    ) -> bool {
        let key = match action {
            SemanticAction::Increment => Key::ArrowUp,
            SemanticAction::Decrement => Key::ArrowDown,
            SemanticAction::Focus => {
                cx.request_focus();
                return true;
            }
            _ => return false,
        };
        self.hosted_keys(cx, [key]);
        true
    }

    fn set_value(&mut self, value: &ControlValue) -> bool {
        let next = match (self.kind, value) {
            (DateTimeKind::Date, ControlValue::Date(Some(date))) => CivilDateTime {
                date: *date,
                time: self.value.time,
            },
            (DateTimeKind::Time, ControlValue::Text(text)) => match CivilTime::parse(text) {
                Ok(time) => CivilDateTime {
                    date: self.value.date,
                    time,
                },
                Err(_) => return false,
            },
            (DateTimeKind::DateTime, ControlValue::Text(text)) => {
                let parsed = text.split_once('T').and_then(|(date, time)| {
                    Some(CivilDateTime {
                        date: CivilDate::parse_iso(date).ok()?,
                        time: CivilTime::parse(time).ok()?,
                    })
                });
                match parsed {
                    Some(value) => value,
                    None => return false,
                }
            }
            _ => return false,
        };
        if next == self.value {
            return true;
        }
        self.typed = None;
        self.before = None;
        self.value = next;
        true
    }
}

impl Calendar {
    pub(crate) fn arrange_caption(&mut self, cx: &MeasureContext<'_>, layout: &CalendarLayout) {
        self.rtl = cx.rtl();
        if let Some(caption) = &mut self.caption {
            caption.arrange(cx, layout.caption);
        }
    }

    pub(crate) fn stops(&self) -> Vec<CalendarFocus> {
        let mut stops = Vec::with_capacity(5);
        if self.can_show_month(-1) {
            stops.push(CalendarFocus::Previous);
        }
        if self.can_show_month(1) {
            stops.push(CalendarFocus::Next);
        }
        if self.caption.is_some() {
            stops.extend([CalendarFocus::Month, CalendarFocus::Year]);
        }
        stops.push(CalendarFocus::Grid);
        stops
    }

    pub(crate) fn press_button(&mut self, part: &mut CalendarFocus) -> bool {
        let delta = match part {
            CalendarFocus::Previous => -1,
            CalendarFocus::Next => 1,
            _ => return false,
        };
        let paged = self.show_month(delta);
        if !self.can_show_month(delta) {
            *part = CalendarFocus::Grid;
        }
        paged
    }

    pub(crate) fn caption_part(&self, focus: CalendarFocus) -> Option<CaptionPart> {
        self.caption.as_ref().and(focus.caption_part())
    }

    pub(crate) fn caption_open(&self) -> Option<CaptionPart> {
        self.caption.as_ref()?.open_part()
    }

    pub(crate) fn caption_frame(&self) -> Option<Rect> {
        self.caption.as_ref()?.frame()
    }

    fn caption_context(&self) -> CaptionContext {
        CaptionContext {
            shown: self.shown,
            minimum: self.minimum,
            maximum: self.maximum,
        }
    }

    fn apply_caption(&mut self, reply: CaptionReply) -> CaptionReply {
        if let CaptionReply::Show(year, month) = reply {
            self.show(year, month);
        }
        reply
    }

    pub(crate) fn open_caption(&mut self, part: CaptionPart) {
        let at = self.caption_context();
        if let Some(caption) = &mut self.caption {
            caption.open(part, at);
        }
    }

    pub(crate) fn close_caption(&mut self) {
        if let Some(caption) = &mut self.caption {
            caption.close();
        }
    }

    pub(crate) fn caption_key(&mut self, part: CaptionPart, key: Key) -> CaptionReply {
        let at = self.caption_context();
        let reply = match &mut self.caption {
            Some(caption) => caption.key(part, key, at),
            None => CaptionReply::Ignored,
        };
        self.apply_caption(reply)
    }

    pub(crate) fn caption_pointer(&mut self, event: &PointerEvent, time: f64) -> CaptionReply {
        let at = self.caption_context();
        let reply = match &mut self.caption {
            Some(caption) => caption.pointer(event, time, at),
            None => CaptionReply::Ignored,
        };
        self.apply_caption(reply)
    }

    pub(crate) fn caption_text(&mut self, text: &str, time: f64) -> CaptionReply {
        match &mut self.caption {
            Some(caption) => caption.text(text, time),
            None => CaptionReply::Ignored,
        }
    }

    pub(crate) fn caption_stop_scroll(&mut self) {
        if let Some(caption) = &mut self.caption {
            caption.stop_scroll();
        }
    }

    pub(crate) fn caption_deadline(&self) -> Option<f64> {
        self.caption.as_ref()?.deadline()
    }

    pub(crate) fn caption_step(&mut self, time: f64) -> bool {
        self.caption
            .as_mut()
            .is_some_and(|caption| caption.step_scroll(time))
    }

    pub(crate) fn semantic_parts(
        &self,
        layout: &CalendarLayout,
        today: Option<CivilDate>,
        focus: CalendarFocus,
        strings: &Localizer,
        parent: Option<usize>,
        parts: &mut SemanticParts,
    ) {
        for (id, rect, part, delta) in [
            (
                "choscorui.month.previous",
                layout.previous,
                CalendarFocus::Previous,
                -1,
            ),
            ("choscorui.month.next", layout.next, CalendarFocus::Next, 1),
        ] {
            let name = strings.message(id, &[]);
            let enabled = self.can_show_month(delta);
            crate::hosted::pressable(parts, parent, SemanticRole::Button, &name, rect, enabled);

            if focus == part {
                parts.set_focused(Some(parts.len() - 1));
            }
        }
        if let Some(caption) = &self.caption {
            caption.semantic_parts(self.shown, focus.caption_part(), parent, parts);
        }
        let today_text = strings.message("choscorui.today", &[]);
        let cells = self.cells();
        for (week, (days, rects)) in cells.chunks(7).zip(layout.days.chunks(7)).enumerate() {
            let Some(bounds) = rects.iter().copied().reduce(Rect::union) else {
                continue;
            };
            let nodes: Vec<_> = days.iter().map(|cell| self.cell_semantics(cell)).collect();
            let name = match (nodes.first(), nodes.last()) {
                (Some(first), Some(last)) => format!("{} – {}", first.name, last.name),
                _ => String::new(),
            };
            parts
                .push(parent, SemanticRole::Row, &name, bounds)
                .item(week);
            let row = Some(parts.len() - 1);
            for ((cell, rect), node) in days.iter().zip(rects).zip(nodes) {
                let part = parts.push(row, SemanticRole::Cell, "", *rect);
                part.node = node;
                if Some(cell.date) == today {
                    part.node.description.clone_from(&today_text);
                }
                if focus == CalendarFocus::Grid && cell.date == self.selected {
                    parts.set_focused(Some(parts.len() - 1));
                }
            }
        }
    }

    pub(crate) fn track_parts(
        &mut self,
        cx: &mut ControlContext<'_>,
        event: &ControlEvent,
        layout: Option<&CalendarLayout>,
    ) {
        let mut parts = self.parts;
        parts.track(cx, event, |point| {
            let covered = self
                .caption_frame()
                .is_some_and(|list| list.contains(point));
            let layout = layout.filter(|_| !covered)?;
            if layout.previous.contains(point) {
                return self.can_show_month(-1).then_some(CalendarPart::Previous);
            }
            if layout.next.contains(point) {
                return self.can_show_month(1).then_some(CalendarPart::Next);
            }
            let index = layout.days.iter().position(|day| day.contains(point))?;
            let enabled = self.cells().get(index).is_some_and(|cell| cell.enabled);
            enabled.then_some(CalendarPart::Day(index))
        });
        self.parts = parts;
    }

    pub(crate) fn paint_caption_list(&self, cx: &mut PaintContext<'_>) {
        if let Some(caption) = &self.caption {
            caption.paint_list(cx, self.shown);
        }
    }
}

impl Calendar {
    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    #[must_use]
    pub fn with_today(mut self, today: CivilDate) -> Self {
        self.today = Some(today);
        self
    }

    fn report(&self, cx: &mut ControlContext<'_>) {
        let value = match self.mode {
            CalendarMode::Single => ControlValue::Date(self.chosen.first().copied()),
            _ => ControlValue::Dates(self.dates()),
        };
        cx.emit(ControlMessage::Changed(value));
        cx.request_semantics();
    }

    fn hosted_press(&mut self, cx: &mut ControlContext<'_>, position: Point) -> EventReply {
        let Some(layout) = &self.layout else {
            return EventReply::Continue;
        };
        self.focus = CalendarFocus::Grid;
        if layout.previous.contains(position) {
            self.show_month(-1);
            cx.request_semantics();
        } else if layout.next.contains(position) {
            self.show_month(1);
            cx.request_semantics();
        } else if let Some(index) = layout.days.iter().position(|day| day.contains(position)) {
            let cell = self.cells().get(index).copied();
            if let Some(cell) = cell.filter(|cell| cell.enabled)
                && self.activate(cell.date)
            {
                self.report(cx);
            }
        }
        cx.request_paint();
        EventReply::Stop
    }

    fn hosted_pointer(&mut self, cx: &mut ControlContext<'_>, event: &PointerEvent) -> EventReply {
        match self.caption_pointer(event, cx.time()) {
            CaptionReply::Ignored => {}
            CaptionReply::Pressed(part) => {
                self.focus = CalendarFocus::from_part(part);
                cx.request_focus();
                cx.request_paint();
                cx.request_semantics();
                return EventReply::Stop;
            }
            reply => {
                cx.request_paint();
                if matches!(reply, CaptionReply::Show(..)) {
                    cx.request_semantics();
                }
                if !matches!(event, PointerEvent::Move { .. }) {
                    return EventReply::Stop;
                }
            }
        }
        match *event {
            PointerEvent::Down {
                position,
                button: PointerButton::Primary,
            } => self.hosted_press(cx, position),
            _ => EventReply::Continue,
        }
    }

    fn hosted_tab(&mut self, cx: &mut ControlContext<'_>) -> EventReply {
        let stops = self.stops();
        let current = stops
            .iter()
            .position(|stop| *stop == self.focus)
            .unwrap_or(0);
        self.close_caption();
        cx.request_paint();
        match crate::hosted::tab_stop(current, stops.len(), cx.modifiers().shift) {
            Some(next) => {
                self.focus = stops[next];
                cx.request_semantics();
                EventReply::Stop
            }
            None => EventReply::Continue,
        }
    }

    fn hosted_key(&mut self, cx: &mut ControlContext<'_>, key: Key) -> EventReply {
        if key == Key::Tab {
            return self.hosted_tab(cx);
        }
        if matches!(self.focus, CalendarFocus::Previous | CalendarFocus::Next) {
            let mut focus = self.focus;
            if !matches!(key, Key::Enter | Key::Space) || !self.press_button(&mut focus) {
                return EventReply::Continue;
            }
            self.focus = focus;
            cx.request_paint();
            cx.request_semantics();
            return EventReply::Stop;
        }
        if let Some(part) = self.focus.caption_part() {
            let reply = self.caption_key(part, key);
            if reply == CaptionReply::Ignored {
                return EventReply::Continue;
            }
            cx.request_paint();
            cx.request_semantics();
            return EventReply::Stop;
        }
        match key {
            Key::Enter | Key::Space => {
                if self.handle_key(key) {
                    self.report(cx);
                }
                if self.mode == CalendarMode::Single {
                    cx.emit(ControlMessage::Activated);
                }
            }
            Key::ArrowLeft
            | Key::ArrowRight
            | Key::ArrowUp
            | Key::ArrowDown
            | Key::PageUp
            | Key::PageDown
            | Key::Home
            | Key::End => {
                if self.handle_key(key) {
                    cx.request_semantics();
                }
            }
            _ => return EventReply::Continue,
        }
        cx.request_paint();
        EventReply::Stop
    }
}

impl CustomControl for Calendar {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        let root = cx.style(StyleQuery::new(ControlKind::Calendar, Slot::Root));
        let grid = Calendar::size(cx.styles, cx.tokens);
        let size = Size::new(
            grid.width + root.padding.horizontal(),
            grid.height + root.padding.vertical(),
        );
        Measured::new(cx.constraints.constrain(size))
    }

    fn arrange(&mut self, cx: &MeasureContext<'_>, bounds: Rect) {
        let root = cx.style(StyleQuery::new(ControlKind::Calendar, Slot::Root));
        let inner = content_rect(bounds, &root, cx.rtl());
        let layout = Calendar::layout(inner.origin, cx.styles, cx.tokens, cx.rtl());
        self.arrange_caption(cx, &layout);
        self.layout = Some(layout);
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        if cx.phase() != EventPhase::Target {
            return EventReply::Continue;
        }
        let layout = self.layout.take();
        self.track_parts(cx, event, layout.as_ref());
        self.layout = layout;
        match event {
            ControlEvent::Pointer(pointer) => self.hosted_pointer(cx, pointer),
            ControlEvent::Key(KeyEvent::Down { key, .. }) => self.hosted_key(cx, *key),
            ControlEvent::Text(text) => {
                if self.caption_text(text, cx.time()) == CaptionReply::Ignored {
                    return EventReply::Continue;
                }
                cx.request_paint();
                cx.request_semantics();
                EventReply::Stop
            }
            ControlEvent::FocusChanged(focused) => {
                let stops = self.stops();
                self.focus = match (focused, cx.modifiers().shift) {
                    (true, false) => stops[0],
                    (true, true) => stops[stops.len() - 1],
                    (false, _) => CalendarFocus::None,
                };
                if !focused {
                    self.close_caption();
                }
                cx.request_paint();
                EventReply::Continue
            }
            ControlEvent::Dismiss => {
                self.close_caption();
                cx.request_paint();
                EventReply::Continue
            }
            ControlEvent::Hover(false) => {
                self.caption_stop_scroll();
                EventReply::Continue
            }
            ControlEvent::Timer => {
                if self.caption_step(cx.time()) {
                    cx.request_paint();
                }
                EventReply::Stop
            }
            _ => EventReply::Continue,
        }
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let root = cx.style(StyleQuery::new(ControlKind::Calendar, Slot::Root));
        let bounds = cx.bounds;
        cx.slot(bounds, &root, |_, _| {});
        let focus = match self.focus {
            CalendarFocus::Month | CalendarFocus::Year if cx.state.focused() => self.focus,
            CalendarFocus::Grid | CalendarFocus::Previous | CalendarFocus::Next
                if cx.state.focus_visible() =>
            {
                self.focus
            }
            _ => CalendarFocus::None,
        };
        if let Some(layout) = &self.layout {
            Calendar::paint(self, cx, layout, self.today, focus);
        }
    }

    fn overlay(&self) -> Option<Rect> {
        self.caption_frame()
    }

    fn paint_overlay(&self, cx: &mut PaintContext<'_>) {
        self.paint_caption_list(cx);
    }

    fn deadline(&self) -> Option<f64> {
        self.caption_deadline()
    }

    fn semantics(&self) -> SemanticNode {
        let mut node = Calendar::semantics(self, &self.name);
        if let Some(part) = self.focus.caption_part() {
            let open = self.caption_open() == Some(part);
            node.state.expanded = Some(open);
            node.actions.extend([
                SemanticAction::ShowMenu,
                if open {
                    SemanticAction::Collapse
                } else {
                    SemanticAction::Expand
                },
            ]);
        }
        node
    }

    fn semantic_parts(&self, strings: &Localizer, parts: &mut SemanticParts) {
        if let Some(layout) = &self.layout {
            Calendar::semantic_parts(self, layout, self.today, self.focus, strings, None, parts);
        }
    }

    fn perform(
        &mut self,
        cx: &mut ControlContext<'_>,
        action: SemanticAction,
        _value: Option<&str>,
    ) -> bool {
        let part = self.focus.caption_part();
        match (action, part) {
            (SemanticAction::Focus, _) => cx.request_focus(),
            (SemanticAction::ShowMenu | SemanticAction::Expand, Some(part)) => {
                self.open_caption(part);
            }
            (SemanticAction::Collapse, Some(_)) => self.close_caption(),
            _ => return false,
        }
        cx.request_paint();
        cx.request_semantics();
        true
    }

    fn set_value(&mut self, value: &ControlValue) -> bool {
        match (self.mode, value) {
            (CalendarMode::Single, ControlValue::Date(date))
                if date.is_none_or(|date| self.allowed(date)) =>
            {
                self.set_dates(date.as_slice());
                true
            }
            (CalendarMode::Multiple | CalendarMode::Range, ControlValue::Dates(dates)) => {
                self.set_dates(dates);
                if let Some(date) = self.chosen.first() {
                    self.selected = *date;
                    self.shown = (date.year(), date.month());
                }
                true
            }
            _ => false,
        }
    }
}
