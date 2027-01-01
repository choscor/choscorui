local native = ...

export type EncodeOptions = {
	pretty: boolean?,
}

local nativeEncode = native.encode :: (value: unknown, pretty: boolean?) -> string

local json = {}

json.null = native.null :: any

json.decode = native.decode :: (text: string) -> any

function json.encode(value: unknown, options: EncodeOptions?): string
	return nativeEncode(value, if options then options.pretty else nil)
end

function json.array<T>(items: { T }): { T }
	return setmetatable(items, native.arrayMark) :: any
end

function json.object<T>(fields: { [string]: T }): { [string]: T }
	return setmetatable(fields, native.objectMark) :: any
end

return table.freeze(json)
