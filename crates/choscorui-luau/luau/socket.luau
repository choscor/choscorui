local native = ...

export type ConnectOptions = {
	secure: boolean?,
}

export type Connection = {
	read: (self: Connection) -> string?,
	write: (self: Connection, data: string | buffer) -> (),
	close: (self: Connection) -> (),
}

export type Datagrams = {
	port: number,
	send: (self: Datagrams, host: string, port: number, data: string | buffer) -> (),
	receive: (self: Datagrams) -> (string, string, number),
}

local connectionMethods = {}
connectionMethods.__index = connectionMethods

function connectionMethods.read(self: any): string?
	return native.read(self.handle)
end

function connectionMethods.write(self: any, data: string | buffer)
	native.write(self.handle, data)
end

function connectionMethods.close(self: any)
	native.close(self.handle)
end

local datagramMethods = {}
datagramMethods.__index = datagramMethods

function datagramMethods.send(self: any, host: string, port: number, data: string | buffer)
	native.sendTo(self.handle, host, port, data)
end

function datagramMethods.receive(self: any): (string, string, number)
	return native.receiveFrom(self.handle)
end

local socket = {}

function socket.connect(host: string, port: number, options: ConnectOptions?): Connection
	local secure = options ~= nil and options.secure == true
	return setmetatable({ handle = native.connect(host, port, secure) }, connectionMethods) :: any
end

function socket.datagrams(port: number?): Datagrams
	local handle, bound = native.bind(port)
	return setmetatable({ handle = handle, port = bound }, datagramMethods) :: any
end

return table.freeze(socket)
