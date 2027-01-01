use crate::ui::page::{Build, PageCx, column, section, stateful};
use choscorui::compose::t;
use choscorui::compose::view::{
    AnyView, Branch, Button, Cx, ForEach, Frame, HStack, HorizontalAlignment, NavigationStack,
    Navigator, PageBreak, Screen, State, Text, VStack, Video, View, ViewExt,
};
use choscorui::controls::ButtonVariant;
use choscorui::core::{ColorRole, MediaSource, PageSetup, Space, TextPreset};

const LINES: i64 = 60;

struct Chapters(i64);

impl View for Chapters {
    fn body(&self, cx: &mut Cx) -> impl View {
        let navigator = cx.env().value::<Navigator<i64>>().copied();
        let next = self.0 * 10 + 1;
        VStack::new(ForEach::new(
            move || (next..next + 3).collect::<Vec<_>>(),
            |chapter: &i64| *chapter,
            move |chapter: &i64| {
                let chapter = *chapter;
                Button::new(t!("screens.chapter", number = chapter), move || {
                    if let Some(navigator) = navigator {
                        navigator.push(chapter);
                    }
                })
                .variant(ButtonVariant::Outline)
            },
        ))
        .alignment(HorizontalAlignment::Leading)
        .spacing(Space::S2)
        .padding(Space::S3)
    }
}

fn screens(_: &PageCx) -> AnyView {
    stateful(|cx| {
        let path = cx.state(Vec::<i64>::new());
        NavigationStack::new(
            path.binding(),
            Screen::new(t!("screens.library"), Chapters(0)),
            |chapter: &i64| {
                Screen::new(t!("screens.chapter", number = *chapter), Chapters(*chapter))
            },
        )
        .frame(Frame::size(460.0, 360.0))
        .border(ColorRole::Border, 1.0)
        .corner_radius(12.0)
    })
}

fn report() -> impl View {
    VStack::new((
        Text::new(t!("printing.report")).text_style(TextPreset::H2),
        VStack::new(ForEach::new(
            || (1..=LINES).collect::<Vec<_>>(),
            |line: &i64| *line,
            |line: &i64| Text::new(t!("printing.line", number = *line)).keep_together(),
        ))
        .spacing(Space::S2),
        PageBreak,
        Text::new(t!("printing.end")),
    ))
    .alignment(HorizontalAlignment::Leading)
    .spacing(Space::S4)
}

fn printing(_: &PageCx) -> AnyView {
    stateful(|cx| {
        let env = cx.env().clone();
        let result = cx.state(env.text("printing.idle", &[]));
        let printer = cx
            .printer()
            .title(env.text("printing.report", &[]))
            .page(PageSetup::A4)
            .footer(|page, pages| {
                Text::new(t!("printing.footer", page = page, pages = pages))
                    .text_style(TextPreset::Small)
            });
        let show = move |outcome: Result<String, String>| {
            result.set(outcome.unwrap_or_else(|error| error));
        };
        let (paper, count, texts) = (printer.clone(), printer, env.clone());
        column((
            section(
                t!("printing.actions"),
                HStack::new((
                    Button::new(t!("printing.print"), move || {
                        if let Err(error) = paper.print(report()) {
                            show(Err(error.to_string()));
                        }
                    }),
                    Button::new(t!("printing.count"), move || {
                        show(match count.job(report()) {
                            Ok(job) => {
                                let pages = job.pages.len().to_string();
                                Ok(texts.text("printing.pages", &[("pages", &pages)]))
                            }
                            Err(error) => Err(error.to_string()),
                        });
                    })
                    .variant(ButtonVariant::Outline),
                )),
            ),
            Text::new(move || result.get()).text_style(TextPreset::Muted),
            section(t!("printing.preview"), report()),
        ))
    })
}

fn stage(cx: &mut Cx, source: MediaSource) -> impl View + use<> {
    let media = cx.media(source);
    let (shown, toggled) = (media.clone(), media.clone());
    VStack::new((
        Video::new(&media, t!("page.player"))
            .controls(true)
            .frame(Frame::size(480.0, 270.0)),
        HStack::new((
            Button::new(t!("player.toggle"), move || toggled.toggle()),
            Text::new(t!(
                "player.time",
                seconds = move || shown.status().position as i64
            )),
        )),
    ))
}

fn player(_: &PageCx) -> AnyView {
    stateful(|cx| {
        let choosing = cx.state(false);
        let film: State<Option<MediaSource>> = cx.state(None);
        VStack::new((
            Button::new(t!("player.choose"), move || choosing.set(true)).file_importer(
                choosing.binding(),
                &["mp4", "mov", "m4a", "mp3"],
                move |chosen| {
                    if let Some(path) = chosen.ok().and_then(|paths| paths.into_iter().next()) {
                        film.set(Some(MediaSource::File(path)));
                    }
                },
            ),
            Branch::new(
                move || film.get(),
                |film: &Option<MediaSource>| match film.clone() {
                    Some(source) => stateful(move |cx| stage(cx, source.clone())),
                    None => Text::new(t!("player.empty"))
                        .text_style(TextPreset::Muted)
                        .into_any(),
                },
            ),
        ))
        .spacing(Space::S4)
    })
}

pub fn page(id: &str) -> Option<Build> {
    Some(match id {
        "screens" => screens,
        "printing" => printing,
        "player" => player,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use crate::ui::pages::tests::Harness;
    use choscorui::core::SemanticAction;

    #[test]
    fn chapters_open_and_close() {
        let mut harness = Harness::new("screens");
        harness.act("Chapter 2", SemanticAction::Activate);
        harness.act("Chapter 21", SemanticAction::Activate);
        harness.node("Chapter 211");
        assert_eq!(harness.host.take_errors(), Vec::new());
    }

    #[test]
    fn the_report_fills_more_than_one_page() {
        let mut harness = Harness::new("printing");
        harness.act("Count the pages", SemanticAction::Activate);
        harness.node("The report has 4 pages");
    }
}
