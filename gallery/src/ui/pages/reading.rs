use crate::ui::page::{Build, PageCx, column, section, stateful};
use choscorui::compose::t;
use choscorui::compose::view::{
    AnyView, Button, FindBar, ForEach, Frame, HStack, Markdown, RowList, ScrollPosition,
    ScrollSnap, ScrollTarget, ScrollView, Spacer, Text, VStack, View, ViewExt, move_rows,
    with_animation,
};
use choscorui::core::{Animation, Axis, ColorRole, Space, Spring};

const ROWS: usize = 40;

fn rows() -> impl View {
    VStack::new(ForEach::new(
        || (1..=ROWS).collect::<Vec<_>>(),
        |row: &usize| *row,
        |row: &usize| Text::new(t!("scrolling.row", index = *row)).padding(Space::S2),
    ))
}

fn controlled() -> AnyView {
    stateful(|cx| {
        let position: ScrollPosition = cx.scroll_position();
        let jump = |position: ScrollPosition, target: ScrollTarget| {
            move || {
                with_animation(Animation::spring(Spring::SMOOTH), || {
                    position.scroll_to(target)
                })
            }
        };
        VStack::new((
            ScrollView::new(rows())
                .position(position)
                .frame(Frame::size(320.0, 180.0))
                .border(ColorRole::Border, 1.0),
            HStack::new((
                Button::new(t!("scrolling.top"), jump(position, ScrollTarget::START)),
                Button::new(t!("scrolling.end"), jump(position, ScrollTarget::END)),
                Text::new(t!(
                    "scrolling.progress",
                    percent = move || format!("{:.0}", position.metrics().progress() * 100.0)
                )),
            ))
            .spacing(Space::S2),
        ))
        .spacing(Space::S2)
    })
}

fn pages() -> AnyView {
    let page = |role: ColorRole| {
        Spacer::new()
            .frame(Frame::size(320.0, 120.0))
            .background(role)
    };
    ScrollView::new(HStack::new((
        page(ColorRole::Chart1),
        page(ColorRole::Chart2),
        page(ColorRole::Chart3),
    )))
    .axis(Axis::Horizontal)
    .snap(ScrollSnap::Page)
    .frame(Frame::size(320.0, 120.0))
    .into_any()
}

pub fn scrolling(_: &PageCx) -> AnyView {
    column((
        section(t!("scrolling.position"), controlled()),
        section(t!("scrolling.pages"), pages()),
    ))
}

pub fn row_list(_: &PageCx) -> AnyView {
    let list = stateful(|cx| {
        let name = cx.env().text("rows.name", &[]);
        let items = cx.state((1..=200).collect::<Vec<usize>>());
        let chosen = cx.state(Vec::new());
        VStack::new((
            RowList::new(
                items,
                |row: &usize| *row,
                36.0,
                |row: &usize| Text::new(t!("scrolling.row", index = *row)).padding(Space::S2),
            )
            .selection(chosen.binding())
            .on_move(move |rows, to| items.update(|items| move_rows(items, rows, to)))
            .on_delete(move |keys: Vec<usize>| {
                items.update(|items| items.retain(|item| !keys.contains(item)));
            })
            .accessibility_label(name)
            .frame(Frame::size(320.0, 260.0))
            .border(ColorRole::Border, 1.0),
            Text::new(t!("rows.chosen", count = move || chosen.get().len())),
        ))
        .spacing(Space::S2)
    });
    column(section(t!("rows.move"), list))
}

const DOCUMENT: &str = "\
# Markdown\n\n\
Text can be **bold**, _italic_, `code`, or a [link](https://example.com).\n\n\
1. First\n2. Second\n   - Nested\n\n\
> A quotation stands apart.\n\n\
| Key | Action |\n| :-- | --: |\n| F | Find |\n| G | Next |\n\n\
---\n\n\
```\nlet answer = 42;\n```\n";

pub fn markdown(_: &PageCx) -> AnyView {
    let document = stateful(|cx| {
        let find = cx.text_find();
        let (bar, open) = (find.clone(), find.clone());
        VStack::new((
            HStack::new((
                Button::new(t!("markdown.find"), move || open.open()),
                FindBar::new(&bar),
            ))
            .spacing(Space::S2),
            Markdown::new(DOCUMENT.to_owned())
                .text_selection(true)
                .frame(Frame::new().width(460.0)),
        ))
        .spacing(Space::S4)
        .find_scope(&find)
    });
    column(section(t!("markdown.document"), document))
}

pub fn page(id: &str) -> Option<Build> {
    Some(match id {
        "scrolling" => scrolling,
        "row-list" => row_list,
        "markdown" => markdown,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use crate::ui::pages::tests::Harness;
    use choscorui::core::SemanticAction;

    #[test]
    fn the_end_button_scrolls_to_the_last_row() {
        let mut harness = Harness::new("scrolling");
        harness.host.advance(1.0);
        harness.act("End", SemanticAction::Activate);
        for step in 0..40 {
            harness.host.advance(1.1 + f64::from(step) * 0.1);
            harness.host.layout();
            harness.host.paint();
        }
        assert!(harness.host.find("100% scrolled").is_some());
        assert_eq!(harness.host.take_errors(), Vec::new());
    }

    #[test]
    fn the_find_button_opens_the_find_bar() {
        let mut harness = Harness::new("markdown");
        assert!(harness.host.find("Next match").is_none());
        harness.act("Find in this document", SemanticAction::Activate);
        harness.host.layout();
        assert!(harness.host.find("Next match").is_some());
        assert_eq!(harness.host.take_errors(), Vec::new());
    }
}
