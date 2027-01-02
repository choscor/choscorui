---
name: verify-app
description: Check that ChoscorUI works as a real application, with native smoke tests on macOS, Linux, and Windows. Use after a change to a backend, a control, text, paint, layout, or input, and before a release.
---

# Verify the application

> **Caution:** The native tests open windows and use the focus. Run them one at a time, and do not use the keyboard or the mouse.

Two tests use the whole toolkit in a real window on each system:

- `controls_smoke` shows each group of controls, reads their roles and names, and changes the theme. On Linux, a client in a different process also reads and operates them through AT-SPI.
- `performance_smoke` scrolls a list of 100,000 rows, types, resizes, and changes the theme. Each change must paint. The idle app must not paint or use the processor, and closed windows must leave nothing open.

## On any computer

Run the headless tests. They use the real controls, layout, and painter without a window:

```sh
cargo test --workspace --exclude choscorui-windows --exclude choscorui-linux --locked
```

The golden files in `crates/choscorui/tests/golden` record the visible output. If a golden file changes, read the difference. Accept it only when the change is intended.

On a computer without macOS, check the types of the macOS backend:

```sh
rustup target add aarch64-apple-darwin
cargo clippy -p choscorui-macos --target aarch64-apple-darwin --all-targets --locked -- -D warnings
```

This command does not run the backend. Get the result of the native tests from the CI `macos` job.

## On a Mac with a display

With these variables, a message to a released object crashes with a report. The lifetime test also needs freed memory back.

```sh
export NSZombieEnabled=YES MallocScribble=1 CHOSCORUI_RUN_MACOS_SMOKE=1
cargo test -p choscorui-macos --test window_smoke --locked
cargo test -p choscorui-macos --test menu_smoke --locked
NSDeallocateZombies=YES cargo test -p choscorui-macos --test lifetime_smoke --locked
cargo test -p choscorui --test app_smoke --locked
cargo test -p choscorui --test controls_smoke --locked
cargo test -p choscorui --test performance_smoke --locked
cargo test -p choscorui --test journey_smoke --locked
cargo test -p choscorui --test metal_parity_smoke --locked
CHOSCORUI_RUN_MACOS_CLIPBOARD=1 cargo test -p choscorui-macos --test clipboard_smoke --locked
```

Then open an app with `cargo run -p choscorui-luau-ui -- crates/choscorui-luau-ui/examples/todos.luau`. Use it with the keyboard only.

## On Linux

`scripts/linux/run-in-container.sh` needs Docker. It runs the jobs of CI in the image of `scripts/linux/Dockerfile`:

- `check` runs the lints and the tests.
- `native` runs each smoke test in a headless session, on Wayland and X11, with the GLES painter and the Cairo painter.
- `-- COMMAND` runs one command in a headless session.

A pull request runs only `check`. To run `native` on a branch, start the `ci` workflow by hand on that branch.

On a Linux machine with the packages of the Dockerfile, run `scripts/linux/jobs.sh` with the same names.

## On Windows

Run `scripts/windows/jobs.sh check` and `scripts/windows/jobs.sh native` in Git Bash. The binding check needs MinGW-w64 `g++` on the path, or its path in `CHOSCORUI_WINDOWS_CXX`.

## What these checks cannot show

Ask the maintainer to check these items by hand before a release. Do not report them as verified from automated evidence:

- text input with real input methods
- VoiceOver, Orca, Narrator, and NVDA
- real GPU drivers on Linux and Windows
- GNOME and KDE, including client-side decorations
- HiDPI and fractional scaling on real monitors
- a notarized installation on a clean machine
- Intel hardware
- frame times, memory, and binary size. `performance_smoke` prints the frame times, but no check limits them.
