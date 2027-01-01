local native = ...

export type Algorithm = "sha256" | "sha384" | "sha512"

type Data = string | buffer

local crypto = {}

crypto.hash = native.hash :: (algorithm: Algorithm, data: Data) -> string

crypto.hashBytes = native.hashBytes :: (algorithm: Algorithm, data: Data) -> string

crypto.hmac = native.hmac :: (algorithm: Algorithm, key: Data, data: Data) -> string

crypto.hmacBytes = native.hmacBytes :: (algorithm: Algorithm, key: Data, data: Data) -> string

crypto.equal = native.equal :: (left: Data, right: Data) -> boolean

crypto.randomBytes = native.randomBytes :: (count: number) -> string

crypto.uuid = native.uuid :: () -> string

crypto.encrypt = native.encrypt :: (key: Data, data: Data, context: Data?) -> string

crypto.decrypt = native.decrypt :: (key: Data, sealed: Data, context: Data?) -> string

crypto.deriveKey = native.deriveKey :: (password: Data, salt: Data) -> string

return table.freeze(crypto)
