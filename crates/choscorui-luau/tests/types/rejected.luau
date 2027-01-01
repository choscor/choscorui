local errors = require("@choscorui/errors")
local task = require("@choscorui/task")
local crypto = require("@choscorui/crypto")
local datetime = require("@choscorui/datetime")

local pending = task.spawn(function()
	return 3
end)
local _rejectedResult: string = pending:await()
local _rejectedTimeout: number = task.timeout(1, function()
	return "text"
end)
local _rejectedArgument = task.spawn(3)
local _rejectedKind = errors.is(nil, "notfound")
local _rejectedAlgorithm = crypto.hash("md5", "")
local _rejectedUnit = datetime.add(datetime.now(), { days = "one" })

local fs = require("@choscorui/fs")
local http = require("@choscorui/http")
local os = require("@choscorui/os")
local sqlite = require("@choscorui/sqlite")
local watch = require("@choscorui/watch")

local _rejectedData = fs.write("/notes", 3)
local _rejectedTimeoutType = http.get("https://example.com", { timeout = "5" })
local _rejectedFolder = os.folder("music")
local _rejectedValues = sqlite.memory():query("SELECT ?", 1)
local _rejectedPaths: string = watch.open("/"):next()
