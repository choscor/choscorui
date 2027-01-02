use crate::desktop::openable;
use crate::node::Node;
use crate::parse::{self, Parsed, field, kind_of};
use choscorui::compose::view::{
    AnyView, Cx, FindBar, HorizontalAlignment, ImageFit, ImageSource, ImageView, Markdown,
    RichText, VStack, View, ViewExt,
};
use choscorui::controls::ShortcutModifiers;
use choscorui::core::{ImageSampling, Key, RichDocument, SpanFormat};
use choscorui_luau::mlua::Value;
use std::path::{Path, PathBuf};

pub(crate) fn readable(root: &Path, value: &Value) -> Parsed<(String, PathBuf)> {
    let name = parse::text(value)?;
    let path = root.join(&name);
    if !path.is_file() {
        return Err(format!(
            "no file is at {name}; a path starts at the folder of the app"
        ));
    }
    Ok((name, path))
}

fn source(root: &Path, value: &Value) -> Parsed<ImageSource> {
    let Value::Table(table) = value else {
        return readable(root, value).map(|(_, path)| ImageSource::file(path));
    };
    parse::only(table, &["bytes"])?;
    let bytes = field(table, "bytes", |value| match value {
        Value::String(bytes) => Ok(bytes.as_bytes().to_vec()),
        Value::Buffer(bytes) => Ok(bytes.to_vec()),
        value => Err(format!(
            "expected a string or a buffer, got a {}",
            kind_of(value)
        )),
    })?;
    bytes
        .map(ImageSource::bytes)
        .ok_or_else(|| "expected a path or { bytes = ... }".to_owned())
}

pub(crate) fn image(node: &Node) -> AnyView {
    let place = &node.place;
    let root = place.script.root.clone();
    let source = place.part("source").live(
        &node.get("source"),
        ImageSource::file(PathBuf::new()),
        move |value| source(&root, value),
    );
    let mut image = ImageView::new(source, node.label());
    let fits = [
        ("natural", ImageFit::Natural),
        ("contain", ImageFit::Contain),
        ("cover", ImageFit::Cover),
        ("stretch", ImageFit::Stretch),
    ];
    if let Some(fit) = node.optional("fit", |value| parse::name("fit", value, &fits)) {
        image = image.fit(fit);
    }
    if node.optional("pixelated", parse::boolean) == Some(true) {
        image = image.sampling(ImageSampling::Nearest);
    }
    if let Some(scale) = node.optional("pixelsPerPoint", parse::length) {
        image = image.pixels_per_point(scale);
    }
    if let Some(loaded) = node.handler::<Option<String>>("onLoad") {
        image = image.on_load(move |result| loaded(result.err()));
    }
    image.into_any()
}

pub(crate) fn markdown(node: &Node) -> AnyView {
    let text = node
        .place
        .part("text")
        .live(&node.get("text"), String::new(), parse::text);
    let mut markdown = Markdown::new(text);
    if let Some(open) = node.handler::<String>("onLink") {
        markdown = markdown.on_link(move |link| open(link.to_owned()));
    }
    markdown.into_any()
}

fn part(value: &Value, any_link: bool) -> Parsed<(String, SpanFormat)> {
    let Value::Table(table) = value else {
        return parse::text(value).map(|text| (text, SpanFormat::default()));
    };
    parse::only(
        table,
        &[
            "text",
            "bold",
            "italic",
            "underline",
            "strikethrough",
            "code",
            "color",
            "link",
        ],
    )?;
    let on = |name| field(table, name, parse::boolean).map(|on| on == Some(true));
    let format = SpanFormat {
        bold: on("bold")?,
        italic: on("italic")?,
        underline: on("underline")?,
        strikethrough: on("strikethrough")?,
        code: on("code")?,
        color: field(table, "color", |color| parse::hex(&parse::text(color)?))?,
        link: field(table, "link", |link| {
            let link = parse::text(link)?;
            if !any_link {
                openable(&link).map_err(|fault| fault.message)?;
            }
            Ok(link)
        })?,
    };
    let text = field(table, "text", parse::text)?.ok_or("the part needs a text")?;
    Ok((text, format))
}

pub(crate) fn rich_text(node: &Node) -> AnyView {
    let open = node.handler::<String>("onLink");
    let any_link = open.is_some();
    let parts =
        node.place
            .part("parts")
            .live(&node.get("parts"), RichDocument::new(), move |value| {
                let mut document = RichDocument::new();
                for (text, format) in parse::list(value, |value| part(value, any_link))? {
                    document
                        .insert(document.end(), &text, Some(&format))
                        .map_err(|error| error.to_string())?;
                }
                Ok(document)
            });
    let text = RichText::new(parts);
    match open {
        Some(open) => text.on_link(move |link| open(link.to_owned())).into_any(),
        None => text.into_any(),
    }
}

pub(crate) struct Findable(pub AnyView);

impl View for Findable {
    fn mount(self, cx: &mut Cx) {
        let find = cx.text_find();
        let open = find.clone();
        let command = ShortcutModifiers {
            command: true,
            ..ShortcutModifiers::default()
        };
        VStack::new((FindBar::new(&find), self.0))
            .alignment(HorizontalAlignment::Fill)
            .find_scope(&find)
            .keyboard_shortcut(Key::Character('f'), command, move || open.open())
            .mount(cx);
    }
}
