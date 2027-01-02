use crate::harness::run;

const SETTLING_ROUNDS: usize = 4;

fn settle(app: &mut crate::harness::Running) {
    for _ in 0..SETTLING_ROUNDS {
        app.ui.update();
        let lua = app.ui.app().runtime().lua();
        lua.gc_collect().expect("a collection");
    }
}

fn live_objects(app: &mut crate::harness::Running) -> usize {
    settle(app);
    let heap = app
        .ui
        .app()
        .runtime()
        .lua()
        .heap_dump()
        .expect("a list of the objects");
    heap.size_by_type(None)
        .values()
        .map(|(count, _)| count)
        .sum()
}

#[test]
fn building_and_removing_views_leaves_no_objects() {
    let mut app = run(r#"
return App(function()
	local shown = ui.state(true)
	return VStack({
		Button("Switch", function() shown.value = not shown.value end),
		ui.Show(shown, function()
			local own = ui.state({ 1, 2, 3 })
			local holder = ui.state(nil :: any)
			holder.value = function() return holder end
			local double = ui.derived(function() return #own.value * 2 end)
			ui.effect(function() local _ = own.value end)
			ui.task(function() end)
			ui.onCleanup(function() end)
			return VStack({
				Text(function() return tostring(double.value) end):foreground("focus"),
				ui.ForEach(own, function(item) return Button(`b{item:peek()}`, function() own.value = {} end) end),
				ui.TextField("t", ui.state("")):onSubmit(function() own.value = {} end),
				ui.TextEditor("n", ui.state("")),
				ui.Checkbox("c", ui.state(true)),
				ui.Toggle("g", ui.state(true)),
				ui.Slider("s", ui.state(1)),
				ui.Picker("p", ui.state("a"), { "a", "b" }),
				function() return ui.Checkbox("d", ui.state(true)) end,
				ui.List(own, function(item) return Text("row") end, {
					selected = ui.state(nil :: any),
					onDelete = function() own.value = {} end,
					reorder = true,
				}):findable(),
				ui.ScrollView({
					position = ui.state(0),
					onScroll = function() own.value = {} end,
					Text("far"):onTap(function() own.value = {} end):onDrag(function() own.value = {} end),
					Text("drop"):onDrop({ "text" }, function() own.value = {} end):draggable(function() return tostring(#own.value) end),
					Text("menu"):contextMenu({ { label = "Clear", action = function() own.value = {} end } }),
				}),
				ui.Markdown("*m*", { onLink = function() own.value = {} end }),
				ui.Grid({
					columns = 2,
					ui.Shape("circle", { gradient = function() return { colors = { "focus", "foreground" } } end }),
					ui.Svg({ text = "<svg viewBox='0 0 1 1'/>" }, "v", { tint = function() return "focus" end }):span(2),
					ui.SizeReader(function(size) return Text(function() return size.value.width end) end):frame({ height = 9 }),
					ui.FirstThatFits({ Text("fits"):onSize(function() holder.value = own end):onDisappear(function() holder.value = own end) }),
					ui.ShareButton("s", function() return tostring(#own.value) end):onCopy(function() return tostring(#own.value) end),
				}),
				ui.Audio("main.luau", { playing = ui.state(false), onEnd = function() own.value = {} end }),
				ui.NavigationStack(ui.state({ "a" }), { title = "r", content = function() return Text(`r{double:peek()}`) end }, function(route)
					return { title = function() return `{route}{double.value}` end, content = function() return Button("z", function() own.value = {} end) end }
				end),
				ui.List(own, function(item) return ui.Checkbox("l", ui.binding(function() return item.value == 1 end, function() end)) end),
			})
		end),
	})
end)"#);
    for _ in 0..20 {
        app.press("Switch");
    }
    let before = live_objects(&mut app);
    for _ in 0..400 {
        app.press("Switch");
    }
    let after = live_objects(&mut app);
    assert!(before > 0, "the count sees the objects");
    assert_eq!(after, before, "400 switches left other Luau objects");
    app.assert_clean();
}

#[test]
fn a_state_that_a_reload_cannot_restore_is_released_with_its_view() {
    let mut app = run(r#"
local seen = setmetatable({}, { __mode = "k" }) :: any
return App(function()
	local shown = ui.state(false)
	local left = ui.state("unknown")
	return VStack({
		Button("Switch", function() shown.value = not shown.value end),
		Button("Count", function()
			local count = 0
			for _ in seen do
				count += 1
			end
			left.value = `{count} left`
		end),
		Text(function() return left.value end),
		ui.Show(shown, function()
			local own = ui.state(1)
			seen[own] = true
			return Text(function() return tostring(own.value) end)
		end),
	})
end)"#);
    app.press("Switch");
    settle(&mut app);
    app.press("Count");
    assert!(app.texts().contains(&"1 left".to_owned()));
    for _ in 0..5 {
        app.press("Switch");
    }
    settle(&mut app);
    app.press("Count");
    assert!(
        app.texts().contains(&"0 left".to_owned()),
        "{:?}",
        app.texts()
    );
    app.assert_clean();
}

#[test]
fn closing_the_app_releases_the_virtual_machine() {
    let app = run(r#"
local theme = ui.Theme({ styles = { Button = { radius = 2 } } })
return App(function()
	local count = ui.state(0)
	return Button("Add", function() count.value += 1 end):tooltip(function() return tostring(count.value) end)
end, { theme = function() return theme end })"#);
    let weak = app.ui.app().runtime().lua().weak();
    assert!(weak.try_upgrade().is_some());
    drop(app);
    assert!(weak.try_upgrade().is_none(), "the app still holds Luau");
}
