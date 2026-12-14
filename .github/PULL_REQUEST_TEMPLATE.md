## What and why

<!-- What does this change, and what problem does it solve? Link the issue: Fixes #123 -->

## How I checked it

<!-- Tests added or changed, manual checks, and a screenshot for UI changes. -->

## Checklist

- [ ] `cargo xtask ci` passes locally
- [ ] Tests added or updated (a bug fix has a test that fails without it)
- [ ] Round trip holds: an unchanged document re-saves byte-identical, and one edit changes only the affected lines
- [ ] Diagram-type code stays in its own `crates/alp-diagrams/src/<kind>.rs`, with no imports between kinds
- [ ] No hard-coded colours (brand tokens only) and UI strings are in Fluent files
- [ ] New `unsafe` (only in `alp-app`'s `objc2` module) has a `// SAFETY:` comment
- [ ] A change of UI toolkit, rendering approach or dependency floor has an ADR in `docs/adr/`
- [ ] Docs or the spec are updated if behaviour or decisions changed

By submitting this PR I agree my contribution is licensed under the project's MIT licence. See [CONTRIBUTING.md](../CONTRIBUTING.md).
