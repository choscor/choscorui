use crate::harness::run;
use choscorui::controls::ShortcutModifiers;
use choscorui::core::{
    DragEvent, DragFormat, DragItem, DragOperation, DragOperations, GestureEvent, SemanticAction,
};

#[test]
fn gestures_give_luau_their_values() {
    let mut app = run(r#"
return App(function()
	local log = ui.state("")
	local function say(text) log.value = text end
	return VStack({
		Text("Tap"):onTap(function(tap) say(`tap {tap.shift}`) end),
		Text("Drag"):onDrag(function(drag) say(`{drag.phase} {drag.dx} {drag.dy}`) end),
		Text("Turn"):onRotate(function(degrees) say(`turn {math.round(degrees)}`) end)
			:onMagnify(function(scale) say(`zoom {scale}`) end),
		Text(function() return log.value end),
	})
end)"#);
    let at = app.center("Tap");
    app.drag_by(at, 0.0, 0.0);
    assert_eq!(app.texts().last().map(String::as_str), Some("tap false"));
    let at = app.center("Drag");
    app.drag_by(at, 30.0, 10.0);
    assert_eq!(app.texts().last().map(String::as_str), Some("ended 30 10"));
    let position = app.center("Turn");
    for (event, said) in [
        (
            GestureEvent::Rotate {
                position,
                radians: std::f64::consts::FRAC_PI_2,
            },
            "turn 90",
        ),
        (
            GestureEvent::Magnify {
                position,
                scale: 0.5,
            },
            "zoom 0.5",
        ),
    ] {
        app.host().gesture(event, ShortcutModifiers::default());
        app.ui.update();
        assert_eq!(app.texts().last().map(String::as_str), Some(said));
    }
    app.assert_clean();
}

#[test]
fn a_drop_reports_what_it_holds_and_when_it_is_over() {
    let mut app = run(r#"
return App(function()
	local got, over = ui.state("none"), ui.state(false)
	return VStack({
		Text("Here"):onDrop({ "text", "files" }, function(drop)
			got.value = drop.text or table.concat(drop.files, ",")
		end, over),
		Text(function() return `{got.value} {over.value}` end),
	})
end)"#);
    let position = app.center("Here");
    let enter = |format| DragEvent::Enter {
        position,
        formats: vec![format],
        allowed: DragOperations::ALL,
    };
    assert!(!app.host().drag(enter(DragFormat::Image)));
    for (item, said) in [
        (DragItem::Text("hi".to_owned()), "hi false"),
        (
            DragItem::Files(vec!["/a.txt".into(), "/b.txt".into()]),
            "/a.txt,/b.txt false",
        ),
    ] {
        assert!(app.host().drag(enter(item.format())));
        app.ui.update();
        assert!(app.texts()[1].ends_with("true"));
        assert!(app.host().drag(DragEvent::Drop {
            position,
            items: vec![item],
            operation: DragOperation::Copy,
        }));
        app.ui.update();
        assert_eq!(app.texts()[1], said);
    }
    app.assert_clean();
}

#[test]
fn a_context_menu_follows_its_states_and_runs_its_actions() {
    let mut app = run(r#"
return App(function()
	local copied, locked, loud = ui.state(0), ui.state(false), ui.state(false)
	return VStack({
		Button("Target", function() end):contextMenu(function()
			return {
				{ label = `Copy {copied.value}`, action = function() copied.value += 1 end, disabled = locked },
				"divider",
				{ label = "Loud", checked = loud },
			}
		end),
		Text(function() return `{copied.value} {loud.value}` end),
	})
end)"#);
    for (item, said) in [
        ("Copy 0", "1 false"),
        ("Copy 1", "2 false"),
        ("Loud", "2 true"),
    ] {
        let target = app.node("Target");
        assert!(app.host().perform(target, SemanticAction::ShowMenu, None));
        app.ui.update();
        app.press(item);
        assert_eq!(app.texts().last().map(String::as_str), Some(said));
    }
    app.assert_clean();
}

#[test]
fn an_animation_moves_a_value_over_time() {
    let mut app = run(r##"
return App(function()
	local faded = ui.state(false)
	return VStack({
		Button("Fade", function() faded.value = true end),
		Text("Ghost"):background("#102030")
			:opacity(function() return if faded.value then 0 else 1 end)
			:animation({ curve = "linear", duration = 1 }),
	})
end)"##);
    app.host().advance(0.0);
    let solid = app.paint();
    app.press("Fade");
    app.host().advance(0.0);
    app.host().advance(0.5);
    let half = app.paint();
    app.host().advance(2.0);
    let gone = app.paint();
    assert_ne!(solid, half);
    assert_ne!(half, gone);
    assert!(!app.host().advance(2.1));
    app.key(choscorui::core::Key::Tab, ShortcutModifiers::default());
    app.assert_clean();
}
