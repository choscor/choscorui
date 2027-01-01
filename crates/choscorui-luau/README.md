# choscorui-luau

This crate runs app logic in Luau. It owns the sandboxed virtual machine, the task scheduler, the module loader, and the libraries. It depends on no other ChoscorUI crate.

## Use

1. Build a `Runtime` with the folder of the app, a wake callback, and an error callback.
2. Load a file with `Runtime::load` and start it with `Runtime::spawn`.
3. Call `Runtime::poll` on the thread that owns the runtime each time that the wake callback runs.

The wake callback can run on any thread. It must only ask the owner thread to call `poll`.

```mermaid
sequenceDiagram
    participant App as Luau task
    participant Runtime as Runtime (owner thread)
    participant Background as Background threads
    App->>Runtime: call that waits
    Runtime->>Background: start the work
    Runtime-->>Runtime: run other tasks
    Background->>Runtime: wake
    Runtime->>App: resume with the result or throw
```

## Libraries

An app loads a library with `require("@choscorui/<name>")`.

| Name | Purpose |
|---|---|
| [`crypto`](luau/crypto.luau) | Hashes, message authentication, random bytes, and UUIDs |
| [`datetime`](luau/datetime.luau) | Dates and times in time zones, with calendar arithmetic |
| [`encoding`](luau/encoding.luau) | Base64, hexadecimal, and percent encoding |
| [`errors`](luau/errors.luau) | Make and examine errors that have a `kind` and a `message` |
| [`json`](luau/json.luau) | Read and write JSON |
| [`path`](luau/path.luau) | Join, clean, and divide file paths |
| [`regex`](luau/regex.luau) | Regular expressions that always finish in linear time |
| [`task`](luau/task.luau) | Start, await, cancel, and combine tasks, and wait for a time |
| [`url`](luau/url.luau) | Parse, join, and build URLs |

## Behavior

- A call that waits suspends only its task. Such a call outside a task throws an error of the kind `invalid`.
- Cancellation stops a task and each task that it started. Each call that waits then throws an error of the kind `cancelled`.
- A failed task reports its error to the error callback, unless another task awaits it.
- Code that runs for too long without a wait stops with an error of the kind `timeout`. `RuntimeBuilder::task_limit` sets the limit.
- `Runtime::poll` stops after some milliseconds and asks for a new poll when work remains.
