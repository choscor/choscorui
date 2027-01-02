use crate::arrange;
use crate::bars;
use crate::canvas;
use crate::charts;
use crate::chat;
use crate::choices;
use crate::content;
use crate::dates;
use crate::desktop::openable;
use crate::display;
use crate::drawing;
use crate::gestures;
use crate::kinds::known;
use crate::live::Place;
use crate::media::Player;
use crate::models;
use crate::modifiers;
use crate::parse::{self, Parsed, check_fields, kind_of};
use crate::problem::Problem;
use crate::rows::{each, list};
use crate::screens;
use crate::script::{Leaving, Phase, Registered, Script, is_ref, site_of};
use crate::scrolling::Scroller;
use crate::sheets;
use crate::shell;
use crate::structure;
use crate::values;
use choscorui::compose::view::{
    AnyView, Binding, Branch, Button, Cx, Divider, Dynamic, Empty, HStack, Input, Link, Live,
    Localized, PageBreak, Progress, ShareButton, Spacer, Spinner, Styled, Switch, Text,
    TextContent, Textarea, VStack, View, ViewExt, ZStack,
};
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

    pub fn live_option<T: Clone + 'static>(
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

    pub fn words(&self, name: &str) -> Live<TextContent> {
        match self.get(name) {
            Value::Nil => Live::Value(TextContent::from("")),
            value => self
                .place
                .part(name)
                .live(&value, String::new(), parse::text)
                .map(TextContent::from),
        }
    }

    pub fn words_or(&self, name: &str, key: &str) -> Live<TextContent> {
        match self.get(name) {
            Value::Nil => Live::Value(TextContent::Localized(Localized::new(key))),
            _ => self.words(name),
        }
    }

    pub fn children(&self) -> Vec<AnyView> {
        children(&self.place.script, &self.props, Some(&self.place))
    }

    pub fn content(&self) -> AnyView {
        VStack::new(self.children())
            .alignment(choscorui::compose::view::HorizontalAlignment::Fill)
            .into_any()
    }

    pub fn bound<T>(
        &self,
        name: &str,
        parse: impl Fn(&Value) -> Parsed<T> + 'static,
    ) -> Option<Binding<T>>
    where
        T: Clone + PartialEq + Default + mlua::IntoLua + 'static,
    {
        match self.get(name) {
            Value::Nil => None,
            state => self
                .place
                .part(name)
                .binding(&state, T::default(), parse, |value| value),
        }
    }

    pub fn state<T, W>(
        &self,
        parse: impl Fn(&Value) -> Parsed<T> + 'static,
        write: impl Fn(T) -> W + 'static,
    ) -> Option<Binding<T>>
    where
        T: Clone + PartialEq + Default + 'static,
        W: mlua::IntoLua + 'static,
    {
        self.state_or(T::default(), parse, write)
    }

    pub fn state_or<T, W>(
        &self,
        fallback: T,
        parse: impl Fn(&Value) -> Parsed<T> + 'static,
        write: impl Fn(T) -> W + 'static,
    ) -> Option<Binding<T>>
    where
        T: Clone + PartialEq + 'static,
        W: mlua::IntoLua + 'static,
    {
        self.place
            .binding(&self.get("value"), fallback, parse, write)
    }

    fn view(self) -> AnyView {
        for problem in check_fields("option", &self.props, known(&self.kind)) {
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
        Some(match self.kind.as_str() {
            "VStack" => {
                let mut stack = VStack::new(self.children());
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
                let mut stack = HStack::new(self.children());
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
                let mut stack = ZStack::new(self.children());
                if let Some(alignment) = self.optional("alignment", parse::alignment) {
                    stack = stack.alignment(alignment);
                }
                stack.into_any()
            }
            "ScrollView" => Scroller::new(self, self.content()).into_any(),
            "Spacer" => match self.optional("minLength", parse::length) {
                Some(length) => Spacer::new().min_length(length).into_any(),
                None => Spacer::new().into_any(),
            },
            "PageBreak" => PageBreak.into_any(),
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
            "RichText" => content::rich_text(self),
            "Spinner" => Spinner::new(self.label()).into_any(),
            "Shape" => drawing::shape_view(self)?,
            "Svg" => drawing::svg(self),
            "Grid" => arrange::grid(self)?,
            "FirstThatFits" => arrange::first_that_fits(self),
            "SizeReader" => arrange::size_reader(self)?,
            "SidePanel" => sheets::side_panel(self)?,
            "Searchable" => sheets::searchable(self)?,
            "NavigationStack" => screens::stack(self)?,
            "GroupBox" => structure::group_box(self),
            "Form" => structure::form(self),
            "FormRow" => structure::form_row(self),
            "Field" => structure::labelled(self),
            "SplitView" => structure::split_view(self)?,
            "Canvas" => canvas::canvas(self)?,
            "Keyframes" => structure::keyframes(self)?,
            "Timeline" => structure::timeline(self)?,
            "Video" => Player::of(self, true)?.into_any(),
            "Audio" => Player::of(self, false)?.into_any(),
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
            "Link" => {
                let url = self
                    .place
                    .part("url")
                    .live(&self.get("url"), String::new(), |value| {
                        let url = parse::text(value)?;
                        openable(&url).map_err(|fault| fault.message)?;
                        Ok(url)
                    });
                Link::new(self.label(), url).into_any()
            }
            "ShareButton" => {
                let items = self.place.part("items").live(
                    &self.get("items"),
                    Vec::new(),
                    gestures::carried,
                );
                ShareButton::new(self.label(), move || {
                    choscorui::Runtime::untracked(|| items.get())
                })
                .into_any()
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
            "Checkbox" => values::checkbox(self)?,
            "Toggle" => Switch::new(self.label(), self.state(parse::boolean, |v| v)?).into_any(),
            "Badge" => display::badge(self),
            "Avatar" => display::avatar(self),
            "Keys" => display::keys(self)?,
            "Skeleton" => display::skeleton(self),
            "Alert" => display::alert(self),
            "EmptyState" => display::empty_state(self),
            "Breadcrumb" => display::breadcrumb(self)?,
            "Pagination" => display::pagination(self)?,
            "Carousel" => display::carousel(self)?,
            "Accordion" => display::accordion(self)?,
            "Table" => models::table(self)?,
            "Tree" => models::tree(self)?,
            "ColumnBrowser" => models::column_browser(self)?,
            "Toolbar" => bars::toolbar(self),
            "Sidebar" => shell::sidebar(self)?,
            "NavigationMenu" => shell::navigation_menu(self),
            "StatusBar" => shell::status_bar(self),
            "InputGroup" => shell::input_group(self)?,
            "AvatarGroup" => shell::avatar_group(self),
            "NumericDisplay" => shell::numeric_display(self),
            "WindowBar" => shell::window_bar(self),
            "Messages" => chat::messages(self),
            "Marker" => chat::marker(self),
            "Attachment" => chat::attachment(self),
            "Questions" => chat::questions(self)?,
            "Chart" => charts::chart(self)?,
            "CommandList" => charts::command_list(self),
            "ToggleButton" => choices::toggle_button(self)?,
            "ToggleGroup" => choices::toggle_group(self)?,
            "Picker" => choices::picker(self)?,
            "ComboBox" => choices::combo_box(self)?,
            "RadioGroup" => choices::radio_group(self)?,
            "Tabs" => choices::tabs(self)?,
            "Slider" => values::slider(self)?,
            "RangeSlider" => values::range_slider(self)?,
            "Dial" => values::dial(self)?,
            "NumberField" => values::number_field(self)?,
            "CodeField" => values::code_field(self)?,
            "ShortcutField" => values::shortcut_field(self)?,
            "ColorPicker" => values::color_picker(self)?,
            "Calendar" => dates::calendar(self)?,
            "DatePicker" => dates::date_picker(self)?,
            "TimeField" => dates::time_field(self)?,
            "Progress" => match self.get("value") {
                Value::Nil => Progress::indeterminate(self.label()).into_any(),
                value => {
                    let value = self.place.part("value").live(&value, 0, |value| {
                        parse::share(value).map(|share| (share * 1000.0).round() as u32)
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

    pub fn placeholder(&self) -> Live<TextContent> {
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
        let kinds: [(&str, Make); 7] = [
            ("text", Input::new),
            ("password", Input::password),
            ("email", Input::email),
            ("phone", Input::tel),
            ("url", Input::url),
            ("search", Input::search),
            ("number", Input::number),
        ];
        let make = self
            .optional("kind", |value| parse::name("kind", value, &kinds))
            .unwrap_or(Input::new);
        let value = self.state(parse::text, |value| value)?;
        let rules = values::Rules::of(self);
        let hint = self.placeholder();
        Some(
            make(self.label(), value)
                .with_env(move |input, env| input.with_placeholder(hint.get().resolve(env)))
                .with(move |input| values::ruled(input, &rules))
                .into_any(),
        )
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
