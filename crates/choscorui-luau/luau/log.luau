local native = ...

export type Fields = { [string]: string | number | boolean }

local write = native.write :: (level: string, message: string, fields: Fields?) -> ()

local log = {}

function log.trace(message: string, fields: Fields?)
	write("trace", message, fields)
end

function log.debug(message: string, fields: Fields?)
	write("debug", message, fields)
end

function log.info(message: string, fields: Fields?)
	write("info", message, fields)
end

function log.warn(message: string, fields: Fields?)
	write("warn", message, fields)
end

function log.error(message: string, fields: Fields?)
	write("error", message, fields)
end

return table.freeze(log)
