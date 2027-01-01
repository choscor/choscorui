local native = ...

local path = {}

path.separator = native.separator :: string

path.join = native.join :: (...string) -> string

path.normalize = native.normalize :: (path: string) -> string

path.relative = native.relative :: (from: string, to: string) -> string?

path.parent = native.parent :: (path: string) -> string?

path.name = native.name :: (path: string) -> string?

path.stem = native.stem :: (path: string) -> string?

path.extension = native.extension :: (path: string) -> string?

path.isAbsolute = native.isAbsolute :: (path: string) -> boolean

return table.freeze(path)
