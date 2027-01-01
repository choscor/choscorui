use crate::harness::run;

const SLACK: usize = 64 * 1024;

fn memory(app: &crate::harness::Running) -> usize {
    let lua = app.ui.app().runtime().lua();
    lua.gc_collect().expect("a collection");
    lua.gc_collect().expect("a collection");
    lua.used_memory()
}

#[test]
fn building_and_removing_views_keeps_memory_flat() {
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
				ui.List(own, function(item) return ui.Checkbox("l", ui.binding(function() return item.value == 1 end, function() end)) end),
			})
		end),
	})
end)"#);
    for _ in 0..20 {
        app.press("Switch");
    }
    let before = memory(&app);
    for _ in 0..400 {
        app.press("Switch");
    }
    let after = memory(&app);
    assert!(
        after <= before + SLACK,
        "400 switches grew Luau memory from {before} to {after} bytes"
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
