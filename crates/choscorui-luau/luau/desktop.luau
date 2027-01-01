local native = ...

export type OpenOptions = {
	title: string?,
	extensions: { string }?,
}

export type SaveOptions = {
	title: string?,
	name: string?,
	extensions: { string }?,
}

export type Action = {
	id: string,
	title: string,
	reply: string?,
	destructive: boolean?,
	opensApp: boolean?,
}

export type Notification = {
	id: string?,
	title: string,
	body: string?,
	subtitle: string?,
	silent: boolean?,
	after: number?,
	actions: { Action }?,
}

local nativeChoose = native.choose :: (kind: string, options: (OpenOptions | SaveOptions)?) -> { string }

local desktop = {}

desktop.copy = native.copy :: (text: string) -> ()

desktop.paste = native.paste :: () -> string?

desktop.open = native.open :: (url: string) -> ()

desktop.reveal = native.reveal :: (path: string) -> ()

desktop.notify = native.notify :: (notification: Notification) -> string

desktop.removeNotification = native.removeNotification :: (id: string) -> ()

desktop.setBadge = native.setBadge :: (text: string?) -> ()

desktop.setProgress = native.setProgress :: (fraction: number?) -> ()

desktop.quit = native.quit :: () -> ()

function desktop.chooseFile(options: OpenOptions?): string?
	return nativeChoose("file", options)[1]
end

function desktop.chooseFiles(options: OpenOptions?): { string }
	return nativeChoose("files", options)
end

function desktop.chooseFolder(options: OpenOptions?): string?
	return nativeChoose("folder", options)[1]
end

function desktop.chooseSaveFile(options: SaveOptions?): string?
	return nativeChoose("save", options)[1]
end

return table.freeze(desktop)
