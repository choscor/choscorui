local native = ...

export type Shortcut = {
	next: (self: Shortcut) -> boolean,
	remove: (self: Shortcut) -> (),
}

local methods = {}
methods.__index = methods

function methods.next(self: any): boolean
	return native.next(self.handle)
end

function methods.remove(self: any)
	native.remove(self.handle)
end

local shortcuts = {}

function shortcuts.register(keys: string): Shortcut
	return setmetatable({ handle = native.register(keys) }, methods) :: any
end

return table.freeze(shortcuts)
