local json = require("@choscorui/json")
type Signal = { read __signal: true }
type Site = { file: string, line: number }

type Native = {
	signal: () -> Signal,
	track: (signal: Signal) -> boolean,
	changed: (signal: Signal) -> (),
	writable: () -> boolean,
	derive: (compute: () -> any) -> Signal,
	derived: (signal: Signal) -> any,
	focus: () -> Signal,
	gather: () -> Signal,
	remember: ((file: string, line: number, state: any) -> any)?,
	effect: (run: () -> ()) -> boolean,
	task: (run: () -> ()) -> boolean,
	cleanup: (run: () -> ()) -> boolean,
	theme: (theme: any) -> (),
	stale: (file: string, line: number) -> (),
	window: {
		run: (number: number, command: string, value: any, site: any) -> string?,
		open: (content: any, site: any) -> (number?, string?),
		state: (number: number) -> (any, boolean),
	},
	extras: {
		animate: (animation: any, change: () -> (), done: (() -> ())?) -> string?,
		announce: (text: string, urgent: boolean?) -> string?,
	},
	documents: {
		run: (command: string, path: string?) -> string?,
		recent: () -> { string },
	},
	settings: {
		read: (key: string, kind: string, site: any, receive: (value: any) -> ()) -> (any, string?),
		save: (key: string, value: any) -> string?,
	},
	language: {
		translate: (key: string, values: { [string]: any }, site: any) -> string,
		number: (value: any, digits: number?) -> (string?, string?),
		date: (date: any, long: boolean) -> (string?, string?),
		time: (time: any) -> (string?, string?),
	},
	toast: {
		show: (content: any, earlier: number?) -> (number?, string?),
		dismiss: (id: number) -> (),
	},
}

local native: Native = ...

export type State<T> = {
	value: T,
	peek: (self: any) -> T,
	update: (self: any, change: (draft: T) -> ...any) -> (),
	field: (self: any, name: string) -> any,
}

export type Live<T> = T | (() -> T) | State<T>

export type Reading<T> = T | (() -> T)

export type Color = string

export type Font =
	"largeTitle"
	| "title"
	| "title2"
	| "title3"
	| "headline"
	| "body"
	| "lead"
	| "footnote"
	| "caption"
	| "quote"
	| "code"

export type Weight = "light" | "regular" | "medium" | "semibold" | "bold" | "extrabold"

export type Alignment =
	"center"
	| "leading"
	| "trailing"
	| "top"
	| "bottom"
	| "topLeading"
	| "topTrailing"
	| "bottomLeading"
	| "bottomTrailing"

export type Axis = "horizontal" | "vertical"

export type Insets = number | {
	top: number?,
	bottom: number?,
	leading: number?,
	trailing: number?,
	horizontal: number?,
	vertical: number?,
}

export type Frame = {
	width: number?,
	height: number?,
	minWidth: number?,
	minHeight: number?,
	maxWidth: number?,
	maxHeight: number?,
	alignment: Alignment?,
}

export type Curve = "smooth" | "snappy" | "bouncy" | "linear" | "easeIn" | "easeOut" | "easeInOut"

export type Animation = Curve | {
	curve: Curve?,
	duration: number?,
	delay: number?,
	bounce: number?,
	speed: number?,
	repeats: (boolean | number)?,
}

export type Edge = "top" | "bottom" | "leading" | "trailing"

export type Transition = "fade" | "scale" | "slide" | "none" | {
	fade: boolean?,
	scale: number?,
	edge: Edge?,
	push: Edge?,
	x: number?,
	y: number?,
	arrive: Transition?,
	leave: Transition?,
	animation: Animation?,
}

export type Keys = { cmd: boolean, ctrl: boolean, alt: boolean, shift: boolean }

export type Tap = Keys & { x: number, y: number }

export type Drag = Tap & {
	phase: "began" | "changed" | "ended" | "cancelled",
	startX: number,
	startY: number,
	dx: number,
	dy: number,
	velocityX: number,
	velocityY: number,
}

export type Wheel = Tap & { dx: number, dy: number, precise: boolean }

export type Dropped = {
	x: number,
	y: number,
	text: string?,
	url: string?,
	files: { string }?,
	image: string?,
	html: string?,
	data: string?,
}

export type Carried = string | {
	text: string?,
	html: string?,
	url: string?,
	files: { string }?,
}

export type Size = { width: number, height: number }

export type ShapeName = "rectangle" | "rounded" | "capsule" | "ellipse" | "circle"

export type Spot =
	"center"
	| "top"
	| "bottom"
	| "left"
	| "right"
	| "topLeft"
	| "topRight"
	| "bottomLeft"
	| "bottomRight"

export type Gradient = {
	colors: { Color },
	stops: { number }?,
	from: Spot?,
	to: Spot?,
	center: Spot?,
}

export type Cursor =
	"arrow"
	| "text"
	| "pointer"
	| "grab"
	| "grabbing"
	| "crosshair"
	| "notAllowed"
	| "resizeHorizontal"
	| "resizeVertical"
	| "resizeDown"
	| "resizeUp"

export type MenuRole =
	"about"
	| "services"
	| "hide"
	| "hideOthers"
	| "showAll"
	| "quit"
	| "undo"
	| "redo"
	| "cut"
	| "copy"
	| "paste"
	| "selectAll"
	| "closeWindow"
	| "minimize"
	| "zoom"
	| "fullScreen"
	| "bringAllToFront"

export type MenuEntry = "divider" | {
	label: string?,
	role: MenuRole?,
	action: (() -> ())?,
	icon: string?,
	shortcut: string?,
	checked: State<boolean>?,
	disabled: Live<boolean>?,
	destructive: boolean?,
	items: { any }?,
}

export type Menu = { MenuEntry } | (() -> { MenuEntry })

export type SheetOptions = {
	side: ("left" | "right" | "top" | "bottom")?,
	stops: { number }?,
	stop: State<number>?,
}

export type AccessibilityRole =
	"group"
	| "button"
	| "checkbox"
	| "toggle"
	| "link"
	| "image"
	| "text"
	| "textField"
	| "slider"
	| "progress"
	| "list"
	| "listItem"
	| "table"
	| "row"
	| "cell"
	| "tab"
	| "tabList"
	| "toolbar"
	| "statusBar"
	| "dialog"

