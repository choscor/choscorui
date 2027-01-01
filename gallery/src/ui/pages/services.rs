use crate::ui::page::{Build, PageCx, column, section, stateful};
use choscorui::compose::t;
use choscorui::compose::view::{
    AnyView, Binding, Button, Env, ForEach, HStack, HorizontalAlignment, ShareButton, State,
    Switch, Text, VStack, ViewExt,
};
use choscorui::controls::ButtonVariant;
use choscorui::core::{
    AlertRequest, AppFolder, Awake, DragFormat, DragItem, KeepAwake, ServiceError, Space,
    TextPreset, UserFolder, app_folder, user_folder,
};
use std::cell::RefCell;
use std::rc::Rc;

const APP: &str = "com.choscor.gallery";

fn rich() -> Vec<DragItem> {
    vec![
        DragItem::Text("ChoscorUI".to_owned()),
        DragItem::Html("<b>ChoscorUI</b>".to_owned()),
    ]
}

fn power(env: &Env) -> Result<String, ServiceError> {
    let power = env.services().power()?;
    let Some(charge) = power.charge else {
        return Ok(env.text("services.no_battery", &[]));
    };
    let charge = (charge * 100.0).round().to_string();
    let source = if power.on_battery {
        "services.on_battery"
    } else {
        "services.on_mains"
    };
    Ok(env.text(source, &[("charge", &charge)]))
}

fn ask(env: &Env) -> Result<String, ServiceError> {
    let text = |key: &str| env.text(key, &[]);
    let answers = [text("services.keep"), text("services.delete")];
    let request = AlertRequest::new(text("services.question"), answers.clone())
        .detail(text("services.detail"));
    let chosen = env.services().alert(&request)?;
    Ok(env.text("services.chosen", &[("answer", &answers[chosen])]))
}

fn copied(env: &Env) -> Result<String, ServiceError> {
    env.services().set_clipboard(&rich())?;
    let forms = env
        .services()
        .clipboard(&[DragFormat::Text, DragFormat::Html])?;
    Ok(env.text("services.copied", &[("forms", &forms.len().to_string())]))
}

fn awake(env: Env, last: State<String>, on: State<bool>) -> Binding<bool> {
    let held: Rc<RefCell<Option<KeepAwake>>> = Rc::default();
    Binding::new(
        move || on.get(),
        move |wanted| {
            held.take();
            on.set(false);
            if wanted {
                match env.services().keep_awake(Awake::Display, APP) {
                    Ok(awake) => {
                        held.replace(Some(awake));
                        on.set(true);
                    }
                    Err(error) => last.set(error.to_string()),
                }
            }
        },
    )
}

fn folders() -> Vec<(&'static str, String)> {
    [
        ("services.documents", user_folder(UserFolder::Documents)),
        ("services.downloads", user_folder(UserFolder::Downloads)),
        ("services.data", app_folder(AppFolder::Data, APP)),
        ("services.cache", app_folder(AppFolder::Cache, APP)),
    ]
    .into_iter()
    .filter_map(|(name, path)| Some((name, path?.display().to_string())))
    .collect()
}

fn services(_: &PageCx) -> AnyView {
    stateful(|cx| {
        let env = cx.env().clone();
        let (last, on) = (cx.state(env.text("printing.idle", &[])), cx.state(false));
        let button = |label, action: fn(&Env) -> Result<String, ServiceError>| {
            let env = env.clone();
            Button::new(t!(label), move || {
                last.set(action(&env).unwrap_or_else(|error| error.to_string()));
            })
            .variant(ButtonVariant::Outline)
        };
        let keys = env.clone();
        let unlock = Button::new(t!("services.unlock"), move || {
            let (texts, reason) = (keys.clone(), keys.text("services.reason", &[]));
            let asked = keys.services().authenticate(&reason, move |granted| {
                last.set(texts.text(
                    if granted {
                        "services.unlocked"
                    } else {
                        "services.locked"
                    },
                    &[],
                ));
            });
            if let Err(error) = asked {
                last.set(error.to_string());
            }
        })
        .variant(ButtonVariant::Outline);
        column((
            section(
                t!("services.actions"),
                HStack::new((
                    ShareButton::new(t!("services.share"), rich),
                    button("services.copy", copied),
                    button("services.ask", ask),
                    button("services.power", power),
                    unlock,
                ))
                .spacing(Space::S3),
            ),
            Switch::new(t!("services.awake"), awake(env.clone(), last, on)),
            Text::new(move || last.get()).text_style(TextPreset::Muted),
            section(
                t!("services.folders"),
                VStack::new(ForEach::new(
                    folders,
                    |(name, _)| *name,
                    |(name, path)| Text::new(t!(*name, path = path.clone())),
                ))
                .alignment(HorizontalAlignment::Leading)
                .spacing(Space::S1),
            ),
        ))
    })
}

pub fn page(id: &str) -> Option<Build> {
    (id == "services").then_some(services as Build)
}

#[cfg(test)]
mod tests {
    use crate::ui::pages::tests::Harness;
    use choscorui::core::SemanticAction;

    #[test]
    fn a_missing_service_says_so_on_the_page() {
        let mut harness = Harness::new("services");
        harness.act("Battery", SemanticAction::Activate);
        harness.node("this backend does not support power information");
        harness.act("Keep the screen on", SemanticAction::Activate);
        assert_eq!(harness.host.take_errors(), Vec::new());
    }
}
