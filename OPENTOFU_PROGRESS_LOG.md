# OpenTofu (CR-010) progress log

Spec: [docs/OPENTOFU.md](docs/OPENTOFU.md) (§15 milestones, §17 open evidence, §20 plan).

## How to resume

1. Read **In progress** and **Next action** below.
2. Run `git status` and `git diff`. Uncommitted changes belong to the **In progress** slice only.
3. Finish or discard that slice; commit only when its verify command passes.

Rules: update **In progress** before starting a slice; one green commit per slice; never fill a provider field from memory.

## In progress

- Nothing. T2a is finished (commit "OpenTofu sidecar data").

## Next action

- T2b: new crate `alp-tofu` with the catalogue loader and validator, `resources/tofu/aws.json` first, container list in `resources/icon-packs/presets/*.json` and `architecture/palette.rs`, capability method on `DiagramKind`. Then A18 (below), A1, A15, A21–A23.

## Done

- `99aa86e` progress log.
- T1a schema evidence (next commit): `docs/opentofu/evidence-{aws,azurerm,google}.md`, `tools/tofu-schema/evidence.py`, fmt goldens; spec §8 alignment rule corrected, §17.2 note. `tofu console` confirmed the A12 escapes; duplicate `required_providers` is rejected.

- T2a: `tofu` in the layout sidecar (`alp-core/src/tofu.rs`, `DocumentEngine::{set_tofu, tofu, tofu_not_persisted}`), ADR-0029, tests in `alp-sync/tests/{tofu,pre_tofu_bytes}.rs`.

## Deferred (owner step)

- A18 type check (`tofu.type_mismatch`): needs the catalogue and node icons. **T2b**.
- A17 prompt to turn layout storage on: engine reports `tofu_not_persisted()`; the UI is **T4**.
- Ambiguity parking groups edges by ends and label, not port pair, so it parks more than strictly needed. Revisit in **T5**.
- Older-build preservation relies on the block's unknown-field map; not run against an old binary.

## Blocked

- Not in the provider schema, needs docs before T4 goldens (§17.2): conflict/paired-argument rules, built-in role names, subnet-count rules, AKS identity for Key Vault.

## Order

T1a evidence → ADR-0029 → T2a sidecar → T1 remaining doc checks → T2b catalogue (AWS first) → T3 … T7.
