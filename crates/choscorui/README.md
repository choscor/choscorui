# choscorui

`choscorui` is the crate that an app uses to make ChoscorUI windows. It contains no `unsafe` code. The `prelude` module has the types that most apps use.

On a target without a backend, the crate compiles and `App::run` returns `AppError::Unsupported`.

## Log

An app that sets `App::id` writes its own log file. Each line is one JSON object with the time, level, target, message, and run.

| System | File |
| --- | --- |
| macOS | `~/Library/Logs/<app id>/app.log` |
| Linux | `~/.local/state/<app id>/app.log` |
| Windows | `%LOCALAPPDATA%\<app id>\Logs\app.log` |

- The log records starts, stops, windows, view errors, panics, slow frames, and slow updates.
- It does not record typed text, file paths, or URLs that the user opens.
- Set `CHOSCORUI_LOG` to `trace`, `debug`, `info`, `warn`, or `error` to change the level. The `trace` level records the time of each frame.
- Call `cx.env().log()` in a view to write your own records.
- Call `App::log` to use different destinations.
- Call `AppContext::last_crash` at the start to get the records of the last run, if that run did not stop correctly. Show them or send them only when the user agrees.
