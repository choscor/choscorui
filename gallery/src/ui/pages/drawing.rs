use crate::ui::page::{Build, PageCx, column, landscape, section, stateful};
use choscorui::compose::t;
use choscorui::compose::view::{
    AnyView, Badge, Button, FirstThatFits, Frame, Gradient, Grid, GridItem, HStack,
    HorizontalAlignment, ImageFit, ImageView, Shape, SizeReader, Slider, Spacer, Text, UnitPoint,
    VStack, View, ViewExt, ZStack,
};
use choscorui::core::{Axis, ColorRole, Path, Point, Rect, Space, StrokeStyle, TextPreset};

const TILE: f64 = 72.0;

fn tile(shape: impl View) -> impl View {
    shape.frame(Frame::size(TILE, TILE))
}

fn star(bounds: Rect) -> Path {
    let center = bounds.center();
    let corner = |step: u32| {
        let radius = bounds.size.width / if step.is_multiple_of(2) { 2.0 } else { 4.5 };
        let (sin, cos) = (f64::from(step) * std::f64::consts::PI / 5.0).sin_cos();
        Point::new(center.x + sin * radius, center.y - cos * radius)
    };
    let mut path = Path::new();
    path.move_to(corner(0));
    for step in 1..10 {
        path.line_to(corner(step));
    }
    path.close();
    path
}

fn warm() -> Gradient {
    Gradient::linear(
        UnitPoint::TOP_LEFT,
        UnitPoint::BOTTOM_RIGHT,
        [ColorRole::Chart1, ColorRole::Chart4],
    )
}

fn shapes(_: &PageCx) -> AnyView {
    column((
        section(
            t!("shapes.outlines"),
            HStack::new((
                tile(Shape::rounded(16.0).fill(ColorRole::Chart2)),
                tile(Shape::circle().fill(ColorRole::Chart3)),
                Shape::capsule()
                    .fill(ColorRole::Chart5)
                    .frame(Frame::size(120.0, 40.0)),
                Shape::ellipse()
                    .stroke(ColorRole::Primary, StrokeStyle::new(2.0))
                    .frame(Frame::size(110.0, TILE)),
                tile(Shape::path(star).fill(ColorRole::Chart4)),
            ))
            .spacing(Space::S4),
        ),
        section(
            t!("shapes.gradients"),
            HStack::new((
                tile(Shape::rounded(16.0).gradient(warm())),
                tile(Shape::circle().gradient(Gradient::radial(
                    UnitPoint::CENTER,
                    [ColorRole::Background, ColorRole::Chart2],
                ))),
                Text::new(t!("shapes.banner"))
                    .text_style(TextPreset::Large)
                    .padding(Space::S5)
                    .background_gradient(warm())
                    .corner_radius(12.0),
            ))
            .spacing(Space::S4),
        ),
        section(
            t!("shapes.layers"),
            ZStack::new((
                ImageView::new(landscape(), t!("media.landscape"))
                    .fit(ImageFit::Cover)
                    .frame(Frame::size(320.0, 160.0))
                    .clip_to(Shape::rounded(20.0)),
                Text::new(t!("shapes.glass"))
                    .padding(Space::S4)
                    .backdrop_blur(12.0)
                    .corner_radius(12.0)
                    .z_index(1),
            )),
        ),
    ))
}

fn resized() -> AnyView {
    stateful(|cx| {
        let width = cx.state(420);
        let wide = || {
            HStack::new((
                Button::new(t!("adaptive.reply"), || ()),
                Button::new(t!("adaptive.forward"), || ()),
                Button::new(t!("adaptive.archive"), || ()),
            ))
        };
        VStack::new((
            Slider::new(t!("adaptive.width"), width.binding())
                .range(140..=420)
                .frame(Frame::new().width(300.0)),
            FirstThatFits::new((wide(), Button::new(t!("adaptive.more"), || ())))
                .along(Axis::Horizontal)
                .frame(move || Frame::new().width(f64::from(width.get()))),
            SizeReader::new(|size| {
                Text::new(t!(
                    "adaptive.size",
                    width = move || size.get().width.round() as i64
                ))
            })
            .padding(Space::S3)
            .border(ColorRole::Border, 1.0)
            .frame(move || Frame::new().width(f64::from(width.get())).height(44.0)),
        ))
        .alignment(HorizontalAlignment::Leading)
        .spacing(Space::S3)
    })
}

fn spans() -> AnyView {
    let cell = |role: ColorRole, height: f64| {
        Spacer::new()
            .frame(Frame::new().height(height))
            .background(role)
            .corner_radius(10.0)
    };
    Grid::new(
        vec![GridItem::Fixed(96.0); 4],
        (
            cell(ColorRole::Chart1, 104.0).grid_span(2, 2),
            cell(ColorRole::Chart2, 48.0).grid_span(2, 1),
            cell(ColorRole::Chart3, 48.0),
            cell(ColorRole::Chart4, 48.0),
            cell(ColorRole::Chart5, 48.0).grid_span(4, 1),
        ),
    )
    .into_any()
}

fn presence() -> AnyView {
    stateful(|cx| {
        let clipboard = cx.state(String::new());
        Badge::new(t!("adaptive.pasted", text = move || clipboard.get()))
            .focusable(true)
            .on_copy(|| Some("ChoscorUI".to_owned()))
            .on_paste(move |text| clipboard.set(text))
    })
}

fn adaptive(_: &PageCx) -> AnyView {
    column((
        section(t!("adaptive.fit"), resized()),
        section(t!("adaptive.spans"), spans()),
        section(t!("adaptive.copy"), presence()),
    ))
}

pub fn page(id: &str) -> Option<Build> {
    Some(match id {
        "shapes" => shapes,
        "adaptive" => adaptive,
        _ => return None,
    })
}
