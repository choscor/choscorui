# choscorui-luau-ui

Write ChoscorUI apps in Luau. A Luau file describes the views, the state, and the theme. The Rust engine does the layout, the paint, and the input.

## Use

1. Write a file that returns `ui.App`. [`examples/todos.luau`](examples/todos.luau) is a full app.
2. Do a check without a window: `choscorui run --check main.luau`.
3. Run the app: `choscorui run main.luau`.

[`examples/repositories`](examples/repositories/main.luau) is an app with more than one file. It gets data from GitHub, saves it, and refreshes it. Its [`choscorui.toml`](examples/repositories/choscorui.toml) file has its name and its permissions.

To use the command from this repository, write `cargo run -p choscorui-cli --` in place of `choscorui`.

## Build

`choscorui build` makes an app that runs on a computer without ChoscorUI.

1. Write `choscorui.toml` beside the main file.
2. Run `choscorui build` in that folder. The command checks the app first.
3. Get the app from the `build` folder.

```toml
name = "Notes"
id = "com.example.notes"
version = "1.0.0"
icon = "icon.png"
exclude = ["drafts"]
links = ["notes"]

[permissions]
hosts = ["api.example.com"]
read = ["~/Documents"]
```

| Setting | Use |
|---|---|
| `name`, `id`, `version` | The name, the identifier, and the three numbers of the version. An app needs them. |
| `main` | The main file. The default is `main.luau`. |
| `icon` | A PNG image of 1024 by 1024 pixels |
| `exclude` | Files and folders that the app does not contain |
| `links` | The links that the app can claim, such as `notes:` |
| `permissions` | The lists `hosts`, `read`, `write`, `programs`, and `variables`, and the switches `shortcuts`, `startup`, and `updates` |

The app contains each file in the folder, except `build`, the `exclude` list, and names that start with a dot. People can read these files, so keep passwords out of the folder.

The command makes an app for the system on which it runs:

| System | Result |
|---|---|
| macOS | `Notes.app`, for Apple silicon and Intel if you use the downloaded command |
| Windows | The folder `Notes` with `Notes.exe`. Keep the files of the folder together. |
| Linux | The folder `Notes` with the program `Notes`, a desktop entry, and the icon |

An app from the internet shows a warning until you sign it. On macOS, sign it with your Developer ID, then send it to Apple for notarization:

```sh
codesign --force --options runtime --timestamp --sign "Developer ID Application: Your Name" build/Notes.app
```

On Windows, sign `Notes.exe` with `signtool`.

Give people the `THIRD-PARTY-NOTICES.txt` file of the download together with your app.

## Access

An app starts without access to files, hosts, programs, or environment variables. The `permissions` of `choscorui.toml` give access, and so do these options of `choscorui run`:

| Option | Result |
|---|---|
| `--id` | The app has its own data folder and a log file |
| `--allow-host` | The app can connect to this host, with an optional port. `*.example.com` allows each subdomain. |
| `--allow-read` | The app can read the files in this folder |
| `--allow-write` | The app can change the files in this folder |
| `--allow-program` | The app can run this program, by its exact name or path |
| `--allow-variable` | The app can read this environment variable |
| `--allow` | The app can use `shortcuts`, `startup`, `updates`, or `links` |

