---
name: release
description: Publish a version of the ChoscorUI crates to crates.io and GitHub. Use only when the maintainer asks for a release.
---

# Release a version

The [release workflow](../../../.github/workflows/release.yml) starts when you push a version tag. It compares the tag with the crate versions and with `main`, and it runs the full CI checks. It publishes only when all checks pass.

> **Caution:** A published version is permanent on crates.io. Do not run `cargo publish` by hand, because that command skips the checks.

1. Run the [verify-app](../verify-app/SKILL.md) and [verify-models](../verify-models/SKILL.md) skills in full.
2. Set the new version in each `Cargo.toml` and in each dependency on a workspace crate.
3. Run `cargo update -w`.
4. Merge the change as `chore(release): X.Y.Z`.
5. Push the tag `vX.Y.Z` on that commit of `main`.
6. Examine the text of the GitHub release, and correct it if necessary.

The `publish` job reads the secret `CARGO_REGISTRY_TOKEN` of the `crates-io` environment.
