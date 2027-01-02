local desktop = require("@choscorui/desktop")
local fs = require("@choscorui/fs")
local greeting = require("./words/greeting")
local json = require("@choscorui/json")
local os = require("@choscorui/os")
local path = require("@choscorui/path")
local ui = require("@choscorui/ui")

local function prove(problem: string?)
	local folder = os.folder("data")
	local about = desktop.about()
	local proof = {
		greeting = greeting.text,
		identifier = about.identifier,
		name = about.name,
		problem = problem,
		version = about.version,
	}
	fs.createFolder(folder)
	fs.write(path.join(folder, "proof.json"), json.encode(proof))
	desktop.quit()
end

return ui.App({
	title = "Build proof",
	width = 320,
	height = 240,
	body = function()
		return ui.Image("icon.png", "The icon", { onLoad = prove })
	end,
})
