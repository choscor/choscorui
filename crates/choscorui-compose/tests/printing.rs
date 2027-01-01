use choscorui_compose::Runtime;
use choscorui_compose::view::{
    Cx, Empty, Env, ForEach, Frame, ImageSource, ImageView, LazyVStack, PageBreak, PrintError,
    Printer, Text, VStack, View, ViewExt, ViewHost,
};
use choscorui_controls::EstimatedText;
use choscorui_core::{
    BackendCapabilities, DesignTokens, DisplayCommand, DisplayList, Image, ImageDecoder, Insets,
    PageSetup, PrintJob, Service, ServiceBackend, ServiceError, Services, Size, Support,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Default)]
struct Press {
    printed: RefCell<Vec<PrintJob>>,
}

impl ServiceBackend for Press {
    fn capabilities(&self) -> BackendCapabilities {
        let mut capabilities = BackendCapabilities::none("press");
        capabilities.printing = Support::Supported;
        capabilities
    }

    fn print(&self, job: &PrintJob) -> Result<bool, ServiceError> {
        self.printed.borrow_mut().push(job.clone());
        Ok(true)
    }

    fn image_decoder(&self) -> Option<ImageDecoder> {
        Some(|bytes| Image::from_rgba8(1, 1, bytes.to_vec()))
    }
}

struct Owner(Rc<Cell<Option<Printer>>>);

impl View for Owner {
    fn body(&self, cx: &mut Cx) -> impl View {
        self.0.set(Some(cx.printer()));
        Empty
    }
}

fn printer(services: Services) -> Printer {
    let slot = Rc::new(Cell::new(None));
    let mut env = Env::default();
    env.set_services(services);
    let mut host = ViewHost::new(
        Size::new(10.0, 10.0),
        DesignTokens::light(),
        env,
        Runtime::new(),
        Rc::new(EstimatedText),
    );
    host.mount(Owner(slot.clone()));
    slot.take().expect("a printer").page(PageSetup {
        size: Size::new(240.0, 220.0),
        margins: Insets::all(20.0),
    })
}

fn words(page: &DisplayList) -> Vec<String> {
    let text = page.commands().iter().filter_map(|command| match command {
        DisplayCommand::DrawText { text, .. } => Some(text.clone()),
        _ => None,
    });
    text.collect()
}

fn block(name: &str, height: f64) -> impl View + use<> {
    Text::new(name.to_owned()).frame(Frame::new().height(height))
}

#[test]
fn long_content_prints_every_line_once_with_numbered_pages() {
    let printer = printer(Services::none())
        .title("Lines")
        .header(|_, _| Text::new("Report".to_owned()))
        .footer(|page, count| Text::new(format!("{page} of {count}")));
    let job = printer
        .job(LazyVStack::new(120_usize, 24.0, |index| {
            Text::new(format!("Line {index}"))
        }))
        .unwrap();
    assert_eq!(job.title, "Lines");
    assert_eq!(job.size, Size::new(240.0, 220.0));
    let count = job.pages.len();
    let mut lines = Vec::new();
    for (index, page) in job.pages.iter().enumerate() {
        assert!(page.is_balanced());
        let mut found = words(page);
        assert_eq!(found.pop(), Some(format!("{} of {count}", index + 1)));
        assert_eq!(found.pop().as_deref(), Some("Report"));
        assert!(!found.is_empty());
        lines.extend(found);
    }
    let expected: Vec<String> = (0..120).map(|index| format!("Line {index}")).collect();
    assert_eq!(lines, expected);
}

#[test]
fn kept_views_move_whole_and_breaks_start_a_page() {
    let printer = printer(Services::none());
    let job = printer
        .job(
            VStack::new((
                block("intro", 120.0),
                VStack::new((block("total", 60.0), block("sum", 60.0)))
                    .spacing(0.0)
                    .keep_together(),
                PageBreak,
                block("terms", 20.0),
            ))
            .spacing(0.0),
        )
        .unwrap();
    let pages: Vec<Vec<String>> = job.pages.iter().map(words).collect();
    assert_eq!(pages, [vec!["intro"], vec!["total", "sum"], vec!["terms"]]);
}

#[test]
fn a_long_paragraph_continues_on_the_next_page() {
    let text = "word ".repeat(600);
    let job = printer(Services::none())
        .job(Text::new(text.clone()))
        .unwrap();
    assert!(job.pages.len() > 2);
    let printed: usize = job
        .pages
        .iter()
        .flat_map(words)
        .map(|line| line.split_whitespace().count())
        .sum();
    assert_eq!(printed, 600);
}

#[test]
fn images_are_ready_when_the_page_is_made() {
    let printer = printer(Services::new(Rc::new(Press::default())));
    let source = ImageSource::bytes([1, 2, 3, 255]);
    let job = printer
        .job(ImageView::new(source, "Logo".to_owned()).frame(Frame::size(20.0, 20.0)))
        .unwrap();
    assert!(
        job.pages[0]
            .commands()
            .iter()
            .any(|command| matches!(command, DisplayCommand::DrawImage { .. }))
    );
}

#[test]
fn a_view_can_hide_what_paper_does_not_need() {
    struct Page;

    impl View for Page {
        fn body(&self, cx: &mut Cx) -> impl View {
            let rows = if cx.env().is_printing() { 1 } else { 2 };
            ForEach::new(
                move || (0..rows).collect::<Vec<u32>>(),
                |row| *row,
                |row| Text::new(format!("Row {row}")),
            )
        }
    }

    let job = printer(Services::none()).job(Page).unwrap();
    assert_eq!(words(&job.pages[0]), ["Row 0"]);
}

#[test]
fn printing_reaches_the_service_or_says_why_it_cannot() {
    let press = Rc::new(Press::default());
    assert_eq!(
        printer(Services::new(press.clone())).print(block("a", 20.0)),
        Ok(true)
    );
    assert_eq!(press.printed.borrow().len(), 1);

    let unsupported = Err(PrintError::Service(ServiceError::Unsupported(
        Service::Printing,
    )));
    assert_eq!(
        printer(Services::none()).print(block("a", 20.0)),
        unsupported
    );
    let narrow = PageSetup::A4.margins(Insets::all(400.0));
    assert_eq!(
        printer(Services::none())
            .page(narrow)
            .job(block("a", 20.0))
            .err(),
        Some(PrintError::InvalidPage)
    );
}
