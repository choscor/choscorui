# Repository instructions

## Checks

- Rust change: run the
  [fast checks](.claude/skills/verify/SKILL.md#fast-checks).
  Backend or UI change: also run the native checks from the
  [verify-app](.claude/skills/verify-app/SKILL.md) skill.
- Linux backend, facade, or controls change: also run
  `scripts/linux/run-in-container.sh check|native`.
- Windows backend, facade, or controls change: the CI `windows` job must pass.
- Before a commit or a pull request: use the
  [verify](.claude/skills/verify/SKILL.md) skill. It selects the checks.
- Undo, reactive, frame pacing, ordering, date, or geometry change: run
  `scripts/verify.sh`. Never weaken a model, a limit, or a proof to pass.
- Merge only when `ci passed` is green. After the merge, watch the full run on
  `main`, which adds Intel and the native Linux checks, and fix a failure
  before other work.
- New CI job: run it on Linux if it does not need a Mac. Limit a slow job to
  `main` and releases with `github.event_name != 'pull_request'`. Add it to the
  `needs` list of `passed`.
- Release: use the [release](.claude/skills/release/SKILL.md) skill.
- Markdown change: run `scripts/check-docs.sh`.
- New or renamed file, or any comment question: run
  `cargo run -p choscorui-tidy --locked`.
- Fix findings; do not add suppressions. An unavoidable `#[allow]`/`#[expect]`
  names one lint at the narrowest scope, with its `reason = "..."`.
- Report exact commands and outcomes, and name relevant checks not run and why.
- Automation never verifies real input methods, VoiceOver, Orca, Narrator, a notarized
  clean install, Intel hardware, real GPU drivers, GNOME or KDE,
  HiDPI monitors, or frame times on other computers. Do not claim it.

## Apps

- Luau is the only language for apps. The Rust crates are the internal engine,
  so do not write docs or examples for apps in Rust.
- Give a new feature for apps a typed Luau API in
  `crates/choscorui-luau/luau`, with a test in `choscorui-luau-ui` or
  `choscorui-luau`.
- Give a new permission an option of the command that runs apps.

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
- After a change to `ui.metal`, run `scripts/macos/build-shaders.sh` and commit
  the source, the library, and the stamp together.

## Controls and theming

- Take visual values from theme tokens and recipes. Add a token only when it
  has a second use.
- Keep focus order, keyboard activation, and accessibility semantics intact.
- Right-to-left layouts mirror.
- New control: add it to a page of
  `crates/choscorui/tests/controls_smoke/pages.rs`, with its role and name.
- Golden files in `crates/choscorui/tests/golden/` pin behavior. Bless them
  (`CHOSCORUI_BLESS=1 cargo test -p choscorui --test compatibility`) only for an
  intended change, review the diff, and call it out in the commit and PR.

## Performance and tests

- Paint, layout, and input work must not scale with the whole model. Check
  these paths with `cargo test -p choscorui --test scaling` and the
  `performance_smoke` test.
- Do not weaken tests to hide races: no retries, skips, or timeout-only fixes.
- Native smoke tests open windows and use the focus. Run them one at a time.

## Code

- Over a size limit: split by responsibility; do not squash formatting.
- Write no comments, doc comments included. Use names, types, and tests. The
  one exception is safety notes on `unsafe` code: `// SAFETY:` comments and
  `/// # Safety` sections.
- Delete code with its last caller. No test-only wrappers or unused parameters.

## Docs

- Add no document files. `tools/tidy/src/docs.rs` lists the permitted ones;
  keep them current in the same change as the code.
- Keep README.md an introduction, and CONTRIBUTING.md a guide to issues. Put
  procedures in the skills.
- Describe only the current code: no history, plans, comparisons with other
  toolkits, or counts and dates that drift.
- Write Simplified Technical English: active voice, one instruction in each
  numbered step, and at most 25 words in a sentence.

## Commit messages

Use short Conventional Commits.
