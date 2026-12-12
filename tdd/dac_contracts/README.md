# Proposed DAC TDD contracts

These Rust files are **uncompiled, unexecuted test drafts**, kept outside the Cargo workspace because the managed engine and `alp_dac_contract` APIs do not exist. The imports and harnesses describe candidate public behavior; they are not an existing crate, an approved architecture, runnable tests, or evidence that any requirement passes. The contracts may use independently sketched fixture APIs; reconcile them into one real, narrow test interface as the engine design is approved. Do not add them to CI or claim coverage until they compile and actually execute against production code.

- `managed_document.rs`: model validation, envelope, round-trip, version and persistence behavior (E1, P1, F1).
- `conversion.rs`: mappings, capability checks, loss reports, atomic switching and history (C1–C4; later-phase feature).
- `generation.rs`: deterministic Python generation, typed allowlists, hostile input and pure revision/cache behavior (F1 and unit-testable portions of S1/S2).
- `editor.rs`: managed editor, existing Mermaid coexistence, open/save, failed actions and read-only code (R1, E1, C2, U1).

The detailed traceability matrix, missing cases, live security/OS requirements and actual passing existing tests are in [DAC_TDD_TEST_PLAN.md](../../DAC_TDD_TEST_PLAN.md). Unit tests alone cannot prove process isolation, actual resource limits, signed distribution, live accessibility, or real macOS dialogs. Sandbox investigation is explicitly paused at the user's request; the drafts must not launch a sandbox or execute Python.

When work resumes: review design/ADR and reconcile contracts with actual APIs; add one test to the real workspace; observe its expected failure; implement the smallest correct behavior; make it pass; record the result. Repeat, expanding cases and preserving existing Mermaid behavior. Keep speculative tests out of normal Cargo builds until their actual dependencies and fixture harness exist. No source-of-truth, mapping or OS design is approved merely by these examples.
