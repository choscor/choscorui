local errors = require("@choscorui/errors")
local task = require("@choscorui/task")

local function load(name: string): { string }
	local first: string, second: string = unpack(task.all({
		function()
			task.sleep(0.1)
			return name
		end,
		function()
			return "second"
		end,
	}))
	return { first, second }
end

local pending = task.spawn(function()
	return 3
end)
local count: number = pending:await()
local text: string = task.timeout(1, function()
	return `{count} {pending:status()}`
end)

local ok, problem = pcall(load, text)
if not ok and errors.is(problem, "timeout") then
	error(errors.new("network", errors.from(problem).message))
end

local crypto = require("@choscorui/crypto")
local datetime = require("@choscorui/datetime")
local json = require("@choscorui/json")
local regex = require("@choscorui/regex")
local url = require("@choscorui/url")

local due = datetime.add(datetime.now(), { days = 7 })
local digest: string = crypto.hash("sha256", json.encode({ due = datetime.toIso(due) }, { pretty = true }))
local shortened = regex.compile("[0-9]+"):replace(digest, function(found)
	return string.sub(found.text, 1, 1)
end)
local host: string? = url.parse(url.withQuery("https://example.com", { q = shortened, page = 1 })).host
print(host)
