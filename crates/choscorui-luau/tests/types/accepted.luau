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

local csv = require("@choscorui/csv")
local fs = require("@choscorui/fs")
local http = require("@choscorui/http")
local instance = require("@choscorui/instance")
local os = require("@choscorui/os")
local path = require("@choscorui/path")
local process = require("@choscorui/process")
local sqlite = require("@choscorui/sqlite")
local updater = require("@choscorui/updater")
local watch = require("@choscorui/watch")
local worker = require("@choscorui/worker")

local folder = os.folder("data")
local db = sqlite.open(path.join(folder, "notes.db"))
local saved: number = db:transaction(function(tx)
	return tx:execute("INSERT INTO notes (text) VALUES (?)", { "first" }).lastId
end)
local note = db:first("SELECT text FROM notes WHERE id = :id", { id = saved })
fs.write(path.join(folder, "notes.csv"), csv.encodeRows({ "text" }, db:query("SELECT text FROM notes")))

local answer = http.post("https://example.com/notes", { json = note, timeout = 5 })
local status: number = if answer.ok then answer:json().status else answer.status

local claim = instance.claim()
if claim then
	local arguments: { string } = claim:next()
	print(#arguments, status)
end

local update = updater.check({ url = "https://example.com/latest.json", publicKey = "", currentVersion = "1.0.0" })
if update then
	update:install(function(received, total)
		print(received / (total or received))
	end)
end

local watcher = watch.open(folder, { recursive = false })
local changed: { string } = watcher:next() or {}
local resize = worker.start("workers/resize", { files = changed })
resize:send("next")
resize:close()
local logged = { code = 7 }
require("@choscorui/log").info("resized", logged)
print(resize:await(), process.run("git", { arguments = { "status" } }).output)
