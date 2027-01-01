local native = ...

export type Options = {
	headers: { [string]: string }?,
	protocols: { string }?,
}

export type WebSocket = {
	protocol: string?,
	send: (self: WebSocket, text: string) -> (),
	sendBytes: (self: WebSocket, data: string | buffer) -> (),
	receive: (self: WebSocket) -> (string | buffer)?,
	close: (self: WebSocket, code: number?, reason: string?) -> (),
}

local methods = {}
methods.__index = methods

function methods.send(self: any, text: string)
	native.send(self.handle, text)
end

function methods.sendBytes(self: any, data: string | buffer)
	native.sendBytes(self.handle, data)
end

function methods.receive(self: any): (string | buffer)?
	return native.receive(self.handle)
end

function methods.close(self: any, code: number?, reason: string?)
	native.close(self.handle, code, reason)
end

local websocket = {}

function websocket.connect(url: string, options: Options?): WebSocket
	local handle, protocol = native.connect(url, options)
	return setmetatable({ handle = handle, protocol = protocol }, methods) :: any
end

return table.freeze(websocket)