export type View = {
	padding: (self: View, insets: Insets) -> View,
	frame: (self: View, frame: Frame) -> View,
	grow: (self: View, axis: Axis?) -> View,
	font: (self: View, font: Live<Font>) -> View,
	fontFamily: (self: View, family: Live<string>) -> View,
	weight: (self: View, weight: Live<Weight>) -> View,
	foreground: (self: View, color: Live<Color>) -> View,
	background: (self: View, color: Live<Color>) -> View,
	border: (self: View, color: Live<Color>, width: number?) -> View,
	radius: (self: View, radius: Live<number>) -> View,
	opacity: (self: View, opacity: Live<number>) -> View,
	style: (self: View, name: string) -> View,
	hidden: (self: View, hidden: Live<boolean>) -> View,
	disabled: (self: View, disabled: Live<boolean>) -> View,
	tooltip: (self: View, text: Live<string>) -> View,
	focused: (self: View, focused: State<boolean>) -> View,
	focusedValue: (self: View, target: State<any>, value: Live<any>) -> View,
	gives: (self: View, target: State<any>, value: Live<any>) -> View,
	windowValue: (self: View, target: State<any>, value: Live<any>) -> View,
	onSubmit: (self: View, action: () -> ()) -> View,
	shortcut: (self: View, keys: string, action: () -> ()) -> View,
	dialog: (self: View, title: Live<string>, open: State<boolean>, content: () -> Child) -> View,
	sheet: (self: View, title: Live<string>, open: State<boolean>, content: () -> Child, options: SheetOptions?) -> View,
	drawer: (self: View, title: Live<string>, open: State<boolean>, content: () -> Child, options: SheetOptions?) -> View,
	popover: (self: View, open: State<boolean>, content: () -> Child) -> View,
	hoverCard: (self: View, content: () -> Child) -> View,
	accessibilityLabel: (self: View, label: Live<string>) -> View,
	accessibilityHint: (self: View, hint: Live<string>) -> View,
	accessibilityValue: (self: View, value: Live<string>) -> View,
	accessibilityHidden: (self: View, hidden: Live<boolean>?) -> View,
	accessibilityAction: (self: View, name: Live<string>, action: () -> ()) -> View,
	preventsDismissal: (self: View, on: Live<boolean>?) -> View,
	italic: (self: View, on: Live<boolean>?) -> View,
	underline: (self: View, on: Live<boolean>?) -> View,
	strikethrough: (self: View, on: Live<boolean>?) -> View,
	lineLimit: (self: View, lines: number) -> View,
	lineSpacing: (self: View, points: number) -> View,
	selectable: (self: View, on: boolean?) -> View,
	shadow: (self: View, size: Live<"none" | "small" | "medium" | "large">) -> View,
	offset: (self: View, by: Reading<{ x: number?, y: number? }>) -> View,
	scale: (self: View, scale: Live<number>) -> View,
	rotation: (self: View, degrees: Live<number>) -> View,
	aspectRatio: (self: View, ratio: number) -> View,
	priority: (self: View, priority: number) -> View,
	clip: (self: View, shape: ShapeName?) -> View,
	gradient: (self: View, gradient: Reading<Gradient>) -> View,
	blur: (self: View, radius: number) -> View,
	zIndex: (self: View, order: number) -> View,
	span: (self: View, columns: number, rows: number?) -> View,
	allowsInput: (self: View, on: Live<boolean>) -> View,
	combined: (self: View) -> View,
	onKey: (self: View, key: string, action: () -> ()) -> View,
	focusable: (self: View, on: boolean?) -> View,
	accessibilityRole: (self: View, role: AccessibilityRole) -> View,
	accessibilityBusy: (self: View, busy: Live<boolean>?) -> View,
	matched: (self: View, id: string | number) -> View,
	onPointerMove: (self: View, action: (at: { x: number, y: number }?) -> ()) -> View,
	anchor: (self: View, point: Spot) -> View,
	fixedSize: (self: View) -> View,
	dragsWindow: (self: View) -> View,
	keepTogether: (self: View) -> View,
	onAppear: (self: View, action: () -> ()) -> View,
	onDisappear: (self: View, action: () -> ()) -> View,
	onSize: (self: View, action: (size: Size) -> ()) -> View,
	onCopy: (self: View, text: () -> string?) -> View,
	onCut: (self: View, text: () -> string?) -> View,
	onPaste: (self: View, action: (text: string) -> ()) -> View,
	animation: (self: View, animation: Animation) -> View,
	layoutAnimation: (self: View, animation: Animation) -> View,
	transition: (self: View, transition: Transition) -> View,
	onTap: (self: View, action: (tap: Tap) -> ()) -> View,
	onDoubleTap: (self: View, action: (tap: Tap) -> ()) -> View,
	onLongPress: (self: View, action: (at: { x: number, y: number }) -> (), seconds: number?) -> View,
	onHover: (self: View, action: (inside: boolean) -> ()) -> View,
	onDrag: (self: View, action: (drag: Drag) -> ()) -> View,
	onWheel: (self: View, action: (wheel: Wheel) -> ()) -> View,
	onMagnify: (self: View, action: (scale: number, at: { x: number, y: number }) -> ()) -> View,
	onRotate: (self: View, action: (degrees: number, at: { x: number, y: number }) -> ()) -> View,
	onVisible: (self: View, action: (visible: boolean) -> ()) -> View,
	cursor: (self: View, cursor: Live<Cursor>) -> View,
	draggable: (self: View, carried: Reading<Carried>) -> View,
	onDrop: (
		self: View,
		formats: { "text" | "files" | "image" | "url" | "html" },
		action: (dropped: Dropped) -> (),
		over: State<boolean>?
	) -> View,
	contextMenu: (self: View, items: Menu) -> View,
	menu: (self: View, open: State<boolean>, items: Menu) -> View,
	scrollId: (self: View, id: string | number) -> View,
	findable: (self: View) -> View,
}

export type Child = View | false | nil | (() -> Child) | { Child }

export type Look = {
	background: Color?,
	foreground: Color?,
	borderColor: Color?,
	borderWidth: number?,
	outlineColor: Color?,
	outlineWidth: number?,
	radius: number?,
	shadow: ("none" | "small" | "medium" | "large")?,
	padding: (number | { horizontal: number?, vertical: number? })?,
	gap: number?,
	minWidth: number?,
	maxWidth: number?,
	minHeight: number?,
	font: Font?,
	weight: Weight?,
	iconSize: number?,
	opacity: number?,
	transition: number?,
}

export type Style = Look & {
	hover: Look?,
	pressed: Look?,
	focused: Look?,
	disabled: Look?,
	checked: Look?,
	selected: Look?,
	open: Look?,
	invalid: Look?,
	parts: { [string]: Style }?,
}

export type ThemeOptions = {
	scheme: ("light" | "dark")?,
	colors: { [string]: Color | { light: Color, dark: Color } }?,
	styles: { [string]: Style }?,
}

export type Theme = { read __theme: true }

export type NotificationEvent = {
	id: string,
	action: string,
	reply: string?,
}

export type WindowStyle = {
	titleBar: ("standard" | "overlay" | "hidden")?,
	buttonsAt: { x: number, y: number }?,
	resizable: boolean?,
	closable: boolean?,
	minimizable: boolean?,
	movable: boolean?,
	maxWidth: number?,
	maxHeight: number?,
	aspectRatio: number?,
	level: ("behind" | "normal" | "floating" | "topmost")?,
	backdrop: ("opaque" | "clear" | "window" | "sidebar" | "header" | "menu" | "popover" | "hud")?,
	opacity: number?,
	shadow: boolean?,
	everyDesktop: boolean?,
	clickThrough: boolean?,
	private: boolean?,
}

export type WindowState = {
	open: boolean,
	x: number,
	y: number,
	width: number,
	height: number,
	focused: boolean,
	visible: boolean,
	minimized: boolean,
	zoomed: boolean,
	fullScreen: boolean,
	titleBarHeight: number,
	buttonsWidth: number,
}

export type Window = {
	center: () -> (),
	show: () -> (),
	hide: () -> (),
	focus: () -> (),
	minimize: () -> (),
	restore: () -> (),
	zoom: () -> (),
	close: () -> (),
	startDrag: () -> (),
	move: (to: { x: number, y: number }) -> (),
	setFullScreen: (on: boolean) -> (),
	setEdited: (edited: boolean) -> (),
	setDocument: (path: string?) -> (),
	resize: (size: { width: number, height: number }) -> (),
	restyle: (style: WindowStyle) -> (),
	state: () -> WindowState,
}

export type WindowOptions = {
	title: Live<string>,
	width: number?,
	height: number?,
	minWidth: number?,
	minHeight: number?,
	position: ("center" | { x: number, y: number })?,
	remember: string?,
	hidden: boolean?,
	tabs: string?,
	window: WindowStyle?,
	onClose: (() -> boolean?)?,
	id: string?,
	parent: Window?,
	modal: boolean?,
	body: (window: Window) -> Child,
}

export type BarMenu = "app" | "file" | "edit" | "window" | { title: string, items: Menu }

export type Tray = {
	id: string?,
	title: string?,
	tooltip: string?,
	image: string?,
	colored: boolean?,
	items: Menu?,
	onClick: ((frame: { x: number, y: number, width: number, height: number }) -> ())?,
}

export type Document<T> = {
	content: State<T>,
	replace: (content: T) -> (),
	undo: () -> boolean,
	redo: () -> boolean,
	canUndo: () -> boolean,
	canRedo: () -> boolean,
	isEdited: () -> boolean,
	title: () -> string,
	path: () -> string?,
}

