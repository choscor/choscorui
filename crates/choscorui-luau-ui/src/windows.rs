use crate::live::Place;
use crate::node::{Built, build};
use crate::parse::{self, Parsed, field};
use crate::script::{Phase, Script};
use crate::settings::Settings;
use crate::window;
use choscorui::compose::view::{Cx, Env, Live, View, WindowActions};
use choscorui::core::{Point, Rect, Size, WindowPlacement, WindowStyle};
use choscorui::{CloseReply, Scene, Waker, WindowEnv, WindowId, WindowOptions};
use choscorui_luau::TaskHandle;
use choscorui_luau::mlua::{Function, Table, Value};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

const WIDTH: f64 = 800.0;
const HEIGHT: f64 = 600.0;
pub(crate) const MAIN: u64 = 0;

pub(crate) const FRAME: [&str; 12] = [
    "title",
    "width",
    "height",
    "minWidth",
    "minHeight",
    "window",
    "body",
    "onClose",
    "remember",
    "hidden",
    "position",
    "tabs",
];

#[derive(Clone)]
pub(crate) struct Frame {
    pub title: Live<String>,
    pub size: Size,
    pub body: Function,
    pub on_close: Option<Function>,
    style: WindowStyle,
    remember: Option<String>,
    hidden: bool,
    placement: WindowPlacement,
    tabs: Option<String>,
}

fn placement(value: &Value) -> Parsed<WindowPlacement> {
    match value {
        Value::Table(_) => window::point(value).map(WindowPlacement::At),
        value => parse::name("position", value, &[("center", WindowPlacement::Center)]),
    }
}

impl Frame {
    pub fn parse(place: &Place, content: &Table, body: Value) -> Parsed<Self> {
        let size = |name, fallback| {
            field(content, name, parse::length).map(|size| size.unwrap_or(fallback))
        };
        let Value::Function(body) = body else {
            return Err("body must be a function that returns a view".to_owned());
        };
        let title = content.raw_get("title").unwrap_or(Value::Nil);
        let limits = WindowStyle {
            minimum: Size::new(size("minWidth", 0.0)?, size("minHeight", 0.0)?),
            ..WindowStyle::default()
        };
        let style = field(content, "window", |value| {
            window::restyle(limits.clone(), value)
        })?;
        Ok(Self {
            title: place.part("title").live(&title, String::new(), parse::text),
            size: Size::new(size("width", WIDTH)?, size("height", HEIGHT)?),
            body,
            on_close: field(content, "onClose", parse::function)?,
            style: style.unwrap_or(limits),
            remember: field(content, "remember", parse::text)?,
            hidden: field(content, "hidden", parse::boolean)? == Some(true),
            placement: field(content, "position", placement)?.unwrap_or_default(),
            tabs: field(content, "tabs", parse::text)?,
        })
    }

    pub fn options(&self) -> WindowOptions {
        let mut options = WindowOptions::new(
            choscorui::Runtime::untracked(|| self.title.get()),
            self.size.width,
            self.size.height,
        )
        .styled(|style| *style = self.style.clone())
        .placement(self.placement);
        if let Some(tabs) = &self.tabs {
            options = options.tab_group(tabs.clone());
        }
        options
    }

    pub fn scene<V: View>(&self, root: impl Fn() -> V + 'static) -> Scene {
        let title = self.title.clone();
        let mut scene = Scene::new(self.options(), root).title(move || title.get());
        if let Some(name) = &self.remember {
            scene = scene.restore_geometry(&format!("window.{name}"));
        }
        if self.hidden {
            scene = scene.start_hidden();
        }
        scene
    }
}

#[derive(Default)]
struct Slot {
    name: Option<String>,
    actions: RefCell<Option<WindowActions>>,
    id: Cell<Option<WindowId>>,
    waiting: RefCell<Vec<(Place, String, Value)>>,
}

enum Closing {
    App,
    Window(u64),
}

