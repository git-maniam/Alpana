# 0002: Minimum macOS and Universal 2

**Status:** superseded by [ADR-0018](0018-alpdiag-and-apple-silicon.md) (macOS 12, Apple Silicon only; no Intel slice, no Universal 2)

x86_64 slice targets 10.12, arm64 slice 11.0 (`MACOSX_DEPLOYMENT_TARGET`). `rustc` 1.100.1's own
x86_64 floor is 10.12 (`rustc --print deployment-target --target x86_64-apple-darwin`).
`cargo xtask check-minos` reads `LC_VERSION_MIN_MACOSX` / `LC_BUILD_VERSION` from each slice.
CI runs on hosted macOS (arm64 and Intel); no hosted runner is older than 13, so the real 10.12
smoke test is a **manual release gate** (M9). Until then 10.12 support is verified statically.
Crates that drop 10.12 are pinned to their last compatible version and recorded here.
