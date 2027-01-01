use choscorui_compose::Runtime;
use choscorui_compose::view::{
    Cx, Env, FindBar, Frame, Markdown, ScrollView, Text, TextFind, VStack, View, ViewExt, ViewHost,
};
use choscorui_controls::{EditCommand, EstimatedText, ShortcutModifiers};
use choscorui_core::{
    BackendCapabilities, DesignTokens, DisplayCommand, Key, KeyEvent, Point, PointerButton,
    PointerEvent, Rect, SemanticAction, SemanticRole, ServiceBackend, ServiceError, Services, Size,
    Support,
};
use std::cell::RefCell;
use std::rc::Rc;

fn host(view: impl View) -> ViewHost {
    host_with(Env::default(), view)
}

fn host_with(env: Env, view: impl View) -> ViewHost {
    let mut host = ViewHost::new(
        Size::new(400.0, 200.0),
        DesignTokens::light(),
        env,
        Runtime::new(),
        Rc::new(EstimatedText),
    );
    host.mount(view);
    host.layout();
    assert_eq!(host.take_errors(), Vec::new());
    host
}

fn drawn(host: &mut ViewHost) -> Vec<(String, f64, f64)> {
    host.paint()
        .commands()
        .iter()
        .filter_map(|command| match command {
            DisplayCommand::DrawText { text, baseline, .. } => {
                Some((text.trim_end().to_string(), baseline.x, baseline.y))
            }
            _ => None,
        })
        .collect()
}

fn click(host: &mut ViewHost, position: Point) {
    let button = PointerButton::Primary;
    for event in [
        PointerEvent::Down { position, button },
        PointerEvent::Up { position, button },
    ] {
        host.pointer(event, ShortcutModifiers::default());
    }
}

fn key(host: &mut ViewHost, key: Key, modifiers: ShortcutModifiers) {
    host.key(KeyEvent::Down { key, repeat: false }, modifiers);
    host.layout();
}

const COMMAND: ShortcutModifiers = ShortcutModifiers {
    command: true,
    control: false,
    option: false,
    shift: false,
};

#[test]
fn markdown_wraps_places_list_marks_and_opens_links() {
    let opened: Rc<RefCell<Vec<String>>> = Rc::default();
    let log = opened.clone();
    let source = "# Title\n\nSome **bold** text with a [site](https://a.b) link that goes on and on past the edge of the view.\n\n- one\n  - two";
    let mut host = host(
        Markdown::new(source.to_owned()).on_link(move |url| log.borrow_mut().push(url.to_owned())),
    );
    let texts = drawn(&mut host);
    let at = |name: &str| {
        let found = texts.iter().find(|(text, ..)| text == name);
        found
            .unwrap_or_else(|| panic!("{name} in {texts:?}"))
            .clone()
    };
    assert!(at("one").1 > at("•").1);
    assert!(at("two").1 > at("one").1);
    assert!(at("bold").2 > at("Title").2);
    let (entries, _) = host.semantics();
    let text = entries
        .iter()
        .find(|entry| entry.node.role == SemanticRole::StaticText)
        .unwrap();
    assert!(text.bounds.size.width <= 400.0);

    let id = text.id;
    let link = entries
        .iter()
        .find(|entry| entry.node.role == SemanticRole::Link)
        .unwrap();
    assert_eq!(link.node.name, "site");
    assert!(host.perform_part(id, link.part.unwrap(), SemanticAction::Activate));
    assert_eq!(*opened.borrow(), ["https://a.b"]);
    host.focus(Some(id));
    key(&mut host, Key::ArrowDown, ShortcutModifiers::default());
    key(&mut host, Key::Enter, ShortcutModifiers::default());
    assert_eq!(opened.borrow().len(), 2);
}

#[derive(Default)]
struct Board(RefCell<String>);

impl ServiceBackend for Board {
    fn capabilities(&self) -> BackendCapabilities {
        let mut capabilities = BackendCapabilities::none("board");
        capabilities.clipboard = Support::Supported;
        capabilities
    }

    fn set_clipboard_text(&self, text: &str) -> Result<(), ServiceError> {
        text.clone_into(&mut self.0.borrow_mut());
        Ok(())
    }
}

