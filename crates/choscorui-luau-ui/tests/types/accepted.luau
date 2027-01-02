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

local function Values(): ui.View
	local one, names = ui.state("a"), ui.state({ "a", "b" })
	local maybe: ui.State<string?> = ui.state(nil :: string?)
	local all: ui.State<boolean | "mixed"> = ui.state("mixed" :: boolean | "mixed")
	return ui.VStack({
		ui.Checkbox("All", all),
		ui.Picker("Pick", maybe, names),
		ui.ComboBox("City", one, { "Hue" }, { custom = true }),
		ui.RadioGroup("Plan", one, names),
		ui.Tabs("Pages", one, names, function(tab)
			return ui.Text(string.upper(tab))
		end),
		ui.ToggleGroup("Marks", names, { "a", "b" }, { multiple = true, icons = { "check" } }),
		ui.ToggleButton("Bold", ui.state(false), { icon = "check" }),
		ui.RangeSlider("Span", ui.state({ low = 1, high = 2 }), { max = 4 }),
		ui.Dial("Turn", ui.state(1), { wraps = true, step = 5 }),
		ui.NumberField("Price", ui.state(1), { digits = 2, min = 0 }),
		ui.CodeField("Code", one, { length = 4 }),
		ui.ShortcutField("Keys", one, { chords = 2 }),
		ui.ColorPicker("Color", one),
		ui.DatePicker("Day", maybe, { min = "2026-01-01", placeholder = "Choose" }),
		ui.Calendar("Days", names, { choose = "range" }),
		ui.TimeField("Time", one, { kind = "dateTime" }),
		ui.Alert("Offline", "Check the cable", { kind = "error", actions = { { label = "Retry", action = print } } }),
		ui.Pagination("Pages", ui.state(1), 9),
		ui.Accordion("Help", names, { { title = "Ports", text = "Use a cable" } }, { multiple = true }),
		ui.Form({ ui.FormRow("City", ui.Field("City", ui.TextField("City", one), { error = maybe })) }),
		ui.SplitView("Panes", ui.state({ 100 }), { min = { 50, 50 }, ui.Text("a"), ui.Text("b") }),
		ui.Table("People", ui.state({ { id = 1, name = "An" } }), {
			{ title = "Name", value = "name" },
			{
				title = "Length",
				value = function(person)
					return #person.name
				end,
			},
		}, { selection = ui.state({ 1 }), pageSize = 20 }),
		ui.Tree("Files", { { id = "a", title = "src", children = {} } }, { selected = maybe }),
		ui.Chart("bar", "Sales", { "Mon" }, { { label = "Tea", values = { 1 } } }, { legend = true }),
		ui.CommandList("Commands", { { title = "File", items = { { label = "Save", action = function() end } } } }),
		ui.Canvas(function(size)
			return {
				{ shape = "line", points = { { 0, 0 }, { size.width, 4 } }, width = 2 },
				{ shape = "text", text = "a", fill = "#ffffff" },
			}
		end, { zoomable = true }),
		ui.Keyframes(0, { { to = 1, animation = "linear" }, { hold = 1 } }, function(value)
			return ui.Text("a"):opacity(value)
		end),
	})
end

local editor: ui.Window
editor = ui.openWindow({
	id = "editor",
	title = function()
		return "Editor"
	end,
	position = { x = -20, y = 40 },
	modal = true,
	body = function(window)
		return ui.Button("Done", window.close)
	end,
})
ui.openWindow({ title = "Child", parent = editor, position = "center", body = function()
	return nil
end })
editor.move({ x = 1, y = 2 })
local _menus = ui.App({
	title = "Timer",
	stayOpen = true,
	showInDock = false,
	menus = {
		"app",
		{ title = "File", items = { { label = "Save", shortcut = "cmd+s", action = function() end }, "divider", { role = "closeWindow" } } },
	},
	trays = {
		{
			title = "Timer",
			onClick = function(frame)
				editor.move({ x = frame.x, y = frame.y })
			end,
		},
	},
	dockMenu = { { label = "Stop", action = function() end } },
	onQuit = function()
		return true
	end,
	body = function()
		return nil
	end,
})

