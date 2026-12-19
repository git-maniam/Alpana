# OpenTofu (CR-010) progress log

Spec: [docs/OPENTOFU.md](docs/OPENTOFU.md) (§15 milestones, §17 open evidence, §20 plan).

## Handoff bookmark — 2026-12-18

The user has stopped Codex work and will hand over to Claude Code. **Do not treat the redesign or OpenTofu redraw as accepted or complete.** The immediate acceptance case is the user's Azure school portal: compare `/Users/rsmaniam/Desktop/ASIS.png` with `/Users/rsmaniam/Downloads/TOBE.png`. The expected result includes resource-group / VNet / subnet containment, relevant Azure service relationships, meaningful labels and an intelligible layout. Distinguish relationships justified by HCL from inferred or illustrative elements; do not fabricate infrastructure or drop retained HCL.

- **Preserve user data:** `corpus/architecture/x-hld-azure-starter.mmd` is modified. Codex saved the user's applied Azure diagram into that tracked file before restarting the app. Do not reset or overwrite it. The working tree contains other uncommitted code and documentation changes; inspect `git status` and `git diff` before deciding what to retain. No commit was requested.
- **OpenTofu import/redraw:** known single resources whose HCL cannot be modelled may now appear as nodes while their original declarations remain kept. These proxies currently have no parent, and inferred relations are limited to fully modelled resources. As a result the canvas can show disconnected icons and empty containers rather than the target topology. Relevant code: `crates/alp-tofu/src/import.rs` (`convert`, `nest`, `suggest`, proxy construction), `crates/alp-tofu/src/resolve.rs`, `crates/alp-sync/src/tofu_import.rs` and `crates/alp-ui/src/editor/mod.rs`. Review the proxy design, data preservation, hierarchy, relationship inference, positioning and Mermaid/Python output end to end.
- **Code-window design:** the approved interactive light/dark reference is `docs/design/code-window-wireframe.html` (untracked). The native egui implementation is partial; user explicitly rejected earlier claims of fidelity. OpenTofu has a five-file shared draft and visible state/actions; Python/OpenTofu have new line gutters and font controls. Verify visual fidelity, editing, scroll alignment, keyboard navigation and VoiceOver, including long files. The user requires Alpana docked on the left when launched for UI testing; VS Code is on the right.
- **Verification so far:** `cargo test -p alp-tofu -p alp-sync --quiet` passed with oracle/timing tests ignored; `cargo test -p alp-app -p alp-ui --tests --quiet` passed with 10 tests ignored; `cargo xtask bundle` succeeded. A focused Azure import test checks nodes, Mermaid/Python changes, retained HCL and save/reopen. These do **not** establish that the user's complete five-file example produces the target diagram or that Apply → Redraw works end to end. Do that validation before claiming success.
- **Other backlog:** existing T1–T7 and provider-specific limitations remain recorded below and in `docs/OPENTOFU.md`; earlier dated status entries are historical and may be superseded by this bookmark. The preview close control was subsequently fixed and manually checked despite an older note below.

## Claude Code, 2026-12-18: Azure school portal redraw

Cause of the ASIS picture: no real-world Azure resource is model-owned (names are expressions), so everything came from the proxy branch, which set no parent, inferred no relations and labelled every node with its HCL name ("main" x7). Fixed in `alp-tofu/src/import/proxy.rs` (new): every known single resource (modelled or kept-bound) is nested from its own declaration's references (resource group > VNet > subnet > service), parents come first, display-only `reference` connections (`relations::REFERENCE`, generate nothing, so no declaration is written twice) come from direct references and from role assignments (labelled with the role), labels come from the literal `name` with variable defaults and locals substituted for display only (unknown parts show as an ellipsis; HCL is never rewritten), and edge sides are chosen per container so the grid layout reads in layers. Tests: `alp-tofu/tests/azure_portal.rs`, `alp-sync/tests/tofu_azure_portal.rs` (review, apply, save/reopen, reapply no-op, undo, one copy of each declaration). The user's `versions.tofu` was byte-identical to `providers.tofu` (duplicate provider, rejected by design); the fixture uses a stand-in `terraform` block. Not done: private DNS zone, PostgreSQL database and Key Vault secret have no catalogue entries (kept as text, not drawn); web app to database edge (only implied by a connection string); Users/IaC/DNS boxes of the TOBE are illustrative, not from HCL; code-window fidelity against `docs/design/code-window-wireframe.html` is not yet re-audited.

