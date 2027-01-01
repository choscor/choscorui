local native = ...

export type Options = {
	maxSize: number?,
}

local nativeGunzip = native.gunzip :: (data: string | buffer, maxSize: number?) -> string
local nativeUnzip = native.unzip :: (path: string, folder: string, maxSize: number?) -> ()

local archive = {}

archive.gzip = native.gzip :: (data: string | buffer) -> string

function archive.gunzip(data: string | buffer, options: Options?): string
	return nativeGunzip(data, if options then options.maxSize else nil)
end

archive.zip = native.zip :: (folder: string, path: string) -> ()

function archive.unzip(path: string, folder: string, options: Options?)
	nativeUnzip(path, folder, if options then options.maxSize else nil)
end

archive.list = native.list :: (path: string) -> { string }

return table.freeze(archive)