export type Documents = {
	create: () -> (),
	choose: () -> (),
	open: (path: string) -> (),
	save: () -> (),
	saveAs: () -> (),
	revert: () -> (),
	recent: () -> { string },
	forgetRecent: () -> (),
}

export type DocumentOptions<T> = {
	types: { string }?,
	blank: T,
	read: ((file: string) -> T)?,
	write: ((content: T) -> string)?,
	autosave: boolean?,
	body: (document: Document<T>, window: Window) -> Child,
}

export type Translation =
	string
	| { zero: string?, one: string?, two: string?, few: string?, many: string?, other: string }

export type AppOptions = {
	title: Live<string>,
	width: number?,
	height: number?,
	minWidth: number?,
	minHeight: number?,
	position: ("center" | { x: number, y: number })?,
	remember: string?,
	hidden: boolean?,
	tabs: string?,
	id: string?,
	theme: Live<Theme>?,
	locale: Live<string>?,
	translations: { [string]: { [string]: Translation } }?,
	menus: ({ BarMenu } | () -> { BarMenu })?,
	trays: ({ Tray } | () -> { Tray })?,
	dockMenu: Menu?,
	showInDock: Live<boolean>?,
	stayOpen: boolean?,
	onClose: (() -> boolean?)?,
	onQuit: (() -> boolean?)?,
	onNotification: ((event: NotificationEvent) -> ())?,
	onOpen: ((opened: { files: { string }, links: { string } }) -> ())?,
	onSleep: (() -> ())?,
	onWake: (() -> ())?,
	onActivate: (() -> ())?,
	onDeactivate: (() -> ())?,
	developerTools: boolean?,
	window: WindowStyle?,
	documents: Documents?,
	body: (() -> Child)?,
}

export type App = { read __app: true }

local function siteAt(level: number): Site
	local file, line = debug.info(level + 1, "sl")
	return { file = file or "?", line = line or 0 }
end

local function siteTable(site: Site): any
	return { __file = site.file, __line = site.line }
end

local function isRef(value: any): boolean
	return type(value) == "table" and rawget(value, "__ref") == true
end

local function isNode(value: any): boolean
	return type(value) == "table" and rawget(value, "__node") ~= nil
end

local function freeze(value: any)
	if type(value) ~= "table" or table.isfrozen(value) or getmetatable(value) ~= nil then
		return
	end
	table.freeze(value)
	for _, item in value do
		freeze(item)
	end
end

local Ref = {}

local function peek(ref: any): any
	local compute: any = rawget(ref, "__peek")
	if compute then
		return (compute :: any)(ref)
	end
	return rawget(ref, "__value")
end

local function store(ref: any, value: any)
	if rawequal(rawget(ref, "__value"), value) then
		return
	end
	freeze(value)
	rawset(ref, "__value", value)
	native.changed(rawget(ref, "__signal"))
end

local function write(ref: any, value: any, level: number)
	local set: any = rawget(ref, "__write")
	if set ~= false and not native.writable() then
		error("a state was changed while a view value was computed; change states in actions, effects or tasks", level + 1)
	end
	if set == nil then
		store(ref, value)
	elseif set == false then
		error("this value is computed, so it cannot be set; change the state that it reads", level + 1)
	else
		(set :: any)(ref, value, level + 1)
	end
end

local function read(ref: any, level: number): any
	local track: any = rawget(ref, "__track")
	if track then
		return (track :: any)(ref, level + 1)
	end
	if native.track(rawget(ref, "__signal")) then
		local file, line = debug.info(level + 1, "sl")
		native.stale(file or "?", line or 0)
	end
	return peek(ref)
end

local function makeRef(fields: any): any
	fields.__ref = true
	return setmetatable(fields, Ref)
end

local methods = {}

function methods.peek(self: any): any
	return peek(self)
end

function methods.update(self: any, change: (any) -> ...any)
	if not isRef(self) then
		error("call update with a colon, as in state:update(function(draft) ... end)", 2)
	end
	local current = peek(self)
	if type(current) ~= "table" then
		error(`update changes a table, and this state holds a {type(current)}; assign to .value instead`, 2)
	end
	local draft = table.clone(current)
	change(draft)
	write(self, draft, 2)
end

function methods.field(self: any, name: any): any
	if not isRef(self) then
		error('call field with a colon, as in state:field("name")', 2)
	end
	local parent = self
	return makeRef({
		__peek = function()
			local whole = peek(parent)
			return if type(whole) == "table" then whole[name] else nil
		end,
		__track = function(_, level: number)
			local whole = read(parent, level + 1)
			if type(whole) ~= "table" then
				error(`cannot read the field "{name}" of a {type(whole)}`, level + 1)
			end
			return whole[name]
		end,
		__write = function(_, value: any, level: number)
			local whole = peek(parent)
			if type(whole) ~= "table" then
				error(`cannot set the field "{name}" of a {type(whole)}`, level + 1)
			end
			if rawequal(whole[name], value) then
				return
			end
			local copy = table.clone(whole)
			copy[name] = value
			write(parent, copy, level + 1)
		end,
	})
end

function Ref.__index(self: any, key: any): any
	if key == "value" then
		return read(self, 2)
	end
	local method = (methods :: any)[key]
	if method == nil and type(key) == "string" and string.sub(key, 1, 2) ~= "__" then
		error(`a state has no field "{key}"; read its content with .value.{key}`, 2)
	end
	return method
end

function Ref.__newindex(self: any, key: any, value: any)
	if key ~= "value" then
		error(`a state has no field "{tostring(key)}"; assign to .value, or use :field("{tostring(key)}")`, 2)
	end
	write(self, value, 2)
end

function Ref.__tostring(self: any): string
	return `state({tostring(peek(self))})`
end

function Ref.__concat(): string
	return error("a state is not text; use state.value inside function() ... end", 2)
end

local function state<T>(initial: T): State<T>
	freeze(initial)
	local ref = makeRef({ __signal = native.signal(), __value = initial })
	if native.remember then
		local file, line = debug.info(2, "sl")
		local kept = native.remember(file or "?", line or 0, ref)
		if kept ~= nil then
			rawset(ref, "__value", kept)
		end
	end
	return ref
end

local storedStates: { [string]: any } = {}

local function stored<T>(key: string, default: T): State<T>
	local known = storedStates[key]
	if known then
		return known
	end
	local isTable = type(default) == "table"
	freeze(default)
	local ref
	ref = makeRef({
		__signal = native.signal(),
		__value = default,
		__write = function(_, value: any, level: number)
			if type(value) ~= type(default) then
				error(`the stored state "{key}" holds a {type(default)}, got a {type(value)}`, level + 1)
			end
			local problem = native.settings.save(key, if isTable then json.encode(value) else value)
			if problem then
				error(`ui.stored: {problem}`, level + 1)
			end
			store(ref, value)
		end,
	})
	local function receive(value: any)
		if value ~= nil and isTable then
			local read, content = pcall(json.decode, value)
			value = if read and type(content) == "table" then content else nil
		end
		if value ~= nil then
			store(ref, value)
		end
	end
	local value, problem = native.settings.read(key, if isTable then "string" else type(default), siteTable(siteAt(2)), receive)
	if problem then
		error(`ui.stored: {problem}`, 2)
	end
	receive(value)
	storedStates[key] = ref
	return ref
end

local function translated(key: string, values: { [string]: any }?): () -> string
	local site = siteTable(siteAt(2))
	return function()
		local given = {}
		for name, value in values or {} :: { [string]: any } do
			if isRef(value) then
				value = read(value, 2)
			elseif type(value) == "function" then
				value = (value :: any)()
			end
			given[name] = value
		end
		return native.language.translate(key, given, site)
	end
end