Wireframe audit, 2026-12-18 (Claude Code): fixed against `docs/design/code-window-wireframe.html`: no soft wrap with a fixed line-number gutter and horizontal scroll (the gutter had drifted from wrapped lines), font-size control moved into the file header (Python and OpenTofu), left-aligned file list with a dot marker for edited files, Resources pane now lists kept-bound resources, Mermaid header padding, and the generator no longer writes a second `terraform { required_version }` beside a kept one. Checked by screenshot (light/dark, Python/OpenTofu). Not checked: typing, scrolling and keyboard order in the new editor, VoiceOver, long files, the wireframe's footer status line and caret line/column (not built), and the Mermaid preview showing "?" for `azure:` icons (Mermaid's own behaviour for unregistered packs).

Batch 1 and 2 status, 2026-12-18 (Claude Code): `cargo xtask ci` passed in full (fmt, clippy, 2,328 tests, deny, oracle, release build, minos); the pinned `mmdc` renders the redrawn Azure portal. Duplicate-address errors already name the file and line in the app (`TofuDraft::place`). Reference edges no longer carry argument-name labels (only role names). **Blocked, needs an owner decision:** drawing the Private DNS zone, the PostgreSQL database and the Key Vault secret. The icon pack has no Private DNS zone or secret icon, and reusing the Key Vault or SQL icons would make the resolver treat the node as a Key Vault or database and generate a duplicate resource; do not invent icon IDs (spec §10). Options: add dedicated icons to the pack, or a type-aware proxy that never resolves. **Not changed:** the grid layout gaps (shared by all Architecture diagrams, golden-tested) and the Mermaid preview "?" for unregistered `azure:` icons.

## How to resume

Start with this handoff, inspect the uncommitted work and the user's saved diagram, then reproduce the exact Azure case. Update this log every 30 minutes while working. Do not launch or change the app until the new owner starts work; preserve user changes.

## In progress

2026-12-18 — rebuilt and opened the revised Code UI docked left. OpenTofu now has top-toolbar draft actions, edited-file labels, a draft banner, resource cards, line numbers and font controls; Python has line numbers and font controls. Manually checked the OpenTofu edited state and discard, light/dark appearances, and the Python view. The temporary test edit was discarded. `cargo test -p alp-app -p alp-ui --tests --quiet` passed (10 ignored); `cargo xtask bundle` succeeded. Full keyboard/VoiceOver, long-file scrolling and final wireframe fidelity remain to be checked. Before closing the previous app, saved the user's diagram into `corpus/architecture/x-hld-azure-starter.mmd`; it is a modified user file and must not be reverted. Apply/redraw was not retested in this UI pass.

2026-12-18 — wireframe comparison found that the native OpenTofu UI diverged substantially from the approved design. Moved No changes/Unsaved draft, Discard draft and the accent Apply changes button to the code-language toolbar; added a highlighted draft banner and explicit Edited/Generated labels for files. The changes have not been checked in the running app: it currently contains the user's unsaved work and has not been restarted. Remaining design gaps include the OpenTofu/Python line-number gutters and font controls, resource-card styling, and a full light/dark visual and accessibility pass. The Apply/redraw investigation remains separate.

2026-12-18 — investigated the reported Azure Apply → Redraw problem. The importer required complete lossless modelling before drawing a resource; many Azure declarations with expressions, comments or unmodelled fields were therefore retained only as text. Known single resources can now be drawn as canvas nodes while their original HCL remains verbatim and is not generated twice. Mermaid and Python are generated from those canvas nodes. Resources with `count`, `for_each`, unsafe kept content, or no drawable mapping remain text-only; relationships for retained declarations are not inferred. A regression test checks Azure nodes, changed Mermaid and Python, no duplicated declarations and save/reopen preservation. `cargo test -p alp-tofu -p alp-sync --quiet` passed (some oracle/timing tests ignored). Native UI Apply/redraw has not yet been retested by hand; the app remains closed at the user's request.

