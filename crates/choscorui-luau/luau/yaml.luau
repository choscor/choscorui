local native = ...

local yaml = {}

yaml.decode = native.decode :: (text: string) -> any

yaml.encode = native.encode :: (value: unknown) -> string

return table.freeze(yaml)
