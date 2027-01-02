use crate::harness::run;
use choscorui::controls::ShortcutModifiers;
use choscorui::core::{AnnouncementPriority, Key, PointerEvent, SemanticRole};

const CARD: &str = r#"
local log = ui.state("")
local function say(text) return function() log.value ..= text end end
return App(function()
	local card = VStack({ Text("Card") })
		:focusable()
		:accessibilityRole("button")
		:accessibilityLabel("Open")
		:accessibilityBusy(function() return log.value ~= "" end)
		:onKey("space", say("space "))
		:onPointerMove(function(at) log.value ..= if at then `{at.x} ` else "out " end)
	return VStack({
		card,
		Text(function() return log.value end),
		Button("Say", function() ui.announce("Saved", true) end),
	})
end)"#;

#[test]
fn a_view_of_your_own_takes_keys_the_pointer_and_a_role() {
    let mut app = run(CARD);
    let (snapshot, _) = app.host().semantics();
    let card = snapshot.iter().find(|entry| entry.node.name == "Open");
    let card = card.expect("the card");
    assert_eq!(card.node.role, SemanticRole::Button);
    assert!(!card.node.state.busy);
    let (id, origin) = (card.id, card.bounds.origin);
    app.host().focus(Some(id));
    app.key(Key::Space, ShortcutModifiers::default());
    assert!(
        app.texts().contains(&"space ".to_owned()),
        "{:?}",
        app.texts()
    );
    for (x, y) in [(5.0, 5.0), (5.0, 300.0)] {
        let position = choscorui::core::Point::new(origin.x + x, origin.y + y);
        let none = ShortcutModifiers::default();
        app.host().pointer(PointerEvent::Move { position }, none);
    }
    app.ui.update();
    assert!(
        app.texts().contains(&"space 5 out ".to_owned()),
        "{:?}",
        app.texts()
    );
    let (snapshot, _) = app.host().semantics();
    assert!(
        snapshot
            .iter()
            .any(|entry| entry.node.name == "Open" && entry.node.state.busy)
    );
    app.press("Say");
    assert_eq!(
        app.host().take_announcements(),
        [("Saved".to_owned(), AnnouncementPriority::High)]
    );
    app.assert_clean();
}

#[test]
fn a_change_can_animate_and_say_when_it_ends() {
    let mut app = run(r#"
local wide, log = ui.state(false), ui.state("")
return App(function()
	return VStack({
		Text("Box"):opacity(function() return if wide.value then 1 else 0.5 end),
		Text(function() return log.value end),
		Button("Go", function()
			ui.animate({ curve = "linear", duration = 1 }, function() wide.value = true end, function() log.value = "done" end)
		end),
		Button("Wrong", function() ui.animate("wobbly", print) end),
	})
end)"#);
    app.press("Go");
    app.host().advance(0.0);
    app.host().advance(0.5);
    app.ui.update();
    assert!(
        !app.texts().contains(&"done".to_owned()),
        "the change still runs"
    );
    app.host().advance(2.0);
    app.ui.update();
    app.ui.update();
    assert!(
        app.texts().contains(&"done".to_owned()),
        "{:?}",
        app.texts()
    );
    app.assert_clean();
    app.press("Wrong");
    assert!(app.errors()[0].contains("ui.animate"), "{:?}", app.errors());
}
