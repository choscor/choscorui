---
name: release
description: Publish a version of ChoscorUI on GitHub. Use only when the maintainer asks for a release.
---

# Release a version

The [release workflow](../../../.github/workflows/release.yml) starts when you push a version tag. It compares the tag with the workspace version and with `main`, and it runs the full CI checks. It publishes only when all checks pass.

> **Caution:** A release is public. Get the approval of the maintainer before you push the tag.

1. Run the [verify-app](../verify-app/SKILL.md) and [verify-models](../verify-models/SKILL.md) skills in full.
2. Set the new `version` in the `[workspace.package]` table of `Cargo.toml`.
3. Run `cargo update -w`.
4. Merge the change as `chore(release): X.Y.Z`.
5. Push the tag `vX.Y.Z` on that commit of `main`.
6. Examine the text of the GitHub release, and correct it if necessary.
