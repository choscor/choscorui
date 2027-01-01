local ui = require("@choscorui/ui")

local name = ui.state("")
local _rejectedChecked = ui.Checkbox("Done", name)
local _rejectedValue = ui.Checkbox("Done", true)
local _rejectedOption = ui.Button("Save", function() end, { icon = 4 })
local _rejectedModifier = ui.Text("Title"):pading(4)
local _rejectedFont = ui.Text("Title"):font("huge")
local _rejectedAxis = ui.Text("Title"):grow("sideways")
local _rejectedCall = ui.Button("Save", print("now"))
name.value = #"rejected"