2026-12-18 — fixed the OpenTofu editor after user feedback: the files previously opened read-only behind an Edit button. A draft is now created automatically when the Code tab opens, so text is editable immediately. In the rebuilt app, verified typing into versions.tofu and providers.tofu, switching back without losing the first edit, and discarding the test draft. `cargo test -p alp-app --quiet` passed (80 tests); `cargo xtask bundle` succeeded. Apply/redraw, keyboard order, VoiceOver and the other checks listed below remain to be hand-tested.

2026-12-18 — approved code-window redesign: the native Code tab now has an OpenTofu file navigator, one editable highlighted file at a time, markers for changed files and a shared five-file draft. Typing and pasting no longer trigger an OpenTofu review; Apply reviews the combined draft. The review offers redraw, keep editing and rollback of all files. Mermaid and Python have code headers and a larger default monospace font; HCL token coverage and Python string-prefix classification were improved. The native egui UI adapts the approved daisyUI web wireframe rather than embedding a web library. The spec and OpenTofu documentation record the approved design.

Verification: `cargo test -p alp-app -p alp-ui --tests --quiet` passed after the changes (10 tests ignored); a regression test checks that rollback discards a multi-file draft without changing the diagram. The first run exposed a test assuming the old default font size; its expected zoom values were updated for the new default. `git diff --check` passed.

Pending for this redesign: hand-check the rebuilt native app in both themes, file switching and multi-file typing/pasting, valid and invalid Apply, redraw, keep editing and rollback; check narrow/wide layouts, Tab order and VoiceOver. The wireframe's HCL/Python line-number gutter and adjustable font-size controls have not been implemented; Mermaid retains its existing gutter and zoom controls. The native styling and syntax highlighting still need visual review against the wireframe. Launch the app docked to the left of the screen when carrying out UI checks. Existing provider and OpenTofu backlog items below remain open unless later entries say otherwise.

2026-12-18 verification: the ignored release-mode `a5_two_thousand_resources_apply_save_and_reopen` test passed with review 79.5 ms, apply 236.9 ms and save/reopen 246.3 ms. It measures the engine, not the interactive UI thread. The `tofu fmt`/provider and visual checks still have their individual limits below.

Manual verification started 2026-12-18. Working tree was clean at the start. Launching the current source build for the export, Redraw, paste, preview close and load-balancer checks, followed by keyboard and VoiceOver checks. The unbuilt items remain to be assessed after those checks.

Manual progress: `cargo xtask bundle` succeeded (preview runtime and assets absent). In the workspace bundle, AWS export offered OpenTofu and opened the native folder chooser; Cancel returned to the diagram. The AWS load-balancer inspector exposes the IP target, listener, certificate and target port/protocol fields in its accessibility tree. Values, generation, remaining export prompts and the other manual checks are still untested. An older installed Alpana was initially opened and excluded from these results.

Further manual checks: the Mermaid and OpenTofu preview crosses appeared as crosses and closed their panes. OpenTofu Edit → Apply opened a review; Cancel returned to the draft and Discard left edit mode. Pasting an EC2 resource opened a review showing one addition and four removals; Redraw produced the resource on the canvas and in generated code. Export to a temporary folder wrote all five files, including the expected EC2 HCL. Re-export with a modified file replaced it, but the automation did not capture the native confirmation, so that prompt and its cancellation remain unverified. Export dialog Tab initially focused PNG; the full Tab order and VoiceOver remain unverified. The drawn preview cross was absent from the accessibility tree and needs investigation. An attempt to edit an off-screen load-balancer field selected another control instead; the accidental change was undone, so field editing remains unverified.

Accessibility fix in progress: added button metadata and a "Close preview" label to the custom preview cross. `cargo check -p alp-app` and `cargo test -p alp-app` passed (79 tests). The rebuilt app and keyboard/VoiceOver behavior have not yet been checked. All Alpana instances were stopped at the user's request.

Decisions for the remaining slices, subject to provider-specific evidence and owner review:

