use crate::node::build;
use crate::parse::{self, Parsed, field};
use crate::script::{Phase, Script};
use choscorui::compose::view::{Printer, View};
use choscorui::core::{Insets, PageSetup};
use choscorui_luau::mlua::{Function, Table, Value};
use std::rc::Rc;

const PAPERS: [(&str, PageSetup); 2] = [("a4", PageSetup::A4), ("letter", PageSetup::LETTER)];

pub(crate) struct Paper {
    title: String,
    setup: PageSetup,
    content: Function,
    header: Option<Function>,
    footer: Option<Function>,
}

fn margins(value: &Value) -> Parsed<Insets> {
    let Value::Table(table) = value else {
        return parse::length(value).map(Insets::all);
    };
    parse::only(table, &["left", "top", "right", "bottom"])?;
    let side = |name| field(table, name, parse::length).map(Option::unwrap_or_default);
    Ok(Insets {
        left: side("left")?,
        top: side("top")?,
        right: side("right")?,
        bottom: side("bottom")?,
    })
}

impl Paper {
    pub fn parse(options: &Table) -> Parsed<Self> {
        parse::only(
            options,
            &[
                "title",
                "content",
                "header",
                "footer",
                "paper",
                "landscape",
                "margins",
            ],
        )?;
        let mut setup = field(options, "paper", |value| {
            parse::name("paper", value, &PAPERS)
        })?
        .unwrap_or_default();
        if field(options, "landscape", parse::boolean)? == Some(true) {
            setup = setup.landscape();
        }
        if let Some(margins) = field(options, "margins", margins)? {
            setup = setup.margins(margins);
        }
        Ok(Self {
            title: field(options, "title", parse::text)?.unwrap_or_default(),
            setup,
            content: field(options, "content", parse::function)?
                .ok_or("give the content as a function that returns a view")?,
            header: field(options, "header", parse::function)?,
            footer: field(options, "footer", parse::function)?,
        })
    }

    pub fn on(self, printer: Printer, script: &Rc<Script>) -> (Printer, impl View + use<>) {
        let mut printer = printer.title(self.title).page(self.setup);
        let margin = |body: Function| {
            let script = script.clone();
            move |page: usize, pages: usize| build(&script, Phase::Build, &body, (page, pages))
        };
        if let Some(header) = self.header {
            printer = printer.header(margin(header));
        }
        if let Some(footer) = self.footer {
            printer = printer.footer(margin(footer));
        }
        (printer, build(script, Phase::Build, &self.content, ()))
    }
}
