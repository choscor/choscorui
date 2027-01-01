use choscorui_compose::Runtime;
use choscorui_compose::view::{
    Env, Frame, HStack, ShareButton, Text, VStack, View, ViewExt, ViewHost,
};
use choscorui_controls::{EstimatedText, ShortcutModifiers};
use choscorui_core::{
    AlertRequest, Awake, BackendCapabilities, DesignTokens, DesktopEvent, DragFormat, DragItem,
    KeepAwake, Point, PointerButton, PointerEvent, Rect, Service, ServiceBackend, ServiceError,
    Services, Size, Support,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

#[derive(Default)]
struct Desk {
    clipboard: RefCell<Vec<DragItem>>,
    shared: RefCell<Vec<(Vec<DragItem>, Rect)>>,
    awake: Rc<Cell<usize>>,
    events: RefCell<Vec<DesktopEvent>>,
}

struct Backend(Rc<Desk>);

impl ServiceBackend for Backend {
    fn capabilities(&self) -> BackendCapabilities {
        let mut capabilities = BackendCapabilities::none("desk");
        for support in [
            &mut capabilities.clipboard,
            &mut capabilities.sharing,
            &mut capabilities.power,
            &mut capabilities.authentication,
            &mut capabilities.alerts,
        ] {
            *support = Support::Supported;
        }
        capabilities
    }

    fn clipboard(&self, formats: &[DragFormat]) -> Result<Vec<DragItem>, ServiceError> {
        let items = self.0.clipboard.borrow();
        Ok(items
            .iter()
            .filter(|item| formats.contains(&item.format()))
            .cloned()
            .collect())
    }

    fn set_clipboard(&self, items: &[DragItem]) -> Result<(), ServiceError> {
        *self.0.clipboard.borrow_mut() = items.to_vec();
        Ok(())
    }

    fn share(&self, items: &[DragItem], from: Rect) -> Result<(), ServiceError> {
        self.0.shared.borrow_mut().push((items.to_vec(), from));
        Ok(())
    }

    fn keep_awake(&self, _: Awake, _: &str) -> Result<KeepAwake, ServiceError> {
        let count = self.0.awake.clone();
        count.set(count.get() + 1);
        Ok(KeepAwake::new(move || count.set(count.get() - 1)))
    }

    fn authenticate(&self, _: &str) -> Result<(), ServiceError> {
        Ok(())
    }

    fn alert(&self, request: &AlertRequest) -> Result<usize, ServiceError> {
        std::thread::sleep(Duration::from_millis(2));
        Ok(request.buttons.len() - 1)
    }

    fn take_events(&self) -> Vec<DesktopEvent> {
        self.0.events.take()
    }
}

fn desk() -> (Rc<Desk>, Services) {
    let desk = Rc::new(Desk::default());
    (desk.clone(), Services::new(Rc::new(Backend(desk))))
}

fn host(view: impl View, services: Services) -> ViewHost {
    let mut env = Env::default();
    env.set_services(services);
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

#[test]
fn a_share_button_shares_from_its_own_place() {
    let (desk, services) = desk();
    let top = Rc::new(Cell::new(Rect::default()));
    let seen = top.clone();
    let mut host = host(
        VStack::new((
            Text::new("Report").frame(Frame::new().height(40.0)),
            HStack::new((
                Text::new("Ready").frame(Frame::new().width(90.0)),
                ShareButton::new("Share", || vec![DragItem::Text("42".into())])
                    .on_frame(move |frame| seen.set(frame)),
            )),
        )),
        services,
    );
    let button = host
        .views()
        .into_iter()
        .find(|view| view.kind == "Button")
        .unwrap()
        .bounds;
    assert!(button.min_x() >= 90.0 && button.min_y() >= 40.0);
    assert_eq!(top.get(), button);
    let centre = Point::new(
        button.min_x() + button.size.width / 2.0,
        button.min_y() + button.size.height / 2.0,
    );
    for event in [
        PointerEvent::Move { position: centre },
        PointerEvent::Down {
            position: centre,
            button: PointerButton::Primary,
        },
        PointerEvent::Up {
            position: centre,
            button: PointerButton::Primary,
        },
    ] {
        host.pointer(event, ShortcutModifiers::default());
    }
    assert_eq!(
        *desk.shared.borrow(),
        [(vec![DragItem::Text("42".into())], button)]
    );
}

#[test]
fn the_clipboard_holds_several_forms_of_one_copy() {
    let (_, services) = desk();
    let items = [
        DragItem::Text("bold".into()),
        DragItem::Html("<b>bold</b>".into()),
    ];
    services.set_clipboard(&items).unwrap();
    assert_eq!(services.clipboard(&[DragFormat::Html]).unwrap(), items[1..]);
    assert_eq!(services.clipboard(&[DragFormat::Files]).unwrap(), []);
}

#[test]
fn the_computer_stays_awake_only_while_the_app_holds_the_value() {
    let (desk, services) = desk();
    let export = services.keep_awake(Awake::System, "Export").unwrap();
    let film = services.keep_awake(Awake::Display, "Film").unwrap();
    assert_eq!(desk.awake.get(), 2);
    drop(export);
    assert_eq!(desk.awake.get(), 1);
    drop(film);
    assert_eq!(desk.awake.get(), 0);
}

#[test]
fn one_question_at_a_time_learns_who_the_user_is() {
    let (desk, services) = desk();
    let answers = Rc::new(RefCell::new(Vec::new()));
    let ask = |name: &'static str| {
        let answers = answers.clone();
        services.authenticate("Show the keys", move |granted| {
            answers.borrow_mut().push((name, granted));
        })
    };
    ask("first").unwrap();
    assert_eq!(
        ask("second"),
        Err(ServiceError::Failed(Service::Authentication))
    );
    services.poll();
    assert!(answers.borrow().is_empty());
    for granted in [true, false] {
        desk.events
            .borrow_mut()
            .push(DesktopEvent::Authenticated { granted });
    }
    services.poll();
    assert_eq!(*answers.borrow(), [("first", true)]);
    ask("third").unwrap();
}

#[test]
fn time_in_an_alert_is_not_time_that_the_app_was_busy() {
    let (_, services) = desk();
    let request = AlertRequest::new("Delete the file?", ["Delete", "Keep"]);
    assert_eq!(services.alert(&request), Ok(1));
    assert!(services.dialog_time() >= Duration::from_millis(2));
}

#[test]
fn a_backend_without_a_service_says_which_one_is_missing() {
    let services = Services::none();
    let path = std::path::Path::new("/tmp/notes.txt");
    let missing = |service| ServiceError::Unsupported(service);
    assert_eq!(services.trash(path), Err(missing(Service::Trash)));
    assert_eq!(
        services.add_recent_file(path),
        Err(missing(Service::RecentFiles))
    );
    assert_eq!(services.power(), Err(missing(Service::Power)));
    assert_eq!(
        services.authenticate("Keys", |_| {}),
        Err(missing(Service::Authentication))
    );
    assert_eq!(
        services.share(&[], Rect::default()),
        Err(missing(Service::Sharing))
    );
}
