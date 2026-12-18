# OpenTofu (CR-010) progress log

Spec: [docs/OPENTOFU.md](docs/OPENTOFU.md) (§15 milestones, §17 open evidence, §20 plan).

## Bookmark (2026-12-18, T5 core done; T4 and T5 gaps listed below)

- Codex's forms work is committed in `9c40c61`. Baseline `f6673f5` includes the initial AWS region control. Ravi confirmed he authored `3779b3f`.
- **Read [§5.1](docs/OPENTOFU.md#51-element-and-diagram-opentofu-forms-owner-requirement-t4) and A27–A30 first.** Ravi wants the same Element and Diagram OpenTofu forms on AWS, Azure and GCP. Extra JSON arguments must become editable fields and generate typed HCL. Do not revert to an AWS-only region control.
- Open with Ravi — timing of `tofu.*` diagnostics in Problems and the four items under “Choices made”.
- **Small bug seen, not fixed:** the close button of both Code tab preview panes (`pane_close_button` in `alp-app/src/main.rs`) draws an odd glyph instead of a cross.

## How to resume

1. Read **In progress** and **Next action** below.
2. Run `git status` and `git diff`. Uncommitted changes belong to the **In progress** slice only.
3. Finish or discard that slice; commit only when its verify command passes.

Rules: update **In progress** before starting a slice; one green commit per slice; never fill a provider field from memory.

## In progress

T4 close-out (2026-12-18, owner asked for everything missing from T4), in this order, one commit each:
A20 subnet picker, A11 event trigger, Strict canvas markers + palette section, encryption key, Azure/GCP network, LB targets and health checks, Google IAM targets, S3 GCP secret version, by-eye pass. Done: **A20** (subnet picker, `min` rule, `TofuResource.companions`, importer reads a group's extra subnets, S1 golden regenerated). Done: **A11** (S3 → Lambda; `generate/events.rs`, one notification per bucket with `depends_on` its permissions, importer reads it back). Done: **Strict canvas markers + Infrastructure Connectors palette section** (`editor/strict.rs`, `Editor::default_relation`). Done: **encryption key, AWS** (catalogue refs plus `with`, `generate/encryption.rs`, importer reads bucket encryption). Done: **Google network**, **LB targets and health checks**. Done: **Google IAM targets**, **S3 secret version**, by-eye pass. **T4 closed except the items under Next action.**

## T6 (export): built 2026-12-18, CI green (1a1b62c)

`alp-export/src/tofu.rs` (plan, write with staging and rollback, symlink refusal, shadow/override warnings, `format` via `tofu fmt -`), `ExportFormat::OpenTofu` plus folder chooser, overwrite confirmation and optional fmt prompt in `alp-app/src/main.rs`, A26 Mermaid-loss confirmation, unapplied-draft banner. Tests: `alp-export/tests/tofu_export.rs` (A8, symlink, byte re-export).

## T7 (by-eye, keyboard, docs): in progress

Done: screenshots of the Mermaid, Python and OpenTofu Code sides and of the event, encryption and health-check link fields (light and dark); fixed a stray "link" type label on connection forms and the unlabelled "Add properties as JSON" box (`labelled_by`). Modals (export format, Mermaid loss, Redraw review) close on Esc and every button has a text label (code reading).

**Untested cases**
- VoiceOver: never run; only the `labelled_by` wiring was checked by reading code.
- Tab order through the inspector and dialogs: read, not exercised by hand.
- Export folder dialog, overwrite and shadow prompts, the `tofu fmt` prompt: native dialogs, never clicked through.
- Apply, Discard, paste and the close prompt of the OpenTofu editors: not clicked through.
- Redraw of 2,000 resources takes about 7 s on the UI thread.
- Azure and Google link forms (event, encryption, health check exist on AWS only) were not looked at.
- `cargo test --workspace` is run by CI only.

## T5 (read OpenTofu): core done, not closed against the spec

Built: parser (`alp-tofu/src/hcl.rs`), importer (`import.rs`), one-step Redraw
(`alp-sync/src/tofu_import.rs`), five section editors with Apply/Discard and a review in the Code tab.

| Criterion | State |
|---|---|
| A3, A4, A5, A7, A9, A10, A12, A14, A19, A24, §9.2 | pass |
| Round trip S1–S3 | pass, byte for byte |
| Fuzz run | pass 2026-12-18: `cargo +nightly fuzz run parse_hcl -- -max_total_time=300`, 6,201,578 runs, no crash, hang or OOM |

T5 is complete against its exit criteria (fuzz run passed).

Noted for later:
- Performance: Redraw of 2,000 resources takes about 7 s on the UI thread (one command per element);
  the review takes 0.07 s and small diagrams are instant.
- Apply, Discard, paste and the close prompt have not been clicked through by hand; the review was
  checked by screenshot, the draft lifecycle by test.
- A secret in a kept block is saved as written (flagged `tofu.unsafe_kept`).
- The export banner for an unapplied draft moves to T6, where export is built.

## T4 slices (one commit each)

1. ~~Azure/GCP conditional rules (evidence and catalogue).~~ Done 2026-12-18.
2. ~~Relation field on connections, stored in `tofu.links`.~~ Done.
3. ~~Dependency relation (`depends_on`, `tofu.cycle`), all clouds.~~ Done.
4. ~~AWS Network and IAM relations with companions.~~ Done.
5. ~~Secret fix (D10, A7).~~ Done for inspector-made values.
6. ~~Strict (A6, A16, S5).~~ Done except canvas markers.
7. ~~Azure and GCP IAM.~~ Done.
8. ~~S1–S3 goldens.~~ Done (`alp-ui/tests/tofu_scenarios.rs`, `docs/opentofu/goldens/`).

## Next action

T4 is **not complete** against the spec. Remaining:

- Load balancers: Lambda and Auto Scaling targets and a health check (path, matcher) are built. IP targets are not: a listener exists only through a connection to a node, so an explicit IP has no listener to join (needs a listener-only form first). Client ingress is built: an inspector pick (`@clientcidr`) names a string variable with no default (or makes `<lb>_client_cidr`); one ingress rule per listener port, a `# TODO: client_cidr` and `tofu.missing_argument` until then, never a public CIDR.
- Event trigger: only S3 bucket → Lambda is built. SQS and SNS targets need `aws_sqs_queue_policy` / `aws_sns_topic_policy` (not in the catalogue yet) before they can work, so they are not offered.
- Encryption key: AWS only (KMS key to database, cluster, queue, topic, secret, function, bucket). Azure (needs a Key Vault key with its own parameters, identity and access) and Google (needs the service agent's grant) are not built.
- Network: Google done (instance to instance, a tagged `google_compute_firewall`, `generate/firewall.rs`; the importer leaves such a rule as kept text). Azure built (T7, `generate/nsg.rs`): connected virtual machines get a network interface (now a companion, no icon), an application security group and its association; the target gets a network security group on its interface and one inbound rule naming the two groups (never a subnet or address range, no outbound rule). The importer keeps the interface, associations and rule as text (reported as kept); groups come back as nodes.
- Google IAM: bucket, topic, secret and dataset take a grant on themselves, Cloud SQL on the project (warned). Other targets are still not offered.
- Inspector controls checked by screenshot: subnet picker, secret value, Strict markers and connectors. Not looked at by eye: the event, encryption and health-check link fields.
- After T4 and the T5 items above: T6 (export), T7.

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

- T4 forms follow-up (`9c40c61`): repeated nested blocks, schema limits, parent reference display and Azure/GCP container mappings. The GCP Subnet group uses `gcp:cloud-network`; an ordinary service with that icon stays unmapped (A15, A30).
- T4 and T2b-3, local working tree. Shared `alp-tofu/src/form.rs` and `input.rs` support provider and resource edits, schema-checked JSON additions, type selection, nested fields and the A17 storage gate. The inspector caches forms by revision and selection. The AWS, AzureRM and Google catalogues use pinned offline schemas. Run `tools/tofu-schema/trim.py` for each catalogue if the schema changes.
- Verified EC2 visually and tested AWS EC2, Azure Linux VM and GCP Compute Engine through generation, save/reopen, removal and undo. [ADR-0029](docs/adr/0029-opentofu.md#aws-three-tier-constraints) records the S1 provider checks.
- `ALPANA_REQUIRE_TOFU=1 cargo xtask ci` passed with 2,222 passed, 23 ignored and no failures. The additional EC2 add/remove UI test passed separately. Oracle and preview assets skipped because the dependencies were absent. ARM64 release build passed.

- Decimal fidelity: inspector numbers keep their typed digits through storage, fields and HCL (`input.rs` `keep_digits`; the writer accepts exponents). `cargo xtask ci` green (oracle and preview assets skipped).

- Slice 1: documented alternatives for Azure and GCP (`one_of`, with `exclusive` reported as a conflict); not-modelled rules listed in the evidence files. Provider docs were read at the pinned tags.

- Slices 2–3: Relation control on a selected connection (only relations that generate are offered, `alp-tofu/src/relations.rs`), `depends_on`, cycles refused at edit and left out with a note at generation.

- Slice 4: AWS Network (security group per endpoint, ingress and egress rule) and IAM (role, instance profile, policy, attachment) in `alp-tofu/src/access.rs`; protocol, ports, actions and ARN suffixes are typed on the connection. `tofu validate` on the output reports only unfilled required values. Principals are EC2 and Lambda; Load-balancer target, Event trigger and Encryption key are not offered yet.

- Slice 5: a secret argument offers "Use a secret variable" (write-only argument and version where the provider has one, else a sensitive variable); literal secrets in stored data are reported and never written. Nested-block secrets have no button. The A7 Problem for pasted literals waits for T5 (the reader).

- Slice 6: Strict toggle on the Diagram tab; palette shows only mappable icons and hides Other Shapes; Problems lists `tofu.*`; status chip counts excluded items. **Still owed:** markers on the canvas, the Infrastructure Connectors palette section, and a by-eye check.

- Slices 7–8 (2026-12-18): Azure role assignment from a system-assigned identity (Key Vault gets RBAC), Google service account and project grant; S1–S3 goldens pass `tofu fmt` and `tofu validate` with the pinned providers. `secret_id`-style required names are now writable.

- Load-balancer target (2026-12-18): `aws_lb` to `aws_instance` writes one listener per port, one target group, an attachment per target and the security group rules; S1 passes `tofu validate` by hand.

## Choices made (owner may override)

- T5: a Google project grant is read as an IAM connection to the only Cloud SQL instance, whatever
  its role; the target is inferred.
- T5: `admin_password` added to the three Azure VM types, so a pasted one becomes a variable.
- T5: a block is drawn only when the generator would write it back with the same content; otherwise its text is kept. Comments keep a block as text.
- T5: a literal secret in a drawn resource becomes a variable. In a kept block it is saved as written and flagged `tofu.unsafe_kept`.
- Google IAM is offered only for a Storage bucket target (granted on the bucket) or a Cloud SQL target (granted on the whole project, with a warning in the inspector).
- Azure resources follow their containing resource group, and AKS its subnet, by reference.
- `tofu.*` entries appear in Problems only once a diagram has OpenTofu data, and excluded items only with Strict on, so opening an existing vendor diagram warns about nothing.
- IAM actions and ports are always typed; nothing is derived from labels.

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
