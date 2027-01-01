local native = ...

export type Channel = {
	send: (self: Channel, message: unknown) -> (),
	receive: (self: Channel) -> any,
}

export type Worker = {
	send: (self: Worker, message: unknown) -> (),
	receive: (self: Worker) -> any,
	close: (self: Worker) -> (),
	await: (self: Worker) -> any,
	stop: (self: Worker) -> (),
}

local methods = {}
methods.__index = methods

function methods.send(self: any, message: unknown)
	native.send(self.channel, message)
end

function methods.receive(self: any): any
	return native.receive(self.channel)
end

local workerMethods = table.clone(methods) :: any
workerMethods.__index = workerMethods

function workerMethods.close(self: any)
	native.close(self.channel)
end

function workerMethods.await(self: any): any
	return native.await(self.handle)
end

function workerMethods.stop(self: any)
	native.stop(self.handle)
end

local worker = {}

worker.parent = (if native.parent then setmetatable({ channel = native.parent }, methods) else nil) :: Channel?

function worker.start(file: string, input: unknown?): Worker
	local channel, handle = native.start(file, input, false)
	return setmetatable({ channel = channel, handle = handle }, workerMethods) :: any
end

function worker.run(file: string, input: unknown?): any
	local _, handle = native.start(file, input, true)
	local ok, result = pcall(native.await, handle)
	native.stop(handle)
	if not ok then
		error(result, 0)
	end
	return result
end

return table.freeze(worker)
