#[path = "controls_smoke/pages.rs"]
mod pages;

use choscorui::compose::view::*;
use choscorui::controls::{
    CommandId, EstimatedText, ListEntry, MenuItem, NavigationLink, SheetSide, ShortcutModifiers,
    ToggleItem,
};
use choscorui::core::{
    Catalog, CivilDate, DesignTokens, Key, KeyEvent, LayoutDirection, Locale, NodeId,
    SemanticAction, SemanticRole, Size,
};
use choscorui::{Property, Runtime};
use pages::{ENABLED, PAGES, Probe, Showcase};
use std::fmt::Debug;
use std::rc::Rc;

struct Screen(ViewHost);

impl Screen {
    fn open(runtime: &Runtime, tokens: DesignTokens, language: &str, view: impl View) -> Self {
        let locale = Locale::parse(language).expect("a valid language tag");
        let mut host = ViewHost::new(
            Size::new(1_000.0, 800.0),
            tokens,
            Env::new(Rc::new(Catalog::new()), locale),
            runtime.clone(),
            Rc::new(EstimatedText),
        );
        host.mount(view);
        host.layout();
        Self(host)
    }

    fn light(runtime: &Runtime, view: impl View) -> Self {
        Self::open(runtime, DesignTokens::light(), "en", view)
    }

    fn node(&mut self, name: &str) -> NodeId {
        self.0
            .find(name)
            .unwrap_or_else(|| panic!("{name:?} shows"))
    }

    fn act(&mut self, name: &str, action: SemanticAction) {
        let node = self.node(name);
        assert!(self.0.perform(node, action, None), "{name}: {action:?}");
        self.0.layout();
    }

    fn press(&mut self, key: Key) {
        let event = KeyEvent::Down { key, repeat: false };
        self.0.key(event, ShortcutModifiers::default());
        self.0.layout();
    }

    fn is_open(&mut self, node: NodeId) -> bool {
        let trigger = self.0.semantic(node).expect("the trigger stays");
        trigger.state.expanded == Some(true) || trigger.role == SemanticRole::Dialog
    }
}