local function formatted(name: string, text: string?, problem: string?): string
	if text == nil then
		error(`ui.{name}: {problem}`, 3)
	end
	return text
end

local function formatNumber(value: number, digits: number?): string
	return formatted("formatNumber", native.language.number(value, digits))
end

local function formatDate(date: string, style: ("short" | "long")?): string
	return formatted("formatDate", native.language.date(date, style == "long"))
end

local function formatTime(time: string): string
	return formatted("formatTime", native.language.time(time))
end

local function derived<T>(compute: () -> T): State<T>
	local signal = native.derive(compute)
	return makeRef({
		__signal = signal,
		__peek = function()
			return native.derived(signal)
		end,
		__write = false,
	})
end

local function given(signal: Signal): any
	return makeRef({
		__signal = signal,
		__peek = function()
			return native.derived(signal)
		end,
		__write = false,
	})
end

local function focusedValue<T>(): State<T?>
	return given(native.focus())
end

local function gathered<T>(): State<{ T }>
	return given(native.gather())
end

local function binding<T>(get: () -> T, set: (value: T) -> ()): State<T>
	return makeRef({
		__peek = get,
		__track = get,
		__write = function(_, value: any)
			set(value)
		end,
	})
end

local function inside(registered: boolean, name: string)
	if not registered then
		error(`call ui.{name} inside a view function, while the view is built`, 3)
	end
end

local function effect(run: () -> ())
	inside(native.effect(run), "effect")
end

local function task(run: () -> ())
	inside(native.task(run), "task")
end

local function onCleanup(run: () -> ())
	inside(native.cleanup(run), "onCleanup")
end

local ViewMethods = {}
local ViewMeta = {
	__index = function(self: any, key: any): any
		local method = (ViewMethods :: any)[key]
		if method == nil and type(key) == "string" and string.sub(key, 1, 2) ~= "__" then
			error(`a view has no modifier "{key}"`, 2)
		end
		return method
	end,
	__newindex = function(_, key: any)
		error(`a view cannot be changed after it is built; "{tostring(key)}" belongs in a state`, 2)
	end,
}

local function node(kind: string, props: any): any
	local file, line = debug.info(3, "sl")
	return setmetatable({
		__node = kind,
		__props = props,
		__modifiers = {},
		__file = file or "?",
		__line = line or 0,
	}, ViewMeta)
end

local function modifier(name: string)
	ViewMethods[name] = function(self: any, ...: any): any
		if not isNode(self) then
			error(`call {name} with a colon, as in view:{name}(...)`, 2)
		end
		local file, line = debug.info(2, "sl")
		table.insert(rawget(self, "__modifiers"), { name = name, file = file, line = line, count = select("#", ...), ... })
		return self
	end
end

for _, name in
	{
		"padding",
		"frame",
		"grow",
		"font",
		"fontFamily",
		"weight",
		"foreground",
		"background",
		"border",
		"radius",
		"opacity",
		"style",
		"hidden",
		"disabled",
		"tooltip",
		"focused",
		"focusedValue",
		"gives",
		"windowValue",
		"onSubmit",
		"shortcut",
		"dialog",
		"sheet",
		"drawer",
		"popover",
		"hoverCard",
		"preventsDismissal",
		"accessibilityLabel",
		"accessibilityHint",
		"accessibilityValue",
		"accessibilityHidden",
		"accessibilityAction",
		"italic",
		"underline",
		"strikethrough",
		"lineLimit",
		"lineSpacing",
		"selectable",
		"shadow",
		"offset",
		"scale",
		"rotation",
		"aspectRatio",
		"priority",
		"clip",
		"gradient",
		"blur",
		"zIndex",
		"span",
		"allowsInput",
		"combined",
		"onKey",
		"focusable",
		"accessibilityRole",
		"accessibilityBusy",
		"matched",
		"onPointerMove",
		"anchor",
		"fixedSize",
		"dragsWindow",
		"keepTogether",
		"onAppear",
		"onDisappear",
		"onSize",
		"onCopy",
		"onCut",
		"onPaste",
		"animation",
		"layoutAnimation",
		"transition",
		"onTap",
		"onDoubleTap",
		"onLongPress",
		"onHover",
		"onDrag",
		"onWheel",
		"onMagnify",
		"onRotate",
		"onVisible",
		"cursor",
		"draggable",
		"onDrop",
		"contextMenu",
		"menu",
		"scrollId",
		"findable",
	}
do
	modifier(name)
end

export type StackOptions<A> = {
	spacing: number?,
	alignment: A?,
	[number]: Child,
}

local function VStack(content: StackOptions<"leading" | "center" | "trailing" | "fill">): View
	return node("VStack", content)
end

local function HStack(content: StackOptions<"top" | "center" | "bottom" | "baseline" | "fill">): View
	return node("HStack", content)
end

local function ZStack(content: StackOptions<Alignment>): View
	return node("ZStack", content)
end

export type ScrollOptions = {
	axis: Axis?,
	position: State<number>?,
	target: (State<string?> | State<number?>)?,
	align: ("nearest" | "start" | "center" | "end")?,
	onScroll: ((offset: number, remaining: number) -> ())?,
	onNearEnd: (() -> ())?,
	nearEnd: number?,
	snap: ("page" | number)?,
	followEnd: boolean?,
	indicators: boolean?,
	bounces: boolean?,
	fade: number?,
	[number]: Child,
}

local function ScrollView(content: ScrollOptions): View
	return node("ScrollView", content)
end

local function Spacer(minLength: number?): View
	return node("Spacer", { minLength = minLength })
end

local function PageBreak(): View
	return node("PageBreak", {})
end

local function Divider(): View
	return node("Divider", {})
end

local function options(base: any, extra: any): any
	if extra == nil then
		return base
	end
	if type(extra) ~= "table" or isRef(extra) or isNode(extra) then
		error(`the options must be a table, not a {type(extra)}`, 3)
	end
	local merged = table.clone(extra)
	for key, value in base do
		merged[key] = value
	end
	return merged
end

local function Text(text: Live<string | number> | State<any>): View
	return node("Text", { text = text })
end

export type ImageOptions = {
	fit: ("natural" | "contain" | "cover" | "stretch")?,
	pixelated: boolean?,
	pixelsPerPoint: number?,
	onLoad: ((problem: string?) -> ())?,
}

local function Image(source: Reading<string | { bytes: string | buffer }>, label: Live<string>, extra: ImageOptions?): View
	return node("Image", options({ source = source, label = label }, extra))
end

local function Markdown(text: Live<string>, extra: { onLink: ((url: string) -> ())? }?): View
	return node("Markdown", options({ text = text }, extra))
end

export type ButtonOptions = {
	icon: string?,
	loading: Live<boolean>?,
}

local function Button(label: Live<string>, action: () -> (), extra: ButtonOptions?): View
	return node("Button", options({ label = label, action = action }, extra))
end

export type TextFieldOptions = {
	kind: ("text" | "password" | "email" | "phone" | "url" | "search" | "number")?,
	placeholder: string?,
	maxLength: number?,
	accepts: ((text: string) -> boolean)?,
	mask: string?,
}

local function TextField(
	label: Live<string>,
	value: State<string>,
	extra: TextFieldOptions?
): View
	return node("TextField", options({ label = label, value = value }, extra))
end

local function TextEditor(label: Live<string>, value: State<string>, extra: { maxHeight: number?, placeholder: string?, spellCheck: boolean? }?): View
	return node("TextEditor", options({ label = label, value = value }, extra))
end

export type Selection = State<string> | State<string?>

export type DateSelection = State<string> | State<string?> | State<{ string }>

export type Range = { low: number, high: number }

export type NumberOptions = { min: number?, max: number?, step: number? }

export type SliderOptions = NumberOptions & { vertical: boolean? }

export type DialOptions = NumberOptions & { wraps: boolean? }

export type NumberFieldOptions = NumberOptions & { digits: number? }

