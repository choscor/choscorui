use super::View;
use super::host::{Cx, Inner, ViewHost};
use super::image_view::ImageFit;
use super::media::Media;
use super::state::{IntoLive, Live};
use super::text::TextContent;
use choscorui_controls::{
    ControlContext, ControlEvent, CustomControl, MeasureContext, PaintContext,
};
use choscorui_core::{
    ColorRole, Dirty, EventReply, LayoutKind, Measured, NativeContent, NativeFrame, NodeId, Rect,
    SemanticNode, SemanticRole, SemanticState, Size,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub(crate) struct Cover {
    pub panel: Rc<Cell<Rect>>,
    pub scrim: bool,
}

#[derive(Default)]
struct Shared {
    label: RefCell<String>,
    natural: Cell<Option<Size>>,
}

struct NativeLeaf(Rc<Shared>);

impl CustomControl for NativeLeaf {
    fn measure(&mut self, cx: &MeasureContext<'_>) -> Measured {
        let (min, max) = (cx.constraints.min, cx.constraints.max);
        let fill = |min: f64, max: f64| if max.is_finite() { max } else { min };
        Measured::new(self.0.natural.get().map_or_else(
            || Size::new(fill(min.width, max.width), fill(min.height, max.height)),
            |natural| ImageFit::Contain.measure(natural, cx.constraints),
        ))
    }

    fn event(&mut self, _cx: &mut ControlContext<'_>, _event: &ControlEvent) -> EventReply {
        EventReply::Continue
    }

    fn paint(&self, cx: &mut PaintContext<'_>) {
        cx.list
            .fill_rect(cx.bounds, cx.tokens.color(ColorRole::Muted));
    }

    fn semantics(&self) -> SemanticNode {
        SemanticNode {
            role: SemanticRole::Group,
            name: self.0.label.borrow().clone(),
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

fn leaf(cx: &mut Cx, label: Live<TextContent>) -> (NodeId, Rc<Shared>) {
    let shared: Rc<Shared> = Rc::default();
    let node = cx.control(Box::new(NativeLeaf(shared.clone())));
    let (env, named) = (cx.env().clone(), shared.clone());
    cx.bind(label, move |inner, label| {
        *named.label.borrow_mut() = label.resolve(&env);
        inner.touch(node, Dirty::SEMANTICS);
    });
    (node, shared)
}

fn show(inner: &mut Inner, node: NodeId, content: Option<NativeContent>) {
    match content {
        Some(content) => inner.natives.insert(node, content),
        None => inner.natives.remove(&node),
    };
    inner.touch(node, Dirty::PAINT);
}

pub struct NativeView {
    content: Live<Option<NativeContent>>,
    label: Live<TextContent>,
    natural: Option<Size>,
}

impl NativeView {
    pub fn new<C, L>(
        content: impl IntoLive<Option<NativeContent>, C>,
        label: impl IntoLive<TextContent, L>,
    ) -> Self {
        Self {
            content: content.into_live(),
            label: label.into_live(),
            natural: None,
        }
    }

    #[must_use]
    pub fn natural_size(mut self, size: Size) -> Self {
        self.natural = (size.width > 0.0 && size.height > 0.0).then_some(size);
        self
    }
}

impl View for NativeView {
    fn mount(self, cx: &mut Cx) {
        let (node, shared) = leaf(cx, self.label);
        shared.natural.set(self.natural);
        cx.bind(self.content, move |inner, content| {
            show(inner, node, content)
        });
    }
}

const WIDESCREEN: Size = Size {
    width: 640.0,
    height: 360.0,
};

pub struct Video {
    media: Media,
    label: Live<TextContent>,
    controls: bool,
}

impl Video {
    pub fn new<L>(media: &Media, label: impl IntoLive<TextContent, L>) -> Self {
        Self {
            media: media.clone(),
            label: label.into_live(),
            controls: true,
        }
    }

    #[must_use]
    pub fn controls(mut self, controls: bool) -> Self {
        self.controls = controls;
        self
    }
}

impl View for Video {
    fn mount(self, cx: &mut Cx) {
        let (node, shared) = leaf(cx, self.label);
        let (media, controls) = (self.media, self.controls);
        let pictured = media.clone();
        cx.react(move |inner| show(inner, node, pictured.picture(controls)));
        let size = cx.memo(move || media.status().size);
        cx.react(move |inner| {
            shared.natural.set(Some(size.get().unwrap_or(WIDESCREEN)));
            inner.touch(node, Dirty::LAYOUT);
        });
    }
}

impl Inner {
    fn native_frame(&self, node: NodeId, content: &NativeContent) -> Option<NativeFrame> {
        let frame = self.tree.window_bounds(node)?;
        let window = self.tree.bounds(self.tree.root())?;
        let mut visible = frame.intersection(window);
        let mut shown = true;
        let mut inside = vec![node];
        for parent in std::iter::successors(Some(node), |node| self.tree.parent(*node)) {
            inside.push(parent);
            shown &= self.tree.visible(parent) == Some(true);
            let data = self.nodes.get(&parent);
            let clips = data.is_some_and(|data| data.decor.clip)
                || matches!(
                    self.engine.style(parent).map(|style| &style.kind),
                    Some(LayoutKind::Scroll { .. })
                );
            shown &= data.is_none_or(|data| data.decor.opacity > 0.0);
            if clips {
                let bounds = self.tree.window_bounds(parent).unwrap_or_default();
                visible = visible.and_then(|visible| visible.intersection(bounds));
            }
        }
        let covered = |area: Rect| {
            self.covers
                .iter()
                .filter(|(layer, _)| !inside.contains(layer))
                .any(|(_, cover)| cover.scrim || cover.panel.get().intersects(area))
                || self
                    .controls
                    .overlays()
                    .any(|overlay| overlay.intersects(area))
        };
        Some(NativeFrame {
            content: content.clone(),
            frame,
            visible: visible.filter(|area| shown && !covered(*area)),
        })
    }
}

impl ViewHost {
    pub fn native_frames(&self) -> Vec<NativeFrame> {
        self.inner
            .natives
            .iter()
            .filter_map(|(node, content)| self.inner.native_frame(*node, content))
            .collect()
    }
}
