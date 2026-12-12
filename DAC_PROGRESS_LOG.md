# Diagram as Code: resumable work log

Keep this file current after each meaningful investigation, change, test, or push. Record evidence, failures, decisions, and the next action. Do not include credentials or sensitive user data.

## Current checkpoint — 2026-12-12

- Branch: `DAC`, tracking `origin/DAC`; worktree: `/Users/rsmaniam/Projects/Alpana-DAC`.
- The original `/Users/rsmaniam/Projects/Alpana` worktree remains on `main` with unrelated uncommitted bug-fix changes. Do not move, overwrite, commit, or revert them. Gemini and Claude may work on `main` independently.
- Governing design: [multi-engine specification](ALPANA_MULTI_ENGINE_DIAGRAM_AS_CODE_SPEC.md). Phase 0 evidence and test plan: [feasibility report](DAC_PHASE_0_FEASIBILITY.md).
- `c9ca3cf`: added the specification; `566cd60`: added the initial feasibility investigation. Both were pushed to `origin/DAC`.
- No engine, helper, `.alpdiag` format, or UI implementation has been added. No application tests or sandbox tests have been run for this feature.

## Decisions and constraints

- Preserve Mermaid's existing behavior. The proposed managed Python engine, format, renderer and conversion are conditional on the specification's staged gates; do not execute arbitrary Python or ship an unsandboxed fallback.
- Phase 0 comes first. The specification calls for an approved ADR, pilot subset and sandbox prototype before committing to the engine architecture. Security, legal, supported OS and product questions remain open; see the feasibility report.
- User requested this resumable log and conserving tokens. Update it and push meaningful checkpoints to `DAC`. Do not merge into `main` unless asked. Respect unrelated changes and do not force-push.

## Investigation log

1. Created a separate worktree for `DAC` to avoid interfering with the dirty `main` worktree. Published the specification and phase 0 report to GitHub.
2. Verified the current investigation machine reports macOS 27.2.1 (build 26B7131), arm64; Xcode developer directory `/Applications/Xcode.app/Contents/Developer`, SDK 27.2, system Python 3.9.6. `codesign`, `sandbox-exec` and Xcode `clang` are present. This describes only the current host, not minimum-OS or signing feasibility.
3. An exploratory `sandbox-exec -h` returned `illegal option -- h` and printed usage. This did not exercise a sandbox or establish security properties. The existing build's target and signing references are in `xtask/src/main.rs` and `docs/adr/0002-minimum-macos-and-universal-binary.md`.

## Resume here

1. Run `git status --short --branch` in the DAC worktree and read this log and the feasibility report; preserve any new changes from other sessions.
2. Continue phase 0: design a reproducible signed-helper isolation spike, distinguish ad-hoc local experiments from production distribution, and record actual findings and limitations. Do not treat `sandbox-exec` availability as proof of a supported production boundary.
3. Confirm the intended managed-model/ADR decision and pilot scope before integrating the engine. Prove no-network, no-user-file and resource/descendant limits on supported signed targets before enabling rendering. Record failed or unavailable tests explicitly.
4. After each meaningful step, append results and exact next actions here; commit and push the DAC checkpoint when appropriate. Check the remote and branch status before reporting completion.
