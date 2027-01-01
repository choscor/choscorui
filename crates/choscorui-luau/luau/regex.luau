local native = ...

export type Options = {
	ignoreCase: boolean?,
	multiLine: boolean?,
	dotAll: boolean?,
}

export type Match = {
	text: string,
	first: number,
	last: number,
	groups: { [number | string]: string },
}

export type Regex = {
	matches: (self: Regex, text: string) -> boolean,
	find: (self: Regex, text: string) -> Match?,
	findAll: (self: Regex, text: string) -> { Match },
	replace: (self: Regex, text: string, replacement: string | (found: Match) -> string) -> string,
	split: (self: Regex, text: string) -> { string },
}

local methods = {}
methods.__index = methods

function methods.matches(self: any, text: string): boolean
	return native.matches(self.handle, text)
end

function methods.find(self: any, text: string): Match?
	return native.find(self.handle, text)
end

function methods.findAll(self: any, text: string): { Match }
	return native.findAll(self.handle, text)
end

function methods.split(self: any, text: string): { string }
	return native.split(self.handle, text)
end

function methods.replace(self: any, text: string, replacement: string | (found: Match) -> string): string
	if type(replacement) == "string" then
		return native.replace(self.handle, text, replacement)
	end
	local parts = {}
	local position = 1
	for _, found: Match in native.findAll(self.handle, text) do
		table.insert(parts, string.sub(text, position, found.first - 1))
		table.insert(parts, replacement(found))
		position = found.last + 1
	end
	table.insert(parts, string.sub(text, position))
	return table.concat(parts)
end

local regex = {}

function regex.compile(pattern: string, options: Options?): Regex
	local chosen: Options = options or {}
	local handle = native.compile(
		pattern,
		chosen.ignoreCase == true,
		chosen.multiLine == true,
		chosen.dotAll == true
	)
	return setmetatable({ handle = handle }, methods) :: any
end

regex.escape = native.escape :: (text: string) -> string

return table.freeze(regex)
