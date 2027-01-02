use crate::harness::run;
use choscorui::core::SemanticAction;

#[test]
fn a_conversation_shows_new_messages() {
    let mut app = run(r#"
local messages = ui.state({ { author = "Ana", initials = "A", bubbles = { "Hello" } } })
return App(function()
	return VStack({
		ui.Messages("Chat", messages):frame({ width = 300, height = 300 }),
		ui.Marker("Today", { kind = "separator" }),
		Button("Send", function()
			messages:update(function(draft)
				table.insert(draft, { author = "Me", mine = true, bubbles = { { text = "Good morning", kind = "tinted", reactions = "+1" } } })
			end)
		end),
	})
end)"#);
    let said = |app: &mut crate::harness::Running, text: &str| {
        app.host().advance(0.1);
        let (snapshot, _) = app.host().semantics();
        snapshot.iter().any(|entry| {
            let node = &entry.node;
            let value = node.value.as_deref().unwrap_or_default();
            [&node.name, &node.description, value]
                .iter()
                .any(|words| words.contains(text))
        })
    };
    assert!(said(&mut app, "Hello") && said(&mut app, "Today"));
    assert!(!said(&mut app, "Good morning"));
    app.press("Send");
    assert!(said(&mut app, "Hello") && said(&mut app, "Good morning"));
    app.assert_clean();
}

#[test]
fn an_attachment_can_be_removed() {
    let mut app = run(r#"
local state, log = ui.state("uploading"), ui.state("here")
return App(function()
	return VStack({
		ui.Attachment("photo.png", { detail = "2 MB", state = state, progress = 0.5, onRemove = function() log.value = "gone" end }),
		Button("Finish", function() state.value = "done" end),
		Text(function() return log.value end),
	})
end)"#);
    app.press("Finish");
    let file = app.node("photo.png");
    app.host().perform(file, SemanticAction::Dismiss, None);
    app.ui.update();
    assert_eq!(app.texts().last().map(String::as_str), Some("gone"));
    app.assert_clean();
}

#[test]
fn questions_give_their_answers_by_id_at_the_end() {
    let mut app = run(r#"
local log = ui.state("")
return App(function()
	return VStack({
		ui.Questions("Survey", {
			{ id = "plan", title = "Which plan?", choices = { "Free", "Pro" }, required = true },
			{ id = "parts", title = "Which parts?", choices = { "Speed", "Price", "Looks" }, multiple = true },
			{ id = "why", title = "Why?", placeholder = "Type here" },
		}, function(answers)
			log.value = `{answers.plan} {table.concat(answers.parts :: any, "+")} {answers.why}`
		end),
		Text(function() return log.value end),
	})
end)"#);
    app.press("Next");
    app.press("Pro");
    app.press("Next");
    app.press("Looks");
    app.press("Speed");
    app.press("Next");
    app.press("Skip");
    assert_eq!(
        app.texts().last().map(String::as_str),
        Some("Pro Speed+Looks nil")
    );
    app.assert_clean();
}
