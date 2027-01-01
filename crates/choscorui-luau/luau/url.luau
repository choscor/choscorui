local native = ...

export type Url = {
	scheme: string,
	username: string,
	password: string?,
	host: string?,
	port: number?,
	path: string,
	query: { [string]: { string } },
	fragment: string?,
}

local url = {}

url.parse = native.parse :: (text: string) -> Url

url.join = native.join :: (base: string, relative: string) -> string

url.withQuery = native.withQuery :: (text: string, parameters: { [string]: string | number | boolean }) -> string

return table.freeze(url)
