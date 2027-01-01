use crate::content;
use crate::live::Place;
use crate::modifiers;
use crate::parse::{self, Parsed, check_fields, kind_of};
use crate::problem::Problem;
use crate::rows::{each, list};
use crate::script::{Leaving, Phase, Registered, Script, is_ref, site_of};
use crate::scrolling::Scroller;
use choscorui::compose::view::{
    AnyView, Binding, Branch, Button, Checkbox, Cx, Divider, Dynamic, Empty, HStack, Input, Live,
    Progress, Select, Slider, Spacer, Spinner, Styled, Switch, Text, TextContent, Textarea, VStack,
    View, ViewExt, ZStack,
};
use choscorui::controls::ListEntry;
use choscorui::core::{ColorRole, MainAlign};
use choscorui_luau::mlua::{self, Function, IntoLuaMulti, Table, Value};
use std::rc::Rc;

pub(crate) struct Built {
    script: Rc<Script>,
    view: AnyView,
    registered: Registered,
}

struct Guard {
    script: Rc<Script>,
    leaving: Option<Leaving>,
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(leaving) = self.leaving.take() {
            self.script.leave(leaving);
        }
    }
}

fn hold(cx: &mut Cx, script: &Rc<Script>, leaving: Leaving) {
    let guard = Guard {
        script: script.clone(),
        leaving: Some(leaving),
    };
    cx.effect(move || {
        let _ = &guard;
    });
}

impl View for Built {
    fn mount(self, cx: &mut Cx) {
        let Self {
            script,
            view,
            registered,
        } = self;
        view.mount(cx);
        for effect in registered.effects {
            let script = script.clone();
            cx.effect(move || {
                if let Err(problem) = script.call(Phase::Action, &effect, ()) {
                    script.report(problem);
                }
            });
        }
        for task in registered.tasks {
            if let Some(handle) = script.start(&task, ()) {
                hold(cx, &script, Leaving::Cancel(handle));
            }
        }
        for cleanup in registered.cleanups {
            hold(cx, &script, Leaving::Run(cleanup));
        }
    }
}

pub(crate) fn build(
    script: &Rc<Script>,
    phase: Phase,
    body: &Function,
    args: impl IntoLuaMulti,
) -> Built {
    let (view, registered) = script.collect(|| match script.call(phase, body, args) {
        Ok(value) => child(script, &value, None),
        Err(problem) => broken(script, problem),
    });
    Built {
        script: script.clone(),
        view,
        registered,
    }
}

pub(crate) fn broken(script: &Script, problem: Problem) -> AnyView {
    let text = problem.to_string();
    script.report(problem);
    Text::new(text)
        .foreground(ColorRole::Destructive)
        .padding(4.0)
        .into_any()
}

pub(crate) fn child(script: &Rc<Script>, value: &Value, parent: Option<&Place>) -> AnyView {
    match value {
        Value::Nil | Value::Boolean(false) => Empty.into_any(),
        Value::Function(body) => {
            let script = script.clone();
            let body = body.clone();
            Dynamic::new(move || build(&script, Phase::Live, &body, ())).into_any()
        }
        Value::Table(table) => {
            if let Ok(Some(kind)) = table.raw_get::<Option<String>>("__node") {
                return Node::new(script, table, kind).view();
            }
            if is_ref(table) || table.metatable().is_some() {
                return wrong_child(script, value, parent);
            }
            children(script, table, parent).into_any()
        }
        value => wrong_child(script, value, parent),
    }
}

fn wrong_child(script: &Rc<Script>, value: &Value, parent: Option<&Place>) -> AnyView {
    let hint = match value {
        Value::String(_) | Value::Integer(_) | Value::Number(_) => "; write ui.Text(...) around it",
        Value::Table(table) if is_ref(table) => "; write ui.Text(state) to show it",
        _ => "",
    };
    let message = format!("expected a view, got a {}{hint}", kind_of(value));
    let problem = match parent {
        Some(place) => place.problem(message),
        None => Problem::error(&Default::default(), message),
    };
    broken(script, problem)
}

fn children(script: &Rc<Script>, table: &Table, parent: Option<&Place>) -> Vec<AnyView> {
    let mut items: Vec<(i64, Value)> = table
        .pairs::<Value, Value>()
        .flatten()
        .filter_map(|(key, value)| match key {
            Value::Integer(index) => Some((index, value)),
            Value::Number(index) => Some((index as i64, value)),
            _ => None,
        })
        .collect();
    items.sort_by_key(|(index, _)| *index);
    items
        .into_iter()
        .map(|(_, value)| child(script, &value, parent))
        .collect()
}

