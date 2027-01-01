use super::host::Cx;
use super::image_load::{ImageLoad, ImageSource, decode, load};
use super::state::{IntoLive, Live};
use super::text::TextContent;
use super::{Env, View};
use choscorui_controls::{
    ControlContext, ControlEvent, CustomControl, MeasureContext, PaintContext,
};
use choscorui_core::{
    ColorRole, Constraints, Dirty, EventReply, Image, ImageSampling, Measured, Point, Rect,
    SemanticNode, SemanticRole, SemanticState, Size,
};
use std::cell::RefCell;
use std::rc::Rc;

const POLL_SECONDS: f64 = 1.0 / 60.0;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ImageFit {
    #[default]
    Natural,
    Contain,
    Cover,
    Stretch,
}

impl ImageFit {
    pub(super) fn measure(self, natural: Size, constraints: Constraints) -> Size {
        let max = constraints.max;
        let room = Size::new(
            if max.width.is_finite() {
                max.width
            } else {
                natural.width
            },
            if max.height.is_finite() {
                max.height
            } else {
                natural.height
            },
        );
        match self {
            Self::Cover | Self::Stretch => room,
            Self::Natural | Self::Contain if natural.width <= 0.0 || natural.height <= 0.0 => {
                Size::ZERO
            }
            Self::Natural | Self::Contain => {
                let ratio = |room: f64, natural: f64| {
                    if room.is_finite() {
                        room / natural
                    } else {
                        f64::INFINITY
                    }
                };
                let fit = ratio(max.width, natural.width).min(ratio(max.height, natural.height));
                let grows = self == Self::Contain && fit.is_finite();
                let scale = if grows { fit } else { fit.min(1.0) };
                Size::new(natural.width * scale, natural.height * scale)
            }
        }
    }

    fn place(self, natural: Size, bounds: Rect) -> Rect {
        let (wide, tall) = (
            bounds.size.width / natural.width,
            bounds.size.height / natural.height,
        );
        let scale = match self {
            Self::Stretch => return bounds,
            Self::Natural => wide.min(tall).min(1.0),
            Self::Contain => wide.min(tall),
            Self::Cover => wide.max(tall),
        };
        let size = Size::new(natural.width * scale, natural.height * scale);
        let center = bounds.center();
        Rect::new(
            Point::new(center.x - size.width / 2.0, center.y - size.height / 2.0),
            size,
        )
    }
}

type Finished = Rc<dyn Fn(Result<Size, String>)>;

enum State {
    Loading(ImageLoad),
    Ready(Image),
    Failed,
}

struct Shared {
    source: Option<ImageSource>,
    state: State,
    label: String,
}

pub struct ImageView {
    source: Live<ImageSource>,
    label: Live<TextContent>,
    fit: ImageFit,
    sampling: ImageSampling,
    scale: f64,
    finished: Option<Finished>,
}

impl ImageView {
    pub fn new<S, L>(
        source: impl IntoLive<ImageSource, S>,
        label: impl IntoLive<TextContent, L>,
    ) -> Self {
        Self {
            source: source.into_live(),
            label: label.into_live(),
            fit: ImageFit::default(),
            sampling: ImageSampling::default(),
            scale: 1.0,
            finished: None,
        }
    }

    #[must_use]
    pub fn fit(mut self, fit: ImageFit) -> Self {
        self.fit = fit;
        self
    }

    #[must_use]
    pub fn sampling(mut self, sampling: ImageSampling) -> Self {
        self.sampling = sampling;
        self
    }

    #[must_use]
    pub fn pixels_per_point(mut self, scale: f64) -> Self {
        if scale.is_finite() && scale > 0.0 {
            self.scale = scale;
        }
        self
    }

    #[must_use]
    pub fn on_load(mut self, finished: impl Fn(Result<Size, String>) + 'static) -> Self {
        self.finished = Some(Rc::new(finished));
        self
    }
}

struct ImageLeaf {
    shared: Rc<RefCell<Shared>>,
    fit: ImageFit,
    sampling: ImageSampling,
    scale: f64,
    poll_at: f64,
    finished: Option<Finished>,
    env: Env,
}

