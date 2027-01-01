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