local saving = ui.toast({ title = "Saving", kind = "loading", duration = false })
saving.update({ title = "Saved", action = { label = "Undo", run = print } })
saving.dismiss()

local desktop = require("@choscorui/desktop")
local file: string? = desktop.chooseFile({ title = "Open", extensions = { "md" } })
local id: string = desktop.notify({ title = "Done", actions = { { id = "show", title = "Show" } } })
desktop.copy(file or desktop.paste() or id)
desktop.setBadge()
local crash = desktop.lastCrash()
print(crash and crash.message, desktop.usage())
desktop.requestAttention(true)
if desktop.notificationPermission() == "ask" then
	desktop.askForNotifications()
end
local pointer = desktop.pointer()
print(pointer and pointer.x, desktop.screens()[1].usable.width)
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
	local aimed = ui.focusedValue() :: ui.State<string?>
	local titles = ui.gathered() :: ui.State<{ string }>
	return ui.ScrollView({
		position = place,
		fade = 24,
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
		end, over):accessibilityHint("Drop a file"):accessibilityAction("Clear", function()
			place.value = 0
		end):contextMenu({
			{ label = "Open", shortcut = "cmd+o", action = function() end },
			"divider",
			{ label = "On", checked = open },
		}),
		ui.List(names, function(name)
			return ui.Text(name):italic():underline(over):fontFamily("mono"):preventsDismissal(over)
		end, { selected = chosen, reorder = true, onDelete = print }),
		ui.Button("Aim", print):focusedValue(aimed, "button"):windowValue(aimed, function()
			return aimed.value or "window"
		end),
		ui.Text("one"):gives(titles, "one"),
		ui.SidePanel({
			open = over,
			width = 200,
			panel = function()
				return ui.Text("Details")
			end,
			ui.Searchable({ label = "Find", query = aimed :: any, ui.Text("rows") }),
		}):sheet("Filters", open, function()
			return ui.Text("All")
		end, { stops = { 120, 0.5, 1 }, stop = place }):drawer("Menu", open, function()
			return nil
		end, { side = "left" }):popover(open, function()
			return ui.Text("More")
		end),
		ui.Button("Full", function()
			ui.window.setFullScreen(not ui.window.state().fullScreen)
			ui.window.restyle({ level = "floating" })
		end),
	})
end

local function Notes(): ui.View
	local initial: { string } = {}
	local path = ui.state(initial)
	local playing, at = ui.state(false), ui.state(0)
	return ui.NavigationStack(path, {
		title = "Notes",
		content = function()
			return ui.Grid({
				columns = { 80, "fill", { min = 40 } },
				spacing = 4,
				ui.Shape("circle", { gradient = { colors = { "#ff0000", "mark" }, center = "top" } }):span(2),
				ui.Shape("rounded", { stroke = "mark", width = 2, dash = { 4, 2 } }):clip("capsule"),
				ui.Svg({ text = "<svg/>" }, "Logo", { tint = "mark" }):zIndex(1),
				ui.Video("film.mp4", "Film", { playing = playing, position = at, controls = false }),
				ui.Audio("song.mp3", { repeats = true, onEnd = function() end }),
				ui.Link("Help", "https://example.com"),
				ui.ShareButton("Share", { text = "hi", url = "https://example.com" }),
				ui.SizeReader(function(size)
					return ui.Text(function()
						return size.value.width
					end)
				end),
				ui.FirstThatFits({ axis = "horizontal", ui.Text("long text"), ui.Text("text") }),
				ui.Text("edit"):offset({ x = 4 })
					:gradient({ colors = { "mark", "danger" }, stops = { 0.2, 1 } })
					:onCopy(function()
						return nil
					end)
					:onPaste(print)
					:onSize(function(size)
						print(size.width + size.height)
					end),
				ui.Button("Print", function()
					local awake = desktop.keepAwake("printing", "display")
					local printed: boolean = desktop.print({
						content = function()
							return ui.Text("page"):keepTogether()
						end,
						footer = function(page, pages)
							return ui.Text(`{page}/{pages}`)
						end,
					})
					awake()
					local answer: number = desktop.alert({ message = `{printed}`, buttons = { "Yes", "No" } })
					local pasted = desktop.pasteContent()
					print(answer, desktop.power().charge, pasted.html, pasted.image)
				end),
			})
		end,
	}, function(route)
		return {
			title = route,
			content = function()
				return ui.Text(string.upper(route))
			end,
		}
	end)
