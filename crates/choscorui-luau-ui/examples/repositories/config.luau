local os = require("@choscorui/os")
local path = require("@choscorui/path")

return {
	api = "https://api.github.com",
	file = function(): string
		return path.join(os.folder("data"), "repositories.json")
	end,
}
