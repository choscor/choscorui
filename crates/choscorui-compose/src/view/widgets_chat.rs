use super::configured::Configured;
use super::env::Env;
use super::state::{Binding, IntoLive};
use super::text::TextContent;
use super::widgets::{Items, as_position, label, text, to_position};
use choscorui_controls as controls;
use choscorui_controls::{Bubble, ControlKind, Question, QuestionnaireLabels};
use choscorui_controls::{ControlMessage, ControlValue, CustomControl};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub type Message = Configured<controls::Message>;

impl Configured<controls::Message> {
    pub fn new<M>(author: impl IntoLive<TextContent, M>, bubbles: impl Items<Bubble>) -> Self {
        let author = label(author);
        Configured::custom(ControlKind::Message, move |env| {
            controls::Message::new(text(&author, env), bubbles.items(env))
        })
    }
}

pub type MessageScroller = Configured<controls::MessageScroller>;

impl Configured<controls::MessageScroller> {
    pub fn new<M>(
        name: impl IntoLive<TextContent, M>,
        messages: impl Items<controls::Message>,
    ) -> Self {
        let name = label(name);
        let kept = Kept::default();
        Configured::custom(ControlKind::MessageScroller, move |env| {
            let conversation = kept.conversation(env.locale().tag(), messages.items(env));
            controls::MessageScroller::new(text(&name, env), conversation)
        })
    }
}

#[derive(Default)]
struct Kept(RefCell<Option<(String, controls::Conversation, Option<controls::Message>)>>);

impl Kept {
    fn conversation(
        &self,
        locale: String,
        messages: Vec<controls::Message>,
    ) -> controls::Conversation {
        let mut kept = self.0.borrow_mut();
        let sent = match &*kept {
            Some((tag, conversation, last)) if *tag == locale => {
                let count = conversation.len();
                let same = count <= messages.len()
                    && last.as_ref() == count.checked_sub(1).and_then(|at| messages.get(at));
                same.then(|| (conversation.clone(), count))
            }
            _ => None,
        };
        let (conversation, count) = sent.unwrap_or_default();
        let last = messages.last().cloned();
        for message in messages.into_iter().skip(count) {
            conversation.push(message);
        }
        *kept = Some((locale, conversation.clone(), last));
        conversation
    }
}

pub type Questionnaire = Configured<controls::Questionnaire>;

impl Configured<controls::Questionnaire> {
    pub fn new<M>(
        name: impl IntoLive<TextContent, M>,
        questions: impl Items<Question>,
        labels: impl Fn(&Env) -> QuestionnaireLabels + 'static,
        current: Binding<usize>,
    ) -> Self {
        let name = label(name);
        let answers = Rc::new(Answers::default());
        let record = answers.clone();
        Configured::custom(ControlKind::Questionnaire, move |env| {
            let mut control =
                controls::Questionnaire::new(text(&name, env), questions.items(env), labels(env));
            answers.restore(&mut control);
            control
        })
        .on_message(move |message| record.record(message))
        .bind(current, to_position, as_position)
    }
}

#[derive(Default)]
struct Answers {
    current: Cell<usize>,
    values: RefCell<Vec<(usize, ControlValue)>>,
}

impl Answers {
    fn record(&self, message: &ControlMessage) {
        let ControlMessage::Changed(value) = message else {
            return;
        };
        match value {
            ControlValue::Index(Some(question)) => self.current.set(*question),
            ControlValue::Indices(_) | ControlValue::Text(_) => {
                let current = self.current.get();
                let mut values = self.values.borrow_mut();
                values.retain(|(question, _)| *question != current);
                values.push((current, value.clone()));
            }
            _ => {}
        }
    }

    fn restore(&self, control: &mut controls::Questionnaire) {
        for (question, value) in self.values.borrow().iter() {
            control.set_value(&ControlValue::Index(Some(*question)));
            control.set_value(value);
        }
        control.set_value(&ControlValue::Index(Some(self.current.get())));
    }
}
