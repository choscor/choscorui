---
name: verify-models
description: Run and extend the formal verification of ChoscorUI (TLA+, Lean, Kani, and the trace replay). Use after a change to undo history, reactive flushing, Metal frame pacing, value ordering, dates, pixel cover, or lazy windows, and when a verify.sh step fails.
---

# Verify the models

```sh
scripts/verify.sh
```

You can name one or more steps, for example `scripts/verify.sh models replay`.

| Step | What it does | Tools |
| --- | --- | --- |
| `models` | TLC checks the TLA+ models. The `broken` variants must fail. | Java |
| `proofs` | Lean checks the theorems and the axioms that they use. | Lean |
| `replay` | The real Rust code runs every trace that the models write. | Java, Lean |
| `kani` | Kani checks the real Rust code for every value inside the limits. | Kani |

The script downloads TLC, and Lean on Linux, and compares their checksums. If a different tool is missing, the script shows the command that installs it.

## What is covered

| Property | Code | Evidence |
| --- | --- | --- |
| The clean mark agrees with the saved document. Undo and redo reverse each other. The history keeps its limit. | `choscorui-core/src/undo.rs` | Proved on `lean/UndoHistory.lean` for any edits. Tested by replay of every sequence of five operations. |
| A flush loses no update, ends after a panic, and does not run a removed effect. | `choscorui-compose/src/reactive.rs` | Model-checked for five operations in `tla/ReactiveFlush.tla`. Tested by replay of four operations. |
| The window shows the newest content and then stops its display link, also when the system loses a presented handler. | `choscorui-macos/src/metal/pacing.rs` | Model-checked for the limits in `tla/FramePacing.cfg`. Tested by replay of nine events. |
| The order of numbers, flags, and check states is total. Joined item keys are unique. | `choscorui-core/src/model.rs`, `proxy.rs` | Model-checked on the code, with all 64-bit numbers. |
| Date arithmetic is exact, or it returns an error. | `choscorui-core/src/datetime.rs` | Model-checked on the code. |
| Pixel cover leaves no part of a rectangle out. A lazy window has exactly the visible items. | `choscorui-core/src/geometry.rs`, `stack_window.rs` | Model-checked on the code, for quarter-point coordinates and the scales and pitches in `verification/src/geometry.rs`. |

## What is not covered

- The frame pacing model assumes that the display shows almost every frame within 200 ms of its commit. A display that is always slower can cause continuous redraws.
- The replay runs the decisions in `pacing.rs`. It does not run `surface.rs`, which connects them to Metal, or the Objective-C calls.
- The models have no threads. They treat each step as one event.
- Text layout, the order of text values, file models, and the threads that post work have only tests.

Do not report these items as proved or model-checked.

## When a step fails

1. Read the counterexample. TLC logs are in `verification/target/verify`, and a replay failure shows the full trace.
2. Decide which side is wrong. The model describes the behavior that users need.
3. If the code is wrong, write a unit test that fails for the same reason. Then repair the code.
4. If the behavior changed on purpose, change the model, and then run all the steps again.

Do not decrease a limit, remove a property, or remove a trace to make a step pass.

## When you add a property

1. Select the tool. Use Kani for a function with plain values, TLA+ for an order of events, and Lean for a statement without limits.
2. Connect a model to the code with traces and a replay test in `verification/tests`.
3. Make one fault in the code, and make sure that a step fails.
4. For a TLA+ model, add a `broken` configuration that must fail.
5. Add the property to the tables in this file.
