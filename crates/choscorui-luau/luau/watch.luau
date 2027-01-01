local native = ...

export type Options = {
	recursive: boolean?,
}

export type Watcher = {
	next: (self: Watcher) -> { string }?,
	close: (self: Watcher) -> (),
}

local methods = {}
methods.__index = methods

function methods.next(self: any): { string }?
	return native.next(self.handle)
end

function methods.close(self: any)
	native.close(self.handle)
end

local watch = {}

function watch.open(path: string, options: Options?): Watcher
	local recursive = options == nil or options.recursive ~= false
	return setmetatable({ handle = native.open(path, recursive) }, methods) :: any
end

return table.freeze(watch)