The [libraries](../choscorui-luau/README.md#libraries) do work that waits, such as `http` and `fs`. Call them in an action of a control or in `ui.task`, and the window continues to respond.

## Log

An app with an `id` writes a log file. Each line is one JSON object with the time, level, target, message, and run.

| System | File |
| --- | --- |
| macOS | `~/Library/Logs/<app id>/app.log` |
| Linux | `~/.local/state/<app id>/app.log` |
| Windows | `%LOCALAPPDATA%\<app id>\Logs\app.log` |

- The log records starts, stops, windows, view errors, panics, slow frames, and slow updates.
- It does not record typed text, file paths, or URLs that the user opens.
- Set `CHOSCORUI_LOG` to `trace`, `debug`, `info`, `warn`, or `error` to change the level. The `trace` level records the time of each frame.
- A built app also records its [problems](#errors), and a problem can contain a file path.
- The library `@choscorui/log` writes your own records to the same file.
- `desktop.lastCrash()` gives the records of the last run, if that run did not stop correctly. Show them or send them only when the user agrees.

## Desktop

The library `@choscorui/desktop` connects an app to the system. An error has a `kind`, such as `unsupported` on a system without the function.

| Call | Result |
|---|---|
| `copy(text)`, `paste()` | Write and read the text of the clipboard |
| `open(url)` | Open an `http`, `https`, or `mailto` link |
| `claimLinks(scheme)`, `claimsLinks(scheme)` | Make the app the default for links such as `notes:`, and ask if it is the default. The app needs the scheme in `links`, or `--allow links`. |
| `reveal(path)` | Show a file that the app can read in the file manager |
| `chooseFile`, `chooseFiles`, `chooseFolder`, `chooseSaveFile` | Ask the user for a path. `folder` is the first folder, and `confirm` is the label of the button. |
| `notify(options)`, `removeNotification(id)` | Show and remove a notification |
| `setBadge(text)`, `setProgress(fraction)` | Change the app icon |
| `requestAttention(untilActive)` | Move the app icon to ask for attention, once or until the user comes back |
| `notificationPermission()`, `askForNotifications()` | `ask`, `pending`, `granted`, or `denied`, and the question of the system |
| `screens()`, `pointer()` | The place of each screen and of the pointer, in the coordinates of a window |
| `quit()`, `relaunch()` | Quit without a question, or quit and start again |
| `addFont(path)` | Add a font file before a view uses it. The result is the list of its families for `fontFamily`. |
| `copyContent(content)`, `pasteContent()` | Write and read `text`, `html`, `url`, and `files` on the clipboard |
| `clipboardChanges()` | A number that changes when the clipboard changes |
| `trash(path)` | Move a file that the app can change to the trash |
| `addRecentFile(path)`, `recentFiles()`, `clearRecentFiles()` | Keep the list of recent files |
| `alert(options)` | Show a system alert. The result is the number of the button. |
| `authenticate(reason)` | Ask the user for a fingerprint or a password. The result is `true` or `false`. |
| `print(paper)`, `pdf(paper)` | Print the `content` view on pages, or get the data of a PDF |
| `power()`, `idleTime()` | The battery, and the seconds since the last input |
| `keepAwake(reason, what)` | Keep the `system` or the `display` awake. Call the result to stop. |
| `about()` | The name and the version of the app |
| `usage()` | The processor time and the memory that the app uses |
| `lastCrash()` | The last log records of the previous run, if it stopped with a crash |

A printed page uses the colors that the theme had when the window opened. `ui.PageBreak()` in a `VStack` starts a new page.

After the user chooses a file or a folder, the app can read and change it until the app quits.

`ui.App` has these options for the system:

- `onClose` runs when the user closes the window or quits. It can wait, for example to save a file. The window stays open if it returns `false`.
- `onQuit` runs before `onClose` when the user quits. The app stays open if it returns `false`.
- `onActivate` and `onDeactivate` run when the user comes to the app and leaves it.
- `stayOpen = true` keeps the app open without a window. Then `ui.window.show()` opens the main window again.
- `onNotification` gets the `id`, the `action`, and the `reply` when the user answers a notification. The action of a click on the notification is `open`.
- `onOpen` gets the `files` and the `links` that the user opens with the app. The app can read and change these files.
- `onSleep` and `onWake` run when the computer sleeps and wakes.
- `developerTools = true` lets Command-Option-I open the view inspector and the frame times.

### Menus and the tray

```luau
return ui.App({
	title = "Timer",
	menus = { "app", { title = "Timer", items = commands }, "edit", "window" },
	trays = { { title = "Timer", image = "tray.png", items = commands } },
	dockMenu = commands,
	body = body,
})
```

The `menus` option is the menu bar. The names `app`, `file`, `edit`, and `window` are the standard menus. The `file` menu is for an app with [documents](#documents). Each item has a `label`, an `action`, and other options such as `shortcut`. An item with a `role`, such as `{ role = "closeWindow" }`, does a standard action of the system.

`ui.Toolbar(label, items)` shows commands in the window. An item has a `label`, an `icon`, an `action`, and the options `disabled` and `checked`. The other items are `"separator"` and `"space"`. Items without space go to a menu. `vertical = true` makes a column.

The `trays` option shows items in the menu bar of macOS or in the tray of other systems. Use `onClick(frame)` instead of `items` to open your own window. An image has one color, except with `colored = true`.

Write the lists as functions to follow states. `showInDock = false` hides the icon of the app in the Dock.

## State

A view function runs one time. A function argument, such as `Text(function() return name.value end)`, runs again when a state that it read changes.

| Call | Result |
|---|---|
| `ui.state(value)` | A value that views follow. Read and write `.value`. |
| `state:update(change)` | Change a copy of the table, then set it |
| `state:field(name)` | A state for one field of the table |
| `state:peek()` | The value now, without a subscription |
| `ui.stored(key, value)` | A state that the app keeps after it quits |
| `ui.derived(compute)` | A value that other states supply |
| `ui.binding(get, set)` | A state with its own read and write functions |
| `ui.effect(run)` | Run again when a state that it read changes |
| `ui.task(run)` | Run a task that stops when the view leaves |
| `ui.onCleanup(run)` | Run one time when the view leaves |

A state freezes its table. Use `state:update` to change it.

`ui.stored` writes the value to the settings file of the app, so the app needs an id. The value is a boolean, a number, text, or a table that JSON can hold. Each call with the same key gives the same state.

`ui.focusedValue()` is a state with the value of the view that has the keyboard focus. Give the value with `:focusedValue(state, value)`, and give the value of the window with `:windowValue(state, value)`. A menu command can read it.

`ui.gathered()` is a state with a list of values from the views below. Each view adds one value with `:gives(state, value)`, and the list has the order of the views.

## Controls

Each control writes to the state that you give it. The label is also the name for a screen reader.

| Control | State | Options |
|---|---|---|
| `ui.TextField`, `ui.TextEditor` | Text | `kind`, `placeholder`, `maxHeight`, `spellCheck` |
| `ui.NumberField` | A number | `min`, `max`, `step`, `digits` |
| `ui.CodeField` | The digits of a code | `length` |
| `ui.ShortcutField` | A shortcut, such as `"cmd+k"` | `placeholder`, `chords` |
| `ui.Checkbox` | `true`, `false`, or `"mixed"` | |
| `ui.Toggle`, `ui.ToggleButton` | `true` or `false` | `icon` for the button |
| `ui.Slider`, `ui.Dial` | A number | `min`, `max`, `step`, `vertical`, `wraps` |
| `ui.RangeSlider` | `{ low = 2, high = 6 }` | `min`, `max`, `step` |
| `ui.Picker`, `ui.ComboBox` | One choice, or `nil` | `placeholder`, `custom` |
| `ui.RadioGroup`, `ui.Tabs` | One choice | |
| `ui.ToggleGroup` | One choice, or a list with `multiple = true` | `icons`, `multiple` |
| `ui.ColorPicker` | A color, such as `"#FF8800"` | |
| `ui.DatePicker`, `ui.Calendar` | A date, such as `"2026-10-12"`, or a list of dates | `choose`, `min`, `max`, `placeholder` |
| `ui.TimeField` | A time, such as `"09:30"` | `kind` |

The `kind` of a `ui.TextField` is `text`, `password`, `email`, `phone`, `url`, `search`, or `number`. These options limit what people can type:

- `maxLength` is the largest number of characters.
- `accepts(text)` returns `false` to refuse a change.
- `mask` is a pattern, such as `"00-00"`. `0` is a digit, `A` is a letter, `N` is a letter or a digit, and `X` is any character.

The choices of a control are a list of text, or a state with the list. `custom = true` lets people write text that is not in the list of a `ui.ComboBox`.

`ui.Tabs(label, state, choices, content)` shows the result of `content(tab)` below the tabs. The `choose` option of a calendar is `"one"`, `"range"`, or `"several"`. The `kind` option of a time field is `"time"`, `"date"`, or `"dateTime"`.

These controls show information or hold other views:

| Control | Use |
|---|---|
| `ui.Badge(label)`, `ui.Avatar(name, initials)`, `ui.Keys(shortcut)` | Show a short label, a person, or a shortcut |
| `ui.Alert(title, text)`, `ui.EmptyState(title, text)` | Show a message with an `icon` and `actions` |
| `ui.Skeleton(label, options)` | Keep the place of content that loads |
| `ui.Breadcrumb(label, names, action)` | Show the path to the current page |
| `ui.Pagination(label, page, pages)`, `ui.Carousel(label, current, slides)` | Move through pages, with a state for the number |
| `ui.Accordion(label, open, items)` | Open and close sections, with a state for the list of open titles |
| `ui.Sidebar(label, selected, groups)` | Choose a page from groups of items, with a state for the `id` |
| `ui.NavigationMenu(label, items)` | Show links in panels below a row of titles |
| `ui.StatusBar(text, sections)`, `ui.WindowBar(content)` | Show text at the bottom of a window, or put views in the title bar |
| `ui.InputGroup(label, text, options)` | Put text, icons, or buttons `before` and `after` a text field |
| `ui.Messages(label, messages)`, `ui.Marker(label)`, `ui.Attachment(name, options)` | Show a conversation, a date between messages, or a file |
| `ui.Questions(label, questions, action)` | Ask one question at a time, and run `action(answers)` at the end |
| `ui.AvatarGroup(label, names)`, `ui.NumericDisplay(label, number)` | Show some people, or a number with the digits of a clock |
| `ui.GroupBox(title, content)` | Put a title above a group of views |
| `ui.Form(rows)`, `ui.FormRow(label, control)` | Align labels and controls in two columns |
| `ui.Field(label, control, options)` | Add a `description` and an `error` to a control |
| `ui.SplitView(label, sizes, content)` | Let people change the sizes of panes |
| `ui.CommandList(label, groups, options)` | Find and run a command |

`ui.toast(content)` shows a short message above the window. Call `update` or `dismiss` on its result to change or close the message:

```luau
local saving = ui.toast({ title = "Saving", kind = "loading" })
saving.update({ title = "Saved", kind = "success" })
```

## Tables, trees, and charts

```luau
ui.Table("People", people, {
	{ title = "Name", value = "name" },
	{ title = "Age", value = function(person) return person.age end },
}, { selection = chosen, filter = "Find a person" })
```

People sort a table with its column titles. The `selection` state has a list of ids. The other options are `id`, `where`, `empty`, `columnMenu`, and `pageSize`.

`ui.Tree(label, roots, options)` shows rows inside rows. Each item has an `id`, a `title`, and `children`. Use the options with the same names to read them from other fields. The `selected` state has one id, and `onActivate(id)` runs for a double-click or Enter.

`ui.ColumnBrowser(label, roots, options)` shows each level of the same rows in its own column. The `path` state has the id of the chosen row in each column.

`ui.Chart(kind, label, categories, series, options)` draws a `bar`, `line`, `area`, `pie`, `radar`, or `radial` chart. Each series has a `label` and its `values`.

## Lists

`ui.ForEach` builds each row. `ui.List` scrolls and builds only the visible rows. Each row gets a state, and a write to it changes the original list. A table item needs an `id` field or the `id` option. The `where` option filters the rows.

`axis = "horizontal"` puts the rows side by side, and `rowWidth` is the width of each row.

These options of `ui.List` let people select and change rows. An id identifies each row.

| Option | Result |
|---|---|
| `selected` | A state with the id of one row, or `nil` |
| `selection` | A state with a list of ids |
| `reorder` | People move rows, and the list in the state changes |
| `onMove(ids, before)` | Your function moves the rows. `before` is `nil` at the end. |
| `onDelete(ids)` | People pressed Delete on the selected rows |
| `onActivate(id)` | People double-clicked a row or pressed Enter |

## Scroll views

The `position` option of `ui.ScrollView` is a state with the offset in points. Write to it to scroll, and use `math.huge` for the end. Write an id to the `target` state to show the view that has the same `:scrollId(id)`.

The `onScroll`, `onNearEnd`, `snap`, `followEnd`, `indicators`, and `bounces` options change how the view scrolls.

## Layout and screens

`ui.Grid` puts views in columns. A column is a width, `"fill"`, `"fit"`, or `{ min = 100, max = 300 }`. A number of columns makes columns of equal width. `:span(columns, rows)` makes one cell larger.

`ui.SizeReader` gives its content a state with the `width` and the `height`. `ui.FirstThatFits` shows the first child that has sufficient space.

`ui.NavigationStack(path, root, screen)` shows one screen above the other. The `path` state has the list of routes, and each route is text or a number. Add a route to open a screen. The `screen` function gets a route and returns a table with a `title`, a `content` function, and an optional `actions` function.

`ui.SidePanel({ open = state, panel = content, ... })` shows a panel at the side of its views. `ui.Searchable({ label = "Find", query = state, ... })` puts a search field above its views. Command-F moves the keyboard focus to the field, and Escape clears it.

| Modifier | Result |
|---|---|
| `:dialog(title, open, content)` | Show a dialog while the `open` state is true |
| `:sheet(title, open, content, options)` | Show a sheet at a `side` of the window |
| `:drawer(title, open, content, options)` | Show a sheet that the user can drag away |
| `:popover(open, content)` | Show a small panel near the view |
| `:hoverCard(content)` | Show a small panel while the pointer rests on the view |

The `stops` option of a sheet has the sizes at which it can rest, such as `{ 120, 0.5, 1 }`. A stop of not more than 1 is a part of the window. The user drags the sheet from one stop to the next, and the `stop` state has the number of the stop.

## Drawing and media

| View | Result |
|---|---|
| `ui.RichText(parts, options)` | Text with parts such as `{ text = "now", bold = true }`. A part can be `italic`, `underline`, `strikethrough`, or `code`, and can have a `color` or a `link`. |
| `ui.Markdown(text, options)` | Text from Markdown |
| `ui.Shape(name, options)` | A `rectangle`, `rounded`, `capsule`, `ellipse`, or `circle` with a `fill`, `gradient`, or `stroke` |
| `ui.Canvas(draw, options)` | The marks that `draw(size)` returns |
| `ui.Svg(source, label, options)` | A vector image from a file or from `{ text = ... }` |
| `ui.Video(source, label, options)` | A film with the controls of the system |
| `ui.Audio(source, options)` | Sound without a view |
| `ui.Link(label, url)` | A link that opens in the browser |
| `ui.ShareButton(label, content)` | The share menu of the system |

A gradient has two or more `colors`, and optional `stops` from 0 to 1. It goes `from` one place `to` another place, or starts at a `center`. Use it in a shape or with `:gradient(gradient)`.

A mark of a canvas is a table with a `shape`. The shapes are `line`, `path`, `rectangle`, `ellipse`, `circle`, and `text`:

```luau
ui.Canvas(function(size)
	return {
		{ shape = "line", points = { { 0, 0 }, { size.width, level.value } }, stroke = "#FF8800", width = 2 },
		{ shape = "circle", x = 20, y = 20, radius = 8, fill = "foreground" },
	}
end, { label = "Level", zoomable = true })
```

The canvas draws again when its size or a state that `draw` reads changes. Each step of a `path` has 2 numbers for a line, or 4 or 6 numbers for a curve.

The `playing` and `position` options of a film are states. Write to them to control the film. They also follow the film. An address on the internet needs access to the host.

| Modifier | Result |
|---|---|
| `:clip(shape)`, `:blur(radius)` | Cut the view to a shape, and blur what is behind it |
| `:zIndex(order)` | Put the view above or below the views at its side |
| `:onAppear`, `:onDisappear`, `:onSize` | Run a function when the view arrives, leaves, or changes its size |
| `:onCopy`, `:onCut`, `:onPaste` | Answer the edit commands when the keyboard focus is in the view |
| `:allowsInput(on)` | Let the pointer pass through the view |
| `:accessibilityRole(role)`, `:accessibilityBusy(on)` | Say what the view is, such as `button`, and that it is busy |
| `:combined()` | Read the view as one element in a screen reader |
| `:fixedSize()` | Keep the natural size of the view |
| `:keepTogether()` | Do not divide the view between two printed pages |

`ui.announce(text, urgent)` tells a screen reader about a change.

## Input and motion

| Modifier | Result |
|---|---|
| `:onTap`, `:onDoubleTap`, `:onLongPress`, `:onHover` | Run a function for a pointer |
| `:onDrag`, `:onWheel`, `:onMagnify`, `:onRotate` | Follow a movement |
| `:onPointerMove(run)` | Get the place of the pointer, or `nil` when it leaves |
| `:focusable()`, `:onKey(key, run)` | Let the view take the keyboard focus, and run a function for a key |
| `:dragsWindow()` | Move the window when the user drags the view |
| `:draggable(value)`, `:onDrop(formats, run, over)` | Move data in and out of the app |
| `:contextMenu(items)`, `:menu(open, items)` | Show a menu |
| `:animation(animation)` | Animate each change of the modifiers before it |
| `:layoutAnimation(animation)` | Animate the position and the size |
| `:matched(id)` | Move from the last place of a view with the same id |
| `:anchor(place)` | The point that `:scale` and `:rotation` keep in its place, such as `topLeft` |
| `:transition(transition)` | Animate the view when it arrives and leaves |
| `:findable()` | Find text in the view with Command-F |

An animation is a name, such as `"snappy"`, or a table, such as `{ curve = "easeOut", duration = 0.2 }`. All times are in seconds.

`ui.animate(animation, change, done)` animates all that `change` changes, and runs `done` at the end.

## Window

The `window` option of `ui.App` has the style of the window, such as `titleBar`, `level`, and `backdrop`. An action can call `ui.window`, for example `ui.window.minimize()`. `ui.window.restyle(style)` changes the style, and `ui.window.state()` gives the size and the state of the window.

`ui.openWindow(options)` opens one more window and returns it. The window has the same functions as `ui.window`:

```luau
local editor = ui.openWindow({
	id = "editor",
	title = "Editor",
	width = 480,
	height = 320,
	body = function(window)
		return ui.Button("Done", window.close)
	end,
})
```

| Option | Result |
|---|---|
| `id` | A second call with the same id shows the window that is open |
| `parent` | The window stays above this window and closes with it |
| `modal` | The parent, or the main window, waits until this window closes |
| `position` | The first place of the window: `"center"`, or `{ x = 20, y = 40 }` |
| `remember` | A name. The window opens again at its last place. The app needs an id. |
| `hidden` | The window opens without a view on the screen, until you call `show` |
| `tabs` | A name. On macOS, windows with the same name are tabs of one window. |
| `onClose` | Runs when the user closes the window. The window stays open if it returns `false`. |

`ui.App` also has `position`, `remember`, `hidden`, and `tabs`.

## Languages

```luau
return ui.App({
	title = "Files",
	locale = ui.stored("language", "default"),
	translations = {
		default = { files = { one = "{count} file", other = "{count} files" } },
		vi = { files = { other = "{count} tệp" } },
	},
	body = function()
		return ui.Text(ui.translated("files", { count = count }))
	end,
})
```

`ui.translated(key, values)` gives a text that follows the `locale` option and each state in `values`. The number `count` selects the plural form. A text that a language does not have comes from `default`.

`ui.formatNumber(value, digits)`, `ui.formatDate(date, "long")`, and `ui.formatTime(time)` write a value in the format of the language. Call them in a function argument, so that the view follows the language. A language such as Arabic also mirrors the layout.

The keys that start with `choscorui.` are the texts of the standard controls, such as `choscorui.cancel`. A translation can replace them.

## Documents

An app that edits files has one window for each document:

```luau
local notes = ui.documents({
	types = { "txt" },
	blank = "",
	autosave = true,
	body = function(document)
		return ui.TextEditor("Note", document.content)
	end,
})

return ui.App({ title = "Notes", width = 480, height = 320, documents = notes })
```

The app gets a File menu, the list of recent files, undo, and a question before an edited document closes. It also asks when another app changes the file.

| Option | Result |
|---|---|
| `types` | The extensions of the files |
| `blank` | The content of a new document |
| `read(file)`, `write(content)` | Change the data of the file to the content, and back. Text does not need them. An `error` stops the call and the user sees the message. |
| `autosave` | Save a document that has a file some seconds after a change |
| `body(document, window)` | The view of one document |

`document.content` is a state, and quick changes to it are one step to undo. `document.replace(content)` is always one step. The other functions are `undo`, `redo`, `canUndo`, `canRedo`, `isEdited`, `title`, and `path`.

The result of `ui.documents` has the functions `create`, `choose`, `open(path)`, `save`, `saveAs`, `revert`, `recent`, and `forgetRecent`. The app can open a path that it can read and change, or a recent file. The user can open all other files.

## Themes

The controls have no look of their own. They keep their behavior, layout, keyboard input, and accessibility. A theme, a named style, or a modifier supplies each color, border, corner, shadow, and space.

`ui.Theme` has the colors and the styles. A style name is a control, such as `Button`, or a control and a name, such as `["Button.danger"]`. Use the second form with `:style("danger")`.

A modifier on the view replaces a value of the named style. The named style replaces a value of the control style. In one style, a state such as `hover` replaces the base value. A style does not change the children of a view.

A theme follows the light or dark mode of the system. Its `scheme` option keeps one mode. Give a color for each mode with `{ light = "#ffffff", dark = "#16181c" }`.

Four colors always exist, and `colors` can replace each of them:

| Color | Use |
|---|---|
| `background` | The window, menus, dialogs, and tooltips |
| `foreground` | Text and the marks of a control |
| `focus` | The outline of the control with keyboard focus |
| `selection` | Selected text, painted at one quarter of its strength |

The `parts` table of a style changes one part of a control:

| Control | Parts |
|---|---|
| `TextField` | `placeholder`, `icon` |
| `TextEditor` | `placeholder`, `selection` |
| `Checkbox` | `label` |
| `Toggle` | `thumb`, `label` |
| `Slider` | `fill`, `thumb` |
| `Picker` | `value`, `placeholder`, `icon`, `menu`, `item`, `check`, `scrollUp`, `scrollDown` |
| `ComboBox` | `value`, `placeholder`, `menu`, `item`, `check` |
| `RadioGroup` | `mark`, `label` |
| `Tabs` | `tab`, `indicator` |
| `Dial` | `track`, `fill`, `thumb` |
| `Calendar` | `caption`, `weekday`, `day`, `range`, `previous`, `next` |
| `DatePicker` | `placeholder`, `menu` |
| `Progress` | `fill` |
| `Dialog`, `Sheet`, `Drawer` | `backdrop` |
| `Tooltip` | `arrow` |
| `Menu` | `item`, `separator` |
| `Avatar` | `initials` |
| `Alert` | `title`, `text`, `icon` |
| `EmptyState` | `title`, `text`, `icon` |
| `Breadcrumb` | `link`, `current`, `separator` |
| `Pagination` | `page`, `previous`, `next` |
| `Carousel` | `previous`, `next` |
| `Accordion` | `title`, `text`, `icon` |
| `GroupBox` | `title` |
| `Field` | `label`, `description`, `error` |
| `SplitView` | `handle`, `grip` |
| `Table` | `header`, `row`, `cell` |
| `Tree` | `row`, `arrow` |
| `CommandList` | `field`, `title`, `item`, `shortcut` |
| `Toast` | `title`, `text`, `icon`, `action`, `close` |

`ui.NumberField`, `ui.TimeField`, and `ui.ShortcutField` use the style of `TextField`. `ui.RangeSlider` uses the style of `Slider`.

The command `choscorui run` reads a theme file again when you save it, and the views do not start again. Put the theme in a different file from the main file.

## Saved changes

The command `choscorui run` reads the Luau files of the app again when you save one. The window stays open and shows the new views. If a file has an error, the earlier views continue, and the command prints the error.

A state keeps its value when its line did not change and the line ran one time. A state in a row of a list starts again. The size and the style of the window do not change until you start the app again.

## Errors

Each problem has the file, the line, and the correction. A part of the view with an error shows the message in its place, and the other parts continue.