1. Nested encryption: implement one target at a time, preserving existing nested blocks and refusing conflicting key values. Start with targets whose block path and key argument can be verified against the pinned schema and provider documentation.
2. Google key grants: add only when each service identity, project and required key role are verified. Keep the existing TODO for services whose identity cannot be resolved; do not guess a principal. Google documents distinct service agents for [Cloud Storage](https://docs.cloud.google.com/storage/docs/encryption/customer-managed-keys) and [Secret Manager](https://docs.cloud.google.com/secret-manager/docs/cmek).
3. (Built; see the status lines below.) Outside-VPC IP targets: add an explicit target location/availability-zone choice and validate the supported load-balancer and protocol combinations. Private IP syntax alone does not establish whether a target is inside the VPC. AWS documents [network load balancer restrictions](https://docs.aws.amazon.com/elasticloadbalancing/latest/network/load-balancer-target-groups.html).
4. (Open for IP targets only; node, function and scaling-group targets are built.) Multiple listeners: design a repeated listener model with independent ports, protocols, certificates and target groups, plus duplicate-port validation and round-trip coverage. The existing single set of fields cannot represent this safely.

These are implementation directions, not completed features. No provider grants or additional resource mappings have been generated in this slice.

Cloud Run encryption slice built: the pinned [Google provider documentation](https://raw.githubusercontent.com/hashicorp/terraform-provider-google/v8.12.0/website/docs/r/cloud_run_v2_service.html.markdown) places `encryption_key` in `template`. Generation preserves the existing template, reports a different explicit key as a conflict, and retains the existing TODO for the Google service-agent grant. The import/reopen test also checks a missing template and a conflicting key. `cargo test -p alp-tofu -p alp-sync` passed; oracle and timing tests marked ignored were not run. This slice and the preview accessibility fix are uncommitted. Cloud Run has not been checked in the running app or against a real cloud deployment.

Manual verification in the rebuilt bundle: both Mermaid and OpenTofu previews expose a `Close preview` button in the accessibility tree. In an AWS starter, entered `10.0.1.10`, listener port 80/HTTP and target port 8080/HTTP, using Tab between fields; generated HCL contained the corresponding target group, attachment and listener. VoiceOver speech could not be checked because computer audio recording is unavailable to this model. Full dialog Tab order remains unverified.

Outside-VPC IP target slice built: the load balancer form accepts `all` as the shared availability zone for its private IP targets, and each generated attachment includes it. The [pinned AWS provider](https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/lb_target_group_attachment.html.markdown) requires this for private IP targets outside the VPC. Mixed per-target settings remain preserved on import rather than being represented by the shared field. `cargo test -p alp-ui --test tofu_inspector`, `cargo test -p alp-tofu --test import`, and `cargo test -p alp-sync --test tofu_acceptance` passed (one timing test ignored). The new field has not been checked in the running app or deployed to AWS.

Multiple listeners verified: existing AWS node-target connections generate separate listeners by port. A two-EC2 test checks that both links and ports are drawn back on import. Lambda and Auto Scaling targets also generate separate listeners, and, since 2026-12-19, import draws them back as target links (a function by `arn` through `aws_lb_target_group_attachment`, a scaling group through `aws_autoscaling_attachment`); a changed attachment fails the regenerate check and stays text (tests `redraw_draws_a_function_and_a_scaling_group_behind_a_load_balancer`, `a_changed_scaling_attachment_stays_text_and_draws_no_link`). IP targets still have one shared listener in the current form. `cargo test -p alp-ui --test tofu_inspector` passed (35 tests); `git diff --check` passed.

T1 to T7 are built (last commit `b1574d2`).

Built since that commit: Azure key vault role assignment for storage account and disk encryption set targets (`azurerm_role_assignment`, RBAC); Google encryption for Cloud Functions, Memorystore, Firestore and GKE; AWS load-balancer private IP targets (form fields on the balancer, `generate/iptargets.rs`, private addresses only); Azure network rule read back as a network link.

Earlier today: T5 fuzz pass (6.2M runs, no crash); T6 export (`alp-export/src/tofu.rs`, `ExportFormat::OpenTofu`, A8 and A26); T7 by-eye pass and Redraw 34x faster; S3 to SQS/SNS events; Azure and Google encryption keys; Azure network rules; AWS client ingress from a variable; Google IAM for Cloud Run, Functions and instances; Google firewall import.

Not built, with reasons: Google key grants (the pinned schema has no `google_project_service_identity`, and the generator writes no data blocks); encryption keys for Bigtable, Secret Manager, BigQuery tables, Compute disks and templates, Azure VM and scale-set disks (the key argument sits inside nested blocks or there is no node), and Azure SQL, Cosmos DB, PostgreSQL, Service Bus, Redis and AKS (identity choice or a versionless key id); per-target IP availability-zone choices, Azure and Google IP-target variants, multiple IP-target listeners, and importing Lambda or Auto Scaling target links.

Not tested by hand: VoiceOver and Tab order; click-through of export dialogs; Apply, Discard and paste; the close-button cross; the new load-balancer fields in the running app.

## T6 (export): built 2026-12-18, CI green (1a1b62c)

`alp-export/src/tofu.rs` (plan, write with staging and rollback, symlink refusal, shadow/override warnings, `format` via `tofu fmt -`), `ExportFormat::OpenTofu` plus folder chooser, overwrite confirmation and optional fmt prompt in `alp-app/src/main.rs`, A26 Mermaid-loss confirmation, unapplied-draft banner. Tests: `alp-export/tests/tofu_export.rs` (A8, symlink, byte re-export).

## T7 (by-eye, keyboard, docs): built 2026-12-18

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

1. Hand click-through in the running app: export dialogs, Apply, Discard, paste, the close-button cross and the new load-balancer fields.
2. Decide the unbuilt items under In progress (owner choice; each one needs its own slice).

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
  - Reconciled 2026-12-19: the Azure and Google conditional rules are done (`docs/OPENTOFU.md` implementation status; `docs/opentofu/evidence-azurerm.md`). Only the AKS identity for Key Vault is still open.

## Order

T1a evidence → ADR-0029 → T2a sidecar → T1 remaining doc checks → T2b catalogue (AWS first) → T3 … T7.

## Added files beside the five (2026-12-19)

The OpenTofu pane lets the user add and remove files (`.tofu`, `.tf`, `.tfvars`, `.tfvars.json`; plain names only, never one of the five). They live in the draft, are saved in the diagram's OpenTofu data (`TofuData.files`, additive and optional), and the folder export writes them after the five (`alp-export` `plan_added`/`write_added`, asking before it replaces one).

- `.tofu` / `.tf` text joins the draft text, so its declarations are drawn and its errors name the file and line.
- `.tfvars` / `.tfvars.json` only supply variable values for labels (`rg-${var.prefix}` shows `rg-demo`). Nothing is evaluated and they generate nothing; a later file overrides an earlier one.
- Removing a file is part of the draft: Discard draft brings it back, and an applied removal is one undo step.
- Tests: `alp-sync/tests/tofu_extra_files.rs`, `alp-export/tests/tofu_export.rs`, the draft test in `alp-app`.

## Google library system redraw (2026-12-19)

Fixture `alp-tofu/tests/fixtures/gcp_library` (the user's five files and `terraform.tfvars`), test `alp-sync/tests/tofu_gcp_library.rs`. Fixes in `import/proxy.rs` and the redraw:

- A container named inside a nested block (Cloud Run `vpc_access`, Cloud SQL `ip_configuration`) now places the resource: Cloud Run sits in the subnet, SQL in the VPC.
- `secret_id` names a secret (`gradlib-prod-db-password`), not "Secret Manager Secret x".
- `google_storage_bucket_iam_member` and `google_secret_manager_secret_iam_member` draw as a labelled edge from the member to the bucket or secret (`storage.objectAdmin`). A direct arrow that the `a → holder → target` path already explains is dropped.
- Edge sides fan out over bottom, right and left.
- A redraw that makes more than half of the diagram new now lays it all out (`auto_arrange_in_group`, the same undo step); an established diagram keeps its positions.

Open: Identity Platform has no catalogue entry (the icon `gcp:identity-platform` exists, but `resources/tofu/gcp.schema.json` has no `google_identity_platform_config`; regenerate the schema rather than editing it by hand). The Gemini picture's Users, College IdP and Pluralsight boxes are not in the OpenTofu text, so they are not drawn. A fourth edge from one source can still cross a neighbour.

## Google library: closer to the reference picture (2026-12-19)

- A `google_service_account` that exactly one workload runs as (`service_account` argument, nested blocks included) is folded into that workload: the label reads "<workload> · runs as <account>", its IAM grants leave from the workload, and the declaration stays kept text (written once). Shared accounts keep their node.
- Role labels show the last segment (`secretAccessor`, `objectAdmin`).
- A drawn node that names an undrawn declaration reaches the drawn nodes that declaration names, one hop on (Cloud Run → Identity Platform through the inbound SAML config).
- `google_identity_platform_config` joined the catalogue (icon `gcp:identity-platform`). The schema was regenerated with `tofu providers schema -json` (google 8.12.0) and `tools/tofu-schema/trim.py`; the diff adds that one resource and changes nothing else.
- Not done: collapsing the three secrets into one box. A drawn node stands for one declaration (`standing()` maps address → key), so several secrets on one node would show up as removals on the next Redraw.
- Still not in the OpenTofu text, so not drawn: users, College IdP, Pluralsight, the project box.

## Breadth batches (2026-12-19)

D4 amended in `docs/OPENTOFU.md`: breadth beyond 30–40 drawable types per cloud begins M-TOFU2. Each batch: types chosen from the icon list, entries appended by `tools/tofu-schema/add_types.py` (every provider-required argument becomes an asked field, taken from the full schema), `trim.py` and `evidence.py` regenerated, then checked with `alp-sync/tests/tofu_validate.rs` (`ALPANA_TOFU_VALIDATE=<cloud>:<dir>`, ignored by default; runs `tofu validate` on a diagram drawing each type).

- **AWS (+30, 56 → 86 types, 31 → 61 drawable):** CloudWatch Logs, Kinesis, Athena, Redshift, OpenSearch, Cognito, CodeCommit, CloudTrail, GuardDuty, Neptune, AppSync, Backup, Global Accelerator, Batch, CloudFormation, SageMaker notebook, Elastic Beanstalk, EMR, Macie, Security Hub, X-Ray, App Mesh, Lightsail, IoT thing, EFS, ECR, EBS volume, DocumentDB, SES identity, FSx for Lustre. Redshift and DocumentDB carry the D10 write-only master password. Leftover `validate` messages are value rules (enum, ARN, name length) that only the user's real values can meet. EBS asks for `size` (the provider wants `size` or `snapshot_id`; that rule is not in the schema).
- Left out on purpose (needs a required nested block or a hand-written entry): Glue job, CodeBuild, CodePipeline, MSK, App Runner, Firehose, SSM parameter (secret value).
- Python map: six more AWS icons (EFS, ECR, EBS, DocumentDB, Kafka, Data Firehose) gained a `diagrams` class by alias.
- **Azure (+28, 50 → 78 types):** Container Registry, Data Factory, Databricks, Stream Analytics, AI Search, Cognitive Services, MySQL Flexible Server (D10 write-only admin password), Local Network Gateway, Bastion, Route Table, Network Watcher, Recovery Services Vault, Automation, Logic Apps, Static Web Apps, App Configuration, Batch, Shared Image Gallery, Virtual WAN, Managed Grafana, Communication Services, Maps, Digital Twins, Notification Hubs, NetApp, Virtual Desktop host pool, Managed Disk, CDN profile (classic). Each takes `resource_group_name` from the resource group (as the existing 50 do). `azurerm_spring_cloud_service` was dropped: the provider marks it deprecated (retirement 2028-05-31). Local Network Gateway asks for `gateway_address` (the provider wants it or `gateway_fqdn`; not in the schema). `tofu validate` left only enum/name-format messages for the sample values. Three new icons have no unique `diagrams` class (Container Registries, Databricks, NetApp Files: two classes with different pictures), so Python draws them generically. `add_types.py` gained `arg=Type.attr!` for the parent-filled reference. Skipped (required nested blocks): Virtual Network Gateway, ExpressRoute, Traffic Manager, Private Endpoint, Container Instances, IoT Hub, SignalR, Kusto, ML workspace.
- **Google (+25, 48 → 73 types):** Cloud Logging sink, Artifact Registry, Cloud Tasks, Dataflow, Dataproc, Composer, Persistent Disk, HA VPN gateway, Apigee, Workflows, Data Fusion, Network Connectivity hub, Interconnect attachment, Private CA pool, Security Command Center source, Healthcare dataset, App Engine, Dataplex lake, Cloud IDS endpoint, Cloud Deploy pipeline, Cloud CDN backend bucket, Vertex AI endpoint, Dataproc Metastore, Workload Identity pool, Analytics Hub exchange. Seven candidates were dropped after `tofu validate`: Compute route, Cloud Build trigger, Cloud Scheduler job, Storage Transfer job, Certificate Manager certificate and Uptime check each need one of several nested blocks (a rule the schema does not state), and Data Catalog entry group is deprecated. `google_project` was left out on purpose (it creates a project; the existing note treats projects as data). The evidence table got rows for the new types only (its hand-added sections stay). Python: seven GCP icons gained a `diagrams` class by alias (Logging, Tasks, Composer, VPN, Apigee, Data Fusion, CDN); nine have no class (Artifact Registry, Workflows, Healthcare, Dataplex, Cloud Deploy, Interconnect, Dataproc Metastore, Workload Identity, Analytics Hub), so Python draws them generically.
- **Totals:** supported icons 30/36/26 → 60/64/51 (AWS/Azure/Google), 175 in all (was 92).
- **Required nested blocks (2026-12-19, step 4):** the provider schema itself states `min_items` for nested blocks, so these need no guessing. `add_types.py` now writes each required block (recursively) with its required attributes as asked block args; `tofu_validate.rs` fills them. Added and checked with `tofu validate` (only value rules such as enums, ARNs and ID formats remain): **Azure +9** (Virtual Network Gateway, ExpressRoute circuit, Traffic Manager profile, Private Endpoint, Container Instances, IoT Hub, SignalR, Data Explorer cluster, Machine Learning workspace) and **AWS +4** (Glue job, CodeBuild, CodePipeline with stages and actions, MSK cluster). Private Endpoint also asks `private_connection_resource_id` in its connection block: the provider documents "one of the resource id or the alias", which the schema does not state.
- **Hand-written from provider docs (2026-12-19, step 5):** the docs, fetched at the pinned tags, state a rule for only three of the nine left-out types. Built, each with its `one_of` and the doc URL as evidence: **Google Compute route** (exactly one of the five next hops) and **AWS SSM parameter** (exactly one of `value`, `value_wo`, `insecure_value`; `value` is a D10 secret). Both pass `tofu validate`. `tofu_validate.rs` now fills one name from each `one_of` rule.
- **Either/or rules inside a block (2026-12-19, step 6):** a block in the catalogue can now carry `one_of` (same shape as a resource's: names, `exclusive`, `evidence` URL; names are checked against the block's schema). Generation writes `# TODO: <block>: a or b` when none is given and `# TODO: only one of ...` when two are, per block instance. Built with it: **AWS App Runner** (source: `image_repository` or `code_repository`, doc: "Either ... must be specified (but not both)"; starts with the image form) and **Google Storage Transfer job** (`transfer_spec` or `replication_spec`; starts with a Cloud Storage source and sink asked for a bucket). Both pass `tofu validate`. The icon for Storage Transfer is `gcp:transfer` (named just "Transfer" in the pack); confirmed by the owner on 2026-12-19.
- **Still not built, and why:** AWS Firehose (the nested block depends on the `destination` value, a rule a block `one_of` cannot state); Google Cloud Scheduler job, Cloud Build trigger, Certificate Manager certificate and Uptime check (the docs give examples but no stated rule; a rule read from examples would be a guess).
- **Totals now:** supported icons 66 / 73 / 53 (AWS / Azure / Google), 192 in all.

## CR-010 backlog, code items (2026-12-19)

- **Built:** Redraw draws Lambda and Auto Scaling targets behind a load balancer as links (commit `1529026`).
- **Waiting for an owner decision (nothing built, so nothing silently chosen):**
  - *Google KMS grants.* The grant needs the service agent's address, which contains the project number. The generator writes no `data` blocks and `google_project_service_identity` is not in the pinned schema, so either (a) the generator learns to write `data "google_project"`, or (b) the number becomes a user variable. Each service agent's address format also needs its own documentation evidence. Today's `# TODO` comments stay.
  - *Remaining encryption targets* (Azure SQL, Cosmos DB, PostgreSQL, Service Bus, Redis, AKS, VM and scale-set disks; Google Bigtable, Secret Manager, BigQuery tables, Compute disks and templates). Each needs an identity the owner chooses, or a versionless key id; the provider schema does not say which.
  - *Multiple IP-target listeners.* The IP-target settings live in a single set of companion fields (`generate/iptargets.rs`); repeated listeners need a list in the stored data, which changes the sidecar format (an ADR-level change).
- **Owner-only checks** (need a person at the running app): export manual checks, VoiceOver and keyboard pass, the outside-VPC availability-zone field.
