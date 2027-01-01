use crate::harness::{Running, run};

fn live(app: &mut Running) -> usize {
    for _ in 0..3 {
        let lua = app.ui.app().runtime().lua();
        lua.gc_collect().expect("a collection");
        app.ui.update();
    }
    app.press("Count");
    app.texts()[0].parse().expect("a count")
}

#[test]
fn a_removed_view_releases_its_states_and_functions() {
    let mut app = run(r#"
local kept = setmetatable({}, { __mode = "k" }) :: any
local function keep<T>(object: T): T
	kept[object] = true
	return object
end
return App(function()
	local shown = ui.state(true)
	local count = ui.state("")
	return VStack({
		Text(count),
		Button("Count", function()
			local total = 0
			for _ in kept do
				total += 1
			end
			count.value = tostring(total)
		end),
		Button("Switch", function() shown.value = not shown.value end),
		ui.Show(shown, function()
			local own = keep(ui.state({ 1, 2, 3 }))
			local holder = keep(ui.state(nil :: any))
			holder.value = keep(function() return holder end)
			local double = keep(ui.derived(keep(function() return #own.value * 2 end)))
			ui.effect(keep(function() local _ = own.value end))
			ui.task(keep(function() local _ = own end))
			ui.onCleanup(keep(function() local _ = own end))
			return keep(VStack({
				Text(keep(function() return tostring(double.value) end)):foreground("focus"),
				ui.ForEach(own, keep(function(item) return Button(`b{item:peek()}`, keep(function() own.value = {} end)) end)),
				ui.TextField("t", keep(ui.state(""))):onSubmit(keep(function() own.value = {} end)),
				ui.TextEditor("n", keep(ui.state(""))),
				ui.Checkbox("c", keep(ui.state(true))),
				ui.Toggle("g", keep(ui.state(true))),
				ui.Slider("s", keep(ui.state(1))),
				ui.Picker("p", keep(ui.state("a")), { "a", "b" }),
				keep(function() return ui.Checkbox("d", keep(ui.state(#own.value > 0))) end),
				ui.List(own, keep(function(item) return Text(`row {item:peek()} of {#own:peek()}`) end), {
					selected = keep(ui.state(nil :: any)),
					onDelete = keep(function() own.value = {} end),
					reorder = true,
				}):findable(),
				ui.ScrollView({
					position = keep(ui.state(0)),
					onScroll = keep(function() own.value = {} end),
					Text("far"):onTap(keep(function() own.value = {} end)):onDrag(keep(function() own.value = {} end)),
					Text("drop"):onDrop({ "text" }, keep(function() own.value = {} end)):draggable(keep(function() return tostring(#own.value) end)),
					Text("menu"):contextMenu({ { label = "Clear", action = keep(function() own.value = {} end) } }),
				}),
				ui.Markdown("*m*", { onLink = keep(function() own.value = {} end) }),
				ui.Grid({
					columns = 2,
					ui.Shape("circle", { gradient = keep(function() return { colors = { if #own.value > 0 then "focus" else "selection", "foreground" } } end) }),
					ui.Svg({ text = "<svg viewBox='0 0 1 1'/>" }, "v", { tint = keep(function() return if #own.value > 0 then "focus" else "selection" end) }):span(2),
					ui.SizeReader(keep(function(size) return Text(keep(function() return `{size.value.width} {#own.value}` end)) end)):frame({ height = 9 }),
					ui.FirstThatFits({ Text("fits"):onSize(keep(function() holder.value = own end)):onDisappear(keep(function() holder.value = own end)) }),
					ui.ShareButton("s", keep(function() return tostring(#own.value) end)):onCopy(keep(function() return tostring(#own.value) end)),
				}),
				ui.Audio("main.luau", { playing = keep(ui.state(false)), onEnd = keep(function() own.value = {} end) }),
				ui.NavigationStack(keep(ui.state({ "a" })), { title = "r", content = keep(function() return Text(`r{double:peek()}`) end) }, keep(function(route)
					return keep({
						title = keep(function() return `{route}{double.value}` end),
						content = keep(function() return Button("z", keep(function() own.value = {} end)) end),
					})
				end)),
				ui.List(own, keep(function(item) return ui.Checkbox("l", keep(ui.binding(keep(function() return item.value == 1 end), keep(function(_) own.value = {} end)))) end)),
			}))
		end),
	})
end)"#);
    let shown = live(&mut app);
    for _ in 0..40 {
        app.press("Switch");
    }
    assert_eq!(live(&mut app), shown);
    app.press("Switch");
    assert_eq!(live(&mut app), 0);
    assert!(shown > 0, "the view has objects to release");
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
