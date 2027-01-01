---
name: verify-app
description: Check that ChoscorUI works as a real application, with native smoke tests, the gallery, and the performance budgets. Use after a change to a backend, a control, text, paint, layout, or input, and before a release.
---

# Verify the application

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

This command does not run the backend. Get the result of the native tests from the CI `native` job.

## On a Mac with a display

> **Caution:** These commands open windows and use the focus. Run them one at a time, and do not use the keyboard or the mouse.

1. Run the native commands from [CONTRIBUTING.md](../../../CONTRIBUTING.md#before-submitting-a-maintainer-change). They include the smoke tests, the gallery, and its autopilot.
2. Start the gallery with `cargo run -p choscorui-gallery --locked`.
3. Open the pages that the change affects. Examine them in the light theme, in the dark theme, and in a right-to-left language.
4. Use each changed control with the keyboard only.

## On the reference machine

Run the benchmark check when paint, layout, text, or input changed:

```sh
cargo build --release -p choscorui-gallery -p choscorui-bench --locked
target/release/choscorui-bench --check bench/budgets.txt
```

The budgets have no meaning on a different computer. Do not report them from there.

## What these checks cannot show

Read the [scope of desktop evidence](../../../CONTRIBUTING.md#scope-of-desktop-evidence). Ask the maintainer to do those checks by hand before a release.
