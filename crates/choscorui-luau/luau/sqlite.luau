local native = ...
local errors = require("@choscorui/errors")

export type Value = string | number | boolean | buffer
export type Values = { unknown } | { [string]: unknown }
export type Row = { [string]: any }
export type Result = { changes: number, lastId: number }

export type Transaction = {
	execute: (self: Transaction, sql: string, values: Values?) -> Result,
	query: (self: Transaction, sql: string, values: Values?) -> { Row },
	first: (self: Transaction, sql: string, values: Values?) -> Row?,
}

export type Database = {
	execute: (self: Database, sql: string, values: Values?) -> Result,
	query: (self: Database, sql: string, values: Values?) -> { Row },
	first: (self: Database, sql: string, values: Values?) -> Row?,
	transaction: <T>(self: Database, work: (transaction: Transaction) -> T) -> T,
	migrate: (self: Database, steps: { string }) -> (),
	compact: (self: Database) -> (),
	close: (self: Database) -> (),
}

local function usable(self: any): any
	if self.owner == coroutine.running() then
		error(errors.new("invalid", "use the transaction here, not the database"), 0)
	end
	return self.handle
end

local methods = {}
methods.__index = methods

function methods.execute(self: any, sql: string, values: Values?): Result
	local changes, lastId = native.execute(usable(self), sql, values)
	return { changes = changes, lastId = lastId }
end

function methods.query(self: any, sql: string, values: Values?): { Row }
	return native.query(usable(self), sql, values)
end

function methods.first(self: any, sql: string, values: Values?): Row?
	return native.query(usable(self), sql, values, 1)[1]
end

local databaseMethods = table.clone(methods) :: any
databaseMethods.__index = databaseMethods

function databaseMethods.transaction(self: any, work: (transaction: Transaction) -> any): any
	local handle = native.begin(usable(self))
	self.owner = coroutine.running()
	local ok, result = pcall(function()
		local value = work(setmetatable({ handle = handle }, methods) :: any)
		native.commit(handle)
		return value
	end)
	self.owner = nil
	native.release(handle)
	if not ok then
		error(result, 0)
	end
	return result
end

function databaseMethods.migrate(self: any, steps: { string })
	native.migrate(usable(self), steps)
end

function databaseMethods.compact(self: any)
	native.compact(usable(self))
end

function databaseMethods.close(self: any)
	native.close(usable(self))
end

local function opened(path: string?): Database
	return setmetatable({ handle = native.open(path) }, databaseMethods) :: any
end

local sqlite = {}

sqlite.null = native.null

function sqlite.open(path: string): Database
	return opened(path)
end

function sqlite.memory(): Database
	return opened(nil)
end

return table.freeze(sqlite)