fn names<const N: usize>(values: [&'static str; N]) -> impl Fn(&Env) -> Vec<String> + 'static {
    move |_| values.map(str::to_owned).to_vec()
}

#[test]
fn every_page_shows_its_controls_in_each_theme_direction_and_state() {
    for (index, page) in PAGES.iter().enumerate() {
        for dark in [false, true] {
            for (language, direction) in
                [("en", LayoutDirection::Ltr), ("ar", LayoutDirection::Rtl)]
            {
                for enabled in [true, false] {
                    let what = format!("{} dark={dark} {language} enabled={enabled}", page.title);
                    let runtime = Runtime::new();
                    let tokens = if dark {
                        DesignTokens::dark()
                    } else {
                        DesignTokens::light()
                    };
                    let view = Showcase {
                        page: runtime.property(index),
                        enabled: runtime.property(enabled),
                    };
                    let mut screen = Screen::open(&runtime, tokens, language, view);
                    assert_eq!(screen.0.env().direction(), direction);
                    match page.probe {
                        Probe::Activate(name) if enabled => {
                            screen.act(name, SemanticAction::Activate);
                        }
                        Probe::Focus(name) if enabled => {
                            screen.act(name, SemanticAction::Focus);
                            screen.0.advance(0.0);
                            screen.0.advance(10.0);
                            screen.0.layout();
                        }
                        _ => {}
                    }
                    assert!(!screen.0.paint().commands().is_empty(), "{what}");
                    let (entries, _) = screen.0.semantics();
                    if enabled || matches!(page.probe, Probe::Look) {
                        for (role, name) in page.shows {
                            let found = entries
                                .iter()
                                .any(|entry| entry.node.role == *role && entry.node.name == *name);
                            assert!(found, "{what}: {role:?} {name:?}");
                        }
                    }
                    let page_is_disabled = entries
                        .iter()
                        .any(|entry| entry.node.state.disabled && entry.node.name != ENABLED);
                    assert!(
                        enabled || page_is_disabled,
                        "{what}: no control is disabled"
                    );
                    let errors = screen.0.take_errors();
                    assert!(errors.is_empty(), "{what}: {errors:?}");
                }
            }
        }
    }
}

#[test]
fn every_control_gives_its_name_to_assistive_technology() {
    let names: [(&str, &[&str]); 6] = [
        ("Text", &["Name", "Password", "Note", "Document", "Code"]),
        (
            "Choices",
            &[
                "Italic",
                "Alignment",
                "Styles",
                "Fruit",
                "Status",
                "City",
                "Settings",
            ],
        ),
        (
            "Ranges",
            &["Volume", "Price", "Copies", "Download", "Angle", "Loading"],
        ),
        ("Tables", &["Payments", "Start"]),
        (
            "Pictures",
            &[
                "Ana Lee",
                "Visitors",
                "Loading picture",
                "Album",
                "Slides",
                "No albums",
                "Cover",
                "Today",
                "photo.png",
            ],
        ),
        (
            "Shell",
            &[
                "Editor",
                "Path",
                "Archive",
                "Site",
                "Commands",
                "Navigation",
                "Palette",
            ],
        ),
    ];
    for (title, names) in names {
        let index = PAGES.iter().position(|page| page.title == title);
        let runtime = Runtime::new();
        let view = Showcase {
            page: runtime.property(index.expect("the page exists")),
            enabled: runtime.property(true),
        };
        let mut screen = Screen::light(&runtime, view);
        let (entries, _) = screen.0.semantics();
        let missing: Vec<&&str> = names
            .iter()
            .filter(|name| !entries.iter().any(|entry| entry.node.name == **name))
            .collect();
        assert!(missing.is_empty(), "{title}: {missing:?}");
    }
}

fn bound<T: Clone + PartialEq + 'static>(value: &Property<T>) -> Binding<T> {
    let (source, target) = (value.clone(), value.clone());
    Binding::new(move || source.get(), move |next| target.set(next))
}

fn changes<T: Clone + PartialEq + Debug + 'static, V: View>(
    name: &str,
    before: T,
    after: T,
    build: impl FnOnce(Binding<T>) -> V,
    input: impl FnOnce(&mut Screen),
) {
    let runtime = Runtime::new();
    let value = runtime.property(before);
    let mut screen = Screen::light(&runtime, build(bound(&value)));
    screen.act(name, SemanticAction::Focus);
    input(&mut screen);
    assert_eq!(value.get(), after, "{name}");
    let errors = screen.0.take_errors();
    assert!(errors.is_empty(), "{name}: {errors:?}");
}

fn keys(keys: &'static [Key]) -> impl FnOnce(&mut Screen) {
    move |screen| {
        for key in keys {
            screen.press(*key);
        }
    }
}

type BuildInput = fn(Binding<String>) -> Input;

fn typed(text: &'static str) -> impl FnOnce(&mut Screen) {
    move |screen| {
        assert!(screen.0.text(text), "{text:?} is accepted");
        screen.0.layout();
    }
}

#[test]
fn group_choices_reach_their_bindings() {
    let styles = |_: &Env| ["Left", "Right"].map(ToggleItem::new).to_vec();
    changes(
        "Alignment",
        Some(0),
        Some(1),
        |value| ToggleGroup::single("Alignment", styles, value),
        keys(&[Key::ArrowRight, Key::Space]),
    );
    changes(
        "Styles",
        vec![0],
        vec![0, 1],
        |value| ToggleGroup::multiple("Styles", styles, value),
        keys(&[Key::ArrowRight, Key::Space]),
    );
    changes(
        "Questions",
        vec![],
        vec![0],
        |value| {
            let items = |_: &Env| vec![("Returns".to_owned(), "Within 30 days".to_owned())];
            Accordion::new("Questions", items, value)
        },
        keys(&[Key::Enter]),
    );
    changes(
        "Three repositories",
        false,
        true,
        |value| {
            Collapsible::new(
                "Three repositories",
                "Toggle",
                "core",
                names(["compose"]),
                value,
            )
        },
        keys(&[Key::Enter]),
    );
}