export type CalendarOptions = {
	choose: ("one" | "range" | "several")?,
	min: string?,
	max: string?,
}

export type DatePickerOptions = CalendarOptions & { placeholder: Live<string>? }

local function Checkbox(label: Live<string>, checked: State<boolean> | State<boolean | "mixed">): View
	return node("Checkbox", { label = label, value = checked })
end

local function Toggle(label: Live<string>, on: State<boolean>): View
	return node("Toggle", { label = label, value = on })
end

local function ToggleButton(label: Live<string>, on: State<boolean>, extra: { icon: string? }?): View
	return node("ToggleButton", options({ label = label, value = on }, extra))
end

local function Slider(label: Live<string>, value: State<number>, extra: SliderOptions?): View
	return node("Slider", options({ label = label, value = value }, extra))
end

local function RangeSlider(label: Live<string>, value: State<Range>, extra: NumberOptions?): View
	return node("RangeSlider", options({ label = label, value = value }, extra))
end

local function Dial(label: Live<string>, value: State<number>, extra: DialOptions?): View
	return node("Dial", options({ label = label, value = value }, extra))
end

local function NumberField(label: Live<string>, value: State<number>, extra: NumberFieldOptions?): View
	return node("NumberField", options({ label = label, value = value }, extra))
end

local function CodeField(label: Live<string>, value: State<string>, extra: { length: number? }?): View
	return node("CodeField", options({ label = label, value = value }, extra))
end

local function ShortcutField(
	label: Live<string>,
	value: State<string>,
	extra: { placeholder: Live<string>?, chords: number? }?
): View
	return node("ShortcutField", options({ label = label, value = value }, extra))
end

local function ColorPicker(label: Live<string>, value: State<Color>): View
	return node("ColorPicker", { label = label, value = value })
end

local function Calendar(label: Live<string>, date: DateSelection, extra: CalendarOptions?): View
	return node("Calendar", options({ label = label, value = date }, extra))
end

local function DatePicker(label: Live<string>, date: DateSelection, extra: DatePickerOptions?): View
	return node("DatePicker", options({ label = label, value = date }, extra))
end

local function TimeField(
	label: Live<string>,
	value: State<string>,
	extra: { kind: ("time" | "date" | "dateTime")? }?
): View
	return node("TimeField", options({ label = label, value = value }, extra))
end

local function Picker(
	label: Live<string>,
	selection: Selection,
	choices: Live<{ string }>,
	extra: { placeholder: string? }?
): View
	return node("Picker", options({ label = label, value = selection, choices = choices }, extra))
end

local function ComboBox(
	label: Live<string>,
	selection: Selection,
	choices: Live<{ string }>,
	extra: { placeholder: Live<string>?, custom: boolean? }?
): View
	return node("ComboBox", options({ label = label, value = selection, choices = choices }, extra))
end

local function RadioGroup(label: Live<string>, selection: State<string>, choices: Live<{ string }>): View
	return node("RadioGroup", { label = label, value = selection, choices = choices })
end

local function ToggleGroup(
	label: Live<string>,
	selection: Selection | State<{ string }>,
	choices: Live<{ string }>,
	extra: { icons: { string }?, multiple: boolean? }?
): View
	return node("ToggleGroup", options({ label = label, value = selection, choices = choices }, extra))
end

local function Tabs(
	label: Live<string>,
	selection: State<string>,
	choices: Live<{ string }>,
	content: ((tab: string) -> Child)?
): View
	return node("Tabs", { label = label, value = selection, choices = choices, content = content })
end

local function Progress(label: Live<string>, value: Live<number>?): View
	return node("Progress", { label = label, value = value })
end

local function Spinner(label: Live<string>): View
	return node("Spinner", { label = label })
end

local function Show(condition: Live<any>, content: () -> Child, otherwise: (() -> Child)?): View
	return node("Show", { condition = condition, content = content, otherwise = otherwise })
end

local function Link(label: Live<string>, url: Live<string>): View
	return node("Link", { label = label, url = url })
end

local function ShareButton(label: Live<string>, items: Reading<Carried>): View
	return node("ShareButton", { label = label, items = items })
end

export type ShapeOptions = {
	fill: Live<Color>?,
	gradient: Reading<Gradient>?,
	stroke: Live<Color>?,
	width: number?,
	dash: { number }?,
	radius: number?,
}

local function Shape(shape: ShapeName, extra: ShapeOptions?): View
	return node("Shape", options({ shape = shape }, extra))
end

local function Svg(source: Reading<string | { text: string }>, label: Live<string>, extra: { tint: Live<Color>? }?): View
	return node("Svg", options({ source = source, label = label }, extra))
end

export type Column = number | "fill" | "fit" | { min: number?, max: number? }

local function Grid(content: { columns: number | { Column }, spacing: number?, [number]: Child }): View
	return node("Grid", content)
end

local function FirstThatFits(content: { axis: Axis?, [number]: Child }): View
	return node("FirstThatFits", content)
end

local function SidePanel(content: { open: State<boolean>, panel: () -> Child, width: number?, [number]: Child }): View
	return node("SidePanel", content)
end

local function Searchable(content: { label: Live<string>, query: State<string>, [number]: Child }): View
	return node("Searchable", content)
end

local function SizeReader(content: (size: State<Size>) -> Child): View
	local size = state({ width = 0, height = 0 })
	return node("SizeReader", {
		size = size,
		content = function()
			return content(size)
		end,
	})
end

export type ActionItem = { label: string, action: () -> () }

local function Badge(label: Live<string>, extra: { icon: string?, action: (() -> ())? }?): View
	return node("Badge", options({ label = label }, extra))
end

local function Avatar(name: Live<string>, initials: string): View
	return node("Avatar", { label = name, initials = initials })
end

local function Keys(shortcut: string): View
	return node("Keys", { keys = shortcut })
end

local function Skeleton(label: Live<string>, extra: { width: number?, height: number?, circle: boolean? }?): View
	return node("Skeleton", options({ label = label }, extra))
end

local function Alert(
	title: Live<string>,
	text: Live<string>,
	extra: { kind: ("normal" | "error")?, icon: string?, actions: { ActionItem }? }?
): View
	return node("Alert", options({ label = title, text = text }, extra))
end

local function EmptyState(
	title: Live<string>,
	text: Live<string>,
	extra: { icon: string?, actions: { ActionItem }? }?
): View
	return node("EmptyState", options({ label = title, text = text }, extra))
end

local function Breadcrumb(label: Live<string>, names: Live<{ string }>, action: ((index: number) -> ())?): View
	return node("Breadcrumb", { label = label, choices = names, action = action })
end

local function Pagination(
	label: Live<string>,
	page: State<number>,
	pages: Live<number>,
	extra: { previous: string?, next: string? }?
): View
	return node("Pagination", options({ label = label, value = page, pages = pages }, extra))
end

local function Carousel(
	label: Live<string>,
	current: State<number>,
	slides: Live<{ string }>,
	extra: { previous: string?, next: string?, perView: number?, vertical: boolean? }?
): View
	return node("Carousel", options({ label = label, value = current, choices = slides }, extra))
end

local function Accordion(
	label: Live<string>,
	open: State<{ string }>,
	items: Live<{ { title: string, text: string } }>,
	extra: { multiple: boolean? }?
): View
	return node("Accordion", options({ label = label, value = open, items = items }, extra))
end

local function GroupBox(title: Live<string>, content: { [number]: Child }): View
	return node("GroupBox", options({ label = title }, content))
end

local function Form(content: { spacing: number?, [number]: Child }): View
	return node("Form", content)
end

local function FormRow(label: Live<string>, control: View): View
	return node("FormRow", { label = label, control = control })
end

local function Field(
	label: Live<string>,
	control: View,
	extra: { description: Live<string>?, error: Live<string?>?, horizontal: boolean? }?
): View
	return node("Field", options({ label = label, control = control }, extra))
end