type MainScene = Rc<dyn Fn() -> Option<Scene>>;

#[derive(Default)]
pub(crate) struct Windows {
    env: OnceCell<Env>,
    slots: RefCell<BTreeMap<u64, Rc<Slot>>>,
    next: Cell<u64>,
    main: RefCell<Option<MainScene>>,
    closing: RefCell<Vec<(Closing, TaskHandle)>>,
    quitting: Cell<bool>,
    agreed: Cell<bool>,
    pub waker: Arc<OnceLock<Waker>>,
}

pub(crate) struct Opened {
    script: Rc<Script>,
    number: u64,
}

impl Drop for Opened {
    fn drop(&mut self) {
        self.script.windows.slots.borrow_mut().remove(&self.number);
    }
}

struct Page {
    script: Rc<Script>,
    number: u64,
    body: Function,
}

impl View for Page {
    fn body(&self, cx: &mut Cx) -> impl View {
        Windows::attach(&self.script, cx, self.number);
        let built: Built = build(&self.script, Phase::Build, &self.body, ());
        built
    }
}

impl Windows {
    pub fn attach(script: &Rc<Script>, cx: &mut Cx, number: u64) {
        let windows = &script.windows;
        let env = cx.env();
        Settings::attach(script, env);
        let _ = windows.env.set(env.clone());
        let actions = env.window().clone();
        let slot = windows
            .slots
            .borrow_mut()
            .entry(number)
            .or_default()
            .clone();
        slot.id.set(env.window_id());
        *slot.actions.borrow_mut() = Some(actions.clone());
        for (place, command, value) in slot.waiting.take() {
            place.or_report(window::run(&actions, &command, &value));
        }
        let opened = Opened {
            script: script.clone(),
            number,
        };
        cx.effect(move || {
            let _ = &opened;
        });
    }

    pub fn set_main(&self, scene: impl Fn() -> Option<Scene> + 'static) {
        *self.main.borrow_mut() = Some(Rc::new(scene));
    }

    pub fn env(&self) -> Option<&Env> {
        self.env.get()
    }

    pub fn number(&self) -> u64 {
        let number = self.next.get() + 1;
        self.next.set(number);
        number
    }

    fn slot(&self, number: u64) -> Option<Rc<Slot>> {
        self.slots.borrow().get(&number).cloned()
    }

    pub fn actions(&self, number: u64) -> Option<WindowActions> {
        self.slot(number)?.actions.borrow().clone()
    }

    pub fn run(&self, place: &Place, number: u64, command: &str, value: &Value) -> Parsed<()> {
        let Some(slot) = self.slot(number) else {
            return match (number, self.env.get()) {
                (MAIN, None) => {
                    Err("the window is not open yet; call this from an action".to_owned())
                }
                (MAIN, Some(env)) if matches!(command, "show" | "focus" | "restore") => {
                    let main = self.main.borrow().clone();
                    if let Some(scene) = main.and_then(|main| main()) {
                        env.open_window(scene);
                    }
                    Ok(())
                }
                _ => Ok(()),
            };
        };
        let actions = slot.actions.borrow().clone();
        match actions {
            Some(actions) => window::run(&actions, command, value),
            None => {
                let command = (place.clone(), command.to_owned(), value.clone());
                slot.waiting.borrow_mut().push(command);
                Ok(())
            }
        }
    }

