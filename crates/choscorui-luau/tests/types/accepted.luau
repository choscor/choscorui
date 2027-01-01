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
