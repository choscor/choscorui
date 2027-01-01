local native = ...

local toml = {}

toml.decode = native.decode :: (text: string) -> any

toml.encode = native.encode :: (value: unknown) -> string

return table.freeze(toml)
