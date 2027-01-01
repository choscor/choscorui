use choscorui_compose::Runtime;
use choscorui_compose::view::{Button, Env, Frame, Text, VStack, View, ViewExt, ViewHost};
use choscorui_controls::{EditCommand, EstimatedText, ShortcutModifiers};
use choscorui_core::{
    BackendCapabilities, BaseColor, ColorScheme, DesignTokens, DisplayCommand, Key, KeyEvent,
    Locale, Point, PointerButton, PointerDetails, PointerEvent, Rect, ServiceBackend, ServiceError,
    Services, Size, Support,
};
use std::cell::RefCell;
use std::rc::Rc;

const GLYPH: f64 = 7.7;
const LINE: f64 = 20.0;
const STORY: &str = "The quick brown fox\njumps over";

#[derive(Default)]
struct Board(RefCell<String>);

impl ServiceBackend for Board {
    fn capabilities(&self) -> BackendCapabilities {
        let mut capabilities = BackendCapabilities::none("test");
        capabilities.clipboard = Support::Supported;
        capabilities
    }

    fn set_clipboard_text(&self, text: &str) -> Result<(), ServiceError> {
        *self.0.borrow_mut() = text.to_owned();
        Ok(())
    }
}

struct Stage {
    host: ViewHost,
    board: Rc<Board>,
    bounds: Rect,
    modifiers: ShortcutModifiers,
}

impl Stage {
    fn new(view: impl View, name: &str) -> Self {
        Self::with(Env::default(), view, name)
    }

    fn with(mut env: Env, view: impl View, name: &str) -> Self {
        let board = Rc::new(Board::default());
        env.set_services(Services::new(board.clone()));
        let mut host = ViewHost::new(
            Size::new(400.0, 400.0),
            DesignTokens::new(BaseColor::default(), ColorScheme::Light),
            env,
            Runtime::new(),
            Rc::new(EstimatedText),
        );
        host.mount(view);
        host.layout();
        host.paint();
        let node = host.find(name).unwrap();
        let bounds = host.tree().bounds(node).unwrap();
        Self {
            host,
            board,
            bounds,
            modifiers: ShortcutModifiers::default(),
        }
    }

    fn at(&self, column: f64, line: f64) -> Point {
        Point::new(
            self.bounds.origin.x + column * GLYPH,
            self.bounds.origin.y + (line + 0.5) * LINE,
        )
    }

    fn drag(&mut self, clicks: u32, from: (f64, f64), to: (f64, f64)) {
        let details = PointerDetails {
            click_count: clicks,
            ..PointerDetails::default()
        };
        let button = PointerButton::Primary;
        let (position, end) = (self.at(from.0, from.1), self.at(to.0, to.1));
        for event in [
            PointerEvent::Move { position },
            PointerEvent::Down { position, button },
            PointerEvent::Move { position: end },
            PointerEvent::Up {
                position: end,
                button,
            },
        ] {
            self.host.pointer_with(event, self.modifiers, details);
        }
    }

    fn extend(&mut self, key: Key) -> String {
        let modifiers = ShortcutModifiers {
            shift: true,
            ..self.modifiers
        };
        self.host
            .key(KeyEvent::Down { key, repeat: false }, modifiers);
        self.copy()
    }

    fn copy(&mut self) -> String {
        self.board.0.borrow_mut().clear();
        self.host.edit(EditCommand::Copy);
        self.board.0.borrow().clone()
    }

    fn highlights(&mut self) -> Vec<Rect> {
        self.host.layout();
        let list = self.host.paint();
        list.commands()
            .iter()
            .filter_map(|command| match command {
                DisplayCommand::FillRect { rect, .. } => Some(*rect),
                _ => None,
            })
            .collect()
    }
}

fn story() -> Stage {
    Stage::new(Text::new(STORY).text_selection(true), STORY)
}