end

type Lines = { items: { string } }
local lists: ui.Documents = ui.documents({
	types = { "list" },
	blank = { items = {} } :: Lines,
	read = function(file): Lines
		return { items = { file } }
	end,
	write = function(list: Lines)
		return table.concat(list.items)
	end,
	body = function(document: ui.Document<Lines>, window: ui.Window): ui.Child
		document.content:update(function(list)
			table.insert(list.items, document.title())
		end)
		return ui.Button("Close", window.close)
	end,
})
lists.open(lists.recent()[1])

return ui.App({
	title = "Todos",
	developerTools = true,
	onOpen = function(opened)
		print(opened.files[1], opened.links[1], desktop.claimsLinks("notes"))
		desktop.claimLinks("notes")
	end,
	onSleep = function() end,
	theme = theme,
	locale = ui.stored("language", "default"),
	translations = {
		default = { hello = "Hello {name}", files = { one = "{count} file", other = "{count} files" } },
	},
	window = { titleBar = "overlay", backdrop = "sidebar" },
	body = function()
		ui.Text("Card"):focusable():onKey("space", function() end):accessibilityRole("button"):anchor("topLeft"):matched(4)
		ui.animate("snappy", function() end)
		local page = ui.state("inbox")
		ui.Sidebar("Places", page, { { title = "Mail", items = { { id = "inbox", label = "Inbox" } } } }, { side = "right" })
		ui.NavigationMenu("Site", { { label = "Help", action = function() end } })
		ui.InputGroup("Address", page, { before = { "https://" }, placeholder = "Site" })
		ui.Messages("Chat", { { author = "Ana", bubbles = { "Hello" } } })
		ui.Messages("Chat", function()
			return { { author = "Bo", bubbles = { "Hi" } } :: ui.Message }
		end)
		ui.StatusBar("Ready", function()
			return { { text = "UTF-8" } :: ui.StatusSection }
		end)
		ui.Attachment("photo.png", { state = "done" })
		ui.Questions("Survey", { { title = "Why?" } }, function(answers)
			print(answers["Why?"])
		end)
		ui.WindowBar(ui.Text("Top"))
		ui.StatusBar("Ready", { { text = "UTF-8" } })
		ui.NumericDisplay("Count", 4, { base = "octal" })
		ui.AvatarGroup("Team", { "Ana" })
		ui.Marker("Today", { kind = "border" })
		ui.PageBreak()
		local places = { { id = "asia", title = "Asia" } }
		ui.ColumnBrowser("Places", places, { path = ui.state({ "asia" }) })
		ui.Toolbar("Format", { { label = "Bold", action = function() end, checked = true }, "separator" }, { vertical = true })
		ui.RichText({ "Read ", { text = "this", bold = true, link = "https://example.com" } })
		ui.Text("Lan"):hoverCard(function()
			return ui.TextField("Phone", ui.state(""), { kind = "phone", maxLength = 12, mask = "00 00" })
		end)
		local width = ui.stored("width", 4)
		width.value += 1
		local text: () -> string = ui.translated("files", { count = width })
		ui.Text(ui.formatNumber(4.5, 2) .. ui.formatDate("2026-10-12", "long") .. ui.formatTime("09:30") .. text())
		return ui.VStack({ Todos(), Values(), Canvas(), Notes() })
	end,
})