local function SplitView(
	label: Live<string>,
	sizes: State<{ number }>,
	content: { axis: Axis?, min: { number }?, grip: boolean?, [number]: Child }
): View
	return node("SplitView", options({ label = label, value = sizes }, content))
end

local function Timeline(content: (seconds: State<number>) -> Child, extra: { every: number? }?): View
	local seconds = state(0)
	return node("Timeline", options({
		value = seconds,
		content = function()
			return content(seconds)
		end,
	}, extra))
end

export type ToastOptions = {
	title: string,
	text: string?,
	kind: ("normal" | "success" | "info" | "warning" | "error" | "loading")?,
	action: { label: string, run: () -> () }?,
	duration: (number | false)?,
}

export type Toast = {
	update: (content: ToastOptions) -> (),
	dismiss: () -> (),
}

local function toast(content: ToastOptions): Toast
	local function show(next: ToastOptions, earlier: number?): number
		local id, problem = native.toast.show(next, earlier)
		if id == nil then
			error(`ui.toast: {problem}`, 3)
		end
		return id
	end
	local id = show(content)
	return {
		update = function(next: ToastOptions)
			show(next, id)
		end,
		dismiss = function()
			native.toast.dismiss(id)
		end,
	}
end

export type Screen = {
	title: Live<string>,
	content: () -> Child,
	actions: (() -> Child)?,
	bar: boolean?,
}

local function NavigationStack<R>(path: State<{ R }>, root: Screen, screen: (route: R) -> Screen): View
	return node("NavigationStack", { path = path, root = root, screen = screen })
end

export type MediaOptions = {
	playing: State<boolean>?,
	position: State<number>?,
	volume: Live<number>?,
	muted: Live<boolean>?,
	speed: Live<number>?,
	repeats: boolean?,
	onReady: ((duration: number?) -> ())?,
	onEnd: (() -> ())?,
	onProblem: ((problem: string) -> ())?,
}

local function Video(source: Live<string>, label: Live<string>, extra: (MediaOptions & { controls: boolean? })?): View
	return node("Video", options({ source = source, label = label }, extra))
end

local function Audio(source: Live<string>, extra: MediaOptions?): View
	return node("Audio", options({ source = source }, extra))
end

export type Row<T> = State<T>
export type RowOptions<T> = {
	id: ((item: T) -> string | number)?,
	where: ((item: T) -> boolean)?,
}
export type ListOptions<T> = RowOptions<T> & {
	rowHeight: number?,
	axis: Axis?,
	rowWidth: number?,
	spacing: number?,
	selected: (State<string?> | State<number?>)?,
	selection: (State<{ string }> | State<{ number }>)?,
	onActivate: ((id: any) -> ())?,
	onDelete: ((ids: { any }) -> ())?,
	onMove: ((ids: { any }, before: any) -> ())?,
	reorder: boolean?,
}

local function defaultId(item: any): any
	if type(item) == "table" then
		return item.id
	end
	return item
end