#[test]
fn typed_text_reaches_its_binding() {
    let fields: [(&str, BuildInput, &'static str); 6] = [
        (
            "Password",
            |value| Input::password("Password", value),
            "s3cret",
        ),
        ("Email", |value| Input::email("Email", value), "a@b.vn"),
        ("Site", |value| Input::url("Site", value), "https://b.vn"),
        ("Phone", |value| Input::tel("Phone", value), "0123"),
        ("Find", |value| Input::search("Find", value), "Huế"),
        ("Age", |value| Input::number("Age", value), "42"),
    ];
    for (name, build, text) in fields {
        changes(name, String::new(), text.to_owned(), build, typed(text));
    }
    changes(
        "Code",
        String::new(),
        "1234".to_owned(),
        |value| InputOtp::new("Code", 4, value),
        typed("1234"),
    );
}

#[test]
fn page_moves_reach_their_bindings() {
    changes(
        "Archive",
        0,
        1,
        |value| Pagination::new("Archive", "Previous", "Next", 5_usize, value),
        |screen| screen.act("Archive", SemanticAction::Increment),
    );
    changes(
        "Slides",
        0,
        1,
        |value| Carousel::new("Slides", "Previous", "Next", names(["One", "Two"]), value),
        |screen| screen.act("Slides", SemanticAction::Increment),
    );
}

fn opens(name: &str, key: Key, build: impl FnOnce(&Runtime) -> AnyView) {
    let runtime = Runtime::new();
    let view = build(&runtime);
    let mut screen = Screen::light(&runtime, view);
    screen.act(name, SemanticAction::Focus);
    let node = screen.node(name);
    assert!(!screen.is_open(node), "{name} starts closed");
    screen.press(key);
    assert!(screen.is_open(node), "{name} opens");
    assert!(!screen.0.paint().commands().is_empty());
    screen.press(Key::Escape);
    assert!(!screen.is_open(node), "{name} closes");
    let errors = screen.0.take_errors();
    assert!(errors.is_empty(), "{name}: {errors:?}");
}

#[test]
fn every_list_opens_from_the_keyboard_and_escape_closes_it() {
    let fruits = |_: &Env| ["Apple", "Banana"].map(ListEntry::option).to_vec();
    opens("Fruit", Key::Enter, |runtime| {
        Select::new("Fruit", fruits, bound(&runtime.property(None))).into_any()
    });
    opens("Status", Key::Enter, |runtime| {
        Select::native("Status", fruits, bound(&runtime.property(None))).into_any()
    });
    opens("City", Key::Space, |runtime| {
        Combobox::new("City", names(["Huế"]), bound(&runtime.property(None))).into_any()
    });
    opens("Town", Key::ArrowDown, |runtime| {
        let text = bound(&runtime.property(String::new()));
        Combobox::editable("Town", names(["Huế"]), text).into_any()
    });
    opens("Start", Key::Enter, |runtime| {
        let month = CivilDate::clamped(2026, 10, 12);
        DatePicker::new("Start", month, bound(&runtime.property(None))).into_any()
    });
    opens("Site", Key::Enter, |_| {
        let links = |_: &Env| {
            let guide = NavigationLink::new("Guide", "Start here");
            vec![("Learn".to_owned(), vec![guide])]
        };
        NavigationMenu::new("Site", links).into_any()
    });
}

#[test]
fn every_overlay_opens_from_the_keyboard_and_escape_closes_it() {
    opens("Share", Key::Enter, |runtime| {
        Popover::new(
            "Share",
            "Share",
            "Send a link",
            bound(&runtime.property(false)),
        )
        .into_any()
    });
    opens("Edit profile", Key::Enter, |runtime| {
        let open = bound(&runtime.property(false));
        Dialog::new("Edit profile", "Profile", "Change your name", open).into_any()
    });
    for side in [
        SheetSide::Top,
        SheetSide::Right,
        SheetSide::Bottom,
        SheetSide::Left,
    ] {
        opens("Filters", Key::Enter, |runtime| {
            let open = bound(&runtime.property(false));
            Dialog::sheet(side, "Filters", "All filters", "Choose", open).into_any()
        });
        opens("Goal", Key::Enter, |runtime| {
            let open = bound(&runtime.property(false));
            Dialog::drawer(side, "Goal", "Daily goal", "Choose", open).into_any()
        });
    }
}

#[test]
fn a_context_menu_shows_its_items() {
    let runtime = Runtime::new();
    let items = |_: &Env| vec![MenuItem::action("Reload", CommandId(1))];
    let mut screen = Screen::light(&runtime, ContextMenu::new("Page", "Right click", items));
    screen.act("Page", SemanticAction::Focus);
    screen.press(Key::Enter);
    let (entries, _) = screen.0.semantics();
    assert!(entries.iter().any(|entry| entry.node.name == "Reload"));
}
