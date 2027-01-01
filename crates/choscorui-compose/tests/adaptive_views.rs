use choscorui_compose::Runtime;
use choscorui_compose::view::{
    Branch, Button, Cx, Empty, Env, FirstThatFits, Frame, Gradient, Grid, GridItem, HStack, Layout,
    Shape, SizeReader, State, Svg, Text, UnitPoint, VStack, View, ViewExt, ViewHost, ZStack,
};
use choscorui_controls::{EditCommand, EstimatedText, ShortcutModifiers};
use choscorui_core::{
    BackendCapabilities, ChildMeasure, Color, ColorRole, Constraints, CustomLayout, DesignTokens,
    DisplayCommand, LayoutDirection, NodeId, Paint, Point, PointerButton, PointerEvent, Rect,
    SemanticAction, ServiceBackend, ServiceError, Services, Size, StrokeStyle, Support,
    SvgDocument,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const RED: Color = Color::rgba8(200, 0, 0, 255);
const BLUE: Color = Color::rgba8(0, 0, 200, 255);

fn host_with(view: impl View, env: Env) -> ViewHost {
    let mut host = ViewHost::new(
        Size::new(400.0, 300.0),
        DesignTokens::light(),
        env,
        Runtime::new(),
        Rc::new(EstimatedText),
    );
    host.mount(view);
    host.paint();
    host
}

fn host(view: impl View) -> ViewHost {
    host_with(view, Env::default())
}

fn names(host: &mut ViewHost) -> Vec<String> {
    let (entries, _) = host.semantics();
    entries.into_iter().map(|entry| entry.node.name).collect()
}

fn bounds(host: &mut ViewHost, name: &str) -> Rect {
    let node = host.find(name).unwrap_or_else(|| panic!("no {name}"));
    host.tree().bounds(node).unwrap()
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

fn text(name: &str) -> Text {
    Text::new(name.to_owned())
}

#[test]
fn named_actions_reach_assistive_technology_and_run() {
    struct Mail;
    impl View for Mail {
        fn body(&self, cx: &mut Cx) -> impl View {
            let (starred, log) = (cx.state(false), cx.state(String::new()));
            let add = move |word: &str| log.update(|log| log.push_str(word));
            VStack::new((
                Text::new(move || log.get()),
                Button::new("Letter", move || add("open "))
                    .accessibility_action(
                        move || if starred.get() { "Unstar" } else { "Star" }.to_owned(),
                        move || {
                            starred.update(|on| *on = !*on);
                            add("star ");
                        },
                    )
                    .accessibility_action("Archive", move || add("archive ")),
                HStack::new((text("plain"),)).accessibility_action("Copy", move || add("copy ")),
                Button::new("Off", || {})
                    .accessibility_action("Never", move || add("never "))
                    .disabled(true),
            ))
        }
    }
    let mut host = host(Mail);
    let named = |host: &mut ViewHost| -> Vec<(NodeId, Vec<String>)> {
        let entries = host.semantics().0.into_iter();
        entries
            .filter(|entry| !entry.custom_actions.is_empty())
            .map(|entry| (entry.id, entry.custom_actions))
            .collect()
    };
    let found = named(&mut host);
    let names: Vec<_> = found.iter().map(|(_, names)| names.clone()).collect();
    assert_eq!(names, [vec!["Star", "Archive"], vec!["Copy"]]);
    let (letter, plain) = (found[0].0, found[1].0);
    assert!(host.perform(letter, SemanticAction::Custom(1), None));
    assert!(host.perform(letter, SemanticAction::Custom(0), None));
    assert!(host.perform(plain, SemanticAction::Custom(0), None));
    assert!(!host.perform(letter, SemanticAction::Custom(2), None));
    let off = host.find("Off").unwrap();
    assert!(!host.perform(off, SemanticAction::Custom(0), None));
    host.layout();
    assert!(host.find("archive star copy ").is_some());
    assert_eq!(named(&mut host)[0].1, ["Unstar", "Archive"]);
}

#[test]
fn a_view_reads_its_size_and_changes_with_it() {
    let mut host = host(SizeReader::new(|size: State<Size>| {
        Branch::new(
            move || size.get().width < 300.0,
            |narrow| text(if *narrow { "Menu button" } else { "Sidebar" }),
        )
    }));
    assert_eq!(names(&mut host), ["Sidebar"]);
    host.resize(Size::new(200.0, 300.0));
    host.paint();
    assert_eq!(names(&mut host), ["Menu button"]);
}

#[test]
fn on_size_reports_each_new_size_once() {
    let sizes: Rc<RefCell<Vec<f64>>> = Rc::default();
    let seen = sizes.clone();
    struct Page(Rc<Cell<Option<State<f64>>>>, Rc<RefCell<Vec<f64>>>);
    impl View for Page {
        fn body(&self, cx: &mut Cx) -> impl View {
            let width = cx.state(40.0);
            self.0.set(Some(width));
            let seen = self.1.clone();
            text("box")
                .frame(move || Frame::size(width.get(), 20.0))
                .on_size(move |size| seen.borrow_mut().push(size.width))
        }
    }
    let width = Rc::new(Cell::new(None));
    let mut host = host(Page(width.clone(), seen));
    host.paint();
    width.get().unwrap().set(90.0);
    host.flush();
    host.paint();
    host.paint();
    assert_eq!(*sizes.borrow(), [40.0, 90.0]);
}

#[test]
fn the_first_choice_that_fits_is_the_only_one_in_use() {
    let mut host = host(
        FirstThatFits::new((
            HStack::new((
                Button::new("Save this document now".to_owned(), || ()),
                text("as a copy"),
            ))
            .padding(4.0),
            Button::new("Save".to_owned(), || ()),
        ))
        .along(choscorui_core::Axis::Horizontal),
    );
    assert_eq!(names(&mut host), ["Save this document now", "as a copy"]);
    host.resize(Size::new(90.0, 300.0));
    host.paint();
    assert_eq!(host.take_errors(), []);
    assert_eq!(names(&mut host), ["Save"]);
    assert!(host.focus_next(false).is_some());
    let first = host.tree().focus();
    host.focus_next(false);
    assert_eq!(host.tree().focus(), first);
}

#[test]
fn a_custom_layout_places_views() {
    struct Diagonal;

    impl CustomLayout for Diagonal {
        fn layout(
            &self,
            space: Constraints,
            _direction: LayoutDirection,
            children: &mut dyn ChildMeasure,
        ) -> (Size, Vec<Rect>) {
            let mut corner = Point::new(0.0, 0.0);
            let places = (0..children.len())
                .map(|index| {
                    let size = children.measure(index, Constraints::loose(space.max)).size;
                    let place = Rect::new(corner, size);
                    corner = Point::new(place.max_x(), place.max_y());
                    place
                })
                .collect();
            (Size::new(corner.x, corner.y), places)
        }
    }

    let square = |name: &str| text(name).frame(Frame::size(30.0, 20.0));
    let mut host = host(Layout::new(Diagonal, (square("a"), square("b"))));
    let (a, b) = (bounds(&mut host, "a"), bounds(&mut host, "b"));
    assert!(b.min_x() >= a.max_x() && b.min_y() >= a.max_y());
}

#[test]
fn grid_cells_span_columns_and_rows_and_the_rest_flow_around_them() {
    let cell = |name: &str| text(name).frame(Frame::size(40.0, 20.0));
    let mut host = host(
        Grid::new(
            vec![GridItem::Fixed(40.0); 3],
            (
                cell("tall").grid_span(1, 2),
                cell("wide").grid_span(2, 1),
                cell("c"),
                cell("d"),
                cell("e"),
            ),
        )
        .spacing(0.0),
    );
    let mut at = |name: &str| {
        let bounds = bounds(&mut host, name);
        let origin = bounds.center();
        (origin.x, origin.y)
    };
    let (tall, wide) = (at("tall"), at("wide"));
    let (c, d, e) = (at("c"), at("d"), at("e"));
    assert!(wide.1 == tall.1 && wide.1 < c.1, "{tall:?} {wide:?} {c:?}");
    assert_eq!((c.1, c.0 - tall.0), (d.1, 40.0));
    assert_eq!(d.0 - c.0, 40.0);
    assert_eq!(e.0, tall.0);
    assert!(e.1 > d.1);
}

#[test]
fn a_higher_order_paints_and_takes_clicks_first() {
    let pressed: Rc<RefCell<Vec<&str>>> = Rc::default();
    let button = |name: &'static str| {
        let pressed = pressed.clone();
        Button::new(name.to_owned(), move || pressed.borrow_mut().push(name))
            .frame(Frame::size(120.0, 40.0))
    };
    let mut host = host(ZStack::new((
        button("front").z_index(1),
        button("back"),
        text("glass")
            .frame(Frame::size(120.0, 40.0))
            .z_index(2)
            .allows_hit_testing(false),
    )));
    let painted: Vec<String> = host
        .paint()
        .commands()
        .iter()
        .filter_map(|command| match command {
            DisplayCommand::DrawText { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(painted, ["back", "front", "glass"]);
    click(&mut host, Point::new(200.0, 150.0));
    assert_eq!(*pressed.borrow(), ["front"]);
}

#[test]
fn shapes_gradients_and_vector_images_draw_in_their_bounds() {
    let svg = SvgDocument::parse(
        "<svg viewBox='0 0 10 10'><path d='M0 0h10v10z' fill='currentColor'/></svg>",
    )
    .unwrap();
    let mut host = host(VStack::new((
        Shape::circle()
            .fill(RED)
            .stroke(BLUE, StrokeStyle::new(2.0))
            .frame(Frame::size(60.0, 40.0)),
        text("card")
            .frame(Frame::size(100.0, 50.0))
            .background_gradient(Gradient::linear(
                UnitPoint::TOP,
                UnitPoint::BOTTOM,
                [RED, BLUE],
            )),
        Svg::new(svg, "Logo".to_owned()).tint(ColorRole::Primary),
        text("clipped")
            .frame(Frame::size(30.0, 30.0))
            .clip_to(Shape::ellipse()),
    )));
    let list = host.paint();
    assert!(list.is_balanced());
    let paths: Vec<(Rect, &Paint)> = list
        .commands()
        .iter()
        .filter_map(|command| match command {
            DisplayCommand::FillPath { path, paint, .. } => Some((path.bounds(), paint)),
            _ => None,
        })
        .collect();
    let circle = paths.iter().find(|(_, paint)| **paint == RED.into());
    assert_eq!(circle.unwrap().0.size, Size::new(40.0, 40.0));
    let gradient = paths.iter().find_map(|(area, paint)| match paint {
        Paint::LinearGradient { start, end, stops } => Some((area, start, end, stops)),
        _ => None,
    });
    let (area, start, end, stops) = gradient.unwrap();
    assert_eq!((start.y, end.y), (area.min_y(), area.max_y()));
    assert_eq!([stops[0].color, stops[1].color], [RED, BLUE]);
    assert!(
        list.commands()
            .iter()
            .any(|command| matches!(command, DisplayCommand::PushClipPath(_)))
    );
    assert!(names(&mut host).contains(&"Logo".to_owned()));
}

#[test]
fn appearing_and_disappearing_run_once_each() {
    let log: Rc<RefCell<Vec<&str>>> = Rc::default();
    let open = Rc::new(Cell::new(None));
    struct Page(
        Rc<Cell<Option<State<bool>>>>,
        Rc<RefCell<Vec<&'static str>>>,
    );
    impl View for Page {
        fn body(&self, cx: &mut Cx) -> impl View {
            let open = cx.state(true);
            self.0.set(Some(open));
            let log = self.1.clone();
            Branch::new(
                move || open.get(),
                move |open| {
                    let (shown, gone) = (log.clone(), log.clone());
                    if *open {
                        text("panel")
                            .on_appear(move || shown.borrow_mut().push("appear"))
                            .on_disappear(move || gone.borrow_mut().push("disappear"))
                            .into_any()
                    } else {
                        Empty.into_any()
                    }
                },
            )
        }
    }
    let mut host = host(Page(open.clone(), log.clone()));
    assert_eq!(*log.borrow(), ["appear"]);
    open.get().unwrap().set(false);
    host.flush();
    assert_eq!(*log.borrow(), ["appear", "disappear"]);
}

#[derive(Default)]
struct Board(RefCell<String>);

impl ServiceBackend for Board {
    fn capabilities(&self) -> BackendCapabilities {
        let mut capabilities = BackendCapabilities::none("board");
        capabilities.clipboard = Support::Supported;
        capabilities
    }

    fn clipboard_text(&self) -> Result<Option<String>, ServiceError> {
        Ok(Some(self.0.borrow().clone()))
    }

    fn set_clipboard_text(&self, text: &str) -> Result<(), ServiceError> {
        text.clone_into(&mut self.0.borrow_mut());
        Ok(())
    }
}

#[test]
fn a_focused_view_answers_the_edit_commands() {
    let board = Rc::new(Board::default());
    let pasted: Rc<RefCell<Vec<String>>> = Rc::default();
    let mut env = Env::default();
    env.set_services(Services::new(board.clone()));
    let taken = pasted.clone();
    let mut host = host_with(
        HStack::new((Button::new("Row".to_owned(), || ()),))
            .on_copy(|| Some("row 7".to_owned()))
            .on_cut(|| None)
            .on_paste(move |text| taken.borrow_mut().push(text)),
        env,
    );
    assert!(!host.edit(EditCommand::Copy));
    host.focus_next(false);
    assert!(host.edit(EditCommand::Copy));
    assert_eq!(*board.0.borrow(), "row 7");
    assert!(!host.edit(EditCommand::Cut));
    assert!(host.edit(EditCommand::Paste));
    assert_eq!(*pasted.borrow(), ["row 7"]);
}

#[test]
fn a_combined_group_reads_as_one_element() {
    let mut host = host(HStack::new((text("Battery"), text("80 percent"))).accessibility_combine());
    assert_eq!(names(&mut host), ["Battery, 80 percent"]);
}

#[test]
fn a_hidden_view_keeps_its_place() {
    let mut shown = host(HStack::new((
        text("first").frame(Frame::size(50.0, 20.0)),
        text("second"),
    )));
    let mut hidden = host(HStack::new((
        text("first").frame(Frame::size(50.0, 20.0)).hidden(true),
        text("second"),
    )));
    hidden.resize(Size::new(401.0, 300.0));
    hidden.resize(Size::new(400.0, 300.0));
    hidden.paint();
    assert_eq!(bounds(&mut hidden, "second"), bounds(&mut shown, "second"));
    assert!(hidden.find("first").is_none());
}