impl ImageLeaf {
    fn natural(&self, image: &Image) -> Size {
        Size::new(
            f64::from(image.width()) / self.scale,
            f64::from(image.height()) / self.scale,
        )
    }

    fn poll(&mut self, cx: &mut ControlContext<'_>) {
        let result = match &self.shared.borrow().state {
            State::Loading(load) => load.poll(),
            _ => None,
        };
        let Some(result) = result else {
            self.poll_at = cx.time() + POLL_SECONDS;
            return;
        };
        let report = match result {
            Ok(image) => {
                let size = self.natural(&image);
                self.shared.borrow_mut().state = State::Ready(image);
                Ok(size)
            }
            Err(error) => {
                self.env.log().warn(
                    "choscorui.image",
                    &format!("an image did not load: {error}"),
                );
                self.shared.borrow_mut().state = State::Failed;
                Err(error)
            }
        };
        self.poll_at = 0.0;
        cx.request_layout();
        cx.request_semantics();
        if let Some(finished) = &self.finished {
            finished(report);
        }
    }
}

impl CustomControl for ImageLeaf {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        let natural = match &self.shared.borrow().state {
            State::Ready(image) => self.natural(image),
            _ => Size::ZERO,
        };
        Measured::new(self.fit.measure(natural, cx.constraints))
    }

    fn event(&mut self, cx: &mut ControlContext<'_>, event: &ControlEvent) -> EventReply {
        if *event == ControlEvent::Timer {
            self.poll(cx);
        }
        EventReply::Continue
    }

    fn deadline(&self) -> Option<f64> {
        matches!(self.shared.borrow().state, State::Loading(_)).then_some(self.poll_at)
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        let shared = self.shared.borrow();
        let State::Ready(image) = &shared.state else {
            cx.list
                .fill_rect(cx.bounds, cx.tokens.color(ColorRole::Muted));
            return;
        };
        let rect = self.fit.place(self.natural(image), cx.bounds);
        cx.list.push_clip(cx.bounds);
        let _ = cx.list.draw_image(image.clone(), rect, self.sampling);
        let _ = cx.list.pop_clip();
    }

    fn semantics(&self) -> SemanticNode {
        let shared = self.shared.borrow();
        SemanticNode {
            role: SemanticRole::Image,
            name: shared.label.clone(),
            description: String::new(),
            value: None,
            state: SemanticState {
                busy: matches!(shared.state, State::Loading(_)),
                ..SemanticState::default()
            },
            relations: Vec::new(),
            actions: Vec::new(),
            text: None,
        }
    }

    fn focusable(&self) -> bool {
        false
    }
}

impl View for ImageView {
    fn mount(self, cx: &mut Cx) {
        let env = cx.env().clone();
        let shared = Rc::new(RefCell::new(Shared {
            source: None,
            state: State::Failed,
            label: String::new(),
        }));
        let node = cx.control(Box::new(ImageLeaf {
            shared: shared.clone(),
            fit: self.fit,
            sampling: self.sampling,
            scale: self.scale,
            poll_at: 0.0,
            finished: self.finished,
            env: env.clone(),
        }));
        let decoder = env.services().image_decoder();
        let (printing, log) = (env.is_printing(), env.log().clone());
        let current = shared.clone();
        cx.bind(self.source, move |inner, source| {
            let mut shared = current.borrow_mut();
            if shared.source.as_ref() == Some(&source) {
                return;
            }
            shared.state = match &source {
                ImageSource::Image(image) => State::Ready(image.clone()),
                _ if printing => match decode(&source, decoder) {
                    Ok(image) => State::Ready(image),
                    Err(error) => {
                        log.warn(
                            "choscorui.image",
                            &format!("an image did not load: {error}"),
                        );
                        State::Failed
                    }
                },
                _ => State::Loading(load(&source, decoder)),
            };
            shared.source = Some(source);
            inner.touch(node, Dirty::LAYOUT.with(Dirty::SEMANTICS));
        });
        cx.bind(self.label, move |inner, label| {
            shared.borrow_mut().label = label.resolve(&env);
            inner.touch(node, Dirty::SEMANTICS);
        });
    }
}
