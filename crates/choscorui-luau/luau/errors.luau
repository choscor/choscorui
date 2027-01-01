local native = ...

export type Kind =
	"alreadyExists"
	| "cancelled"
	| "invalid"
	| "network"
	| "notFound"
	| "permission"
	| "runtime"
	| "system"
	| "timeout"
	| "unsupported"

export type Error = {
	kind: Kind,
	message: string,
}

local errors = {}

errors.new = native.new :: (kind: Kind, message: string) -> Error

errors.from = native.from :: (caught: unknown) -> Error

function errors.is(caught: unknown, kind: Kind): boolean
	return errors.from(caught).kind == kind
end

return table.freeze(errors)
