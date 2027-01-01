# Repository instructions

## Checks

- Rust change: run the fast checks from
  [CONTRIBUTING.md](CONTRIBUTING.md#before-submitting-a-maintainer-change).
  Backend or UI change: also run the native checks from the same section.
- Linux backend, facade, or controls change: also run
  `scripts/linux/run-in-container.sh check|native`,
  see [CONTRIBUTING.md](CONTRIBUTING.md#linux-checks).
- Windows backend, facade, or controls change: the CI `windows` job must pass,
  see [CONTRIBUTING.md](CONTRIBUTING.md#windows-checks).
- Before a commit or a pull request: use the
  [verify](.claude/skills/verify/SKILL.md) skill. It selects the checks.
- Undo, reactive, frame pacing, ordering, date, or geometry change: run
  `scripts/verify.sh`. Never weaken a model, a limit, or a proof to pass.
- Merge only when `ci passed` is green. After the merge, watch the full run on
  `main`, which adds Intel and the native Linux checks, and fix a failure
  before other work.
- New CI job: follow [the rules](CONTRIBUTING.md#checks-in-ci).
- Markdown change: run `scripts/check-docs.sh`.
- New or renamed file, or any comment question: run
  `cargo run -p choscorui-tidy --locked`.
- Fix findings; do not add suppressions. An unavoidable `#[allow]`/`#[expect]`
  names one lint at the narrowest scope, with its `reason = "..."`.
- Report exact commands and outcomes, and name relevant checks not run and why.
- Automation never verifies real input methods, VoiceOver, Orca, Narrator, a notarized
  clean install, Intel hardware, real GPU drivers, GNOME or KDE,
  HiDPI monitors, or budgets off the reference machine. Do not claim it.

## Architecture

Read the layer rules in [bylaw.toml](bylaw.toml) before a cross-crate change.

- Platform-independent behavior and policy live in core, `controls`, or
  `compose`, never in a backend.
- Branch on `capabilities()`, not the OS version or `cfg!(target_os)`.
- Fallible public APIs return a domain error enum, never panic.

## FFI

- `unsafe` lives only in platform crates. In `choscorui-macos` and
  `choscorui-windows` it lives only in `src/ffi/`: each block is one raw call with a `SAFETY` comment.
- Outside `ffi` the code is safe. Send messages through a registered `Msg`,
  hold objects in `Retained`/`CfRetained`, and declare C functions, SDK
  constants, structs, and callbacks through the `ffi` macros.
- `cargo test -p choscorui-macos` checks each binding against the runtime and
  the SDK headers, deprecations included. Fix the binding; never weaken, skip,
  or suppress the check.
- Catch callback panics at the boundary.

## Controls and theming

- Take visual values from theme tokens and recipes. Add a token only when it
  has a second use.
- Keep focus order, keyboard activation, and accessibility semantics intact.
- Sample strings go through the `.lang` catalogs; right-to-left layouts mirror.
- Golden files in `crates/choscorui/tests/golden/` pin behavior. Bless them
  (`CHOSCORUI_BLESS=1 cargo test -p choscorui --test compatibility`) only for an
  intended change, review the diff, and call it out in the commit and PR.

## Performance and tests

- Paint, layout, and input work must not scale with the whole model. Check
  these paths with `choscorui-bench --check bench/budgets.txt`.
- Do not weaken tests to hide races: no retries, skips, or timeout-only fixes.
- Native smoke tests, the gallery, and autopilot open AppKit windows. Run them
  one at a time.

## Code

- Over a size limit: split by responsibility; do not squash formatting.
- Write no comments, doc comments included. Use names, types, and tests. The
  one exception is safety notes on `unsafe` code: `// SAFETY:` comments and
  `/// # Safety` sections.
- Delete code with its last caller. No test-only wrappers or unused parameters.

## Docs

- Add no document files. CONTRIBUTING.md lists the
  [permitted ones](CONTRIBUTING.md#comments-and-documents); keep them current
  in the same change as the code.
- Before editing Markdown, read the rules in
  [CONTRIBUTING.md](CONTRIBUTING.md#documentation).

## Commit messages

Use short Conventional Commits.
