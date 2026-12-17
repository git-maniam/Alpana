# OpenTofu (CR-010) progress log

Spec: [docs/OPENTOFU.md](docs/OPENTOFU.md) (§15 milestones, §17 open evidence, §20 plan).

## How to resume

1. Read **In progress** and **Next action** below.
2. Run `git status` and `git diff`. Uncommitted changes belong to the **In progress** slice only.
3. Finish or discard that slice; commit only when its verify command passes.

Rules: update **In progress** before starting a slice; one green commit per slice; never fill a provider field from memory.

## In progress

- Slice T2b-2c: parent through a companion (database and cache subnet groups), then T2b-2d: A21 check in `cargo xtask ci`.

## Next action

- T2b-2: capability method on `DiagramKind` (implemented in `architecture.rs`) returning nodes, parents, icons and edge keys; then A18 (type mismatch), A1, A22, A23 and the A21 check in `cargo xtask ci`.
- T2b-3: Azure and GCP catalogues and their container list in `resources/icon-packs/presets/*.json` (A15).

## Done

- `99aa86e` progress log.
- T1a schema evidence (next commit): `docs/opentofu/evidence-{aws,azurerm,google}.md`, `tools/tofu-schema/evidence.py`, fmt goldens; spec §8 alignment rule corrected, §17.2 note. `tofu console` confirmed the A12 escapes; duplicate `required_providers` is rejected.

- T2a: `tofu` in the layout sidecar (`alp-core/src/tofu.rs`, `DocumentEngine::{set_tofu, tofu, tofu_not_persisted}`), ADR-0029, tests in `alp-sync/tests/{tofu,pre_tofu_bytes}.rs`.

- T2b-1: `crates/alp-tofu` catalogue; `resources/tofu/aws.json` (hand-written choices) + `aws.schema.json` (from `tools/tofu-schema/trim.py`). 31 drawable types, 21 companions.

- T2b-2a: `alp_core::InfraGraph` and `DiagramKind::infra_graph` (Architecture only).

- T2b-2b: `alp_tofu::resolve` and `DocumentEngine::tofu_resolution` (A1, A18, A22, A23, HCL names). Deliberately not in the Problems panel: `tofu.unmapped_edge` would mark every connector of every existing AWS diagram. **Owner decides at T4** when these show.

## Choices made (owner may override)

- `aws_launch_template` is a companion; the Auto Scaling icon means `aws_autoscaling_group`.
- `aws_route53_record` is a companion; both Route 53 icons mean the zone (the starter uses one).
- ECS icon asks cluster or service; the two IAM icons ask role or policy.
- Common icons without a type (Fargate, Cognito, CloudWatch, Kinesis, Redshift, SageMaker) stay unmapped, so Strict hides them.

## Deferred (owner step)

- Parent through a companion: `aws_db_instance` / `aws_rds_cluster` reach subnets only via `aws_db_subnet_group.subnet_ids`, and `aws_elasticache_replication_group` needs `aws_elasticache_subnet_group` (not in the catalogue or §10.1; add it from the schema). Decide the format in **T2b-2**, before the Azure and GCP catalogues copy the shape. Test: `starter_containment_is_expressible_except_the_known_gaps`.
- `trim.py` drops deprecated attributes, so pasted code that uses one will be kept, not drawn.

- A18 type check (`tofu.type_mismatch`): needs the catalogue and node icons. **T2b**.
- A17 prompt to turn layout storage on: engine reports `tofu_not_persisted()`; the UI is **T4**.
- Ambiguity parking groups edges by ends and label, not port pair, so it parks more than strictly needed. Revisit in **T5**.
- Older-build preservation relies on the block's unknown-field map; not run against an old binary.

## Blocked

- Relations (§11 tuples), and the security-group pairing, are not in the catalogue yet: they need provider documentation (§17.2) before T4.

- Not in the provider schema, needs docs before T4 goldens (§17.2): conflict/paired-argument rules, built-in role names, subnet-count rules, AKS identity for Key Vault.

## Order

T1a evidence → ADR-0029 → T2a sidecar → T1 remaining doc checks → T2b catalogue (AWS first) → T3 … T7.
