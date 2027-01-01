local describe, notInTask = ...

local raise = error
local protect = xpcall
local wait = coroutine.yield
local canWait = coroutine.isyieldable

local function settle(ok: boolean?, ...: any): ...any
	if not ok then
		raise((...), 0)
	end
	return ...
end

local function settleOrWait(ok: boolean?, ...: any): ...any
	if ok == nil then
		return settle(wait())
	end
	return settle(ok, ...)
end

local function immediate(native: (...any) -> (boolean?, ...any))
	return function(...: any): ...any
		return settle(native(...))
	end
end

local function waitable(begin: (...any) -> (boolean?, ...any))
	return function(...: any): ...any
		if not canWait() then
			raise(notInTask(), 0)
		end
		return settleOrWait(begin(...))
	end
end

local function run(work: (...any) -> ...any, ...: any): (boolean, ...any)
	return protect(work, describe, ...)
end

return immediate, waitable, run
