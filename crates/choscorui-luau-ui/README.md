# choscorui-luau-ui

This crate makes ChoscorUI apps from Luau. A Luau file describes the views, the state, and the theme. The Rust engine does the layout, the paint, and the input.

## Use

1. Write a file that returns `ui.App`. [`examples/todos.luau`](examples/todos.luau) is a full app.
2. Do a check without a window: `cargo run -p choscorui-luau-ui -- --check main.luau`.
3. Run the app: `cargo run -p choscorui-luau-ui -- main.luau`.

[`examples/repositories`](examples/repositories/main.luau) is an app with more than one file. It gets data from GitHub, saves it, and refreshes it. Run it with its permissions:

```sh
cargo run -p choscorui-luau-ui -- --id com.example.repositories --allow-host api.github.com crates/choscorui-luau-ui/examples/repositories/main.luau
```

An app in Rust opens the same file with `LuauApp::builder().open(file)`. `LuauApp::run` opens a window where `choscorui` has a backend. `LuauApp::headless` needs no window.

## Access

An app starts without access to files and hosts. The command gives access with these options, and `LuauAppBuilder` has a method for each of them:

| Option | Method | Result |
|---|---|---|
| `--id` | `identifier` | The app has its own data folder and a log file |
| `--allow-host` | `permissions` | The app can connect to this host |
| `--allow-read` | `permissions` | The app can read the files in this folder |
| `--allow-write` | `permissions` | The app can change the files in this folder |

The [libraries](../choscorui-luau/README.md#libraries) do work that waits, such as `http` and `fs`. Call them in an action of a control or in `ui.task`, and the window continues to respond. Records of the `log` library go to the same log as the records of the engine.

## State

A view function runs one time. A function argument, such as `Text(function() return name.value end)`, runs again when a state that it read changes.

| Call | Result |
|---|---|
| `ui.state(value)` | A value that views follow. Read and write `.value`. |
| `state:update(change)` | Change a copy of the table, then set it |
| `state:field(name)` | A state for one field of the table |
| `state:peek()` | The value now, without a subscription |
| `ui.derived(compute)` | A value that other states supply |
| `ui.binding(get, set)` | A state with its own read and write functions |
| `ui.effect(run)` | Run again when a state that it read changes |
| `ui.task(run)` | Run a task that stops when the view leaves |
| `ui.onCleanup(run)` | Run one time when the view leaves |

A state freezes its table. Use `state:update` to change it.

## Lists

`ui.ForEach` builds each row. `ui.List` scrolls and builds only the visible rows. Each row gets a state, and a write to it changes the original list. A table item needs an `id` field or the `id` option. The `where` option filters the rows.

## Themes

The controls have no look of their own. They keep their behavior, layout, keyboard input, and accessibility. A theme, a named style, or a modifier supplies each color, border, corner, shadow, and space.

`ui.Theme` has the colors and the styles. A style name is a control, such as `Button`, or a control and a name, such as `["Button.danger"]`. Use the second form with `:style("danger")`.

A modifier on the view replaces a value of the named style. The named style replaces a value of the control style. In one style, a state such as `hover` replaces the base value. A style does not change the children of a view.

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
| `Progress` | `fill` |
| `Dialog` | `backdrop` |
| `Tooltip` | `arrow` |

The command `choscorui-run` reads a theme file again when you save it. The app keeps its state. Put the theme in a different file from the main file.

## Errors

Each problem has the file, the line, and the correction. A part of the view with an error shows the message in its place, and the other parts continue. `LuauAppBuilder::on_problem` gets each problem.