    pub fn open(script: &Rc<Script>, place: &Place, content: &Table) -> Parsed<u64> {
        let known = [&FRAME[..], &["id", "modal", "parent"]].concat();
        parse::only(content, &known)?;
        let windows = &script.windows;
        let env = windows
            .env
            .get()
            .ok_or("the app has no window yet; call this in an action or in ui.task")?;
        if content.raw_get("title").unwrap_or(Value::Nil).is_nil() {
            return Err("the window needs a title".to_owned());
        }
        let name = field(content, "id", parse::text)?;
        let shown = windows.slots.borrow().iter().find_map(|(number, slot)| {
            (slot.name.is_some() && slot.name == name).then_some(*number)
        });
        if let Some(number) = shown {
            windows.run(place, number, "focus", &Value::Nil)?;
            return Ok(number);
        }
        let modal = field(content, "modal", parse::boolean)? == Some(true);
        let parent = field(content, "parent", parse::number)?.map(|number| number as u64);
        let body = content.raw_get("body").unwrap_or(Value::Nil);
        let frame = Frame::parse(place, content, body)?;
        let number = windows.number();
        let (page, body) = (script.clone(), frame.body.clone());
        let mut scene = frame.scene(move || Page {
            script: page.clone(),
            number,
            body: body.clone(),
        });
        if let Some(parent) = parent.or(modal.then_some(MAIN)) {
            let slot = windows.slot(parent).ok_or("the parent window is closed")?;
            if let Some(id) = slot.id.get() {
                scene = if modal {
                    scene.modal_to(id)
                } else {
                    scene.child_of(id)
                };
            }
        }
        if let Some(ask) = frame.on_close {
            let asked = script.clone();
            scene = scene.on_close_request(move || asked.windows.ask(&asked, number, Some(&ask)));
        }
        let slot = Slot {
            name,
            ..Slot::default()
        };
        if !env.open_window(scene) {
            return Err("this app cannot open more windows".to_owned());
        }
        windows.slots.borrow_mut().insert(number, Rc::new(slot));
        Ok(number)
    }

    pub fn ask(&self, script: &Script, number: u64, ask: Option<&Function>) -> CloseReply {
        let Some(ask) = ask else {
            return CloseReply::Close;
        };
        let asked = self
            .closing
            .borrow()
            .iter()
            .any(|(closing, _)| matches!(closing, Closing::Window(asked) if *asked == number));
        if !asked {
            self.wait_for(Closing::Window(number), script.start(ask, ()));
        }
        CloseReply::Keep
    }

    pub fn ask_to_quit(&self, script: &Script, ask: Option<&Function>) -> CloseReply {
        self.quitting.set(true);
        let Some(ask) = ask.filter(|_| !self.agreed.get()) else {
            return CloseReply::Close;
        };
        let asked = self
            .closing
            .borrow()
            .iter()
            .any(|(closing, _)| matches!(closing, Closing::App));
        if !asked {
            self.wait_for(Closing::App, script.start(ask, ()));
        }
        CloseReply::Keep
    }

    fn wait_for(&self, closing: Closing, task: Option<TaskHandle>) {
        if let Some(task) = task {
            self.closing.borrow_mut().push((closing, task));
        }
        if let Some(waker) = self.waker.get() {
            waker.wake();
        }
    }

    pub fn finish_closing(&self) {
        let finished: Vec<_> = {
            let mut closing = self.closing.borrow_mut();
            closing
                .extract_if(.., |(_, task)| task.outcome().is_some())
                .collect()
        };
        for (closing, task) in finished {
            let answer = task.outcome().and_then(Result::ok);
            if answer.is_some_and(|values| matches!(values.front(), Some(Value::Boolean(false)))) {
                self.quitting.set(false);
                self.agreed.set(false);
                continue;
            }
            match closing {
                Closing::App => self.agreed.set(true),
                Closing::Window(number) => {
                    if let Some(actions) = self.actions(number) {
                        actions.close();
                    }
                }
            }
            if let (true, Some(env)) = (self.quitting.get(), self.env.get()) {
                env.app().request_quit();
            }
        }
    }

    pub fn close_opened(&self) {
        let slots = self.slots.borrow();
        for slot in slots.range(MAIN + 1..).map(|(_, slot)| slot) {
            slot.waiting.take();
            if let Some(actions) = &*slot.actions.borrow() {
                actions.close();
            }
        }
    }
}

pub(crate) fn moved(window: &WindowActions, to: Point) {
    let frame = window.state().frame;
    window.set_frame(Rect::new(to, frame.size));
}
