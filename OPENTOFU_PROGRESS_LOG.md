# OpenTofu (CR-010) progress log

Spec: [docs/OPENTOFU.md](docs/OPENTOFU.md) (§15 milestones, §17 open evidence, §20 plan).

## How to resume

1. Read **In progress** and **Next action** below.
2. Run `git status` and `git diff`. Uncommitted changes belong to the **In progress** slice only.
3. Finish or discard that slice; commit only when its verify command passes.

Rules: update **In progress** before starting a slice; one green commit per slice; never fill a provider field from memory.

## In progress

- Slice T1b: `docs/adr/0029-opentofu.md`.

## Next action

- Write ADR-0029, commit, then T2a: add `tofu` to `LayoutSidecar` (`alp-core/src/layout.rs`), starting with byte fixtures of the current writer's output.

## Done

- `99aa86e` progress log.
- T1a schema evidence (next commit): `docs/opentofu/evidence-{aws,azurerm,google}.md`, `tools/tofu-schema/evidence.py`, fmt goldens; spec §8 alignment rule corrected, §17.2 note. `tofu console` confirmed the A12 escapes; duplicate `required_providers` is rejected.

## Blocked

- Not in the provider schema, needs docs before T4 goldens (§17.2): conflict/paired-argument rules, built-in role names, subnet-count rules, AKS identity for Key Vault.

## Order

T1a evidence → ADR-0029 → T2a sidecar → T1 remaining doc checks → T2b catalogue (AWS first) → T3 … T7.
