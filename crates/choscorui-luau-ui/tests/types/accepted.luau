local ui = require("@choscorui/ui")

type Todo = { id: number, title: string, done: boolean }

local theme = ui.Theme({
	scheme = "dark",
	colors = { danger = { light = "#DD3333", dark = "#AA0000" }, mark = "#112233" },
	styles = {
		Button = { radius = 6 },
		["Button.danger"] = { background = "danger", hover = { opacity = 0.9 } },
	},
})

local function Todos(): ui.View
	local initial: { Todo } = { { id = 1, title = "one", done = false } }
	local todos = ui.state(initial)
	local name = ui.state("")
	local level = ui.state(3)
	local open = ui.state(false)
	local left = ui.derived(function()
		return #todos.value
	end)
	ui.effect(function()
		print(left.value)
	end)
	return ui.VStack({
		spacing = 8,
		alignment = "leading",
		ui.Text(function()
			return `{left.value} left`
		end):font("title"):foreground("danger"),
		ui.TextField("Name", name, { kind = "email" }):onSubmit(function()
			name.value = ""
		end),
		ui.Slider("Level", level, { min = 0, max = 10 }),
		ui.Button("Save", function()
			todos:update(function(list)
				table.insert(list, { id = 2, title = name.value, done = false })
			end)
		end, { icon = "check" }):style("danger"):disabled(open),
		ui.ForEach(todos, function(todo)
			return ui.Checkbox(function()
				return todo.value.title
			end, todo:field("done"))
		end),
		ui.Show(open, function()
			return ui.Text("open")
		end),
		function()
			return if open.value then ui.Spinner("Wait") else nil
		end,
	}):padding(20)
end

local desktop = require("@choscorui/desktop")
local file: string? = desktop.chooseFile({ title = "Open", extensions = { "md" } })
local id: string = desktop.notify({ title = "Done", actions = { { id = "show", title = "Show" } } })
desktop.copy(file or desktop.paste() or id)
desktop.setBadge()
local _closing = ui.App({
	title = "Editor",
	onClose = function()
		return false
	end,
	onNotification = function(event)
		print(event.id, event.action, event.reply)
	end,
	body = function()
		return nil
	end,
})

local function Canvas(): ui.View
	local x, y = ui.state(0), ui.state(0)
	local over, open = ui.state(false), ui.state(false)
	local names = ui.state({ "a", "b" })
	local chosen: ui.State<string?> = ui.state(nil :: string?)
	local place = ui.state(0)
	return ui.ScrollView({
		position = place,
		snap = "page",
		onScroll = function(offset, remaining)
			print(offset + remaining)
		end,
		ui.Image("dot.png", "A dot", { fit = "cover" })
			:offset(function()
				return { x = x.value, y = y.value }
			end)
			:onDrag(function(drag)
				if drag.phase == "changed" then
					x.value, y.value = drag.dx, drag.dy
				end
			end)
			:animation("snappy")
			:transition({ arrive = { edge = "leading", fade = true }, leave = "fade" })
			:cursor("grab")
			:shadow("small"),
		ui.Markdown("*hi*", { onLink = print }):selectable():lineLimit(2):findable(),
		ui.Text("drop"):onDrop({ "text", "files" }, function(drop)
			print(drop.text, drop.files)
		end, over):contextMenu({
			{ label = "Open", shortcut = "cmd+o", action = function() end },
			"divider",
			{ label = "On", checked = open },
		}),
		ui.List(names, function(name)
			return ui.Text(name):italic():underline(over)
		end, { selected = chosen, reorder = true, onDelete = print }),
		ui.Button("Full", function()
			ui.window.setFullScreen(not ui.window.state().fullScreen)
			ui.window.restyle({ level = "floating" })
		end),
	})
end

return ui.App({
	title = "Todos",
	theme = theme,
	window = { titleBar = "overlay", backdrop = "sidebar" },
	body = function()
		return ui.VStack({ Todos(), Canvas() })
	end,
})
