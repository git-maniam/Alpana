# OpenTofu (CR-010) progress log

Spec: [docs/OPENTOFU.md](docs/OPENTOFU.md) (§15 milestones, §17 open evidence, §20 plan).

## Bookmark (2026-12-17, T4 started)

- Last pushed baseline `0e32055` includes T1a, T2 (AWS), T3 and the handoff. Ravi confirmed he authored `3779b3f`.
- Continue T4 on AWS. [ADR-0029](docs/adr/0029-opentofu.md#aws-three-tier-constraints) records the S1 provider checks. Azure and GCP catalogues (T2b-3) remain queued.
- Open with Ravi — timing of `tofu.*` diagnostics in Problems and the four items under “Choices made”.
- **Small bug seen, not fixed:** the close button of both Code tab preview panes (`pane_close_button` in `alp-app/src/main.rs`) draws an odd glyph instead of a cross.

## How to resume

1. Read **In progress** and **Next action** below.
2. Run `git status` and `git diff`. Uncommitted changes belong to the **In progress** slice only.
3. Finish or discard that slice; commit only when its verify command passes.

Rules: update **In progress** before starting a slice; one green commit per slice; never fill a provider field from memory.

## In progress

- T4a (AWS), local and uncommitted. Verified S1 conditions in ADR-0029 and added peer presence rules in both directions. Diagram → OpenTofu → AWS region now edits the provider, with a layout-storage prompt, undo and reopen coverage.
- Focused checks passed — 13 alp-tofu tests, 26 alp-sync tests (tofu, tofu_resolve, tofu_generate, pre_tofu_bytes with ALPANA_REQUIRE_TOFU=1), 3 alp-ui tofu_inspector tests. Full CI not rerun.

## Next action

- Continue AWS catalogue-driven resource forms, then relations, companions, Strict, diagnostics and secret fixes. Reuse the A17 storage guard for resource edits.
- T2b-3 later covers Azure and GCP catalogues, preset and palette containers (A15), and `catalogue_for`.

## Done

- `99aa86e` progress log.
- T1a schema evidence (next commit): `docs/opentofu/evidence-{aws,azurerm,google}.md`, `tools/tofu-schema/evidence.py`, fmt goldens; spec §8 alignment rule corrected, §17.2 note. `tofu console` confirmed the A12 escapes; duplicate `required_providers` is rejected.

- T2a: `tofu` in the layout sidecar (`alp-core/src/tofu.rs`, `DocumentEngine::{set_tofu, tofu, tofu_not_persisted}`), ADR-0029, tests in `alp-sync/tests/{tofu,pre_tofu_bytes}.rs`.

- T2b-1: `crates/alp-tofu` catalogue; `resources/tofu/aws.json` (hand-written choices) + `aws.schema.json` (from `tools/tofu-schema/trim.py`). 31 drawable types, 21 companions.

- T2b-2a: `alp_core::InfraGraph` and `DiagramKind::infra_graph` (Architecture only).

- T2b-2b: `alp_tofu::resolve` and `DocumentEngine::tofu_resolution` (A1, A18, A22, A23, HCL names). Deliberately not in the Problems panel: `tofu.unmapped_edge` would mark every connector of every existing AWS diagram. **Owner decides at T4** when these show.

- T2b-2c/d: parent through a subnet-group companion (`aws_elasticache_subnet_group` added, 22 companions); A21 layering check in `cargo xtask ci`.

- `tofu.unmapped` for nodes and groups without a resource (junctions excluded); `Resolution::relatable` lists the connections that can carry a relation; the cloud is forgotten when a diagram has no vendor icons.

- T3a: `alp-tofu/src/{generate,write}.rs`, `DocumentEngine::tofu_generate`. Output passes `tofu fmt`; the starter's only `tofu validate` errors are unfilled required values. Not yet generated: relations and their companions, Strict (T4). A subnet-group companion has no inspector, so `aws_elasticache_subnet_group.name` stays a TODO until T4 decides.

- T3b: `alp-ui/src/hcl_highlight.rs`, OpenTofu side of the Code tab and its resource summary pane (read-only; editing is T5). Checked by screenshot in light and dark. Not done: keyboard and VoiceOver pass (T7), gallery format label and its colour token.

- T3c: the generator writes only catalogue arguments and blocks (a tampered file cannot add a provisioner); kept text is flagged; offline `tofu fmt` golden test. `tofu validate` was run by hand only. **T5** still owes `tofu.unsafe_kept` for kept text.

## Choices made (owner may override)

- `aws_launch_template` is a companion; the Auto Scaling icon means `aws_autoscaling_group`.
- `aws_route53_record` is a companion; both Route 53 icons mean the zone (the starter uses one).
- ECS icon asks cluster or service; the two IAM icons ask role or policy.
- Common icons without a type (Fargate, Cognito, CloudWatch, Kinesis, Redshift, SageMaker) stay unmapped, so Strict hides them.

## Deferred (owner step)

- `trim.py` drops deprecated attributes, so pasted code that uses one will be kept, not drawn.

- A18 type check (`tofu.type_mismatch`): needs the catalogue and node icons. **T2b**.
- A17 region edits are gated on layout storage. Still surface `tofu.not_persisted` for existing unsaved data in Problems.
- Ambiguity parking groups edges by ends and label, not port pair, so it parks more than strictly needed. Revisit in **T5**.
- Older-build preservation relies on the block's unknown-field map; not run against an old binary.

## Blocked

- S1 peer presence is in the catalogue. Enforce exactly one peer, paired TCP ports, distinct ALB zones and RDS conflicts in T4. Audit remaining §11 tuples separately.

- Not in the provider schema, needs docs before T4 goldens (§17.2): Azure and GCP conditional rules, built-in role names and AKS identity for Key Vault.

## Order

T1a evidence → ADR-0029 → T2a sidecar → T1 remaining doc checks → T2b catalogue (AWS first) → T3 … T7.
