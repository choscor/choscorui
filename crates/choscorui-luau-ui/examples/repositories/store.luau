local config = require("./config")
local fs = require("@choscorui/fs")
local github = require("./github")
local json = require("@choscorui/json")
local path = require("@choscorui/path")

local store = {}

function store.load(): { github.Repository }
	local file = config.file()
	return if fs.exists(file) then json.decode(fs.readText(file)) else {}
end

function store.save(repositories: { github.Repository })
	local file = config.file()
	fs.createFolder(assert(path.parent(file)))
	fs.write(file, json.encode(json.array(table.clone(repositories)), { pretty = true }))
end

return table.freeze(store)
