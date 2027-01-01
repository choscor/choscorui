use crate::node::Node;
use crate::parse::{self, Parsed};
use crate::rows::RowKey;
use choscorui::Runtime;
use choscorui::compose::view::{
    AnyView, Binding, Cx, ScrollAlign, ScrollPosition, ScrollSnap, ScrollTarget, ScrollView, View,
};
use choscorui::core::Axis;
use choscorui_luau::mlua::Value;
use std::rc::Rc;

const NEAR: f64 = 200.0;
const CLOSE: f64 = 0.5;

const ALIGNS: [(&str, ScrollAlign); 4] = [
    ("nearest", ScrollAlign::Nearest),
    ("start", ScrollAlign::Start),
    ("center", ScrollAlign::Center),
    ("end", ScrollAlign::End),
];

type OnScroll = Rc<dyn Fn((f64, f64))>;

pub(crate) struct Scroller {
    content: AnyView,
    axis: Axis,
    position: Option<Binding<f64>>,
    target: Option<Binding<Option<RowKey>>>,
    align: ScrollAlign,
    on_scroll: Option<OnScroll>,
    near_end: Option<Rc<dyn Fn(())>>,
    near: f64,
    snap: Option<ScrollSnap>,
    follow_end: bool,
    indicators: bool,
    bounces: bool,
}

fn snap(value: &Value) -> Parsed<ScrollSnap> {
    if let Value::String(_) = value {
        return parse::name("snap", value, &[("page", ScrollSnap::Page)]);
    }
    let step = parse::length(value)?;
    if step == 0.0 {
        return Err("expected \"page\" or a distance of more than 0".to_owned());
    }
    Ok(ScrollSnap::Every(step))
}

impl Scroller {
    pub fn new(node: &Node, content: AnyView) -> Self {
        let axes = [
            ("vertical", Axis::Vertical),
            ("horizontal", Axis::Horizontal),
        ];
        let flag = |name| node.optional(name, parse::boolean);
        let target = match node.get("target") {
            Value::Nil => None,
            target => node
                .place
                .part("target")
                .binding(&target, RowKey::optional, |key| key),
        };
        Self {
            content,
            axis: node
                .optional("axis", |value| parse::name("axis", value, &axes))
                .unwrap_or(Axis::Vertical),
            position: match node.get("position") {
                Value::Nil => None,
                position => {
                    node.place
                        .part("position")
                        .binding(&position, parse::number, |offset| offset)
                }
            },
            target,
            align: node
                .optional("align", |value| parse::name("align", value, &ALIGNS))
                .unwrap_or_default(),
            on_scroll: node.handler("onScroll"),
            near_end: node.handler("onNearEnd"),
            near: node.optional("nearEnd", parse::length).unwrap_or(NEAR),
            snap: node.optional("snap", snap),
            follow_end: flag("followEnd").unwrap_or(false),
            indicators: flag("indicators").unwrap_or(true),
            bounces: flag("bounces").unwrap_or(false),
        }
    }
}

fn follow(cx: &mut Cx, position: ScrollPosition, offset: Binding<f64>) {
    cx.effect(move || {
        let wanted = offset.get();
        Runtime::untracked(|| {
            let metrics = position.metrics();
            if (wanted.clamp(0.0, metrics.maximum()) - metrics.offset).abs() > CLOSE
                || metrics.viewport == 0.0
            {
                position.scroll_to(if wanted == f64::INFINITY {
                    ScrollTarget::END
                } else {
                    ScrollTarget::offset(wanted)
                });
            }
        });
    });
}

impl View for Scroller {
    fn mount(self, cx: &mut Cx) {
        let position = cx.scroll_position();
        let mut view = ScrollView::new(self.content)
            .axis(self.axis)
            .position(position)
            .indicators(self.indicators)
            .bounces(self.bounces);
        if let Some(snap) = self.snap {
            view = view.snap(snap);
        }
        if self.follow_end {
            view = view.follow_end();
        }
        if let Some(near_end) = self.near_end {
            view = view.on_near_end(self.near, move || near_end(()));
        }
        let offset = self.position;
        let on_scroll = self.on_scroll;
        if offset.is_some() || on_scroll.is_some() {
            view = view.on_scroll(move |metrics| {
                if let Some(offset) = &offset
                    && Runtime::untracked(|| offset.get()) != metrics.offset
                {
                    offset.set(metrics.offset);
                }
                if let Some(action) = &on_scroll {
                    action((metrics.offset, metrics.remaining()));
                }
            });
        }
        view.mount(cx);
        if let Some(offset) = self.position {
            follow(cx, position, offset);
        }
        if let Some(target) = self.target {
            let align = self.align;
            cx.effect(move || {
                if let Some(key) = target.get() {
                    Runtime::untracked(|| {
                        position.scroll_to(ScrollTarget::view(&key).align(align));
                        target.set(None);
                    });
                }
            });
        }
    }
}
