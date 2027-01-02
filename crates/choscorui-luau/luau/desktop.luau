local native = ...

export type OpenOptions = {
	title: string?,
	extensions: { string }?,
	folder: string?,
	confirm: string?,
}

export type SaveOptions = {
	title: string?,
	name: string?,
	extensions: { string }?,
	folder: string?,
	confirm: string?,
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

export type Content = {
	text: string?,
	html: string?,
	url: string?,
	files: { string }?,
}

export type Pasted = Content & { image: string? }

export type Power = {
	onBattery: boolean,
	charge: number?,
	charging: boolean,
	lowPower: boolean,
}

export type About = {
	name: string?,
	identifier: string?,
	version: string?,
	build: string?,
}

export type Usage = {
	cpu: number,
	memory: number,
	peakMemory: number,
}

export type Crash = {
	run: string,
	message: string?,
	records: { string },
}

export type Alert = {
	message: string,
	detail: string?,
	kind: ("information" | "warning" | "critical")?,
	buttons: { string }?,
}

export type Margins = number | {
	left: number?,
	top: number?,
	right: number?,
	bottom: number?,
}

export type Paper = {
	title: string?,
	content: () -> any,
	header: ((page: number, pages: number) -> any)?,
	footer: ((page: number, pages: number) -> any)?,
	paper: ("a4" | "letter")?,
	landscape: boolean?,
	margins: Margins?,
}

export type Screen = {
	name: string,
	x: number,
	y: number,
	width: number,
	height: number,
	usable: { x: number, y: number, width: number, height: number },
	scale: number,
	primary: boolean,
}

local nativeKeepAwake = native.keepAwake :: (reason: string, what: string?) -> number
local nativeAllowSleep = native.allowSleep :: (id: number) -> ()
local nativeChoose = native.choose :: (kind: string, options: (OpenOptions | SaveOptions)?) -> { string }

local desktop = {}

desktop.copy = native.copy :: (text: string) -> ()

desktop.paste = native.paste :: () -> string?

desktop.open = native.open :: (url: string) -> ()

desktop.claimLinks = native.claimLinks :: (scheme: string) -> ()

desktop.claimsLinks = native.claimsLinks :: (scheme: string) -> boolean

desktop.reveal = native.reveal :: (path: string) -> ()

desktop.notify = native.notify :: (notification: Notification) -> string

desktop.removeNotification = native.removeNotification :: (id: string) -> ()

desktop.setBadge = native.setBadge :: (text: string?) -> ()

desktop.setProgress = native.setProgress :: (fraction: number?) -> ()

desktop.requestAttention = native.requestAttention :: (untilActive: boolean?) -> ()

desktop.notificationPermission = native.notificationPermission :: () -> "ask" | "pending" | "granted" | "denied"

desktop.askForNotifications = native.askForNotifications :: () -> ()

desktop.screens = native.screens :: () -> { Screen }

desktop.pointer = native.pointer :: () -> { x: number, y: number }?

desktop.copyContent = native.copyContent :: (content: Content) -> ()

desktop.pasteContent = native.pasteContent :: () -> Pasted

desktop.clipboardChanges = native.clipboardChanges :: () -> number

desktop.about = native.about :: () -> About

desktop.usage = native.usage :: () -> Usage?

desktop.lastCrash = native.lastCrash :: () -> Crash?

desktop.addFont = native.addFont :: (path: string) -> { string }
desktop.trash = native.trash :: (path: string) -> ()

desktop.addRecentFile = native.addRecentFile :: (path: string) -> ()

desktop.recentFiles = native.recentFiles :: () -> { string }

desktop.clearRecentFiles = native.clearRecentFiles :: () -> ()

desktop.power = native.power :: () -> Power

desktop.idleTime = native.idleTime :: () -> number

desktop.alert = native.alert :: (alert: Alert) -> number

desktop.authenticate = native.authenticate :: (reason: string) -> boolean

desktop.print = native.print :: (paper: Paper) -> boolean

desktop.pdf = native.pdf :: (paper: Paper) -> buffer

function desktop.keepAwake(reason: string, what: ("system" | "display")?): () -> ()
	local id = nativeKeepAwake(reason, what)
	return function()
		nativeAllowSleep(id)
	end
end

desktop.quit = native.quit :: () -> ()
desktop.relaunch = native.relaunch :: () -> ()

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
