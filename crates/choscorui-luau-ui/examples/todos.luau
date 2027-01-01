local ui = require("@choscorui/ui")
local VStack, HStack, Text, Button = ui.VStack, ui.HStack, ui.Text, ui.Button
local TextField, Checkbox, ForEach = ui.TextField, ui.Checkbox, ui.ForEach

local function Todos()
	local draft = ui.state("")
	local todos = ui.state({ { id = 1, title = "Try Luau", done = false } })

	local function add()
		todos:update(function(list)
			table.insert(list, { id = #list + 1, title = draft.value, done = false })
		end)
		draft.value = ""
	end

	return VStack({
		spacing = 12,
		Text(function()
			return `{#todos.value} todos`
		end):font("title"),
		HStack({
			spacing = 8,
			TextField("New todo", draft):onSubmit(add),
			Button("Add", add),
		}),
		ForEach(todos, function(todo)
			return Checkbox(function()
				return todo.value.title
			end, todo:field("done"))
		end),
	}):padding(20)
end

return ui.App({ title = "Todos", width = 420, height = 480, body = Todos })
