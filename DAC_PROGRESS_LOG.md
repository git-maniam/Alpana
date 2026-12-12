# Diagram as Code: resumable work log

Keep this file current after each meaningful investigation, change, test, or push. Record evidence, failures, decisions, and the next action. Do not include credentials or sensitive user data.

## Current checkpoint — 2026-12-12

- Branch: `DAC`, tracking `origin/DAC`; worktree: `/Users/rsmaniam/Projects/Alpana-DAC`.
- The original `/Users/rsmaniam/Projects/Alpana` worktree remains on `main` with unrelated uncommitted bug-fix changes. Do not move, overwrite, commit, or revert them. Gemini and Claude may work on `main` independently.
- Governing design: [multi-engine specification](ALPANA_MULTI_ENGINE_DIAGRAM_AS_CODE_SPEC.md). Phase 0 evidence: [feasibility report](DAC_PHASE_0_FEASIBILITY.md). Code map, dependencies, implementation mind map and test plan: [implementation tech spec](DAC_IMPLEMENTATION_TECH_SPEC.md).
- Published checkpoints include `c9ca3cf` (specification), `566cd60` (feasibility), `009822b` (sandbox experiment), `554ee8a` (implementation map), `5aed935` (10 passing regressions and TDD plan), and `aa2ac36` (48 uncompiled contract drafts). See `git log` for the latest documentation checkpoint.
- No production engine, helper, `.alpdiag` format, or UI implementation has been added. No application tests have been run for this feature. The experimental sandbox check ran and was inconclusive as recorded below.

## Decisions and constraints

- Preserve Mermaid's existing behavior. The proposed managed Python engine, format, renderer and conversion are conditional on the specification's staged gates; do not execute arbitrary Python or ship an unsandboxed fallback.
- Phase 0 comes first. The specification calls for an approved ADR, pilot subset and sandbox prototype before committing to the engine architecture. Security, legal, supported OS and product questions remain open; see the feasibility report.
- User requested this resumable log and conserving tokens. Update it and push meaningful checkpoints to `DAC`. Do not merge into `main` unless asked. Respect unrelated changes and do not force-push.

## Investigation log

1. Created a separate worktree for `DAC` to avoid interfering with the dirty `main` worktree. Published the specification and phase 0 report to GitHub.
2. Verified the current investigation machine reports macOS 27.2.1 (build 26B7131), arm64; Xcode developer directory `/Applications/Xcode.app/Contents/Developer`, SDK 27.2, system Python 3.9.6. `codesign`, `sandbox-exec` and Xcode `clang` are present. This describes only the current host, not minimum-OS or signing feasibility.
3. An exploratory `sandbox-exec -h` returned `illegal option -- h` and printed usage. This did not exercise a sandbox or establish security properties. The existing build's target and signing references are in `xtask/src/main.rs` and `docs/adr/0002-minimum-macos-and-universal-binary.md`.
4. Checked [Apple's sandbox guidance](https://developer.apple.com/documentation/security/discovering-and-diagnosing-app-sandbox-violations): a directly launched child inherits the sandbox of a sandboxed parent; separate capabilities require a design such as an XPC service. Apple's [entitlement reference](https://developer.apple.com/library/archive/documentation/Miscellaneous/Reference/EntitlementKeyReference/Chapters/EnablingAppSandbox.html) recommends XPC over a child process for privilege separation. This supports investigating XPC; it does not prove security of any proposed helper.
5. Added `experiments/dac-sandbox/`, a temporary-fixture and loopback experiment using ad-hoc-signed minimal helpers. On the host above the unsandboxed control passed all three operations; the sandbox-entitled standalone helper terminated with signal 5 even for the baseline. The run returned 1 (inconclusive/failed). Cause unknown; this is not evidence of file or network denial. No production code changed. See the experiment README for scope and reproduction. A mistaken inspection of `run.sh` failed because the script is named `run.py`; inspection was corrected.
6. Mapped core, persistence, UI, canvas, packaging, dependencies and tests through read-only repository investigations. Added `DAC_IMPLEMENTATION_TECH_SPEC.md` with a mind map, file impact matrix, contracts, phased work packages, test commands and resume checklist. Verified CI explicitly installs cargo-deny/oracle, while local `cargo xtask ci` can skip them; CI push trigger is limited to `main`. No app or sandbox tests were run for this documentation step.
7. Added `DAC_TDD_TEST_PLAN.md`, tracing R1, E1, C1–C4, P1, S1–S2, U1, B1 and F1 to planned tests and explicitly identifying missing APIs and live-test requirements. Added `crates/alp-io/tests/dac_compatibility.rs` and `crates/alp-sync/tests/dac_mermaid_compatibility.rs`. Targeted offline tests passed 8/8 and 2/2 respectively. These test current Mermaid behavior only; managed engine tests cannot yet be executable because the interfaces do not exist. No production code changed. A first formatting/test invocation was aborted before dispatch; the retry succeeded.
8. At the user's request, paused sandbox work and drafted 48 proposed Rust contract tests under `tdd/dac_contracts/` for managed persistence, conversion, generation and editor behavior. Their independently sketched `alp_dac_contract` interfaces do not exist: these files are outside Cargo, uncompiled and unrun, and require reconciliation with the approved design. Updated the test plan. No application code or sandbox changed, and no tests were run in this step.
9. Updated the handoff to list the published checkpoints and consistently mark sandbox investigation as paused. No tests or implementation changes in this documentation step.

## Resume here

1. Run `git status --short --branch` in the DAC worktree and read this log, the implementation tech spec and the feasibility report; preserve any new changes from other sessions.
2. Sandbox investigation is paused at the user's request. Resume it only when directed: investigate the signal 5 baseline failure and build a properly packaged, signed XPC/helper experiment. Do not treat `sandbox-exec` availability as proof of a supported production boundary.
3. Confirm the intended managed-model/ADR decision and pilot scope before integrating the engine. Reconcile the draft contract tests with actual interfaces and integrate them incrementally; prove no-network, no-user-file and resource/descendant limits on supported signed targets before enabling rendering. Record failed or unavailable tests explicitly.
4. After each meaningful step, append results and exact next actions here; commit and push the DAC checkpoint when appropriate. Check the remote and branch status before reporting completion.
