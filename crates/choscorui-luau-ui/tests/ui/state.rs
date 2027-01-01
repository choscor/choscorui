use crate::harness::run;

#[test]
fn a_button_changes_a_state_and_the_text_follows() {
    let mut app = run(r#"
return App(function()
	local count = ui.state(0)
	return VStack({
		Text(function() return `Count: {count.value}` end),
		Button("Add", function() count.value += 1 end),
	})
end)"#);
    assert_eq!(app.texts(), ["Count: 0"]);
    app.press("Add");
    app.press("Add");
    assert_eq!(app.texts(), ["Count: 2"]);
    app.assert_clean();
}

#[test]
fn a_change_runs_only_the_values_that_read_the_state() {
    let mut app = run(r#"
local runs = { a = 0, b = 0, body = 0 }
return App(function()
	runs.body += 1
	local a, b = ui.state(0), ui.state(0)
	return VStack({
		Text(function() runs.a += 1; return `a{a.value}` end),
		Text(function() runs.b += 1; return `b{b.value}` end),
		Button("Add", function() a.value += 1 end),
		Button("Show", function() error(`{runs.body} {runs.a} {runs.b}`) end),
	})
end)"#);
    app.press("Add");
    app.press("Show");
    assert!(app.errors()[0].ends_with("1 2 1"), "{:?}", app.errors());
}

#[test]
fn a_derived_value_is_current_inside_the_same_action() {
    let mut app = run(r#"
return App(function()
	local items = ui.state({ 1, 2 })
	local total = ui.derived(function()
		local sum = 0
		for _, item in items.value do sum += item end
		return sum
	end)
	local seen = ui.state("")
	return VStack({
		Text(function() return `{total.value} {seen.value}` end),
		Button("Add", function()
			items:update(function(list) table.insert(list, 10) end)
			seen.value = tostring(total.value)
		end),
	})
end)"#);
    app.press("Add");
    assert_eq!(app.texts(), ["13 13"]);
    app.assert_clean();
}

#[test]
fn a_field_writes_a_copy_and_leaves_the_old_table_alone() {
    let mut app = run(r#"
return App(function()
	local user = ui.state({ name = "An", address = { city = "Hue" } })
	local before = user:peek()
	return VStack({
		ui.TextField("City", user:field("address"):field("city")),
		Text(function() return `{user.value.address.city} {before.address.city} {user.value.name}` end),
	})
end)"#);
    app.type_into("City", "X");
    assert_eq!(app.texts(), ["HueX Hue An"]);
    app.assert_clean();
}

#[test]
fn a_binding_converts_between_a_state_and_a_control() {
    let mut app = run(r#"
return App(function()
	local celsius = ui.state(0)
	local text = ui.binding(function() return tostring(celsius.value) end, function(text)
		celsius.value = tonumber(text) or 0
	end)
	return VStack({
		ui.TextField("Degrees", text),
		Text(function() return `{celsius.value * 2}` end),
	})
end)"#);
    app.type_into("Degrees", "7");
    assert_eq!(app.texts(), ["14"]);
    app.assert_clean();
}

#[test]
fn an_effect_runs_again_and_a_cleanup_runs_once_when_the_view_leaves() {
    let mut app = run(r#"
return App(function()
	local shown, count, log = ui.state(true), ui.state(0), ui.state("")
	local function note(text) log.value = log:peek() .. text end
	return VStack({
		Text(function() return log.value end),
		Button("Add", function() count.value += 1 end),
		Button("Hide", function() shown.value = false end),
		ui.Show(shown, function()
			ui.effect(function() note(`e{count.value}`) end)
			ui.onCleanup(function() note("c") end)
			return Text("body")
		end, function() return Text("gone") end),
	})
end)"#);
    app.press("Add");
    app.press("Hide");
    app.press("Add");
    app.ui.update();
    assert_eq!(app.texts(), ["e0e1c", "gone"]);
    app.assert_clean();
}

#[test]
fn a_task_can_wait_and_stops_when_its_view_leaves() {
    let mut app = run(r#"
local task = require("@choscorui/task")
return App(function()
	local shown, log = ui.state(true), ui.state("")
	return VStack({
		Text(function() return log.value end),
		Button("Hide", function() shown.value = false end),
		ui.Show(shown, function()
			ui.task(function()
				log.value = log:peek() .. "start "
				local ok = pcall(task.sleep, 3600)
				log.value = log:peek() .. if ok then "woke" else "stopped"
			end)
			return Text("body")
		end),
	})
end)"#);
    assert_eq!(app.texts(), ["start ", "body"]);
    app.press("Hide");
    app.ui.update();
    assert_eq!(app.texts(), ["start stopped"]);
    app.assert_clean();
}

#[test]
fn a_function_child_rebuilds_when_its_state_changes() {
    let mut app = run(r#"
return App(function()
	local step = ui.state(1)
	return VStack({
		function()
			if step.value > 1 then return Text(`step {step.value}`) end
			return nil
		end,
		Button("Next", function() step.value += 1 end),
		false,
	})
end)"#);
    assert!(app.texts().is_empty());
    app.press("Next");
    assert_eq!(app.texts(), ["step 2"]);
    app.press("Next");
    assert_eq!(app.texts(), ["step 3"]);
    app.assert_clean();
}
