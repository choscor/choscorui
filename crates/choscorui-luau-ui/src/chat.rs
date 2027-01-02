use crate::node::Node;
use crate::parse::{self, Parsed, field};
use choscorui::compose::view::{
    AnyView, Attachment, Binding, Cx, Env, Live, Marker, MessageScroller, Questionnaire,
    TextContent, View,
};
use choscorui::controls::{
    AttachmentMedia, AttachmentState, Avatar, Bubble, BubbleVariant, ControlMessage, ControlValue,
    MarkerVariant, Message, Question, QuestionnaireLabels,
};
use choscorui_luau::mlua::{self, IntoLua, Lua, Value};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

const BUBBLES: [(&str, BubbleVariant); 7] = [
    ("normal", BubbleVariant::Default),
    ("secondary", BubbleVariant::Secondary),
    ("muted", BubbleVariant::Muted),
    ("tinted", BubbleVariant::Tinted),
    ("outline", BubbleVariant::Outline),
    ("plain", BubbleVariant::Ghost),
    ("error", BubbleVariant::Destructive),
];

fn bubble(value: &Value) -> Parsed<Bubble> {
    let Value::Table(table) = value else {
        return parse::text(value).map(Bubble::new);
    };
    parse::only(table, &["text", "kind", "reactions"])?;
    let text = field(table, "text", parse::text)?.ok_or("the bubble needs a text")?;
    let kind = field(table, "kind", |value| parse::name("kind", value, &BUBBLES))?;
    let reactions = field(table, "reactions", parse::text)?.unwrap_or_default();
    Ok(Bubble::new(text)
        .with_variant(kind.unwrap_or_default())
        .with_reactions(reactions))
}

fn message(value: &Value) -> Parsed<Message> {
    let Value::Table(table) = value else {
        return Err("expected a message with an author and bubbles".to_owned());
    };
    parse::only(
        table,
        &["author", "bubbles", "initials", "header", "footer", "mine"],
    )?;
    let author = field(table, "author", parse::text)?.ok_or("the message needs an author")?;
    let bubbles = field(table, "bubbles", |value| parse::list(value, bubble))?
        .ok_or("the message needs a list of bubbles")?;
    let words = |name| field(table, name, parse::text).map(Option::unwrap_or_default);
    let mut message = Message::new(author.clone(), bubbles)
        .with_header(words("header")?)
        .with_footer(words("footer")?);
    if let Some(initials) = field(table, "initials", parse::text)? {
        message = message.with_avatar(Avatar::new(author, initials));
    }
    Ok(if field(table, "mine", parse::boolean)? == Some(true) {
        message.align_end()
    } else {
        message
    })
}

pub(crate) fn messages(node: &Node) -> AnyView {
    let messages = node
        .place
        .part("messages")
        .live(&node.get("messages"), Vec::new(), |value| {
            parse::list(value, message)
        });
    MessageScroller::new(node.label(), move |_: &Env| messages.get()).into_any()
}

pub(crate) fn marker(node: &Node) -> AnyView {
    let kinds = [
        ("normal", MarkerVariant::Default),
        ("border", MarkerVariant::Border),
        ("separator", MarkerVariant::Separator),
    ];
    let kind = node
        .optional("kind", |value| parse::name("kind", value, &kinds))
        .unwrap_or_default();
    let icon = node.optional("icon", parse::icon);
    Marker::new(node.label())
        .with(move |marker| {
            let marker = marker.with_variant(kind);
            match icon {
                Some(icon) => marker.with_icon(icon),
                None => marker,
            }
        })
        .into_any()
}

pub(crate) fn attachment(node: &Node) -> AnyView {
    let states = [
        ("idle", AttachmentState::Idle),
        ("uploading", AttachmentState::Uploading),
        ("processing", AttachmentState::Processing),
        ("error", AttachmentState::Error),
        ("done", AttachmentState::Done),
    ];
    let state = node.live_option("state", AttachmentState::Idle, move |value| {
        parse::name("state", value, &states)
    });
    let progress = node.live_option("progress", 0.0, parse::share);
    let detail = (!node.get("detail").is_nil()).then(|| node.words("detail"));
    let icon = node.optional("icon", parse::icon);
    let removed = node.handler::<()>("onRemove");
    let remove = removed
        .is_some()
        .then(|| node.words_or("remove", "choscorui.attachment.remove"));
    Attachment::new(node.label())
        .with_env(move |mut view, env| {
            if let Some(detail) = &detail {
                view = view.with_detail(detail.get().resolve(env));
            }
            if let Some(icon) = icon {
                view = view.with_media(AttachmentMedia::Icon(icon));
            }
            if let Some(state) = &state {
                view = view.with_state(state.get());
            }
            if let Some(progress) = &progress {
                view = view.with_progress(progress.get());
            }
            match &remove {
                Some(label) => view.with_remove(label.get().resolve(env)),
                None => view,
            }
        })
        .on_dismiss(move || {
            if let Some(removed) = &removed {
                removed(());
            }
        })
        .into_any()
}

