local native = ...

export type Kind = "file" | "folder" | "link" | "other"

export type Entry = {
	name: string,
	kind: Kind,
}

export type Info = {
	kind: Kind,
	size: number,
	modified: number?,
}

export type RemoveOptions = {
	recursive: boolean?,
}

local nativeRemove = native.remove :: (path: string, recursive: boolean) -> ()

local fs = {}

fs.readText = native.readText :: (path: string) -> string

fs.readBytes = native.readBytes :: (path: string) -> buffer

fs.write = native.write :: (path: string, data: string | buffer) -> ()

fs.append = native.append :: (path: string, data: string | buffer) -> ()

fs.list = native.list :: (folder: string) -> { Entry }

fs.info = native.info :: (path: string) -> Info?

fs.createFolder = native.createFolder :: (path: string) -> ()

fs.copy = native.copy :: (from: string, to: string) -> ()

fs.move = native.move :: (from: string, to: string) -> ()

function fs.exists(path: string): boolean
	return fs.info(path) ~= nil
end

function fs.remove(path: string, options: RemoveOptions?)
	nativeRemove(path, options ~= nil and options.recursive == true)
end

return table.freeze(fs)
