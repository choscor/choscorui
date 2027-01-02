use crate::harness::{Running, run};
use choscorui::controls::ShortcutModifiers;
use choscorui::core::{Color, Key, SemanticAction, SemanticRole};

const FORM: &str = r##"
return App(function()
	local sort, plan, tab = ui.state("Date"), ui.state("Free"), ui.state("One")
	local bold, marks, align = ui.state(false), ui.state({ "B" }), ui.state("Left")
	local span, turn, price = ui.state({ low = 2, high = 6 }), ui.state(90), ui.state(1.5)
	local code, color, keys = ui.state("12"), ui.state("#ff0000"), ui.state("")
	local day, days, time = ui.state("2026-10-12"), ui.state({ "2026-10-12", "2026-10-14" }), ui.state("09:30")
	local all = ui.state("mixed")
	return VStack({
		ui.ComboBox("Sort", sort, { "Name", "Date" }),
		ui.RadioGroup("Plan", plan, { "Free", "Pro" }),
		ui.Tabs("Pages", tab, { "One", "Two" }, function(name) return Text(`page {name}`) end),
		ui.ToggleButton("Bold", bold, { icon = "check" }),
		ui.ToggleGroup("Marks", marks, { "B", "I" }, { multiple = true }),
		ui.ToggleGroup("Align", align, { "Left", "Right" }),
		ui.RangeSlider("Span", span, { min = 0, max = 10, step = 2 }),
		ui.Dial("Turn", turn, { min = 0, max = 360, step = 10, wraps = true }),
		ui.NumberField("Price", price, { min = 0, max = 9, step = 0.5 }),
		ui.CodeField("Code", code, { length = 4 }),
		ui.ColorPicker("Color", color),
		ui.ShortcutField("Keys", keys),
		ui.DatePicker("Day", day),
		ui.Calendar("Days", days, { choose = "range" }),
		ui.TimeField("Time", time),
		ui.Checkbox("All", all),
		Text(function()
			return table.concat({
				sort.value, plan.value, tostring(bold.value), table.concat(marks.value, "+"), align.value,
				`{span.value.low}-{span.value.high}`, turn.value, price.value, code.value, color.value, keys.value,
				day.value, table.concat(days.value, "+"), time.value, tostring(all.value),
			}, "|")
		end),
	})
end, { height = 2400, width = 800 })"##;

fn perform(app: &mut Running, name: &str, action: SemanticAction, value: Option<&str>) {
    let node = app.node(name);
    assert!(
        app.host().perform(node, action, value),
        "{name}: {action:?}"
    );
    app.ui.update();
}

fn shown(app: &mut Running) -> String {
    app.texts().pop().expect("the summary")
}

#[test]
fn every_value_control_writes_to_its_state() {
    let mut app = run(FORM);
    app.assert_clean();
    for name in ["Pro", "Two", "Bold", "All"] {
        app.press(name);
    }
    for (name, value) in [
        ("Sort", "Name"),
        ("Align", "Right"),
        ("Code", "1234"),
        ("Color", "#00ff00"),
    ] {
        perform(&mut app, name, SemanticAction::SetValue, Some(value));
    }
    for name in ["Span", "Turn", "Price", "Time"] {
        perform(&mut app, name, SemanticAction::Increment, None);
    }
    app.press("2026-10-20");
    let keys = app.node("Keys");
    app.host().focus(Some(keys));
    app.press("Keys");
    let command = ShortcutModifiers {
        command: true,
        ..ShortcutModifiers::default()
    };
    app.key(Key::Character('k'), command);
    assert!(app.texts().contains(&"page Two".to_owned()));
    assert_eq!(
        shown(&mut app),
        "Name|Pro|true|B|Right|4-6|100|2|1234|#00FF00|cmd+k|2026-10-12|2026-10-12+2026-10-20|10:30|true"
    );
    app.assert_clean();
}