#[derive(Clone)]
struct Asked {
    id: String,
    choices: Option<Vec<String>>,
    multiple: bool,
    question: Question,
}

fn asked(value: &Value) -> Parsed<Asked> {
    let Value::Table(table) = value else {
        return Err("expected a question with a title".to_owned());
    };
    parse::only(
        table,
        &[
            "id",
            "title",
            "choices",
            "multiple",
            "placeholder",
            "required",
        ],
    )?;
    let title = field(table, "title", parse::text)?.ok_or("the question needs a title")?;
    let choices = field(table, "choices", |value| parse::list(value, parse::text))?;
    let multiple = field(table, "multiple", parse::boolean)? == Some(true);
    let hint = field(table, "placeholder", parse::text)?.unwrap_or_default();
    let question = match &choices {
        Some(choices) if multiple => Question::multiple(title.clone(), choices.clone()),
        Some(choices) => Question::choice(title.clone(), choices.clone()),
        None => Question::freeform(title.clone(), hint),
    };
    let required = field(table, "required", parse::boolean)? == Some(true);
    Ok(Asked {
        id: field(table, "id", parse::text)?.unwrap_or(title),
        choices,
        multiple,
        question: if required {
            question.required()
        } else {
            question
        },
    })
}

enum Answer {
    One(String),
    Several(Vec<String>),
}

impl IntoLua for Answer {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        match self {
            Self::One(text) => text.into_lua(lua),
            Self::Several(texts) => texts.into_lua(lua),
        }
    }
}

fn answer(asked: &Asked, value: &ControlValue) -> Option<Answer> {
    match (&asked.choices, value) {
        (Some(choices), ControlValue::Indices(chosen)) => {
            let mut chosen: Vec<_> = chosen
                .iter()
                .filter_map(|index| choices.get(*index).cloned())
                .collect();
            if chosen.is_empty() {
                None
            } else if asked.multiple {
                Some(Answer::Several(chosen))
            } else {
                chosen.pop().map(Answer::One)
            }
        }
        (None, ControlValue::Text(text)) if !text.trim().is_empty() => {
            Some(Answer::One(text.clone()))
        }
        _ => None,
    }
}

struct Survey {
    name: Live<TextContent>,
    asked: Rc<Vec<Asked>>,
    submit: Rc<dyn Fn(HashMap<String, Answer>)>,
}

impl View for Survey {
    fn mount(self, cx: &mut Cx) {
        let at: Binding<usize> = cx.state(0).binding();
        let current = Cell::new(0);
        let values: RefCell<BTreeMap<usize, ControlValue>> = RefCell::default();
        let (asked, submit) = (self.asked.clone(), self.submit);
        let questions: Vec<_> = self
            .asked
            .iter()
            .map(|asked| asked.question.clone())
            .collect();
        let labels = |env: &Env| {
            let strings = env.localizer();
            let text = |key| strings.message(key, &[]);
            QuestionnaireLabels {
                previous: text("choscorui.page.previous"),
                skip: text("choscorui.question.skip"),
                next: text("choscorui.page.next"),
                submit: text("choscorui.question.submit"),
                required: text("choscorui.question.required"),
            }
        };
        Questionnaire::new(self.name, questions, labels, at)
            .with_env(|view, env| {
                let strings = env.localizer();
                view.with_progress(move |index, count| {
                    let (index, count) = (index.to_string(), count.to_string());
                    let values = [("index", index.as_str()), ("count", count.as_str())];
                    strings.message("choscorui.question.position", &values)
                })
            })
            .on_message(move |message| match message {
                ControlMessage::Changed(ControlValue::Index(Some(index))) => current.set(*index),
                ControlMessage::Changed(value) => {
                    values.borrow_mut().insert(current.get(), value.clone());
                }
                ControlMessage::Activated => {
                    let values = values.borrow();
                    let given = values.iter().filter_map(|(index, value)| {
                        let asked = asked.get(*index)?;
                        Some((asked.id.clone(), answer(asked, value)?))
                    });
                    submit(given.collect());
                }
                _ => {}
            })
            .mount(cx);
    }
}

pub(crate) fn questions(node: &Node) -> Option<AnyView> {
    let asked = node.optional("questions", |value| parse::list(value, asked))?;
    if asked.is_empty() {
        node.place.report("give at least one question");
        return None;
    }
    let survey = Survey {
        name: node.label(),
        asked: Rc::new(asked),
        submit: node.handler("action")?,
    };
    Some(survey.into_any())
}
