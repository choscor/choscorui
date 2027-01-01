local native = ...

export type Platform = "linux" | "macos" | "windows"

export type Folder = "cache" | "data" | "desktop" | "documents" | "downloads" | "home" | "temporary"

local os = {}

os.platform = native.platform :: Platform

os.architecture = native.architecture :: string

os.processors = native.processors :: number

os.variable = native.variable :: (name: string) -> string?

os.folder = native.folder :: (folder: Folder) -> string

return table.freeze(os)
