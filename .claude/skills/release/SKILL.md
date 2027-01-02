---
name: release
description: Publish a version of ChoscorUI on GitHub. Use only when the maintainer asks for a release.
---

# Release a version

The [release workflow](../../../.github/workflows/release.yml) starts when you push a version tag. It does these steps, and it publishes only when steps 1 to 4 pass:

1. It compares the tag with the workspace version and with `main`.
2. It runs the full CI checks.
3. It makes the `choscorui` program for macOS, Linux, and Windows with [package.sh](../../../scripts/package.sh).
4. On a clean computer of each system, it installs that program with [install.sh](../../../scripts/install.sh) or [install.ps1](../../../scripts/install.ps1). Then it builds an app and runs the app without its sources.
5. It publishes a GitHub release with the programs, the installers, and their checksums.
6. On each system, it runs the install command of the README against the public release.

A pull request that changes the workflow or its scripts does steps 3, 4, and 6, but publishes nothing. To do the same on `main`, run `gh workflow run release.yml`.

> **Caution:** A release is public. Get the approval of the maintainer before you push the tag.

## Procedure

1. Run the [verify-app](../verify-app/SKILL.md) and [verify-models](../verify-models/SKILL.md) skills in full.
2. Set the new `version` in the `[workspace.package]` table of `Cargo.toml`.
3. Run `cargo update -w`.
4. Merge the change as `chore(release): X.Y.Z`.
5. Push the tag `vX.Y.Z` on that commit of `main`.
6. Examine the text of the GitHub release, and correct it if necessary.

## Signatures

Without these repository secrets, the programs have no certificate. The release works, but a system can show a warning.

| System | Secrets |
| --- | --- |
| macOS | `MACOS_CERTIFICATE` (a Developer ID certificate as a `.p12` file in Base64), `MACOS_CERTIFICATE_PASSWORD`, `MACOS_IDENTITY`, `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD` |
| Windows | `WINDOWS_CERTIFICATE` (a `.pfx` file in Base64), `WINDOWS_CERTIFICATE_PASSWORD` |
