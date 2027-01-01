local native = ...
local errors = require("@choscorui/errors")

type Handle = unknown

export type Status = "cancelled" | "done" | "failed" | "running"

export type Task<T> = {
	await: (self: Task<T>) -> T,
	cancel: (self: Task<T>) -> (),
	status: (self: Task<T>) -> Status,
}

local nativeSpawn = native.spawn :: (work: () -> unknown) -> Handle
local nativeAwait = native.await :: (handle: Handle) -> any
local nativeCancel = native.cancel :: (handle: Handle) -> ()
local nativeStatus = native.status :: (handle: Handle) -> Status

local methods = {}
methods.__index = methods

function methods.await(self: any): any
	return nativeAwait(self.handle)
end

function methods.cancel(self: any)
	nativeCancel(self.handle)
end

function methods.status(self: any): Status
	return nativeStatus(self.handle)
end

local task = {}

function task.spawn<T>(work: () -> T): Task<T>
	return setmetatable({ handle = nativeSpawn(work) }, methods) :: any
end

task.sleep = native.sleep :: (seconds: number) -> ()

local function settleAll<T>(works: { () -> T }, firstWins: boolean): { T }
	local workers: { Task<nil> } = {}
	local results: { T } = {}
	local decided = false
	local failed = false
	local failure: unknown = nil

	local function decide(winner: number)
		decided = true
		for index, worker in workers do
			if index ~= winner then
				worker:cancel()
			end
		end
	end

	for index, work in works do
		workers[index] = task.spawn(function(): nil
			local ok, value = pcall(work)
			if decided then
				return nil
			end
			if ok then
				results[if firstWins then 1 else index] = value
			else
				failed = true
				failure = value
			end
			if firstWins or failed then
				decide(index)
			end
			return nil
		end)
	end

	for _, worker in workers do
		local ok, value = pcall(worker.await, worker)
		if not ok and not decided then
			decide(0)
			error(value, 0)
		end
	end
	if failed then
		error(failure, 0)
	end
	return results
end

function task.all<T>(works: { () -> T }): { T }
	return settleAll(works, false)
end

function task.race<T>(works: { () -> T }): T
	if #works == 0 then
		error(errors.new("invalid", "task.race needs at least one function"), 0)
	end
	return settleAll(works, true)[1]
end

function task.timeout<T>(seconds: number, work: () -> T): T
	return task.race({
		work,
		function(): T
			task.sleep(seconds)
			error(errors.new("timeout", `the work did not finish in {seconds} s`), 0)
		end,
	})
end

return table.freeze(task)
