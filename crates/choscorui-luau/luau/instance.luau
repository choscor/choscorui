local native = ...

export type Instance = {
	next: (self: Instance) -> { string },
}

local methods = {}
methods.__index = methods

function methods.next(self: any): { string }
	return native.next(self.handle)
end

local instance = {}

function instance.claim(arguments: { string }?): Instance?
	local handle = native.claim(arguments)
	return if handle then setmetatable({ handle = handle }, methods) :: any else nil
end

return table.freeze(instance)
