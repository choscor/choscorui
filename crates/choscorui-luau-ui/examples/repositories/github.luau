local config = require("./config")
local datetime = require("@choscorui/datetime")
local errors = require("@choscorui/errors")
local http = require("@choscorui/http")

export type Repository = {
	id: string,
	about: string,
	stars: number,
	issues: number,
	pushed: number,
	problem: string?,
}

local github = {}

function github.name(text: string): string?
	local trimmed = string.gsub(text, "^%s*(.-)%s*$", "%1")
	local path = string.gsub(trimmed, "^https://github%.com/", "")
	return string.match(path, "^[%w%-]+/[%w%-_%.]+$")
end

function github.fetch(name: string): Repository
	local response = http.get(`{config.api}/repos/{name}`, {
		headers = { accept = "application/vnd.github+json", ["user-agent"] = "choscorui-example" },
		timeout = 15,
	})
	if response.status == 404 then
		error(errors.new("notFound", `GitHub has no public repository {name}`), 0)
	elseif response.status == 403 or response.status == 429 then
		error(errors.new("network", "GitHub accepts no more requests for now"), 0)
	elseif not response.ok then
		error(errors.new("network", `GitHub answered with the status {response.status}`), 0)
	end
	local found = response:json()
	return {
		id = found.full_name,
		about = if type(found.description) == "string" then found.description else "",
		stars = found.stargazers_count,
		issues = found.open_issues_count,
		pushed = datetime.parse(found.pushed_at).timestamp,
	}
end

return table.freeze(github)