pub(crate) struct Node {
    pub place: Place,
    kind: String,
    props: Table,
    table: Table,
}

impl Node {
    fn new(script: &Rc<Script>, table: &Table, kind: String) -> Self {
        let empty = || table.clone();
        Self {
            place: Place::new(script, site_of(table), kind.as_str()),
            props: table.raw_get("__props").unwrap_or_else(|_| empty()),
            table: table.clone(),
            kind,
        }
    }

    pub fn get(&self, name: &str) -> Value {
        self.props.raw_get(name).unwrap_or(Value::Nil)
    }

    pub fn optional<T>(&self, name: &str, parse: impl Fn(&Value) -> Parsed<T>) -> Option<T> {
        match self.get(name) {
            Value::Nil => None,
            value => self.place.part(name).or_report(parse(&value)),
        }
    }

    pub fn function(&self, name: &str) -> Option<Function> {
        match self.get(name) {
            Value::Function(function) => Some(function),
            value => {
                self.place.part(name).report(format!(
                    "expected a function that returns a view, got a {}",
                    kind_of(&value)
                ));
                None
            }
        }
    }

    pub fn handler<A: IntoLuaMulti + 'static>(&self, name: &str) -> Option<Rc<dyn Fn(A)>> {
        match self.get(name) {
            Value::Nil => None,
            action => Some(self.place.part(name).handler(&action)),
        }
    }

    fn live_option<T: Clone + 'static>(
        &self,
        name: &str,
        fallback: T,
        parse: impl Fn(&Value) -> Parsed<T> + 'static,
    ) -> Option<Live<T>> {
        match self.get(name) {
            Value::Nil => None,
            value => Some(self.place.part(name).live(&value, fallback, parse)),
        }
    }

    pub fn label(&self) -> Live<TextContent> {
        self.place
            .part("label")
            .live(&self.get("label"), String::new(), parse::text)
            .map(TextContent::from)
    }

    fn state<T, W>(
        &self,
        parse: impl Fn(&Value) -> Parsed<T> + 'static,
        write: impl Fn(T) -> W + 'static,
    ) -> Option<Binding<T>>
    where
        T: Clone + PartialEq + Default + 'static,
        W: mlua::IntoLua + 'static,
    {
        self.place.binding(&self.get("value"), parse, write)
    }

    fn known(&self) -> &'static [&'static str] {
        match self.kind.as_str() {
            "VStack" | "HStack" => &["spacing", "alignment", "distribution"],
            "ZStack" => &["alignment"],
            "ScrollView" => &[
                "axis",
                "position",
                "target",
                "align",
                "onScroll",
                "onNearEnd",
                "nearEnd",
                "snap",
                "followEnd",
                "indicators",
                "bounces",
            ],
            "Image" => &[
                "source",
                "label",
                "fit",
                "pixelated",
                "pixelsPerPoint",
                "onLoad",
            ],
            "Markdown" => &["text", "onLink"],
            "Spacer" => &["minLength"],
            "Text" => &["text"],
            "Button" => &["label", "action", "icon", "loading"],
            "TextField" => &["label", "value", "kind", "placeholder"],
            "TextEditor" => &["label", "value", "maxHeight", "placeholder", "spellCheck"],
            "Checkbox" | "Toggle" | "Progress" => &["label", "value"],
            "Slider" => &["label", "value", "min", "max", "step"],
            "Picker" => &["label", "value", "choices", "placeholder"],
            "Spinner" => &["label"],
            "Show" => &["condition", "content", "otherwise"],
            "ForEach" => &["rows", "content", "id", "where"],
            "List" => &[
                "rows",
                "content",
                "id",
                "where",
                "rowHeight",
                "spacing",
                "selected",
                "selection",
                "onActivate",
                "onDelete",
                "onMove",
                "reorder",
            ],
            _ => &[],
        }
    }

    fn view(self) -> AnyView {
        for problem in check_fields("option", &self.props, self.known()) {
            self.place.report(problem);
        }
        let Some(view) = self.base() else {
            let message = "this control is not shown, because of the problem reported above";
            return Text::new(self.place.problem(message).to_string())
                .foreground(ColorRole::Destructive)
                .into_any();
        };
        modifiers::apply(&self.place, &self.kind, &self.table, view)
    }

    fn base(&self) -> Option<AnyView> {
        let script = &self.place.script;
        Some(match self.kind.as_str() {
            "VStack" => {
                let mut stack = VStack::new(children(script, &self.props, Some(&self.place)));
                if let Some(spacing) = self.optional("spacing", parse::length) {
                    stack = stack.spacing(spacing);
                }
                if let Some(alignment) = self.optional("alignment", parse::horizontal) {
                    stack = stack.alignment(alignment);
                }
                if let Some(distribution) = self.optional("distribution", distribution) {
                    stack = stack.distribution(distribution);
                }
                stack.into_any()
            }
            "HStack" => {
                let mut stack = HStack::new(children(script, &self.props, Some(&self.place)));
                if let Some(spacing) = self.optional("spacing", parse::length) {
                    stack = stack.spacing(spacing);
                }
                if let Some(alignment) = self.optional("alignment", parse::vertical) {
                    stack = stack.alignment(alignment);
                }
                if let Some(distribution) = self.optional("distribution", distribution) {
                    stack = stack.distribution(distribution);
                }
                stack.into_any()
            }
            "ZStack" => {
                let mut stack = ZStack::new(children(script, &self.props, Some(&self.place)));
                if let Some(alignment) = self.optional("alignment", parse::alignment) {
                    stack = stack.alignment(alignment);
                }
                stack.into_any()
            }
            "ScrollView" => {
                let content = VStack::new(children(script, &self.props, Some(&self.place)))
                    .alignment(choscorui::compose::view::HorizontalAlignment::Fill);
                Scroller::new(self, content.into_any()).into_any()
            }
            "Spacer" => match self.optional("minLength", parse::length) {
                Some(length) => Spacer::new().min_length(length).into_any(),
                None => Spacer::new().into_any(),
            },
            "Divider" => Divider.into_any(),
            "Text" => {
                let text = self
                    .place
                    .live(&self.get("text"), String::new(), parse::text)
                    .map(TextContent::from);
                Text::new(text).into_any()
            }
            "Image" => content::image(self),
            "Markdown" => content::markdown(self),
            "Spinner" => Spinner::new(self.label()).into_any(),
            "Show" => self.show()?,
            "ForEach" => each(self)?,
            "List" => list(self)?,
            _ => self.control()?,
        })
    }

    fn show(&self) -> Option<AnyView> {
        let condition =
            self.place
                .part("condition")
                .live(&self.get("condition"), false, parse::truthy);
        let content = self.function("content")?;
        let otherwise = match self.get("otherwise") {
            Value::Nil => None,
            _ => Some(self.function("otherwise")?),
        };
        let script = self.place.script.clone();
        Some(
            Branch::new(
                move || condition.get(),
                move |shown| {
                    let body = if *shown {
                        Some(&content)
                    } else {
                        otherwise.as_ref()
                    };
                    body.map(|body| build(&script, Phase::Build, body, ()))
                },
            )
            .into_any(),
        )
    }

    fn control(&self) -> Option<AnyView> {
        Some(match self.kind.as_str() {
            "Button" => {
                let action = self.place.part("action").action(&self.get("action"));
                let mut button = Button::new(self.label(), move || action());
                if let Some(icon) = self.optional("icon", parse::icon) {
                    button = button.icon(icon);
                }
                if let Some(loading) = self.live_option("loading", false, parse::boolean) {
                    button = button.loading(loading);
                }
                button.into_any()
            }
            "TextField" => self.text_field()?,
            "TextEditor" => {
                let mut editor = Textarea::new(self.label(), self.state(parse::text, |v| v)?);
                if let Some(height) = self.optional("maxHeight", parse::length) {
                    editor = editor.max_height(height);
                }
                if let Some(spelling) = self.optional("spellCheck", parse::boolean) {
                    editor = editor.spell_check(spelling);
                }
                let hint = self.placeholder();
                editor = editor
                    .with_env(move |editor, env| editor.with_placeholder(hint.get().resolve(env)));
                editor.into_any()
            }
            "Checkbox" => {
                Checkbox::new(self.label(), self.state(parse::boolean, |v| v)?).into_any()
            }
            "Toggle" => Switch::new(self.label(), self.state(parse::boolean, |v| v)?).into_any(),
            "Slider" => self.slider()?,
            "Picker" => self.picker()?,
            "Progress" => match self.get("value") {
                Value::Nil => Progress::indeterminate(self.label()).into_any(),
                value => {
                    let value = self.place.part("value").live(&value, 0, |value| {
                        let share = parse::number(value)?;
                        if !(0.0..=1.0).contains(&share) {
                            return Err(format!("expected a number from 0 to 1, got {share}"));
                        }
                        Ok((share * 1000.0).round() as u32)
                    });
                    Progress::new(self.label(), value).maximum(1000).into_any()
                }
            },
            kind => {
                self.place.report(format!("no control is named {kind}"));
                return None;
            }
        })
    }

    fn placeholder(&self) -> Live<TextContent> {
        match self.get("placeholder") {
            Value::Nil => self.label(),
            value => self
                .place
                .part("placeholder")
                .live(&value, String::new(), parse::text)
                .map(TextContent::from),
        }
    }

    fn text_field(&self) -> Option<AnyView> {
        type Make = fn(Live<TextContent>, Binding<String>) -> Input;
        let kinds: [(&str, Make); 6] = [
            ("text", Input::new),
            ("password", Input::password),
            ("email", Input::email),
            ("url", Input::url),
            ("search", Input::search),
            ("number", Input::number),
        ];
        let make = self
            .optional("kind", |value| parse::name("kind", value, &kinds))
            .unwrap_or(Input::new);
        let value = self.state(parse::text, |value| value)?;
        let hint = self.placeholder();
        Some(
            make(self.label(), value)
                .with_env(move |input, env| input.with_placeholder(hint.get().resolve(env)))
                .into_any(),
        )
    }

    fn slider(&self) -> Option<AnyView> {
        let minimum = self.optional("min", parse::number).unwrap_or(0.0);
        let maximum = self.optional("max", parse::number).unwrap_or(100.0);
        let step = self.optional("step", parse::number).unwrap_or(1.0);
        let steps = ((maximum - minimum) / step).round();
        if !(step > 0.0 && maximum > minimum && steps <= f64::from(i32::MAX)) {
            self.place.report(format!(
                "min ({minimum}) must be less than max ({maximum}), and step ({step}) must be more than 0"
            ));
            return None;
        }
        let value = self.state(
            move |value| Ok(((parse::number(value)? - minimum) / step).round() as i32),
            move |position: i32| minimum + f64::from(position) * step,
        )?;
        let shown = Live::Computed(Rc::new(move || {
            let number = minimum + f64::from(value.get()) * step;
            ((number * 1e6).round() / 1e6).to_string()
        }));
        Some(
            Slider::new(self.label(), value)
                .range(0..=steps as i32)
                .accessibility_value(shown)
                .into_any(),
        )
    }

    fn picker(&self) -> Option<AnyView> {
        let choices: Vec<String> = self
            .optional("choices", |value| match value {
                Value::Table(table) => table
                    .sequence_values::<Value>()
                    .map(|choice| match choice {
                        Ok(choice) => parse::text(&choice),
                        Err(error) => Err(error.to_string()),
                    })
                    .collect(),
                value => Err(format!("expected a list of text, got a {}", kind_of(value))),
            })
            .or_else(|| {
                self.place.report("pass the choices as a list of text");
                None
            })?;
        let (names, indices) = (choices.clone(), choices.clone());
        let selection = self.state(
            move |value| match value {
                Value::Nil => Ok(None),
                value => {
                    let text = parse::text(value)?;
                    Ok(indices.iter().position(|choice| *choice == text))
                }
            },
            move |index: Option<usize>| index.and_then(|index| names.get(index).cloned()),
        )?;
        let entries: Vec<ListEntry> = choices.into_iter().map(ListEntry::option).collect();
        let mut picker = Select::new(self.label(), entries, selection);
        if let Some(text) = self.optional("placeholder", parse::text) {
            picker = picker.with(move |picker| picker.with_placeholder(text.clone()));
        }
        Some(picker.into_any())
    }
}

fn distribution(value: &Value) -> Parsed<MainAlign> {
    parse::name(
        "distribution",
        value,
        &[
            ("start", MainAlign::Start),
            ("center", MainAlign::Center),
            ("end", MainAlign::End),
            ("between", MainAlign::SpaceBetween),
        ],
    )
}

pub(crate) type Dressed = Styled<AnyView>;