local function rowSource(source: any, name: string, extra: any): any
	local id: any = (extra and extra.id) or defaultId
	local where: any = extra and extra.where
	local compute: any = source
	local live: any = source
	if type(source) == "function" then
		live = nil
	elseif not isRef(source) then
		if type(source) ~= "table" then
			error(`{name} needs a state that holds a list, a list, or a function that returns a list, not a {type(source)}`, 3)
		end
		live = nil
	end
	local rows: any = {}
	local positions: any = {}
	local last: any = nil

	local function listOf(value: any): { any }
		if type(value) ~= "table" then
			error(`{name} needs a list, and its source holds a {type(value)}`, 0)
		end
		return value
	end

	local function index(list: { any }): { any }
		local keys = table.create(#list)
		local found = {}
		for position, item in ipairs(list) do
			local key = id(item)
			if type(key) ~= "string" and type(key) ~= "number" then
				error(
					`{name}: item {position} has no id; give each item an id field, or pass \{ id = function(item) ... end \}`,
					0
				)
			end
			if found[key] then
				error(`{name}: items {found[key]} and {position} have the same id {tostring(key)}`, 0)
			end
			found[key] = position
			if where == nil or where(item) then
				table.insert(keys, key)
			end
		end
		positions = found
		last = list
		return keys
	end

	local function sync(list: { any })
		for key, row in rows do
			local position = positions[key]
			if position == nil then
				rows[key] = nil
			else
				store(row, list[position])
			end
		end
	end

	local function refresh()
		if live and not rawequal(peek(live), last) then
			local list = listOf(peek(live))
			index(list)
			sync(list)
		end
	end

	local function keys(): { any }
		local value = if live then live.value elseif type(compute) == "function" then (compute :: any)() else source
		local list = listOf(value)
		local result = index(list)
		sync(list)
		return result
	end

	local function row(key: any): any
		local existing = rows[key]
		if existing then
			return existing
		end
		local created = makeRef({
			__signal = native.signal(),
			__value = last[positions[key]],
			__peek = function(self: any)
				refresh()
				return rawget(self, "__value")
			end,
			__write = if live
				then function(self: any, value: any, level: number)
					refresh()
					local position = positions[key]
					if position == nil then
						error("this row was removed from its list, so it cannot be changed", level + 1)
					end
					local copy = table.clone(peek(live))
					copy[position] = value
					freeze(copy)
					last = copy
					store(self, value)
					write(live, copy, level + 1)
				end
				else function(_, _, level: number)
					error(`this row comes from a computed list, so it cannot be changed; pass the state itself to {name}, and filter with \{ where = ... \}`, level + 1)
				end,
		})
		rows[key] = created
		return created
	end

	local function reorder(ids: { any }, before: any)
		local moving, moved, list = {}, {}, {}
		for _, key in ids do
			moving[key] = true
		end
		local current = listOf(peek(live))
		for _, item in ipairs(current) do
			if moving[id(item)] then
				table.insert(moved, item)
			end
		end
		for _, item in ipairs(current) do
			local key = id(item)
			if key == before then
				table.move(moved, 1, #moved, #list + 1, list)
			end
			if not moving[key] then
				table.insert(list, item)
			end
		end
		if before == nil then
			table.move(moved, 1, #moved, #list + 1, list)
		end
		live.value = list
	end

	return { keys = keys, row = row, reorder = if live then reorder else nil }
end

export type Cell = string | number | boolean

export type TableColumn = { title: string, value: string | ((item: any) -> Cell?), hidden: boolean? }

export type TableOptions<T> = RowOptions<T> & {
	selection: (State<{ string }> | State<{ number }>)?,
	filter: string?,
	empty: string?,
	columnMenu: string?,
	pageSize: number?,
	previous: string?,
	next: string?,
}

export type TreeOptions<T> = {
	id: ((item: T) -> string | number)?,
	title: ((item: T) -> string)?,
	children: ((item: T) -> { T }?)?,
	open: { string | number }?,
	selected: (State<string?> | State<number?>)?,
	onActivate: ((id: any) -> ())?,
}

local function reader(source: any): () -> any
	if type(source) == "function" then
		return source
	elseif isRef(source) then
		return function()
			return source.value
		end
	end
	return function()
		return source
	end
end

local function picked(extra: any, ...: string): any
	local kept = {}
	for _, name in { ... } do
		kept[name] = extra and extra[name]
	end
	return kept
end

local function Table<T>(
	label: Live<string>,
	source: Live<{ T }>,
	columns: { TableColumn },
	extra: TableOptions<T>?
): View
	local read = reader(source)
	local id: any = extra and extra.id or defaultId
	local where: any = extra and extra.where
	local headers, hidden = {}, {}
	for index, column in columns do
		headers[index] = column.title
		if column.hidden then
			table.insert(hidden, index)
		end
	end
	local function rows()
		local built: { any } = {}
		for _, item: any in read() do
			if where == nil or where(item) then
				local cells = table.create(#columns)
				for index, column in columns do
					local value = column.value
					local cell = if type(value) == "function" then (value :: any)(item) else item[value]
					cells[index] = if cell == nil then "" else cell
				end
				table.insert(built, { id = id(item), cells = cells })
			end
		end
		return built
	end
	return node("Table", options({
		label = label,
		rows = rows,
		headers = headers,
		hidden = hidden,
	}, picked(extra, "selection", "filter", "empty", "columnMenu", "pageSize", "previous", "next")))
end

local function branches(source: any, extra: any): () -> { any }
	local read = reader(source)
	local id: any = extra and extra.id or defaultId
	local title: any = extra and extra.title or function(item: any)
		return item.title
	end
	local children: any = extra and extra.children or function(item: any)
		return item.children
	end
	local function branch(items: { any }): { any }
		local built = table.create(#items)
		for index, item in items do
			built[index] = { id = id(item), cells = { title(item) }, children = branch(children(item) or {}) }
		end
		return built
	end
	return function()
		return branch(read())
	end
end

local function Tree<T>(label: Live<string>, source: Live<{ T }>, extra: TreeOptions<T>?): View
	return node("Tree", options({
		label = label,
		rows = branches(source, extra),
	}, picked(extra, "open", "selected", "onActivate")))
end

export type BrowserOptions<T> = {
	id: ((item: T) -> string | number)?,
	title: ((item: T) -> string)?,
	children: ((item: T) -> { T }?)?,
	path: (State<{ string }> | State<{ number }>)?,
}

local function ColumnBrowser<T>(label: Live<string>, source: Live<{ T }>, extra: BrowserOptions<T>?): View
	return node("ColumnBrowser", options({
		label = label,
		rows = branches(source, extra),
	}, picked(extra, "path")))
end

export type ToolbarItem =
	"separator"
	| "space"
	| { label: string, icon: string?, action: () -> (), disabled: boolean?, checked: boolean? }

local function Toolbar(
	label: Live<string>,
	items: { ToolbarItem } | () -> { ToolbarItem },
	extra: { vertical: boolean? }?
): View
	return node("Toolbar", options({ label = label, items = items }, extra))
end

export type SidebarLeaf = { id: string?, label: string, icon: string?, badge: string? }
export type SidebarItem = {
	id: string?,
	label: string,
	icon: string?,
	badge: string?,
	items: { SidebarLeaf }?,
}
export type SidebarGroup = { title: string?, items: { SidebarItem } }

export type SidebarOptions = {
	collapse: ("hidden" | "icons" | "never")?,
	side: ("left" | "right")?,
	toggle: Live<string>?,
}

local function Sidebar(
	label: Live<string>,
	selected: State<string> | State<string?>,
	groups: { SidebarGroup } | () -> { SidebarGroup },
	extra: SidebarOptions?
): View
	return node("Sidebar", options({ label = label, value = selected, groups = groups }, extra))
end

export type NavigationItem =
	{ label: string, action: () -> () }
	| { label: string, links: { { label: string, text: string?, action: () -> () } } }

local function NavigationMenu(
	label: Live<string>,
	items: { NavigationItem } | () -> { NavigationItem },
	extra: { current: number? }?
): View
	return node("NavigationMenu", options({ label = label, items = items }, extra))
end

export type StatusSection = { text: string, width: number? }

local function StatusBar(
	label: Live<string>,
	sections: ({ StatusSection } | () -> { StatusSection })?
): View
	return node("StatusBar", { label = label, sections = sections })
end

export type Addon = string | { icon: string } | { label: string, icon: string?, action: () -> () }

local function InputGroup(
	label: Live<string>,
	value: State<string>,
	extra: { before: { Addon }?, after: { Addon }?, placeholder: Live<string>? }?
): View
	return node("InputGroup", options({ label = label, value = value }, extra))
end

local function AvatarGroup(
	label: Live<string>,
	people: Live<{ string }> | Live<{ { name: string, initials: string? } }>
): View
	return node("AvatarGroup", { label = label, people = people })
end

local function NumericDisplay(
	label: Live<string>,
	value: Live<number>,
	extra: { digits: number?, base: ("decimal" | "hexadecimal" | "octal" | "binary")? }?
): View
	return node("NumericDisplay", options({ label = label, value = value }, extra))
end

local function WindowBar(content: Child): View
	return node("WindowBar", { content = content })
end

export type BubbleKind = "normal" | "secondary" | "muted" | "tinted" | "outline" | "plain" | "error"
export type Message = {
	author: string,
	bubbles: { string | { text: string, kind: BubbleKind?, reactions: string? } },
	initials: string?,
	header: string?,
	footer: string?,
	mine: boolean?,
}

local function Messages(label: Live<string>, messages: { Message } | () -> { Message }): View
	return node("Messages", { label = label, messages = messages })
end

local function Marker(
	label: Live<string>,
	extra: { kind: ("normal" | "border" | "separator")?, icon: string? }?
): View
	return node("Marker", options({ label = label }, extra))
end

export type AttachmentState = "idle" | "uploading" | "processing" | "error" | "done"

local function Attachment(
	label: Live<string>,
	extra: {
		detail: Live<string>?,
		icon: string?,
		state: Live<AttachmentState>?,
		progress: Live<number>?,
		onRemove: (() -> ())?,
		remove: Live<string>?,
	}?
): View
	return node("Attachment", options({ label = label }, extra))
end

export type Question = {
	id: string?,
	title: string,
	choices: { string }?,
	multiple: boolean?,
	placeholder: string?,
	required: boolean?,
}
export type Answers = { [string]: string | { string } }

local function Questions(label: Live<string>, questions: { Question }, action: (answers: Answers) -> ()): View
	return node("Questions", { label = label, questions = questions, action = action })
end

export type TextPart =
	string
	| {
		text: string,
		bold: boolean?,
		italic: boolean?,
		underline: boolean?,
		strikethrough: boolean?,
		code: boolean?,
		color: Color?,
		link: string?,
	}

local function RichText(parts: { TextPart } | () -> { TextPart }, extra: { onLink: ((link: string) -> ())? }?): View
	return node("RichText", options({ parts = parts }, extra))
end

export type Series = { label: string, values: { number } }

export type ChartOptions = { legend: boolean?, valueAxis: boolean?, donut: boolean? }

local function Chart(
	kind: "bar" | "line" | "area" | "pie" | "radar" | "radial",
	label: Live<string>,
	categories: Live<{ string }>,
	series: Live<{ Series }>,
	extra: ChartOptions?
): View
	return node("Chart", options({ kind = kind, label = label, categories = categories, series = series }, extra))
end

export type Mark = {
	shape: "line" | "path" | "rectangle" | "ellipse" | "circle" | "text",
	points: { { number } }?,
	steps: { { number } }?,
	closed: boolean?,
	x: number?,
	y: number?,
	width: number?,
	height: number?,
	radius: number?,
	thickness: number?,
	text: (string | number)?,
	size: number?,
	weight: Weight?,
	fill: Color?,
	stroke: Color?,
	dash: { number }?,
	round: boolean?,
}

local function Canvas(draw: (size: Size) -> { Mark }, extra: { label: string?, zoomable: boolean? }?): View
	return node("Canvas", options({ draw = draw }, extra))
end

export type CommandGroup = {
	title: string?,
	items: {
		{ label: string, action: () -> (), icon: string?, shortcut: string?, disabled: boolean? }
	},
}

local function CommandList(
	label: Live<string>,
	groups: { CommandGroup } | () -> { CommandGroup },
	extra: { placeholder: Live<string>?, empty: string? }?
): View
	return node("CommandList", options({ label = label, groups = groups }, extra))
end

export type Keyframe = { to: number, animation: Animation? } | { hold: number }

local function Keyframes(
	start: number,
	frames: { Keyframe },
	content: (value: State<number>) -> Child,
	extra: { trigger: Live<number>? }?
): View
	local value = state(start)
	return node("Keyframes", options({
		value = value,
		frames = frames,
		content = function()
			return content(value)
		end,
	}, extra))
end

local function ForEach<T>(source: Live<{ T }>, content: (row: Row<T>) -> Child, extra: RowOptions<T>?): View
	return node("ForEach", options({ rows = rowSource(source, "ForEach", extra), content = content }, extra))
end

local function List<T>(source: Live<{ T }>, content: (row: Row<T>) -> Child, extra: ListOptions<T>?): View
	return node("List", options({ rows = rowSource(source, "List", extra), content = content }, extra))
end

local function Theme(content: ThemeOptions): Theme
	local site = siteAt(2)
	local theme: any = { __theme = content, __file = site.file, __line = site.line }
	native.theme(theme)
	return theme
end

local function App(content: AppOptions): App
	local site = siteAt(2)
	return { __app = content, __file = site.file, __line = site.line } :: any
end

local COMMANDS = {
	"center",
	"show",
	"hide",
	"focus",
	"minimize",
	"restore",
	"zoom",
	"close",
	"startDrag",
	"move",
	"setFullScreen",
	"setEdited",
	"setDocument",
	"resize",
	"restyle",
}

local function windowOf(number: number): Window
	local window: any = { __number = number }
	for _, command in COMMANDS do
		window[command] = function(value: any)
			local problem = native.window.run(number, command, value, siteTable(siteAt(2)))
			if problem then
				error(`window.{command}: {problem}`, 2)
			end
		end
	end
	function window.state(): WindowState
		local now, stale = native.window.state(number)
		if stale then
			local site = siteAt(2)
			native.stale(site.file, site.line)
		end
		return now
	end
	return window
end

local window = windowOf(0)

local function openWindow(content: WindowOptions): Window
	local opened: Window
	local options: any = table.clone(content :: any)
	if type(content.body) == "function" then
		options.body = function()
			return content.body(opened)
		end
	end
	if options.parent then
		options.parent = options.parent.__number
	end
	local number, problem = native.window.open(options, siteTable(siteAt(2)))
	if number == nil then
		error(`ui.openWindow: {problem}`, 2)
	end
	opened = windowOf(number)
	return opened
end

local function animate(animation: Animation, change: () -> (), done: (() -> ())?)
	local problem = native.extras.animate(animation, change, done)
	if problem then
		error(`ui.animate: {problem}`, 2)
	end
end

local function announce(text: string, urgent: boolean?)
	local problem = native.extras.announce(text, urgent)
	if problem then
		error(`ui.announce: {problem}`, 2)
	end
end

local function documentOf(paper: any): any
	local function writable(name: string)
		if not native.writable() then
			error(`call {name} in an action, an effect, or a task`, 3)
		end
	end
	local function reader(name: string)
		return function()
			return paper[name](paper)
		end
	end
	local function step(name: string)
		return function()
			writable(name)
			return paper[name](paper)
		end
	end
	return {
		content = makeRef({
			__peek = function()
				return paper:peek()
			end,
			__track = function(_, level: number)
				local value, stale = paper:read()
				if stale then
					local file, line = debug.info(level + 1, "sl")
					native.stale(file or "?", line or 0)
				end
				return value
			end,
			__write = function(_, value: any)
				freeze(value)
				paper:set(value)
			end,
		}),
		replace = function(value: any)
			writable("replace")
			freeze(value)
			paper:replace(value)
		end,
		undo = step("undo"),
		redo = step("redo"),
		canUndo = reader("canUndo"),
		canRedo = reader("canRedo"),
		isEdited = reader("isEdited"),
		title = reader("title"),
		path = reader("path"),
	}
end

local function readText(file: string): any
	if utf8.len(file) == nil then
		error("the file is not UTF-8 text", 0)
	end
	return file
end

local function documents<T>(content: DocumentOptions<T>): Documents
	local given: any = table.clone(content :: any)
	local read: any = given.read or readText
	if given.write == nil then
		if type(given.blank) ~= "string" then
			error("ui.documents: give read and write functions when the content is not text", 2)
		end
		given.write = function(text: string)
			return text
		end
	end
	if type(read) == "function" then
		given.read = function(file: string)
			local value = (read :: any)(file)
			freeze(value)
			return value
		end
	end
	freeze(given.blank)
	local body: any = given.body
	if type(body) == "function" then
		given.body = function(paper: any, number: number)
			return (body :: any)(documentOf(paper), windowOf(number))
		end
	end
	local function run(command: string)
		return function(path: string?)
			local problem = native.documents.run(command, path)
			if problem then
				error(`documents.{command}: {problem}`, 2)
			end
		end
	end
	return {
		__documents = given,
		create = run("create"),
		choose = run("choose"),
		open = run("open"),
		save = run("save"),
		saveAs = run("saveAs"),
		revert = run("revert"),
		forgetRecent = run("forgetRecent"),
		recent = native.documents.recent,
	} :: any
end

return {
	App = App,
	documents = documents,
	animate = animate,
	announce = announce,
	window = window,
	openWindow = openWindow,
	Image = Image,
	Markdown = Markdown,
	Theme = Theme,
	state = state,
	stored = stored,
	translated = translated,
	formatNumber = formatNumber,
	formatDate = formatDate,
	formatTime = formatTime,
	derived = derived,
	focusedValue = focusedValue,
	gathered = gathered,
	binding = binding,
	effect = effect,
	task = task,
	onCleanup = onCleanup,
	VStack = VStack,
	HStack = HStack,
	ZStack = ZStack,
	ScrollView = ScrollView,
	Spacer = Spacer,
	Divider = Divider,
	PageBreak = PageBreak,
	Text = Text,
	Button = Button,
	TextField = TextField,
	TextEditor = TextEditor,
	Checkbox = Checkbox,
	Toggle = Toggle,
	Slider = Slider,
	Picker = Picker,
	RangeSlider = RangeSlider,
	Dial = Dial,
	NumberField = NumberField,
	CodeField = CodeField,
	ShortcutField = ShortcutField,
	ColorPicker = ColorPicker,
	Calendar = Calendar,
	DatePicker = DatePicker,
	TimeField = TimeField,
	ComboBox = ComboBox,
	RadioGroup = RadioGroup,
	ToggleButton = ToggleButton,
	ToggleGroup = ToggleGroup,
	Tabs = Tabs,
	Badge = Badge,
	Avatar = Avatar,
	Keys = Keys,
	Skeleton = Skeleton,
	Alert = Alert,
	EmptyState = EmptyState,
	Breadcrumb = Breadcrumb,
	Pagination = Pagination,
	Carousel = Carousel,
	Accordion = Accordion,
	GroupBox = GroupBox,
	Form = Form,
	FormRow = FormRow,
	Field = Field,
	SplitView = SplitView,
	Timeline = Timeline,
	toast = toast,
	Table = Table,
	Tree = Tree,
	ColumnBrowser = ColumnBrowser,
	Toolbar = Toolbar,
	Sidebar = Sidebar,
	NavigationMenu = NavigationMenu,
	StatusBar = StatusBar,
	InputGroup = InputGroup,
	AvatarGroup = AvatarGroup,
	NumericDisplay = NumericDisplay,
	WindowBar = WindowBar,
	Messages = Messages,
	Marker = Marker,
	Attachment = Attachment,
	Questions = Questions,
	RichText = RichText,
	Chart = Chart,
	Canvas = Canvas,
	CommandList = CommandList,
	Keyframes = Keyframes,
	Progress = Progress,
	Spinner = Spinner,
	Show = Show,
	ForEach = ForEach,
	List = List,
	Link = Link,
	ShareButton = ShareButton,
	Shape = Shape,
	Svg = Svg,
	Grid = Grid,
	FirstThatFits = FirstThatFits,
	SizeReader = SizeReader,
	SidePanel = SidePanel,
	Searchable = Searchable,
	NavigationStack = NavigationStack,
	Video = Video,
	Audio = Audio,
}
