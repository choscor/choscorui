use super::View;
use super::configured::Configured;
use super::env::Env;
use super::host::{Cx, Inner};
use super::modifier::{Modifier, Trigger};
use super::present::{Anchor, Content, Placement, Presentation, mount_presentation};
use super::state::{Binding, IntoLive, Live};
use super::text::TextContent;
use super::widgets::Items;
use choscorui_controls::{
    CommandId, CommandState, ControlContext, ControlEvent, ControlKind, ControlMessage,
    CustomControl, DropdownMenu, MeasureContext, MenuCheck, MenuItem, PaintContext, Shortcut,
    ShortcutModifiers, Variant,
};
use choscorui_core::{
    EventPhase, EventReply, Icon, InputModality, KeyEvent, Measured, MenuRole, NodeId, Point,
    PointerButton, PointerEvent, SemanticNode, SemanticRole, SemanticState,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

type Checked = Rc<dyn Fn() -> bool>;

#[derive(Clone)]
pub(crate) enum Row {
    Action(Live<TextContent>, Rc<dyn Fn()>),
    Check(Live<TextContent>, MenuCheck, Checked, Rc<dyn Fn()>),
    Submenu(Live<TextContent>, Vec<MenuChoice>),
    Role(MenuRole),
    Separator,
    Label(Live<TextContent>),
}

#[derive(Clone)]
pub struct MenuChoice {
    pub(crate) row: Row,
    shortcut: Option<String>,
    pub(crate) keys: Option<(char, ShortcutModifiers)>,
    destructive: bool,
    icon: Option<Icon>,
    pub(crate) disabled: Live<bool>,
}

impl MenuChoice {
    fn new(row: Row) -> Self {
        Self {
            row,
            shortcut: None,
            keys: None,
            destructive: false,
            icon: None,
            disabled: Live::Value(false),
        }
    }

    pub fn action<M>(label: impl IntoLive<TextContent, M>, action: impl Fn() + 'static) -> Self {
        Self::new(Row::Action(label.into_live(), Rc::new(action)))
    }

    pub fn checkbox<M>(label: impl IntoLive<TextContent, M>, checked: Binding<bool>) -> Self {
        Self::new(Row::Check(
            label.into_live(),
            MenuCheck::Checkbox,
            Rc::new(move || checked.get()),
            Rc::new(move || checked.update(|on| *on = !*on)),
        ))
    }

    pub fn radio<T, M>(
        label: impl IntoLive<TextContent, M>,
        selection: Binding<T>,
        value: T,
    ) -> Self
    where
        T: Clone + PartialEq + 'static,
    {
        let chosen = value.clone();
        Self::new(Row::Check(
            label.into_live(),
            MenuCheck::Radio,
            Rc::new(move || selection.try_get().is_ok_and(|current| current == chosen)),
            Rc::new(move || selection.set(value.clone())),
        ))
    }

    pub fn submenu<M>(label: impl IntoLive<TextContent, M>, items: Vec<MenuChoice>) -> Self {
        Self::new(Row::Submenu(label.into_live(), items))
    }

    pub fn role(role: MenuRole) -> Self {
        Self::new(Row::Role(role))
    }

    pub fn separator() -> Self {
        Self::new(Row::Separator)
    }

    pub fn label<M>(text: impl IntoLive<TextContent, M>) -> Self {
        Self::new(Row::Label(text.into_live()))
    }

    #[must_use]
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    #[must_use]
    pub fn shortcut(mut self, text: impl Into<String>) -> Self {
        self.shortcut = Some(text.into());
        self
    }

    #[must_use]
    pub fn keyboard_shortcut(mut self, key: char, modifiers: ShortcutModifiers) -> Self {
        self.keys = Some((key, modifiers));
        self
    }

    #[must_use]
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    #[must_use]
    pub fn disabled<M>(mut self, disabled: impl IntoLive<bool, M>) -> Self {
        self.disabled = disabled.into_live();
        self
    }
}

pub(super) fn role_title(role: MenuRole, env: &Env) -> String {
    env.text(role.message(), &[("app", env.app().name())])
}

pub(super) type Actions = Rc<RefCell<Vec<Rc<dyn Fn()>>>>;

pub(super) fn build(
    choices: &[MenuChoice],
    env: &Env,
    actions: &mut Vec<Rc<dyn Fn()>>,
    states: &mut Vec<(CommandId, CommandState)>,
) -> Vec<MenuItem> {
    choices
        .iter()
        .map(|choice| {
            let (label, check, checked, action) = match &choice.row {
                Row::Action(label, action) => (label, MenuCheck::None, false, action),
                Row::Check(label, check, checked, action) => (label, *check, checked(), action),
                Row::Submenu(label, items) => {
                    return MenuItem::submenu(
                        label.get().resolve(env),
                        build(items, env, actions, states),
                    );
                }
                Row::Role(MenuRole::Services) => {
                    return MenuItem::label_row(role_title(MenuRole::Services, env));
                }
                Row::Role(role) => {
                    let (app, role) = (env.app().clone(), *role);
                    actions.push(Rc::new(move || app.perform(role)));
                    return MenuItem::action(
                        role_title(role, env),
                        CommandId(actions.len() as u64),
                    );
                }
                Row::Separator => return MenuItem::Separator,
                Row::Label(label) => return MenuItem::label_row(label.get().resolve(env)),
            };
            actions.push(action.clone());
            let command = CommandId(actions.len() as u64);
            let enabled = !choice.disabled.get();
            if !enabled || checked {
                states.push((command, CommandState { enabled, checked }));
            }
            let mut item = MenuItem::action(label.get().resolve(env), command).with_check(check);
            if let Some(shortcut) = &choice.shortcut {
                item = item.with_shortcut(shortcut.clone());
            }
            if choice.destructive {
                item = item.destructive();
            }
            if let Some(icon) = choice.icon {
                item = item.with_icon(icon);
            }
            item
        })
        .collect()
}

const MENU: Presentation = Presentation {
    kind: ControlKind::Menu,
    variant: Variant(0),
    placement: Placement::Anchored,
    surface: false,
    modal: true,
};

fn name_of(inner: &Inner, node: NodeId) -> String {
    let label = inner
        .nodes
        .get(&node)
        .and_then(|data| data.access.label.clone());
    label
        .or_else(|| {
            inner
                .controls
                .get(node)
                .map(|control| control.semantics().name)
        })
        .unwrap_or_default()
}

fn menu_content(
    name: String,
    items: Rc<dyn Items<MenuChoice>>,
    presented: Binding<bool>,
    keyboard: Rc<Cell<bool>>,
) -> Content {
    Rc::new(move || {
        let actions: Actions = Rc::default();
        let built = actions.clone();
        let (name, items, keyboard) = (name.clone(), items.clone(), keyboard.clone());
        Configured::custom(ControlKind::Menu, move |env| {
            let mut list = Vec::new();
            let mut states = Vec::new();
            let items = build(&items.items(env), env, &mut list, &mut states);
            *built.borrow_mut() = list;
            let mut menu = DropdownMenu::new(items)
                .hosted(name.clone())
                .opened_from_keyboard(keyboard.get());
            for (command, state) in states {
                let _ = menu.set_command(command, state);
            }
            menu
        })
        .on_message(move |message| match message {
            ControlMessage::Command(CommandId(id)) => {
                presented.set(false);
                let index = usize::try_from(*id).unwrap_or(0).wrapping_sub(1);
                let action = actions.borrow().get(index).cloned();
                if let Some(action) = action {
                    action();
                }
            }
            ControlMessage::Dismissed => presented.set(false),
            _ => {}
        })
        .into_any()
    })
}

pub(super) fn dropdown_menu(presented: Binding<bool>, items: impl Items<MenuChoice>) -> Modifier {
    let items: Rc<dyn Items<MenuChoice>> = Rc::new(items);
    Modifier::Present(Rc::new(move |cx: &mut Cx, anchor| {
        let name = name_of(cx.inner, anchor);
        let keyboard: Rc<Cell<bool>> = Rc::default();
        let opened = keyboard.clone();
        cx.react(move |inner| {
            if presented.get() {
                opened.set(inner.tree.input_modality() == InputModality::Keyboard);
            }
        });
        let content = menu_content(name, items.clone(), presented, keyboard);
        mount_presentation(
            cx,
            Anchor::Node(anchor),
            presented,
            (MENU, None),
            (Rc::default(), content),
        );
    }))
}

struct MenuTrigger {
    point: Rc<Cell<Point>>,
    enabled: Rc<Cell<bool>>,
    keyboard: Rc<Cell<bool>>,
}

impl CustomControl for MenuTrigger {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        Measured::new(cx.constraints.min)
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        if !self.enabled.get() {
            return EventReply::Continue;
        }
        match (cx.phase(), event) {
            (
                EventPhase::Capture,
                ControlEvent::Pointer(PointerEvent::Down { position, button }),
            ) => {
                let secondary = *button == PointerButton::Secondary
                    || *button == PointerButton::Primary && cx.modifiers().control;
                if secondary {
                    self.point.set(*position);
                    self.keyboard.set(false);
                    cx.emit(ControlMessage::OpenChanged(true));
                }
                EventReply::Continue
            }
            (EventPhase::Bubble, ControlEvent::Key(KeyEvent::Down { key, .. })) => {
                let shortcut = Shortcut {
                    key: *key,
                    modifiers: cx.modifiers(),
                };
                if !shortcut.opens_context_menu() {
                    return EventReply::Continue;
                }
                let at = cx.focus_bounds().unwrap_or_else(|| cx.bounds());
                self.point.set(at.center());
                self.keyboard.set(true);
                cx.emit(ControlMessage::OpenChanged(true));
                EventReply::Stop
            }
            _ => EventReply::Continue,
        }
    }

    fn paint(&self, _cx: &mut PaintContext<'_>) {}

    fn semantics(&self) -> SemanticNode {
        SemanticNode {
            role: SemanticRole::Group,
            name: String::new(),
            description: String::new(),
            value: None,
            state: SemanticState::default(),
            relations: Vec::new(),
            actions: Vec::new(),
            text: None,
        }
    }

    fn focusable(&self) -> bool {
        false
    }
}

pub(super) fn context_menu(items: impl Items<MenuChoice>) -> Modifier {
    let items: Rc<dyn Items<MenuChoice>> = Rc::new(items);
    let point: Rc<Cell<Point>> = Rc::new(Cell::new(Point::new(0.0, 0.0)));
    let enabled = Rc::new(Cell::new(true));
    let keyboard: Rc<Cell<bool>> = Rc::default();
    let (control_point, control_enabled, control_keyboard) =
        (point.clone(), enabled.clone(), keyboard.clone());
    Modifier::Trigger(Trigger {
        control: Box::new(move |_inner: &mut Inner| {
            Box::new(MenuTrigger {
                point: control_point,
                enabled: control_enabled,
                keyboard: control_keyboard,
            })
        }),
        mount: Box::new(move |cx: &mut Cx, wrapper, view| {
            let open = cx.state(false).binding();
            let disabled = cx.env.disabled.clone();
            let live = enabled.clone();
            cx.bind(disabled, move |_inner, disabled| live.set(!disabled));
            let press = cx.inner.menu_press.clone();
            cx.inner
                .data(wrapper)
                .handlers
                .push(Rc::new(move |message: &ControlMessage| {
                    if *message == ControlMessage::OpenChanged(true) {
                        *press.borrow_mut() = Some(Rc::new(move || open.set(true)));
                    }
                }));
            let (center, shown_by_action) = (point.clone(), keyboard.clone());
            cx.inner.data(view).show_menu = Some(Rc::new(move |inner: &Inner| {
                if !enabled.get() {
                    return;
                }
                if let Some(bounds) = inner.tree.bounds(wrapper) {
                    center.set(bounds.center());
                }
                shown_by_action.set(true);
                open.set(true);
            }));
            let name = name_of(cx.inner, view);
            let content = menu_content(name, items, open, keyboard);
            mount_presentation(
                cx,
                Anchor::Point(point),
                open,
                (MENU, None),
                (Rc::default(), content),
            );
        }),
    })
}
