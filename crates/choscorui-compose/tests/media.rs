use choscorui_compose::Runtime;
use choscorui_compose::view::{
    Cx, Env, Frame, Media, NativeView, ScrollView, State, Text, VStack, Video, View, ViewExt,
    ViewHost,
};
use choscorui_controls::EstimatedText;
use choscorui_core::{
    BackendCapabilities, DesignTokens, MediaPlayer, MediaSource, MediaStatus, NativeContent, Point,
    Rect, ServiceBackend, ServiceError, Services, Size, Support,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[derive(Default)]
struct Deck {
    status: RefCell<MediaStatus>,
    calls: RefCell<Vec<String>>,
}

impl Deck {
    fn say(&self, call: impl Into<String>) {
        self.calls.borrow_mut().push(call.into());
    }

    fn take(&self) -> Vec<String> {
        self.calls.take()
    }
}

impl MediaPlayer for Deck {
    fn status(&self) -> MediaStatus {
        self.status.borrow().clone()
    }

    fn play(&self) {
        let mut status = self.status.borrow_mut();
        status.playing = true;
        status.ended = false;
        self.say("play");
    }

    fn pause(&self) {
        self.status.borrow_mut().playing = false;
        self.say("pause");
    }

    fn seek(&self, seconds: f64) {
        self.status.borrow_mut().position = seconds;
        self.say(format!("seek {seconds}"));
    }

    fn set_volume(&self, volume: f64) {
        self.say(format!("volume {volume}"));
    }

    fn set_muted(&self, muted: bool) {
        self.say(format!("muted {muted}"));
    }

    fn set_rate(&self, rate: f64) {
        self.say(format!("rate {rate}"));
    }

    fn picture(&self, controls: bool) -> Option<NativeContent> {
        Some(NativeContent::new(controls))
    }
}

struct Studio(Rc<Deck>);

impl ServiceBackend for Studio {
    fn capabilities(&self) -> BackendCapabilities {
        let mut capabilities = BackendCapabilities::none("studio");
        capabilities.media = Support::Supported;
        capabilities
    }

    fn media_player(&self, _source: &MediaSource) -> Result<Rc<dyn MediaPlayer>, ServiceError> {
        Ok(self.0.clone())
    }
}

#[derive(Clone, Default)]
struct Slots {
    media: Rc<RefCell<Option<Media>>>,
    asking: Rc<Cell<Option<State<bool>>>>,
}

struct Player(Slots);

impl View for Player {
    fn body(&self, cx: &mut Cx) -> impl View {
        let media = cx.media(MediaSource::Url("https://example.com/a.mp4".to_owned()));
        let asking = cx.state(false);
        *self.0.media.borrow_mut() = Some(media.clone());
        self.0.asking.set(Some(asking));
        ScrollView::new(
            VStack::new((
                Video::new(&media, "Trailer".to_owned()),
                Text::new("Notes".to_owned()).frame(Frame::new().height(900.0)),
            ))
            .spacing(0.0),
        )
        .dialog(asking.binding(), "Sure?".to_owned(), || {
            Text::new("Body".to_owned())
        })
    }
}

fn host(services: Services) -> ViewHost {
    let mut env = Env::default();
    env.set_services(services);
    ViewHost::new(
        Size::new(400.0, 300.0),
        DesignTokens::light(),
        env,
        Runtime::new(),
        Rc::new(EstimatedText),
    )
}

fn player() -> (ViewHost, Rc<Deck>, Media, Slots) {
    let deck = Rc::new(Deck::default());
    let mut host = host(Services::new(Rc::new(Studio(deck.clone()))));
    let slots = Slots::default();
    host.mount(Player(slots.clone()));
    host.advance(0.0);
    host.paint();
    let media = slots.media.borrow().clone().unwrap();
    (host, deck, media, slots)
}

#[test]
fn playback_follows_the_player_and_stops_asking_when_nothing_moves() {
    let (mut host, deck, media, _slots) = player();
    assert_eq!(deck.take(), ["volume 1", "muted false", "rate 1"]);
    media.set_volume(3.0);
    media.play();
    assert_eq!(deck.take(), ["volume 1", "play"]);
    *deck.status.borrow_mut() = MediaStatus {
        ready: true,
        playing: true,
        position: 4.0,
        duration: Some(10.0),
        size: Some(Size::new(400.0, 100.0)),
        ..MediaStatus::default()
    };
    host.advance(1.0);
    assert_eq!(media.status().position, 4.0);
    host.advance(1.05);
    host.paint();
    assert!(!host.needs_frame());
    assert!(host.next_deadline().is_some_and(|at| at > 1.05));

    media.seek(99.0);
    media.toggle();
    assert_eq!(deck.take(), ["seek 10", "pause"]);
    host.advance(2.0);
    assert!(!media.status().playing);

    deck.status.borrow_mut().ended = true;
    host.advance(3.0);
    media.play();
    assert_eq!(deck.take(), ["seek 0", "play"]);
    media.set_repeats(true);
    deck.status.borrow_mut().ended = true;
    host.advance(4.0);
    assert_eq!(deck.take(), ["seek 0", "play"]);
    drop(host);
    assert_eq!(deck.take(), ["pause"]);
}

#[test]
fn the_picture_follows_layout_scrolling_and_dialogs() {
    let (mut host, deck, _media, slots) = player();
    let frames = host.native_frames();
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].content.get::<bool>(), Some(&true));
    assert_eq!(frames[0].frame, Rect::from_xywh(0.0, 0.0, 400.0, 225.0));
    assert_eq!(frames[0].visible, Some(frames[0].frame));

    {
        let mut status = deck.status.borrow_mut();
        status.ready = true;
        status.size = Some(Size::new(400.0, 100.0));
    }
    host.advance(1.0);
    host.paint();
    assert_eq!(host.native_frames()[0].frame.size.height, 100.0);

    host.pointer(
        choscorui_core::PointerEvent::Wheel {
            position: Point::new(10.0, 10.0),
            delta: Point::new(0.0, 60.0),
            unit: choscorui_core::WheelUnit::Points,
        },
        choscorui_controls::ShortcutModifiers::default(),
    );
    host.paint();
    let frame = host.native_frames().remove(0);
    assert_eq!(frame.frame, Rect::from_xywh(0.0, -60.0, 400.0, 100.0));
    assert_eq!(frame.visible, Some(Rect::from_xywh(0.0, 0.0, 400.0, 40.0)));

    slots.asking.get().unwrap().set(true);
    host.flush();
    host.paint();
    assert_eq!(host.native_frames()[0].visible, None);
}

#[test]
fn a_source_that_cannot_open_says_why() {
    let mut host = host(Services::none());
    let slots = Slots::default();
    host.mount(Player(slots.clone()));
    host.paint();
    let media = slots.media.borrow().clone().unwrap();
    let error = media.status().error.unwrap();
    assert!(error.contains("media playback"), "{error}");
    assert!(host.native_frames().is_empty());
}

#[test]
fn a_native_view_keeps_its_natural_size_and_leaves_with_its_node() {
    let mut host = host(Services::none());
    let content = NativeContent::new("map");
    host.mount(
        NativeView::new(Some(content.clone()), "Map".to_owned())
            .natural_size(Size::new(200.0, 200.0)),
    );
    host.paint();
    let frames = host.native_frames();
    assert_eq!(frames[0].content, content);
    assert_eq!(frames[0].frame.size, Size::new(300.0, 300.0));
    host.mount(Text::new("gone".to_owned()));
    host.paint();
    assert!(host.native_frames().is_empty());
}
