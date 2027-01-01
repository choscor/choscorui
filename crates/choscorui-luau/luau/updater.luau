local native = ...
local errors = require("@choscorui/errors")
local fs = require("@choscorui/fs")
local http = require("@choscorui/http")
local json = require("@choscorui/json")
local os = require("@choscorui/os")
local path = require("@choscorui/path")

export type Options = {
	url: string,
	publicKey: string,
	currentVersion: string,
}

export type Progress = (received: number, total: number?) -> ()

export type Update = {
	version: string,
	notes: string?,
	install: (self: Update, onProgress: Progress?) -> (),
}

local function fetch(url: string): string
	local response = http.get(url)
	if not response.ok then
		error(errors.new("network", `updater.check: {url} answered with status {response.status}`), 0)
	end
	return response.body
end

local methods = {}
methods.__index = methods

function methods.install(self: any, onProgress: Progress?)
	local folder = path.join(os.folder("cache"), "updates")
	if fs.exists(folder) then
		fs.remove(folder, { recursive = true })
	end
	fs.createFolder(folder)
	local extension = string.match(self.build.url, "%.(%w+)$") or "bin"
	local file = path.join(folder, `update.{extension}`)
	http.download(self.build.url, file, { onProgress = onProgress })
	native.install(file, self.build.sha256)
end

local updater = {}

function updater.check(options: Options): Update?
	local text = fetch(options.url)
	native.verify(options.publicKey, fetch(`{options.url}.minisig`), text)
	local manifest = json.decode(text)
	if not native.isNewer(manifest.version, options.currentVersion) then
		return nil
	end
	local platform = `{os.platform}-{os.architecture}`
	local build = manifest.platforms[platform]
	if build == nil then
		error(errors.new("notFound", `updater.check: version {manifest.version} has no build for {platform}`), 0)
	end
	local notes: string? = if type(manifest.notes) == "string" then manifest.notes else nil
	return setmetatable({ version = manifest.version, notes = notes, build = build }, methods) :: any
end

return table.freeze(updater)
