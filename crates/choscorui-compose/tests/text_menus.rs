use choscorui_compose::Runtime;
use choscorui_compose::view::{Cx, Env, MenuChoice, Textarea, View, ViewExt, ViewHost};
use choscorui_controls::{EstimatedText, ShortcutModifiers};
use choscorui_core::{
    BaseColor, ColorScheme, DesignTokens, DisplayCommand, PointerButton, PointerEvent, Size,
};
use std::rc::Rc;

const NONE: ShortcutModifiers = ShortcutModifiers {
    shift: false,
    control: false,
    option: false,
    command: false,
};

fn labels(view: impl View) -> Vec<String> {
    let mut host = ViewHost::new(
        Size::new(400.0, 400.0),
        DesignTokens::new(BaseColor::default(), ColorScheme::Light),
        Env::default(),
        Runtime::new(),
        Rc::new(EstimatedText),
    );
    host.mount(view);
    host.layout();
    host.paint();
    let node = host.find("Notes").unwrap();
    let position = host.tree().bounds(node).unwrap().center();
    let button = PointerButton::Secondary;
    host.pointer(PointerEvent::Down { position, button }, NONE);
    host.pointer(PointerEvent::Up { position, button }, NONE);
    host.layout();
    host.advance(10.0);
    let list = host.paint();
    list.commands()
        .iter()
        .filter_map(|command| match command {
            DisplayCommand::DrawText { text, .. } => Some(text.clone()),
            _ => None,
        })
        .filter(|text| text != "hello")
        .collect()
}

struct Notes(Option<&'static str>);

impl View for Notes {
    fn body(&self, cx: &mut Cx) -> impl View {
        let text = cx.state("hello".to_owned());
        let notes = Textarea::new("Notes", text.binding());
        match self.0 {
            Some(label) => notes
                .context_menu(vec![MenuChoice::action(label, || {})])
                .into_any(),
            None => notes.into_any(),
        }
    }
}

#[test]
fn text_has_an_edit_menu_until_the_app_gives_its_own() {
    assert_eq!(labels(Notes(None)), ["Cut", "Copy", "Paste", "Select All"]);
    assert_eq!(labels(Notes(Some("Translate"))), ["Translate"]);
}
