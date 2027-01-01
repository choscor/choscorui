local native = ...
local json = require("@choscorui/json")

export type Headers = { [string]: string }

export type Part = {
	name: string,
	value: (string | buffer)?,
	file: string?,
	fileName: string?,
	contentType: string?,
}

export type Options = {
	method: string?,
	headers: Headers?,
	body: (string | buffer)?,
	json: unknown,
	form: { [string]: string }?,
	file: string?,
	parts: { Part }?,
	timeout: number?,
	maxSize: number?,
}

export type Response = {
	url: string,
	status: number,
	ok: boolean,
	headers: Headers,
	body: string,
	json: (self: Response) -> any,
}

export type Stream = {
	url: string,
	status: number,
	ok: boolean,
	headers: Headers,
	read: (self: Stream) -> string?,
	readLine: (self: Stream) -> string?,
}

export type DownloadOptions = {
	headers: Headers?,
	onProgress: ((received: number, total: number?) -> ())?,
}

local function prepare(url: string, options: Options?, method: string?): { [string]: unknown }
	local request: { [string]: unknown } = if options then table.clone(options) :: any else {}
	request.url = url
	request.method = request.method or method
	if request.json ~= nil then
		local headers = table.clone((request.headers or {}) :: Headers)
		local named = false
		for name in headers do
			named = named or string.lower(name) == "content-type"
		end
		if not named then
			headers["content-type"] = "application/json"
		end
		request.headers = headers
		request.body = json.encode(request.json)
	end
	return request
end

local responseMethods = {}
responseMethods.__index = responseMethods

function responseMethods.json(self: any): any
	return json.decode(self.body)
end

local streamMethods = {}
streamMethods.__index = streamMethods

function streamMethods.read(self: any): string?
	local rest = self.rest
	if rest ~= "" then
		self.rest = ""
		return rest
	end
	return native.read(self.handle)
end

function streamMethods.readLine(self: any): string?
	local parts = {}
	while true do
		local chunk: string? = self:read()
		if chunk == nil then
			return if #parts > 0 then table.concat(parts) else nil
		end
		local finish = string.find(chunk, "\n", 1, true)
		if finish then
			self.rest = string.sub(chunk, finish + 1)
			table.insert(parts, string.sub(chunk, 1, finish - 1))
			return (string.gsub(table.concat(parts), "\r$", ""))
		end
		table.insert(parts, chunk)
	end
end

local http = {}

function http.request(url: string, options: Options?): Response
	return setmetatable(native.request(prepare(url, options)), responseMethods) :: any
end

function http.get(url: string, options: Options?): Response
	return http.request(url, options)
end

function http.post(url: string, options: Options?): Response
	return setmetatable(native.request(prepare(url, options, "POST")), responseMethods) :: any
end

function http.open(url: string, options: Options?): Stream
	local stream = native.open(prepare(url, options))
	stream.rest = ""
	return setmetatable(stream, streamMethods) :: any
end

function http.download(url: string, path: string, options: DownloadOptions?)
	local onProgress = if options then options.onProgress else nil
	local handle = native.download({ url = url, headers = if options then options.headers else nil }, path)
	local done = false
	while not done do
		local received, total
		done, received, total = native.advance(handle)
		if onProgress then
			onProgress(received, total)
		end
	end
end

return table.freeze(http)
