# choscorui

`choscorui` is the engine that opens the windows of ChoscorUI. It joins the controls, the views, and the backend of each system, and it contains no `unsafe` code.

The crate is internal. Write an app in Luau, and run it with [choscorui-luau-ui](../choscorui-luau-ui/README.md).

On a target without a backend, the crate compiles and `App::run` returns `AppError::Unsupported`.
