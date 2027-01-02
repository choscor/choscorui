<h1 align="center">
  <img src=".github/images/icon.svg" alt="ChoscorUI icon, a dog looking over an app window" width="128">
  <br>ChoscorUI
</h1>
<p align="center">
  Native desktop apps for macOS, Linux and Windows, written in Luau.
  <br />
  <a href="#about">About</a>
  ·
  <a href="#use">Use</a>
  ·
  <a href="CONTRIBUTING.md">Contributing</a>
</p>

## About

ChoscorUI makes desktop apps from [Luau](https://luau.org), a small and fast scripting language with types.
You describe a window with views and state, and ChoscorUI does the layout, the paint, the input and the accessibility.
It has the controls of a desktop app, from buttons and text fields to lists, menus and dialogs.

ChoscorUI talks to each system directly. It has no web view.
An app runs in a sandbox, and it opens only the files and the hosts that you permit.
When you save a file, the open window shows the change.

## Use

Install the `choscorui` command on macOS or Linux:

```sh
curl -fsSL https://github.com/choscor/choscorui/releases/latest/download/install.sh | sh
```

On Windows, use PowerShell:

```powershell
irm https://github.com/choscor/choscorui/releases/latest/download/install.ps1 | iex
```

Write an app in `main.luau`:

```luau
local ui = require("@choscorui/ui")

local function Counter()
	local count = ui.state(0)

	return ui.VStack({
		spacing = 12,
		ui.Text(function()
			return `{count.value} clicks`
		end):font("title"),
		ui.Button("Click", function()
			count.value += 1
		end):padding(10):border("foreground"):radius(8),
	}):padding(20)
end

return ui.App({ title = "Counter", width = 320, height = 240, body = Counter })
```

Run it:

```sh
choscorui run main.luau
```

To give the app to other people, [build it](crates/choscorui-luau-ui/README.md#build). They install nothing else.

The [guide](crates/choscorui-luau-ui/README.md) describes the views, the state, the themes and the desktop functions. [todos.luau](crates/choscorui-luau-ui/examples/todos.luau) is a larger app.

ChoscorUI supports these systems:

| System | Needs |
| --- | --- |
| macOS 15 or later | Nothing more |
| Linux | Wayland or X11, and the [system libraries](crates/choscorui-linux/README.md#system-libraries) |
| Windows 10 version 1903 or later | Nothing more |

## Contribute

To report a bug or ask for a change, [create an issue](https://github.com/choscor/choscorui/issues).
ChoscorUI does not accept external pull requests. See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

ChoscorUI is licensed under the [Apache License 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your option.