#[test]
fn a_drag_selects_characters_across_lines() {
    let mut stage = story();
    assert_eq!(stage.copy(), "");
    stage.drag(1, (4.0, 0.0), (5.0, 1.0));
    assert_eq!(stage.copy(), "quick brown fox\njumps");
    let rects = stage.highlights();
    assert_eq!(rects.len(), 2);
    assert_eq!(rects[0].origin.x, stage.at(4.0, 0.0).x);
    assert!((rects[1].size.width - 5.0 * GLYPH).abs() < 0.01);

    stage.drag(1, (9.0, 0.0), (4.0, 0.0));
    assert_eq!(stage.copy(), "quick");
    stage.modifiers.shift = true;
    stage.drag(1, (15.0, 0.0), (15.0, 0.0));
    assert_eq!(stage.copy(), " brown");
}

#[test]
fn two_clicks_select_words_and_three_select_a_paragraph() {
    let mut stage = story();
    stage.drag(2, (5.0, 0.0), (5.0, 0.0));
    assert_eq!(stage.copy(), "quick");
    stage.drag(2, (11.0, 0.0), (5.0, 0.0));
    assert_eq!(stage.copy(), "quick brown");
    stage.drag(3, (2.0, 1.0), (2.0, 1.0));
    assert_eq!(stage.copy(), "jumps over");
}

#[test]
fn shift_and_the_arrow_keys_extend_the_selection() {
    let mut stage = story();
    stage.drag(1, (4.0, 0.0), (4.0, 0.0));
    assert_eq!(stage.extend(Key::ArrowRight), "q");
    assert_eq!(stage.extend(Key::End), "quick brown fox");
    assert_eq!(stage.extend(Key::Home), "The ");
    stage.drag(1, (4.0, 0.0), (4.0, 0.0));
    assert_eq!(stage.extend(Key::ArrowDown), "quick brown fox\njump");
    stage.modifiers.option = true;
    stage.drag(1, (4.0, 0.0), (4.0, 0.0));
    assert_eq!(stage.extend(Key::ArrowRight), "quick");
    assert!(stage.host.edit(EditCommand::SelectAll));
    assert_eq!(stage.copy(), STORY);
}

#[test]
fn wrapped_text_copies_the_original_spaces() {
    let text = "alpha beta  gamma";
    let view = Text::new(text)
        .text_selection(true)
        .frame(Frame::default().width(11.0 * GLYPH));
    let mut stage = Stage::new(view, text);
    stage.drag(1, (6.0, 0.0), (3.0, 1.0));
    assert_eq!(stage.copy(), "beta  gam");
}

#[test]
fn right_to_left_text_measures_from_the_right_edge() {
    let text = "שלום עולם";
    let hebrew = Env::new(Rc::default(), Locale::parse("he").unwrap());
    let mut stage = Stage::with(hebrew, Text::new(text).text_selection(true), text);
    let count = stage.bounds.size.width / GLYPH;
    stage.drag(1, (count - 0.1, 0.0), (count - 4.0, 0.0));
    assert_eq!(stage.copy(), "שלום");
    assert_eq!(stage.extend(Key::ArrowLeft), "שלום ");
}

#[test]
fn selectable_text_takes_focus_from_a_click_but_not_from_the_tab_key() {
    let view = VStack::new((
        Button::new("First", || {}),
        Text::new(STORY),
        Button::new("Second", || {}),
    ))
    .text_selection(true);
    let mut stage = Stage::new(view, STORY);
    let (first, second) = (
        stage.host.find("First").unwrap(),
        stage.host.find("Second").unwrap(),
    );
    let tab = |stage: &mut Stage| {
        let key = Key::Tab;
        let none = ShortcutModifiers::default();
        stage.host.key(KeyEvent::Down { key, repeat: false }, none);
        stage.host.tree().focus()
    };
    assert_eq!(tab(&mut stage), Some(first));
    assert_eq!(tab(&mut stage), Some(second));
    stage.drag(1, (0.0, 0.0), (3.0, 0.0));
    assert_eq!(stage.copy(), "The");
    assert_eq!(tab(&mut stage), Some(second));
    assert!(stage.highlights().len() <= 1);
}

#[test]
fn plain_text_stays_unselectable() {
    let mut stage = Stage::new(Text::new(STORY), STORY);
    stage.drag(1, (0.0, 0.0), (3.0, 0.0));
    assert_eq!(stage.copy(), "");
    assert!(!stage.host.edit(EditCommand::SelectAll));
}
