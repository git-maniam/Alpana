# 0018: `.alpdiag` documents and Apple Silicon only

**Status:** accepted (owner decision, 2026-12-13)

## Context

Mermaid files hold one diagram type, so users cannot mix parts of different types on one canvas. The Diagrams (Python) engine is an architecture-icon tool and does not fill that gap, but it is wanted as an extra output.

## Decisions

1. **New document format `.alpdiag`.** A free canvas of items (embedded Mermaid blocks of any kind, native shapes, groups) and links. Blocks keep their Mermaid text and are edited live by their own kind. This is an exception to ADR-0003: the `.alpdiag` is the source of truth for arrangement and links, while each block's Mermaid text stays the source of truth for that block. Mermaid files are unchanged. Export is per block, or flattened only when lossless.
2. **Python/Graphviz is a parallel optional track**, generated from the validated model only, never executed from document text, no sandbox.
3. **Platform:** this supersedes ADR-0002. Minimum macOS 12 Monterey, Apple Silicon (arm64) only; the x86_64 slice, the 10.12 target and the Universal 2 build are dropped. Bundled Python is 3.14 or newer.

## Consequences

`xtask bundle`, `check-minos`, CI and rust-toolchain targets drop x86_64; CLAUDE.md is updated when that change lands. Existing Intel users stay on older releases.
