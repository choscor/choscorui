local native = ...

export type Options = {
	arguments: { string }?,
	folder: string?,
	variables: { [string]: string }?,
	input: (string | buffer)?,
}

export type Exit = {
	ok: boolean,
	code: number?,
}

export type Output = {
	ok: boolean,
	code: number?,
	output: string,
	errors: string,
}

export type Process = {
	write: (self: Process, data: string | buffer) -> (),
	closeInput: (self: Process) -> (),
	readLine: (self: Process) -> string?,
	readErrorLine: (self: Process) -> string?,
	wait: (self: Process) -> Exit,
	stop: (self: Process) -> (),
}

local methods = {}
methods.__index = methods

function methods.write(self: any, data: string | buffer)
	native.write(self.handle, data)
end

function methods.closeInput(self: any)
	native.closeInput(self.handle)
end

function methods.readLine(self: any): string?
	return native.readLine(self.handle)
end

function methods.readErrorLine(self: any): string?
	return native.readErrorLine(self.handle)
end

function methods.wait(self: any): Exit
	return native.wait(self.handle)
end

function methods.stop(self: any)
	native.stop(self.handle)
end

local process = {}

process.run = native.run :: (program: string, options: Options?) -> Output

function process.start(program: string, options: Options?): Process
	return setmetatable({ handle = native.start(program, options) }, methods) :: any
end

return table.freeze(process)
