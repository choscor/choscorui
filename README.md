<h1 align="center">
  <img src=".github/images/icon.svg" alt="ChoscorUI icon, an app window with the face of a dog" width="128">
  <br>ChoscorUI
</h1>
<p align="center">
  Native desktop apps for macOS, Linux and Windows, written in Rust or Luau.
  <br />
  <a href="#about">About</a>
  ·
  <a href="#use">Use</a>
  ·
  <a href="CONTRIBUTING.md">Contributing</a>
</p>

## About

ChoscorUI is a desktop UI toolkit for Rust.
You describe a window with views and state, and ChoscorUI does the layout, the paint, the input and the accessibility.
It has the controls of a desktop app, from buttons and text editors to tables, charts and docks.

ChoscorUI talks to each system directly, through hand-written bindings. It has no web view.
An app uses only the safe `choscorui` crate, which contains no `unsafe` code.
Formal proofs and models cover the undo history, the state updates, the frame timing and the date arithmetic.

## Use

```sh
cargo add choscorui --git https://github.com/choscor/choscorui
```

```rust
use choscorui::prelude::*;

struct Counter;

impl View for Counter {
    fn body(&self, cx: &mut Cx) -> impl View {
        let count = cx.state(0);
        VStack::new((
            Text::new(move || format!("{} clicks", count.get())),
            Button::new("Click", move || count.update(|n| *n += 1)),
        ))
    }
}

fn main() -> Result<(), AppError> {
    App::new()
        .window(WindowOptions::new("Counter", 320.0, 240.0), || Counter)
        .run()
}
```

ChoscorUI needs Rust 1.88 or later. It supports these systems:

| System | Needs |
| --- | --- |
| macOS 15 or later | The Xcode Command Line Tools |
| Linux | Wayland or X11, and the [system libraries](crates/choscorui-linux/README.md#system-libraries) |
| Windows 10 version 1903 or later | Nothing more |

To write an app in Luau, see [choscorui-luau-ui](crates/choscorui-luau-ui/README.md).

## Contribute

To report a bug or ask for a change, [create an issue](https://github.com/choscor/choscorui/issues).
ChoscorUI does not accept external pull requests. See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

ChoscorUI is licensed under the [Apache License 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at your option.