#[test]
fn value_controls_publish_their_role_and_value() {
    let mut app = run(FORM);
    for (name, role, value) in [
        ("Sort", SemanticRole::ComboBox, "Date"),
        ("Plan", SemanticRole::RadioGroup, "Free"),
        ("Pages", SemanticRole::TabList, "One"),
        ("Marks", SemanticRole::Group, "B"),
        ("Turn", SemanticRole::Slider, "90"),
        ("Price", SemanticRole::SpinButton, "1.5"),
        ("Color", SemanticRole::Group, "#FF0000"),
        ("Day", SemanticRole::Button, "2026-10-12"),
        ("All", SemanticRole::Checkbox, "mixed"),
    ] {
        let node = app.node(name);
        let semantic = app.host().semantic(node).expect("a semantic node");
        assert_eq!(semantic.role, role, "{name}");
        assert_eq!(semantic.value.as_deref(), Some(value), "{name}");
    }
}

#[test]
fn live_choices_change_the_control_and_keep_the_selection() {
    let mut app = run(r#"
return App(function()
	local names, tab = ui.state({ "One", "Two" }), ui.state("Two")
	local picked = ui.state(nil :: string?)
	return VStack({
		ui.Tabs("Pages", tab, names),
		ui.Picker("Pick", picked, names),
		Button("Add", function() names.value = { "Zero", "One", "Two" } end),
		Text(function() return `{tab.value} {picked.value}` end),
	})
end)"#);
    app.press("Add");
    assert_eq!(shown(&mut app), "Two nil");
    app.press("Zero");
    perform(&mut app, "Pick", SemanticAction::SetValue, Some("Zero"));
    assert_eq!(shown(&mut app), "Zero Zero");
    app.assert_clean();
}

#[test]
fn a_custom_combo_box_keeps_text_that_is_not_a_choice() {
    let mut app = run(r#"
return App(function()
	local city = ui.state("")
	return VStack({
		ui.ComboBox("City", city, { "Hue" }, { custom = true }),
		Text(function() return city.value end),
	})
end)"#);
    app.type_into("City", "Da Nang");
    app.key(Key::Enter, ShortcutModifiers::default());
    assert_eq!(shown(&mut app), "Da Nang");
    app.assert_clean();
}

#[test]
fn a_calendar_does_not_choose_a_day_outside_its_limits() {
    let mut app = run(r#"
return App(function()
	local days = ui.state({ "2026-10-12" })
	return VStack({
		ui.Calendar("Days", days, { choose = "several", min = "2026-10-10", max = "2026-10-20" }),
		Text(function() return table.concat(days.value, " ") end),
	})
end, { height = 600 })"#);
    app.press("2026-10-14");
    let (snapshot, _) = app.host().semantics();
    let late = snapshot
        .iter()
        .find(|entry| entry.node.name == "2026-10-21");
    let late = late.expect("the day is shown");
    let (id, part) = (late.id, late.part.expect("a day is a part"));
    app.host().perform_part(id, part, SemanticAction::Activate);
    app.ui.update();
    assert_eq!(shown(&mut app), "2026-10-12 2026-10-14");
    app.assert_clean();
}

#[test]
fn a_wrong_value_names_the_control_and_the_correction() {
    for (view, expected) in [
        (
            r#"ui.DatePicker("x", ui.state("12/10/2026"))"#,
            "DatePicker: \"12/10/2026\" is not a date; write it like \"2026-10-12\"",
        ),
        (
            r#"ui.TimeField("x", ui.state("noon"))"#,
            "TimeField: \"noon\" is not a time; write it like \"09:30\"",
        ),
        (
            r#"ui.TimeField("x", ui.state("2026-10-12"), { kind = "dateTime" })"#,
            "needs a date, a T, and a time, like \"2026-10-12T09:30\"",
        ),
        (
            r#"ui.RadioGroup("x", ui.state("c"), { "a", "b" })"#,
            "RadioGroup: the state must hold one of the choices",
        ),
        (
            r#"ui.RangeSlider("x", ui.state({ low = 1 }))"#,
            "RangeSlider: the high number is missing",
        ),
        (
            r#"ui.ColorPicker("x", ui.state("red"))"#,
            "ColorPicker: \"red\" is not a color; write #RGB, #RRGGBB or #RRGGBBAA",
        ),
        (
            r#"ui.Dial("x", ui.state(1), { min = 5, max = 5 })"#,
            "Dial: min (5) must be less than max (5), and step (1) must be more than 0",
        ),
        (
            r#"ui.Checkbox("x", ui.state("yes"))"#,
            "Checkbox: expected true, false, or \"mixed\"",
        ),
    ] {
        let app = run(&format!("return App(function() return {view} end)"));
        let errors = app.errors();
        assert!(
            errors.iter().any(|error| error.contains(expected)),
            "{view}: {errors:?}"
        );
    }
}

#[test]
fn a_theme_changes_each_part_of_the_value_controls() {
    let mut missing = Vec::new();
    let choices = "{ \"a\", \"b\" }";
    for (control, view, parts) in [
        (
            "ComboBox",
            format!("ui.ComboBox(\"x\", ui.state(\"a\"), {choices})"),
            &["value"][..],
        ),
        (
            "RadioGroup",
            format!("ui.RadioGroup(\"x\", ui.state(\"a\"), {choices})"),
            &["mark", "label"],
        ),
        (
            "Tabs",
            format!("ui.Tabs(\"x\", ui.state(\"a\"), {choices})"),
            &["tab"],
        ),
        (
            "ToggleGroup",
            format!("ui.ToggleGroup(\"x\", ui.state(\"a\"), {choices})"),
            &[],
        ),
        ("ToggleButton", "ui.ToggleButton(\"x\", ui.state(true))".to_owned(), &[]),
        ("Dial", "ui.Dial(\"x\", ui.state(50))".to_owned(), &["track", "fill", "thumb"]),
        ("CodeField", "ui.CodeField(\"x\", ui.state(\"1\"))".to_owned(), &[]),
        ("ColorPicker", "ui.ColorPicker(\"x\", ui.state(\"#fff\"))".to_owned(), &[]),
        (
            "Calendar",
            "ui.Calendar(\"x\", ui.state({ \"2026-10-12\", \"2026-10-15\" }), { choose = \"range\" })".to_owned(),
            &["caption", "weekday", "day", "range", "previous", "next"],
        ),
        ("DatePicker", "ui.DatePicker(\"x\", ui.state(nil))".to_owned(), &["placeholder"]),
        ("TextField", "ui.NumberField(\"x\", ui.state(1))".to_owned(), &[]),
        ("Slider", "ui.RangeSlider(\"x\", ui.state({ low = 1, high = 9 }))".to_owned(), &["fill", "thumb"]),
    ] {
        let mut styles = String::new();
        for (index, part) in parts.iter().enumerate() {
            let color = format!("#0102{:02x}", index + 1);
            styles += &format!("{part} = {{ background = \"{color}\", foreground = \"{color}\" }},");
        }
        let mut app = run(&format!(
            "local theme = ui.Theme({{ styles = {{ {control} = {{ background = \"#010200\", foreground = \"#010200\", parts = {{ {styles} }} }} }} }})
return App(function() return {view} end, {{ theme = theme }})"
        ));
        let painted = format!("{:?}", app.paint());
        for index in 0..=parts.len() {
            let color = Color::rgb8(1, 2, u8::try_from(index).expect("few parts"));
            let part = index.checked_sub(1).map_or("root", |index| parts[index]);
            if !painted.contains(&format!("{color:?}")) {
                missing.push(format!("{control}: {part}"));
            }
        }
        app.assert_clean();
    }
    assert!(missing.is_empty(), "{missing:?}");
}
