local native = ...

local secrets = {}

secrets.get = native.get :: (name: string) -> string?

secrets.set = native.set :: (name: string, value: string) -> ()

secrets.remove = native.remove :: (name: string) -> ()

return table.freeze(secrets)