#[test]
fn selected_markdown_copies_across_blocks() {
    let board = Rc::new(Board::default());
    let mut env = Env::default();
    env.set_services(Services::new(board.clone()));
    let mut host = host_with(
        env,
        Markdown::new("First *one*\n\nSecond".to_owned()).text_selection(true),
    );
    let _ = host.paint();
    let (entries, _) = host.semantics();
    let text = entries
        .iter()
        .find(|entry| entry.node.name.starts_with("First"));
    click(&mut host, text.unwrap().bounds.center());
    host.edit(EditCommand::SelectAll);
    host.edit(EditCommand::Copy);
    assert_eq!(*board.0.borrow(), "First one\nSecond");
}

struct Page;

thread_local! {
    static FIND: RefCell<Option<TextFind>> = const { RefCell::new(None) };
}

impl View for Page {
    fn body(&self, cx: &mut Cx) -> impl View {
        let find = cx.text_find();
        FIND.set(Some(find.clone()));
        VStack::new((
            FindBar::new(&find),
            ScrollView::new(
                VStack::new((
                    Text::new("Alpha beta"),
                    Text::new("gap").frame(Frame::size(50.0, 400.0)),
                    Markdown::new("An **alp**ha and ALPHA".to_owned()),
                ))
                .spacing(0.0),
            ),
        ))
        .find_scope(&find)
    }
}

fn marks(host: &mut ViewHost) -> Vec<(Rect, u8)> {
    let color = host.tokens(host.tree().root());
    let yellow = color.color(choscorui_core::ColorRole::Chart4);
    host.paint()
        .commands()
        .iter()
        .filter_map(|command| match command {
            DisplayCommand::FillRect { rect, color }
                if (color.red, color.green, color.blue)
                    == (yellow.red, yellow.green, yellow.blue) =>
            {
                Some((*rect, color.alpha))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn find_marks_all_texts_and_steps_through_them_in_order() {
    let mut host = host(Page);
    let find = FIND.take().unwrap();
    assert!(marks(&mut host).is_empty());
    key(&mut host, Key::Character('f'), COMMAND);
    assert!(find.is_open());
    host.text("alpha");
    host.layout();
    assert_eq!((find.total(), find.current()), (3, Some(0)));
    assert!(host.find("1 of 3").is_some());
    let before = marks(&mut host);
    assert_eq!(before.len(), 1);
    key(&mut host, Key::Character('g'), COMMAND);
    host.flush();
    host.layout();
    assert_eq!(find.current(), Some(1));
    let (active, _) = marks(&mut host)
        .into_iter()
        .max_by_key(|(_, a)| *a)
        .unwrap();
    assert!(
        active.max_y() <= 200.0 && active.min_y() >= 0.0,
        "{active:?}"
    );
    find.next();
    find.next();
    host.flush();
    assert_eq!(find.current(), Some(0));
    find.previous();
    host.flush();
    assert_eq!(find.current(), Some(2));
    key(&mut host, Key::Escape, ShortcutModifiers::default());
    assert!(!find.is_open() && marks(&mut host).is_empty());
}

#[test]
fn text_looks_limit_lines_and_draw_strikes() {
    let words = "one two three four five six seven eight nine ten eleven twelve thirteen";
    let mut host = host(VStack::new((
        Text::new(format!("{words} {words}")).line_limit(2),
        Text::new("a\nb\nc").line_limit(2),
        Text::new("gone").strikethrough(true).italic(true),
        Text::new("loose\nlines").line_spacing(10.0),
    )));
    let texts = drawn(&mut host);
    let ends: Vec<&str> = texts
        .iter()
        .map(|(text, ..)| text.as_str())
        .filter(|text| text.ends_with('\u{2026}'))
        .collect();
    assert_eq!(ends.len(), 2, "{texts:?}");
    assert_eq!(ends[1], "b\u{2026}");
    let y = |name: &str| texts.iter().find(|(text, ..)| text == name).unwrap().2;
    assert!(y("lines") - y("loose") >= 30.0 - 0.01);
    let strikes = host
        .paint()
        .commands()
        .iter()
        .filter(|command| matches!(command, DisplayCommand::FillRect { .. }))
        .count();
    assert_eq!(strikes, 1);
}
