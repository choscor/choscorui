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
| [`archive`](luau/archive.luau) | Compress with gzip, and pack and unpack zip files |
| [`crypto`](luau/crypto.luau) | Hashes, message authentication, encryption, key derivation, random bytes, and UUIDs |
| [`csv`](luau/csv.luau) | Read and write CSV |
| [`datetime`](luau/datetime.luau) | Dates and times in time zones, with calendar arithmetic |
| [`encoding`](luau/encoding.luau) | Base64, hexadecimal, and percent encoding |
| [`errors`](luau/errors.luau) | Make and examine errors that have a `kind` and a `message` |
| [`fs`](luau/fs.luau) | Read, write, list, copy, move, and remove files and folders |
| [`http`](luau/http.luau) | HTTP requests, streams, uploads, and downloads |
| [`instance`](luau/instance.luau) | Keep one instance of the app, and receive the arguments of later ones |
| [`json`](luau/json.luau) | Read and write JSON |
| [`log`](luau/log.luau) | Write log records with levels and fields |
| [`os`](luau/os.luau) | The platform, the standard folders, and environment variables |
| [`path`](luau/path.luau) | Join, clean, and divide file paths |
| [`process`](luau/process.luau) | Run programs and exchange data with them |
| [`regex`](luau/regex.luau) | Regular expressions that always finish in linear time |
| [`secrets`](luau/secrets.luau) | Keep passwords in the password store of the system |
| [`shortcuts`](luau/shortcuts.luau) | Keyboard shortcuts that work while another app is active |
| [`socket`](luau/socket.luau) | TCP and TLS connections, and UDP datagrams |
| [`sqlite`](luau/sqlite.luau) | SQLite databases with transactions and migrations |
| [`startup`](luau/startup.luau) | Start the app at login |
| [`task`](luau/task.luau) | Start, await, cancel, and combine tasks, and wait for a time |
| [`toml`](luau/toml.luau) | Read and write TOML |
| [`updater`](luau/updater.luau) | Find, verify, and install a new version of the app |
| [`url`](luau/url.luau) | Parse, join, and build URLs |
| [`watch`](luau/watch.luau) | Report changed files and folders |
| [`websocket`](luau/websocket.luau) | WebSocket connections |
| [`worker`](luau/worker.luau) | Run Luau files on other threads |
| [`yaml`](luau/yaml.luau) | Read and write YAML |

## Permissions

An app starts without access to files, hosts, programs, or environment variables. The host gives access with `RuntimeBuilder::permissions`. A call without access throws an error of the kind `permission`.

| Method of `Permissions` | Access |
|---|---|
| `allow_read`, `allow_write` | The files below a folder, after links are resolved |
| `allow_host` | A host, with an optional port. `*.example.com` allows each subdomain |
| `allow_program` | A program, by its exact name or path |
| `allow_variable` | An environment variable |
| `allow` | A `Feature`: shortcuts, start at login, or updates |

`RuntimeBuilder::identifier` names the app, for example `com.example.notes`. The app can then always use its own data and cache folders. The libraries `instance`, `secrets`, `startup`, and `updater` need the identifier.

## Updates

`updater.check` downloads a manifest and the file `<manifest URL>.minisig`. It accepts the manifest only if [minisign](https://jedisct1.github.io/minisign/) verifies the signature with the public key of the app.

```json
{
  "version": "1.2.0",
  "notes": "Faster start",
  "platforms": {
    "macos-aarch64": { "url": "https://example.com/notes.zip", "sha256": "…" }
  }
}
```

An update is a zip file with the app bundle on macOS, an AppImage on Linux, and an installer on Windows. The new version runs at the next start.

## Limits

- Global shortcuts do not work in a Wayland session. The call throws an error of the kind `unsupported`.
- On macOS and Windows, global shortcuts need the runtime on the thread of the user interface.
- A worker can use only the libraries of this crate. It does not get modules that the host adds.

## Behavior

- A call that waits suspends only its task. Such a call outside a task throws an error of the kind `invalid`.
- Cancellation stops a task and each task that it started. Each call that waits then throws an error of the kind `cancelled`.
- A failed task reports its error to the error callback, unless another task awaits it.
- Code that runs for too long without a wait stops with an error of the kind `timeout`. `RuntimeBuilder::task_limit` sets the limit.
- `Runtime::poll` stops after some milliseconds and asks for a new poll when work remains.
