---
name: verify
description: Check that a ChoscorUI change is correct and that the project works. Use before you commit, open or merge a pull request, or when someone asks whether the project works. It selects the checks for the change and the words for the report.
---

# Verify a change

Run the commands from the repository root.

## Select the checks

Read the diff first. Then run each row that applies to it.

| Change | Checks |
| --- | --- |
| Any Rust code | The [fast checks](#fast-checks) |
| `choscorui-core`, `choscorui-compose`, `crates/choscorui-macos/src/metal`, or `verification` | The [verify-models](../verify-models/SKILL.md) skill |
| A backend, a control, text, paint, or input | The [verify-app](../verify-app/SKILL.md) skill |
| `choscorui-luau` or `choscorui-luau-ui` | `cargo test -p choscorui-luau -p choscorui-luau-ui --locked` and `scripts/check-luau.sh` |
| `choscorui-cli` | `cargo test -p choscorui-cli --locked`, then `cargo build -p choscorui-cli` and `scripts/check-build.sh target/debug/choscorui` |
| Markdown | `scripts/check-docs.sh` |
| A new file, a script, or a workflow | `cargo run -p choscorui-tidy --locked` |

Run the two skills in full before a release.

## Fast checks

These commands leave out the Windows and Linux backends. The [verify-app](../verify-app/SKILL.md) skill covers them.

```sh
scripts/check-docs.sh
cargo run -p choscorui-tidy --locked
cargo fmt --all --check
cargo clippy --workspace --exclude choscorui-windows --exclude choscorui-linux --all-targets --locked -- -D warnings
cargo +1.88 check --workspace --exclude choscorui-windows --exclude choscorui-linux --exclude choscorui-luau --exclude choscorui-luau-ui --exclude choscorui-cli --all-targets --locked
cargo test --workspace --exclude choscorui-windows --exclude choscorui-linux --locked
cargo check -p choscorui --all-targets --locked --target x86_64-unknown-freebsd
cargo check -p choscorui-windows -p choscorui --all-targets --locked --target x86_64-pc-windows-gnu
cargo check -p choscorui-linux -p choscorui --all-targets --locked --target x86_64-unknown-linux-gnu
```

On a computer without macOS, also exclude `choscorui-macos`, and lint it with `--target aarch64-apple-darwin`.

The `analysis` job of [ci.yml](../../../.github/workflows/ci.yml) has the pinned versions and the commands for the crate layers, the unused dependencies, and the size limits.

## Select the test layer

Put a new test in the lowest layer that can find the fault:

1. Use a proof or a model when the fault needs a rare order of events or a rare value.
2. Use a unit test for one function.
3. Use an integration test in the `tests` folder of a crate for behavior that other crates or Luau apps see.
4. Use a smoke test for AppKit, Metal, or accessibility behavior that a headless test cannot see.
5. Use `crates/choscorui/tests/scaling.rs` for work that must not grow with the model. Use `performance_smoke` for frames, idle work, and closed windows.

Before you keep a test, put the fault back and make sure that the test fails. Delete a test that cannot fail for a real fault.

## Report

Give the exact commands and their results. Name each relevant check that you did not run, and give the reason.

Use these words with their exact meaning:

- **Proved**: Lean checked the statement for all inputs of the model.
- **Model-checked**: TLC or Kani checked every case inside the stated limits.
- **Tested**: the code gave the expected result for the cases that ran.

A proof about a model is not a proof about the code. The replay tests the connection between them.
