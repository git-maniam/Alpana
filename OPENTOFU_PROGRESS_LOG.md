# OpenTofu (CR-010) progress log

Spec: [docs/OPENTOFU.md](docs/OPENTOFU.md) (§15 milestones, §17 open evidence, §20 plan).

## How to resume

1. Read **In progress** and **Next action** below.
2. Run `git status` and `git diff`. Uncommitted changes belong to the **In progress** slice only.
3. Finish or discard that slice; commit only when its verify command passes.

Rules: update **In progress** before starting a slice; one green commit per slice; never fill a provider field from memory.

## In progress

- Slice T1a: provider schema evidence with the installed `tofu` 1.13.11 (scratch dir, nothing in the repo yet).

## Next action

- `tofu init` + `tofu providers schema -json` for aws 6.75.0 in the scratchpad; check §10.1 and §17.2 AWS rows.

## Done

- (commits listed here)

## Blocked

- none yet

## Order

T1a evidence → ADR-0029 → T2a sidecar (needs only the ADR) → T1 Azure/GCP evidence → T2b catalogue (AWS first) → T3 … T7.
