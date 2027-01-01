# Contributing to ChoscorUI

Anyone can create an issue to report a bug or to suggest a change. ChoscorUI does not accept external pull requests. The maintainer makes the changes and opens the pull requests for the project.

## Maintainer pull request title and description

Keep each change small, so that you can explain and verify it alone. Include behavior tests, and do not include cleanup that is not related. The project has one maintainer, so an approving review is not necessary. The automated checks are the required review.

Give the pull request a specific title that starts with the action. Use the Conventional Commits format `<type>(<scope>): <imperative summary>`, for example `fix(macos): keep field focus after a theme switch`. The title must be clear in a list of pull requests or in the release history.

The [PR template](.github/pull_request_template.md) asks for the reason, the important changes, the verification, and the context that the diff does not show. Use these rules for the description:

- Write the exact checks that you ran and their results. Name each relevant check that you did not run, and give the reason.
- Add screenshots for visible UI changes when they help the reviewer.
- Describe effects on compatibility and the migration steps.
- Link the related issue. Write `Closes #N` only when the pull request fully solves the issue.
- Remove the template sections that you do not use.
- Update the description when the change is different after review.

## Before submitting a maintainer change

Install these tools:

- macOS 15 or later
- the Xcode Command Line Tools: `xcode-select --install`. `cargo test` uses their `xcrun clang++` to compile the SDK header check of `choscorui-macos`.
- Rust stable with `rustfmt` and `clippy`
- Rust 1.88 for the minimum version check: `rustup toolchain install 1.88`
- the targets for the checks of the other platforms: `rustup target add x86_64-pc-windows-gnu x86_64-unknown-linux-gnu x86_64-unknown-freebsd`

