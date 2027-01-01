local native = ...

export type Fields = { [string]: unknown }

local write = native.write :: (level: string, message: string, fields: Fields?) -> ()

local log = {}

function log.debug(message: string, fields: Fields?)
	write("debug", message, fields)
end

function log.info(message: string, fields: Fields?)
	write("info", message, fields)
end

function log.warning(message: string, fields: Fields?)
	write("warning", message, fields)
end

function log.error(message: string, fields: Fields?)
	write("error", message, fields)
end

return table.freeze(log)
