use crate::ui::page::{Build, PageCx, column, landscape, section, stateful};
use choscorui::compose::t;
use choscorui::compose::view::{
    AnyView, Branch, Button, DragPhase, Edge, Fill, ForEach, Frame, HStack, ImageFit, ImageView,
    PhaseAnimator, Spacer, Text, Transition, VStack, View, ViewExt, ZStack, with_animation,
};
use choscorui::core::{
    Animation, ColorRole, CursorShape, DragFormat, DragItem, Point, Space, Spring,
};
use std::f64::consts::TAU;
use std::time::Duration;

const TILE: f64 = 56.0;

fn tile(role: ColorRole) -> impl View {
    Spacer::new()
        .frame(Frame::size(TILE, TILE))
        .background(role)
        .corner_radius(12.0)
}

fn springs() -> AnyView {
    stateful(|cx| {
        let moved = cx.state(false);
        let track = move |spring: Spring, role| {
            tile(role)
                .rotation(move || if moved.get() { TAU / 4.0 } else { 0.0 })
                .offset(move || Point::new(if moved.get() { 220.0 } else { 0.0 }, 0.0))
                .animation(Animation::spring(spring))
        };
        VStack::new((
            track(Spring::SMOOTH, ColorRole::Chart1),
            track(Spring::SNAPPY, ColorRole::Chart2),
            track(Spring::BOUNCY, ColorRole::Chart3),
            Button::new(t!("motion.move"), move || moved.set(!moved.get())),
        ))
    })
}

fn presence() -> AnyView {
    stateful(|cx| {
        let shown = cx.state(true);
        VStack::new((
            Branch::new(
                move || shown.get(),
                |shown: &bool| {
                    let (role, edge) = if *shown {
                        (ColorRole::Chart4, Edge::Leading)
                    } else {
                        (ColorRole::Chart5, Edge::Trailing)
                    };
                    tile(role)
                        .transition(Transition::move_from(edge).and(Transition::fade()))
                        .into_any()
                },
            ),
            Button::new(t!("motion.swap"), move || shown.set(!shown.get())),
        ))
    })
}

fn reorder() -> AnyView {
    stateful(|cx| {
        let rows = cx.state(vec![1, 2, 3, 4]);
        let turn = move || {
            let mut next = rows.get();
            next.rotate_left(1);
            rows.set(next);
        };
        VStack::new((
            HStack::new(ForEach::new(
                move || rows.get(),
                |row: &i32| *row,
                |row: &i32| {
                    Text::new(row.to_string())
                        .frame(Frame::size(TILE, TILE))
                        .background(ColorRole::Secondary)
                        .corner_radius(12.0)
                        .layout_animation(Spring::SNAPPY)
                },
            )),
            Button::new(t!("motion.reorder"), turn),
        ))
    })
}

fn pulse() -> AnyView {
    PhaseAnimator::new(
        [1.0, 0.6],
        |_| Animation::ease_in_out(Duration::from_millis(700)),
        |scale| tile(ColorRole::Primary).scale(move || scale.get()),
    )
    .into_any()
}

pub fn motion(_: &PageCx) -> AnyView {
    column((
        section(t!("motion.springs"), springs()),
        section(t!("motion.transition"), presence()),
        section(t!("motion.rows"), reorder()),
        section(t!("motion.phases"), pulse()),
    ))
}

fn drag_tile() -> AnyView {
    stateful(|cx| {
        let offset = cx.state(Point::new(0.0, 0.0));
        ZStack::new(
            tile(ColorRole::Chart2)
                .offset(move || offset.get())
                .cursor(CursorShape::OpenHand)
                .on_drag(move |drag| match drag.phase {
                    DragPhase::Ended | DragPhase::Cancelled => {
                        with_animation(Animation::spring(Spring::BOUNCY), || {
                            offset.set(Point::new(0.0, 0.0));
                        });
                    }
                    _ => offset.set(drag.translation()),
                }),
        )
        .frame(Frame::size(320.0, 120.0))
    })
}

fn taps() -> AnyView {
    stateful(|cx| {
        let (count, over) = (cx.state(0), cx.state(false));
        Text::new(t!("gestures.count", count = move || count.get()))
            .padding(Space::S4)
            .background(move || {
                Fill::Role(if over.get() {
                    ColorRole::Accent
                } else {
                    ColorRole::Muted
                })
            })
            .corner_radius(8.0)
            .animation(Animation::ease_out(Duration::from_millis(150)))
            .on_hover(move |inside| over.set(inside))
            .on_tap(move |_| count.set(count.get() + 1))
            .on_double_tap(move |_| count.set(0))
    })
}

fn exchange() -> AnyView {
    stateful(|cx| {
        let received = cx.state(String::new());
        HStack::new((
            Text::new(t!("gestures.source"))
                .padding(Space::S4)
                .border(ColorRole::Border, 1.0)
                .draggable(|| vec![DragItem::Text("ChoscorUI".to_owned())]),
            Text::new(t!("gestures.target", text = move || received.get()))
                .padding(Space::S4)
                .border(ColorRole::Border, 1.0)
                .on_drop(&[DragFormat::Text], move |dropped| {
                    for item in dropped.items {
                        if let DragItem::Text(text) = item {
                            received.set(text);
                        }
                    }
                }),
        ))
        .spacing(Space::S4)
    })
}

pub fn gestures(_: &PageCx) -> AnyView {
    column((
        section(t!("gestures.drag"), drag_tile()),
        section(t!("gestures.tap"), taps()),
        section(t!("gestures.exchange"), exchange()),
    ))
}

pub fn media(_: &PageCx) -> AnyView {
    let picture = |fit| {
        ImageView::new(landscape(), t!("media.landscape"))
            .fit(fit)
            .frame(Frame::size(160.0, 160.0))
    };
    column((
        section(
            t!("media.fit"),
            HStack::new((
                picture(ImageFit::Contain),
                picture(ImageFit::Cover),
                picture(ImageFit::Stretch),
            ))
            .spacing(Space::S4),
        ),
        section(
            t!("media.select"),
            Text::new(t!("media.paragraph"))
                .text_selection(true)
                .frame(Frame::new().width(420.0)),
        ),
    ))
}

pub fn page(id: &str) -> Option<Build> {
    Some(match id {
        "motion" => motion,
        "gestures" => gestures,
        "media" => media,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use crate::ui::pages::tests::Harness;
    use choscorui::core::SemanticAction;

    #[test]
    fn the_move_button_starts_motion_that_ends() {
        let mut harness = Harness::new("motion");
        harness.host.advance(1.0);
        harness.act("Move", SemanticAction::Activate);
        harness.host.advance(1.1);
        assert!(harness.host.needs_frame());
        for step in 0..40 {
            harness.host.advance(1.2 + f64::from(step) * 0.1);
            harness.host.paint();
        }
        assert_eq!(harness.host.take_errors(), Vec::new());
    }
}
