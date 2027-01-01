local native = ...

local encoding = {}

encoding.toBase64 = native.toBase64 :: (data: string | buffer) -> string

encoding.toBase64Url = native.toBase64Url :: (data: string | buffer) -> string

encoding.fromBase64 = native.fromBase64 :: (text: string) -> string

encoding.toHex = native.toHex :: (data: string | buffer) -> string

encoding.fromHex = native.fromHex :: (text: string) -> string

encoding.percentEncode = native.percentEncode :: (text: string) -> string

encoding.percentDecode = native.percentDecode :: (text: string) -> string

return table.freeze(encoding)
