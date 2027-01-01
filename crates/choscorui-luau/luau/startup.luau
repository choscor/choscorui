local native = ...

local startup = {}

startup.enable = native.enable :: (arguments: { string }?) -> ()

startup.disable = native.disable :: () -> ()

startup.isEnabled = native.isEnabled :: () -> boolean

return table.freeze(startup)
