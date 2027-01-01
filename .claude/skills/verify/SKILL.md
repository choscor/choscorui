---
name: verify
description: Check that a ChoscorUI change is correct and that the project works. Use before you commit, open or merge a pull request, or when someone asks whether the project works. It selects the checks for the change and the words for the report.
---

# Verify a change

Run the commands from the repository root. [CONTRIBUTING.md](../../../CONTRIBUTING.md#before-submitting-a-maintainer-change) has the full command list.

## Select the checks

Read the diff first. Then run each row that applies to it.

| Change | Checks |
| --- | --- |
| Any Rust code | The fast checks from CONTRIBUTING.md |
| `choscorui-core`, `choscorui-compose`, `crates/choscorui-macos/src/metal`, or `verification` | The [verify-models](../verify-models/SKILL.md) skill |
| A backend, a control, text, paint, or input | The [verify-app](../verify-app/SKILL.md) skill |
| `choscorui-luau` | `cargo test -p choscorui-luau --locked` and `scripts/check-luau.sh` |
| Markdown | `scripts/check-docs.sh` |
| A new file, a script, or a workflow | `cargo run -p choscorui-tidy --locked` |

Run the two skills in full before a release.

## Select the test layer

Put a new test in the lowest layer that can find the fault:

1. Use a proof or a model when the fault needs a rare order of events or a rare value.
2. Use a unit test for one function.
3. Use an integration test in the `tests` folder of a crate for behavior that users of the crate see.
4. Use a smoke test for AppKit, Metal, or accessibility behavior that a headless test cannot see.
5. Use the benchmark for the cost of paint, layout, and input.

Before you keep a test, put the fault back and make sure that the test fails. Delete a test that cannot fail for a real fault.

## Report

Give the exact commands and their results. Name each relevant check that you did not run, and give the reason.

Use these words with their exact meaning:

- **Proved**: Lean checked the statement for all inputs of the model.
- **Model-checked**: TLC or Kani checked every case inside the stated limits.
- **Tested**: the code gave the expected result for the cases that ran.

A proof about a model is not a proof about the code. The replay tests the connection between them.
