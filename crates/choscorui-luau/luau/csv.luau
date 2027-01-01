local native = ...
local errors = require("@choscorui/errors")

export type Options = {
	separator: string?,
}

export type Row = { [string]: string }

local csv = {}

function csv.decode(text: string, options: Options?): { { string } }
	return native.decode(text, if options then options.separator else nil)
end

function csv.encode(rows: { { string } }, options: Options?): string
	return native.encode(rows, if options then options.separator else nil)
end

function csv.decodeRows(text: string, options: Options?): { Row }
	local lines = csv.decode(text, options)
	local names = lines[1] or {}
	local rows: { Row } = {}
	for index = 2, #lines do
		local line = lines[index]
		if #line ~= #names then
			error(errors.new("invalid", `csv.decodeRows: record {index} has {#line} fields, not {#names}`), 0)
		end
		local row: Row = {}
		for column, name in names do
			row[name] = line[column]
		end
		rows[index - 1] = row
	end
	return rows
end

function csv.encodeRows(names: { string }, rows: { { [string]: unknown } }, options: Options?): string
	local lines: { { string } } = { names }
	for _, row in rows do
		local line = table.create(#names, "")
		for column, name in names do
			local value = row[name]
			line[column] = if value == nil then "" else tostring(value)
		end
		table.insert(lines, line)
	end
	return csv.encode(lines, options)
end

return table.freeze(csv)
