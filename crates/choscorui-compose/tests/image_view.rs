use choscorui_compose::Runtime;
use choscorui_compose::view::{
    Env, Frame, ImageFit, ImageSource, ImageView, View, ViewExt, ViewHost,
};
use choscorui_controls::EstimatedText;
use choscorui_core::{
    BackendCapabilities, BaseColor, ColorScheme, DesignTokens, DisplayCommand, Image, ImageDecoder,
    ImageError, Rect, ServiceBackend, Services, Size,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

struct Decoder;

impl ServiceBackend for Decoder {
    fn capabilities(&self) -> BackendCapabilities {
        BackendCapabilities::none("test")
    }

    fn image_decoder(&self) -> Option<ImageDecoder> {
        Some(|bytes| match bytes {
            [width, height] => Ok(solid(u32::from(*width), u32::from(*height))),
            _ => Err(ImageError::DecodeFailed),
        })
    }
}

fn solid(width: u32, height: u32) -> Image {
    Image::from_fn(width, height, |_, _| [0, 0, 0, 255])
}

fn host(runtime: &Runtime, view: impl View) -> ViewHost {
    let mut env = Env::default();
    env.set_services(Services::new(Rc::new(Decoder)));
    let mut host = ViewHost::new(
        Size::new(400.0, 400.0),
        DesignTokens::new(BaseColor::default(), ColorScheme::Light),
        env,
        runtime.clone(),
        Rc::new(EstimatedText),
    );
    host.mount(view);
    host.layout();
    host
}

fn drawn(host: &mut ViewHost) -> Option<Rect> {
    host.layout();
    let list = host.paint();
    list.commands().iter().find_map(|command| match command {
        DisplayCommand::DrawImage { rect, .. } => Some(*rect),
        _ => None,
    })
}

fn settle(host: &mut ViewHost) {
    let started = Instant::now();
    while host.next_deadline().is_some() {
        assert!(started.elapsed() < Duration::from_secs(20), "still loading");
        host.advance(started.elapsed().as_secs_f64());
        std::thread::yield_now();
    }
}

#[test]
fn each_fit_places_the_picture_in_its_frame() {
    let runtime = Runtime::new();
    for (fit, width, height) in [
        (ImageFit::Natural, 50.0, 25.0),
        (ImageFit::Contain, 200.0, 100.0),
        (ImageFit::Cover, 400.0, 200.0),
        (ImageFit::Stretch, 200.0, 200.0),
    ] {
        let view = ImageView::new(solid(100, 50), "photo")
            .pixels_per_point(2.0)
            .fit(fit)
            .frame(Frame::size(200.0, 200.0));
        let rect = drawn(&mut host(&runtime, view)).unwrap();
        assert_eq!(
            (rect.size.width, rect.size.height),
            (width, height),
            "{fit:?}"
        );
        assert_eq!(
            (rect.center().x, rect.center().y),
            (200.0, 200.0),
            "{fit:?}"
        );
    }
    let view = ImageView::new(solid(800, 200), "wide");
    let rect = drawn(&mut host(&runtime, view)).unwrap();
    assert_eq!((rect.size.width, rect.size.height), (400.0, 100.0));
}

#[test]
fn bytes_load_in_the_background_and_a_new_source_replaces_them() {
    let runtime = Runtime::new();
    let source = runtime.property(ImageSource::bytes(vec![40, 20]));
    let (live, results) = (source.clone(), Rc::new(RefCell::new(Vec::new())));
    let seen = results.clone();
    let view = ImageView::new(move || live.get(), "photo").on_load(move |result| {
        seen.borrow_mut().push(result);
    });
    let mut host = host(&runtime, view);
    let node = host.find("photo").unwrap();
    assert!(host.semantic(node).unwrap().state.busy);
    settle(&mut host);
    assert!(!host.semantic(node).unwrap().state.busy);
    assert_eq!(drawn(&mut host).unwrap().size, Size::new(40.0, 20.0));

    source.set(ImageSource::fetch("remote", || Ok(vec![60, 30])));
    host.flush();
    settle(&mut host);
    assert_eq!(drawn(&mut host).unwrap().size, Size::new(60.0, 30.0));

    source.set(ImageSource::file("/no/such/picture.png"));
    host.flush();
    settle(&mut host);
    assert_eq!(drawn(&mut host), None);
    let results = results.take();
    assert_eq!(results[0], Ok(Size::new(40.0, 20.0)));
    assert_eq!(results[1], Ok(Size::new(60.0, 30.0)));
    assert!(results[2].is_err());
}