Run the fast checks. These commands leave out the Windows and Linux backend crates. The [Linux checks](#linux-checks) and the [Windows checks](#windows-checks) cover them:

```sh
scripts/check-docs.sh
cargo run -p choscorui-tidy --locked
cargo fmt --all --check
cargo clippy --workspace --exclude choscorui-windows --exclude choscorui-linux --all-targets --locked -- -D warnings
cargo +1.88 check --workspace --exclude choscorui-windows --exclude choscorui-linux --exclude choscorui-luau --exclude choscorui-luau-ui --all-targets --locked
cargo test --workspace --exclude choscorui-windows --exclude choscorui-linux --locked
cargo check -p choscorui -p choscorui-gallery --all-targets --locked --target x86_64-unknown-freebsd
cargo check -p choscorui-windows -p choscorui -p choscorui-gallery --all-targets --locked --target x86_64-pc-windows-gnu
cargo check -p choscorui -p choscorui-gallery --all-targets --locked --target x86_64-unknown-linux-gnu
cargo check -p choscorui-linux --all-targets --locked --target x86_64-unknown-linux-gnu
cargo publish --workspace --dry-run --locked
```

The `--target` commands check the Linux code, the Windows code, and a target without a backend. They only compile, so they need no other SDK. The dry run checks that the published crates package and build from their own files.

For backend or UI changes, also run the native checks from the CI `macos` job.

> **Caution:** The native checks open foreground AppKit windows. Run them one at a time. Runs at the same time can change the focus and make input tests fail.

The native checks run with `NSZombieEnabled=YES` and `MallocScribble=1`. Then a message to a released object crashes with a zombie report, and freed memory is scribbled. The lifetime check also sets `NSDeallocateZombies=YES`, because its footprint check needs freed memory back.

```sh
export NSZombieEnabled=YES MallocScribble=1
CHOSCORUI_RUN_MACOS_SMOKE=1 cargo test -p choscorui-macos --test window_smoke --locked
CHOSCORUI_RUN_MACOS_SMOKE=1 cargo test -p choscorui-macos --test menu_smoke --locked
NSDeallocateZombies=YES CHOSCORUI_RUN_MACOS_SMOKE=1 cargo test -p choscorui-macos --test lifetime_smoke --locked
CHOSCORUI_RUN_MACOS_SMOKE=1 cargo test -p choscorui --test app_smoke --locked
CHOSCORUI_RUN_MACOS_SMOKE=1 cargo test -p choscorui --test journey_smoke --locked
CHOSCORUI_RUN_MACOS_SMOKE=1 cargo test -p choscorui --test metal_parity_smoke --locked
CHOSCORUI_RUN_MACOS_SMOKE=1 CHOSCORUI_RUN_MACOS_CLIPBOARD=1 cargo test -p choscorui-macos --test clipboard_smoke --locked
CHOSCORUI_GALLERY_AUTOCLOSE_MS=1000 cargo run -p choscorui-gallery --locked
CHOSCORUI_GALLERY_SETTINGS=/tmp/gallery.txt CHOSCORUI_GALLERY_AUTOPILOT=1 cargo run -p choscorui-gallery --locked
```

For changes to paint, layout, text, the display list, or the run loop, also run the benchmark check. The reference machine is a `Mac16,1` with an Apple M4:

```sh
cargo build --release -p choscorui-gallery -p choscorui-bench --locked
target/release/choscorui-bench --check bench/budgets.txt
```

Raise a budget only for a stated reason that the user can see.

### Linux checks

For changes to `choscorui-linux`, to the facade, or to the controls, also run the `linux-check` and `linux-native` jobs of CI. A pull request runs only `linux-check`. To run both on a branch, start the CI workflow by hand. The jobs run in the image of [scripts/linux/Dockerfile](scripts/linux/Dockerfile), which is Ubuntu 22.04 with the Rust toolchains and the system packages.

On a Mac, use Docker Desktop. On Apple silicon, the container is aarch64 Linux.

1. Start Docker Desktop.
2. Run the fast checks: `scripts/linux/run-in-container.sh check`.
3. Run the native checks: `scripts/linux/run-in-container.sh native`.

The fast checks leave out the Luau crates, because the CI `luau` job tests them on Linux. The native checks open the Luau example in a window.

The native checks run each test alone in [scripts/linux/headless-session.sh](scripts/linux/headless-session.sh). That script starts a D-Bus session bus, the AT-SPI registry, a headless sway compositor, and Xvfb. It also builds and starts a virtual keyboard and pointer for sway, from [scripts/linux/virtual-input](scripts/linux/virtual-input/virtual-input.c). A test writes commands to the FIFO in `CHOSCORUI_VIRTUAL_INPUT` to press keys and buttons. The checks run on Wayland and on X11, with the GLES painter and with the Cairo painter. In [gallery_atspi_smoke.rs](crates/choscorui-linux/tests/gallery_atspi_smoke.rs), an AT-SPI client walks the window of the gallery binary. Build the gallery before you run it.

The native job also builds the release gallery and `choscorui-bench`. It runs the bench on Wayland and on X11 with `--check bench/budgets-linux.txt`. That file holds only the budgets that do not depend on the machine, such as leaked windows, missed frames, idle work, and binary sizes.

To run one command in a headless session, use `scripts/linux/run-in-container.sh -- COMMAND`. For example:

```sh
scripts/linux/run-in-container.sh -- env CHOSCORUI_RUN_LINUX_SMOKE=1 CHOSCORUI_BACKEND=x11 cargo test -p choscorui-linux --test window_smoke
```

On a Linux machine, run [scripts/linux/jobs.sh](scripts/linux/jobs.sh) `check` and `native` from the repository root. The binding check compiles C code against the system headers, so it needs these Debian or Ubuntu packages:

- `build-essential` and `pkg-config`
- `libwayland-dev`, `libxkbcommon-dev`, and `libxkbcommon-x11-dev`
- `libxcb1-dev`, `libxcb-xkb-dev`, `libxcb-xinput-dev`, `libxcb-shm0-dev`, `libxcb-present-dev`, `libxcb-randr0-dev`, `libxcb-render0-dev`, `libxcb-cursor-dev`, and `libxcb-xtest0-dev`
- `libx11-dev` and `libx11-xcb-dev`
- `libegl-dev` and `libgles-dev`
- `libcairo2-dev`, `libfreetype-dev`, `libharfbuzz-dev`, and `libfontconfig-dev`
- `libdbus-1-dev`
- `libpng-dev`, `libturbojpeg0-dev`, `libgif-dev`, `libtiff-dev`, `libwebp-dev`, `libheif-dev`, `libcanberra-dev`, `libenchant-2-dev`, and `hunspell-en-us`
- `wayland-protocols` 1.38 or later, and the `wayland.xml` of Wayland 1.23 or later

The native checks also need `sway`, `xvfb`, `dbus`, `at-spi2-core`, and Mesa. A missing package makes the binding check fail with the package name.

### Windows checks

For changes to `choscorui-windows`, to the facade, or to the controls, also run the CI `windows` job. On a Windows machine, run these commands in Git Bash from the repository root.

> **Caution:** The native checks open windows and use the focus. Do not use the keyboard or the mouse while they run.

1. Run the fast checks: `scripts/windows/jobs.sh check`.
2. Run the native checks: `scripts/windows/jobs.sh native`.

The binding check compiles C++ code against the Windows headers, so it needs MinGW-w64 `g++` on the path. To use a compiler that is not on the path, set `CHOSCORUI_WINDOWS_CXX`.

In [accessibility_smoke.rs](crates/choscorui-windows/tests/accessibility_smoke.rs), Windows PowerShell compiles and starts a client of UI Automation. The client is a separate process that reads and controls a test window.

### Formal verification

For changes to `choscorui-core`, `choscorui-compose`, the Metal code of `choscorui-macos`, or `verification/`, also run the formal checks:

```sh
scripts/verify.sh
```

The script checks the TLA+ models, the Lean proofs, and the Kani proofs. It also replays the traces of the models against the Rust code. It needs Java, Lean, and Kani, and it shows how to install a missing tool. The [verify-models skill](.claude/skills/verify-models/SKILL.md) describes each property and its limits.

### Luau crates

The crates `choscorui-luau` and `choscorui-luau-ui` build on macOS, Linux, and Windows. They need Rust 1.89 or later, because the patched SQLite package needs it. The CI `luau` job tests them on Linux and Windows, and the `macos` job tests them after each merge. The `luau` job also checks the Luau types with `luau-analyze` from a pinned [Luau release](https://github.com/luau-lang/luau/releases).

To check the types, run this command with the path of your `luau-analyze`:

```sh
LUAU_ANALYZE=/path/to/luau-analyze scripts/check-luau.sh
```

The files in `crates/choscorui-luau/luau/` contain the types and the wrappers of each library. The `ui` and `desktop` libraries get their native part from `choscorui-luau-ui`. Each other library obeys these rules:

- A call that can take time waits inside its task. It never blocks the thread that polls the runtime.
- A call that fails throws an error with a `kind` and a `message`. It does not return an error value.
- A cancelled call throws an error of the kind `cancelled`, and its background work stops.

On Linux, the test of global shortcuts needs an X11 display. Without one, it checks only that the call is refused. `xvfb-run cargo test -p choscorui-luau` supplies the display.

An accepted use goes in `tests/types/accepted.luau` of the crate. A use that the types must reject goes in `tests/types/rejected.luau`, on a line that contains `rejected`.

The `choscorui-luau-ui` tests run each control without a window. Obey these rules when you add a control or a modifier:

- A script error never stops the app. It reports a problem with the file, the line, and the correction.
- Each Luau function stays in the scope of its view, so it leaves memory with the view. Add the control to the memory test in `tests/ui/lifetime.rs`.

### Metal shaders

The Metal painter loads the precompiled library `crates/choscorui-macos/src/shaders/ui.metallib`, so a build does not need the Metal toolchain. You need the toolchain only to change `ui.metal`. To change the shaders, do these steps:

1. Install the Metal toolchain: `xcodebuild -downloadComponent MetalToolchain`.
2. Edit `crates/choscorui-macos/src/shaders/ui.metal`.
3. Run `scripts/macos/build-shaders.sh`. It writes `ui.metallib` and the stamp file `ui.metallib.stamp`.
4. Commit the source, the library, and the stamp together.

The test `shader_library_matches_source` of `choscorui-macos` fails when the source or the library does not match the stamp.

### Checks in CI

The [CI workflow](.github/workflows/ci.yml) has one set of jobs and two sizes:

| Job | Pull request | `main` and release |
| --- | --- | --- |
| `lint`: documents, format, lints for both Mac architectures, minimum Rust version, build without a backend, packages | yes | yes |
| `analysis`: crate layers, unused dependencies, file and function size | yes | yes |
| `linux-check`: lint, minimum Rust version, and tests on Linux, with the binding check | yes, on x86_64 | yes, on x86_64 and aarch64 |
| `linux-native`: smoke tests, gallery autopilot, and budgets on Wayland and X11 | no | yes, on x86_64 and aarch64 |
| `formal`: models, proofs, and trace replay | only for changes to the verified code | yes, with the Kani proofs |
| `luau`: lints, tests, and types of the Luau crates, on Linux and Windows. The Windows part also opens the Luau apps. | yes | yes |
| `windows`: lint, tests with the binding check, smoke tests, gallery autopilot | yes | yes |
| `macos` on Apple silicon: AppKit tests, native smoke tests, gallery autopilot | yes | yes, with the tests of all crates |
| `macos` on Intel | no | yes |

A pull request that changes only Markdown files runs only the `lint` job. The `passed` job fails when a job that must run does not pass. Merge only when `ci passed` is green.

Use these rules when you add a job:

- Run it on Linux if it does not need a Mac. Mac runners are few, and their queue is long.
- Put it in the pull request size only if it finds errors that the other jobs do not find.
- Limit a slow job to `main` and releases with the condition `github.event_name != 'pull_request'`.
- Add the job to the `needs` list of `passed`.

To run the full size on a branch, start the `ci` workflow manually on that branch.

## Release a version

The [release workflow](.github/workflows/release.yml) starts when you push a version tag. It compares the tag with the crate versions and with `main`. It then runs the full CI checks. It publishes the crates and creates the GitHub release only when all checks pass.

> **Caution:** A published version is permanent on crates.io. Do not run `cargo publish` by hand, because that command skips the checks.

1. On the reference machine, run the benchmark check of [the maintainer checks](#before-submitting-a-maintainer-change). CI cannot check time budgets.
2. Set the new version in each `Cargo.toml` and in each dependency on a workspace crate.
3. Run `cargo update -w`.
4. Merge the change as `chore(release): X.Y.Z`.
5. Push the tag `vX.Y.Z` on that commit of `main`.
6. Examine the text of the GitHub release, and correct it if necessary.

The `publish` job reads the secret `CARGO_REGISTRY_TOKEN` of the `crates-io` environment.

## Comments and documents

The code has no comments except safety notes, and the repository has no free-form documents. `cargo run -p choscorui-tidy --locked` checks these rules, and the CI `lint` job runs it.

The tool reports each comment in Rust, shader, shell, Luau, TOML, YAML, TLA+, Lean, and `.lang` files. Documentation comments and `#[doc = "..."]` attributes are also comments. These forms are permitted:

- a `// SAFETY:` comment in Rust that tells why the `unsafe` code below it is correct
- a `/// # Safety` section on an `unsafe` function, with only the conditions that the caller must keep
- the shebang on the first line of a script
- the version after an action that a full commit hash pins, such as `# v7`, which Dependabot updates

The tool also reports each document that is not in this list:

- `README.md`, `CONTRIBUTING.md`, `CLAUDE.md`, and `SECURITY.md` at the root
- the `README.md` and `THIRD-PARTY-NOTICES.txt` of a crate
- the Markdown files in `.claude/skills/`
- the pull request template

Golden files, the budget files in `bench/`, and the files that the file dialog tests list are test data, not documents. To permit a different file, change `tools/tidy/src/docs.rs`.

Make the code clear with names, types, and tests. Put the reason for a change in the commit message.

## Static analysis

The CI `analysis` job runs these tools on each code change. Install the tools at their pinned versions:

```sh
rustup component add clippy
cargo install rustquty --version 0.4.3 --locked
cargo install cargo-machete --version 0.9.2 --locked
cargo install cargo-bylaw --version 0.1.0 --locked
```

`cargo-bylaw` 0.1.0 needs Rust 1.95 or later. Install and run these tools with a current toolchain. The library workspace still supports Rust 1.88.

Run the checks from the workspace root:

```sh
cargo clippy --workspace --all-targets --all-features -- -D warnings
rustquty qa --profile full --verbose \
  --disable-collector tests \
  --disable-collector coverage \
  --disable-collector deny \
  --disable-collector audit \
  --disable-collector hack \
  --disable-collector mutants \
  --disable-collector duplicates \
  --disable-collector complexity
cargo machete --with-metadata
cargo bylaw check
```

`bylaw.toml` keeps `choscorui-core` at the base of the workspace. The controls, composition, render, and platform crates can depend only on core. No library can depend on the gallery, and the crates cannot have cycles.

## Adding a control

The gallery shows each public name of `choscorui-controls`. A test fails when a name is not in the gallery.

1. Add a view function to the category file in `gallery/src/ui/pages/`. Return it from the `page` function of that file.
2. Add the page to `PAGES` in `gallery/src/catalog.rs`.
3. Add each new export name to `SHOWN`, or to `EXEMPT` with a reason.
4. Show each variant and size of the control on its page. Also show its invalid, checked, and open states when it has them. Add the control to `expectations` in `gallery/src/ui/pages/variants.rs`.
5. Run `cargo test -p choscorui-gallery`.

The coverage test names each export that is missing or stale. The headless page test builds each page with and without the enabled state. The variant test names each variant, size, or state that a page does not paint.

## Source file size

`rustquty.toml` limits a Rust source file to 3,000 lines and a function to 700 lines. `quality/baseline.json` records the current maximum values as a ratchet. Thus, a limit can only become stricter when you split a large file. Run the `rustquty qa` command above to check the limits.

Use these rules for code size:

- Split a file by responsibility before it reaches the limit. Keep related operations together.
- Keep private implementation details out of public APIs.
- Write small functions that each do one logical task. A move of a large function to a different file does not make it simpler.
- Do not compress the formatting to meet the limit.
- Keep the crate layers in `bylaw.toml`. Run `cargo bylaw check` when a new module or dependency crosses crates.

## Exceptions and suppressions

Fix first-party warnings and lint findings. An `#[allow(...)]` or `#[expect(...)]` names one specific lint at the narrowest location. Write the reason in the `reason` field of the attribute. Do not add blanket lint allowances, test retries, or fixes that only increase a timeout.

The `choscorui` facade forbids `unsafe`. Hand-written `unsafe` FFI goes in the platform crates. Each use documents its safety invariant and has a focused test.

In `choscorui-macos`, `unsafe` code is only in `src/ffi/`. The crate root denies `unsafe_code`, and the one `#[allow(unsafe_code)]` is on `mod ffi`. The `[lints]` table in its `Cargo.toml` also denies undocumented `unsafe` blocks and blocks with more than one `unsafe` operation.

The same rules apply to `src/ffi/` in `choscorui-windows`.

The macOS smoke tests are the exception: the public API has no seam to read AppKit state. Each `unsafe` item in a smoke test allows `unsafe_code` by itself, with its reason.

Do not make a test weaker to hide a race. Required tests run one time. If you must remove a check for a short time, write the exact reason and the tracking issue.

## Documentation

Update the [permitted documents](#comments-and-documents) in the same change as the code. Write them in ASD-STE100 Simplified Technical English, and draw diagrams in Mermaid. `scripts/check-docs.sh` checks links, banned terms, and the sentence length. It also fails when a tracked file names the reference design system.

Use these rules:

- Describe only the current code. Do not write history, phases, future plans, comparisons with other toolkits, or counts and dates that drift.
- Write procedures as numbered steps with one imperative instruction in each step.
- Use at most 20 words in a procedural sentence and 25 words in a descriptive sentence. A code span counts as one word.
- Use the active voice and simple tenses. Use at most 6 sentences in a paragraph.
- Use approved words in their approved meaning. Keep technical names unchanged, and use one word for one thing.
- Do not use phrasal verbs or slang. Use noun clusters of at most three nouns.
- Put a warning before the step that it applies to.
- Draw diagrams in `mermaid` fences with `flowchart`, `sequenceDiagram`, or `stateDiagram-v2`. Do not use images or ASCII-art diagrams.

## Scope of desktop evidence

The unit tests and the smoke and autopilot runs check behavior on real AppKit and Win32 windows, and on headless sway and Xvfb. They do not verify these items:

- text input with real input methods (IBus, Fcitx, and the input methods of macOS and Windows)
- VoiceOver, Orca, Narrator, and NVDA
- real GPU drivers on Linux and Windows
- GNOME (mutter) and KDE (KWin) behavior, including client-side decorations under mutter
- HiDPI and fractional scaling on real monitors
- a notarized installation on a clean machine
- Intel hardware
- budgets on hardware other than the reference machine

Do not report these items as verified from automated evidence.

## License

ChoscorUI has a dual license, `MIT OR Apache-2.0`, as the [README](README.md#license) describes. Changes to the project use the same licenses.
