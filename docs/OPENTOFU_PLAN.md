# OpenTofu spec: plan and owner decisions (2026-12-17)

Status: **plan only**. The spec itself (`docs/OPENTOFU.md`) is written from this plan in a session that can read opentofu.org and GitHub (step 1 needs web access; it was blocked on the office machine by managed settings). Start there with step 1.


## Context

Terraform is no longer open source. The owner wants Alpana's three Enterprise (HLD) diagrams (AWS, Azure, GCP: `architecture-beta` documents with a vendor preset) to also produce and read **OpenTofu v1.13** code, next to Mermaid and Python. Drawing and setting properties on the canvas generates OpenTofu. Pasting OpenTofu redraws the canvas. An option, **"Strictly align with OpenTofu"**, keeps the diagram fully expressible in OpenTofu. In that mode connectors are typed infrastructure relations (network connectivity with ports and protocol, IAM, and so on), not free lines.

This task is **the spec only**: write `docs/OPENTOFU.md` with use cases, user scenarios and usability guidelines, and push it. No implementation.

What the codebase gives us (from exploration):
- The Architecture kind (`crates/alp-diagrams/src/architecture/`) has groups, services (icon code, title), junctions, edges (ports, arrows, label) and aligns. It has **no per-element properties**.
- The sidecar (`LayoutSidecar` in `alp-core/src/layout.rs`, `LayoutBlock` in `alp-io/src/layout_block.rs`, copied in `alp-sync/src/sidecar.rs`) already holds `preset`, `style` and the CR-004 `foreign*` fields. New optional fields use serde default plus skip, so old files stay byte-identical. Undo comes through `SideRest`/`same_content` in `document.rs`.
- Python uses `PythonTarget` (`alp-core/src/kind.rs`), `alp-sync/src/python.rs` (generation), `python_parse.rs` (safe-subset reader, never executes) and the paste plus Redraw flow (ADR-0026: `begin_paste`, `resolve_paste`, `paste_dialog::Review`). Icons map through `diagrams-map.tsv`, using the TSV plus `OnceLock` pattern.
- The Code tab is in `alp-app/src/main.rs`: `enum CodeLang { Mermaid, Python }`, `code_lang_toggle`, the `PreviewSide` and preview pane (CR-005), and `ExportFormat`. The highlighter pattern is in `alp-ui/src/python_highlight.rs` (hand-written lexer, cached `LayoutJob`).
- Presets are `resources/icon-packs/presets/{aws,azure,gcp}.json`, loaded by `alp_icons::presets()`. The vendor tiles are `GalleryVariant`s in `architecture.rs`.
- The workspace has no HCL parser. Every grammar in the repo is a hand-written lexer and parser.

## Owner decisions (2026-12-17 Q&A)

| Topic | Decision |
|---|---|
| Research | Read opentofu.org/docs/v1.13 and github.com/opentofu/opentofu properly before writing (needs web access, step 0) |
| Properties | Stored in the `.mmd` `%% @alpana` layout block. Mermaid stays valid. |
| Connectors | Network connectivity, IAM/identity, Dependency, Data flow (diagram only), plus every relation the three clouds need for infrastructure as code |
| Coverage | Two milestones: **M-TOFU1** with 30–40 resource types per cloud, then **M-TOFU2** with full coverage |
| Strict mode on with violations | It turns on at once. Offending elements are marked in Problems and on the canvas, and OpenTofu output skips them. |
| Pasted HCL it can't draw | Draw what maps. Modules become a group. Variables, outputs, locals, data sources and the rest are kept verbatim, re-emitted unchanged, and listed as "kept, not drawn". |
| Editing | OpenTofu side is editable. Changes apply only through the Redraw dialog, as for Python. |
| `tofu` CLI | Optional **fmt only**: if `tofu` is on PATH, a "Format with tofu fmt" button. No init, no validate, no network. |
| Layout of code | One view in the Code tab, with sections. Export writes a folder: `versions.tofu`, `providers.tofu`, `variables.tofu`, `main.tofu`, `outputs.tofu`. |
| Extension | `.tofu` |
| Secrets | Literals allowed, each with a Problems warning that it is stored in plain text. A `variable` with `sensitive = true` is offered as the fix. |
| Clouds | One cloud per diagram (follows the preset). Icons from other vendors are diagram-only. |

## Steps

### 0. Web access (needs the owner)
- Add an allow rule to the project `.claude/settings.local.json` (via the update-config skill): `WebFetch(domain:opentofu.org)`, `WebFetch(domain:github.com)`, `WebFetch(domain:raw.githubusercontent.com)`, `WebFetch(domain:search.opentofu.org)`.
- **Caveat:** the auto-mode rules deny `WebFetch` outright, and a deny beats an allow. If that deny sits in user or org settings, the owner must remove or narrow it themselves. I won't use other fetch tools to get around it.

### 1. Research (Haiku/Sonnet workers, read-only; record each source URL)
- **v1.13 language:** files (`.tofu` precedence over `.tf`), blocks (`terraform`, `required_providers`, `provider` including `for_each`), resources, meta-arguments (`count`, `for_each`, `depends_on`, `lifecycle` including `enabled` if present, `provider`), `variable` (`sensitive`, `ephemeral`, `deprecated`), `output`, `locals`, `data`, `module`, `import`, `moved`, `removed`, `check`, ephemeral resources, write-only attributes, provider-defined functions, expression and template syntax, heredocs, and the `tofu fmt` style rules. Also the "what's new" pages for 1.11, 1.12 and 1.13.
- **Repo:** licence (MPL-2.0), the 1.13 release tag, the HCL spec version, and whether `tofu fmt` reads stdin (`tofu fmt -`).
- **Registry:** provider addresses on `registry.opentofu.org` for `hashicorp/aws`, `hashicorp/azurerm` and `hashicorp/google`, the current major versions to pin, and for each M-TOFU1 resource its required arguments, reference attributes and sensitive or write-only arguments.

### 2. Write `docs/OPENTOFU.md` (Opus writes; style follows `docs/ENTERPRISE_HLD_SPEC.md`)
1. **Decisions**: the table above, plus D-numbers.
2. **Research findings**, with quoted sources and a "verified on" date. Unverified items are labelled.
3. **Use cases**, UC-T1…UC-T12:
   - start an AWS/Azure/GCP diagram with OpenTofu;
   - place a resource and fill its required properties;
   - draw network connectivity (ports, protocol, direction);
   - grant IAM access;
   - nest resources in a VPC/VNet/subnet/resource group;
   - turn Strict mode on or off;
   - view, edit and apply OpenTofu;
   - paste an existing `.tofu`/`.tf` file;
   - export an OpenTofu folder;
   - format with `tofu fmt`;
   - fix a strict-mode violation;
   - reopen in an older build.
4. **User scenarios**: step-by-step stories, each with expected screen states and the Mermaid/Python/OpenTofu result:
   - a three-tier AWS web app (ALB → EC2 on 443, EC2 → RDS on 5432, IAM role to S3);
   - an Azure AKS app with Key Vault access;
   - a GCP Cloud Run app with Cloud SQL;
   - pasting a real module-based repository file;
   - turning Strict on in a mixed diagram.
5. **UX**:
   - **Gallery:** a third "OpenTofu" format label on the three vendor cards only, coloured by a new semantic token added in `tokens.json`.
   - **Palette:** in Strict mode, only mappable items are shown.
   - **Inspector:** schema-driven property forms per resource type, with required markers, defaults, inline checks (CIDR, port ranges, names) and the "sensitive" warning.
   - **Typed connector picker:** palette "Infrastructure connectors" plus an inspector "Relation" field.
   - **Strict toggle:** in the inspector Diagram tab and in the Code tab toolbar.
   - **Code tab:** a third side, OpenTofu, available only for the three presets, with the HCL highlighter and Apply/Discard.
   - **Preview pane on the OpenTofu side:** a resource summary (type, name, count, missing required arguments), not a drawing.
   - **Status bar chip:** "OpenTofu: strict" or "N items not in OpenTofu". Problems codes are `tofu.*`.
6. **Usability guidelines**:
   - never lose user text;
   - every generated change is visible before it applies;
   - required fields come first;
   - plain-language errors with one-click fixes;
   - keyboard and VoiceOver labels;
   - Proper Case labels with provider argument names in monospace;
   - no blocking dialogs except Redraw and secret warnings;
   - consistent with CR-004/CR-006 patterns.
7. **Data model and storage**: a new optional sidecar field `tofu`:
   - `strict: bool`;
   - `provider { version, region/location, ... }`;
   - `resources { <layout key>: { type, name, args } }`;
   - `links { <edge key>: { relation, args } }`;
   - `kept: [verbatim blocks]`.
   It has caps (size, count), validation on read, round trip through older builds via `BlockExtras.extra`, and undo through `SideRest`. Mermaid id equals the OpenTofu resource name, which keeps the identity stable.
8. **Generation**:
   - canonical HCL in `tofu fmt` style;
   - section order;
   - reference expressions (`aws_vpc.main.id`);
   - implicit companion resources (security group per endpoint, instance profile);
   - provider pins;
   - variables for every sensitive input;
   - deterministic output (an unchanged model gives identical text).
9. **Reading OpenTofu**:
   - a safe-subset HCL lexer and parser, hand-written like `python_parse.rs` and never evaluated;
   - limits of 10 MB input, depth 64 and 2,000 resources;
   - mapping resource type to icon through a catalogue TSV;
   - references and `depends_on` become typed connectors;
   - unsupported blocks are kept verbatim;
   - the Redraw dialog `Review::OpenTofu` lists drawn / kept / ignored.
10. **Resource catalogue M-TOFU1**: about 36 per cloud, as a table of icon code, resource type, required arguments, container role and connector roles.
    - **AWS:** vpc, subnet, igw, nat, eip, route table, security group and rules, lb, target group and listener, instance, launch template, ASG, lambda, ECS cluster and service, EKS, RDS instance, Aurora cluster, DynamoDB, ElastiCache, S3, CloudFront, Route 53 zone and record, WAFv2, ACM, API Gateway v2, SQS, SNS, EventBridge rule, Step Functions, IAM role, policy and instance profile, KMS, Secrets Manager, Transit Gateway.
    - **Azure:** resource group, VNet, subnet, NSG and rule, public IP, NAT gateway, App Gateway, LB, Linux/Windows VM, VMSS, NIC, AKS, Container App, Function App, Service Plan, Web App, storage account and container, MSSQL server and database, PostgreSQL flexible, Cosmos DB, Redis, Key Vault, user-assigned identity, role assignment, Service Bus, Event Hubs, APIM, Front Door, DNS zone, Firewall, Log Analytics, App Insights.
    - **GCP:** network, subnetwork, firewall, router and NAT, address, instance, template, MIG, LB family, GKE cluster and node pool, Cloud Run v2, Functions v2, Cloud SQL instance and database, Spanner, Bigtable, Firestore, Memorystore, GCS, BigQuery dataset and table, Pub/Sub topic and subscription, service account, IAM member, KMS ring and key, Secret Manager, Cloud DNS, Cloud Armor, API Gateway.
    - Every type is checked against the registry in step 1.
11. **Connector semantics per cloud**:

    | Relation | AWS | Azure | GCP |
    |---|---|---|---|
    | Network connectivity | `aws_vpc_security_group_ingress_rule` and egress rules referencing the security groups | NSG rules or application security groups | `google_compute_firewall` with tags or service accounts |
    | IAM | role, assume-role policy, policy, instance profile | managed identity plus `azurerm_role_assignment` | service account plus `*_iam_member` |
    | Load-balancer target | — | — | — |
    | Event trigger | — | — | — |
    | Encryption key | — | — | — |
    | Dependency | `depends_on` | `depends_on` | `depends_on` |
    | Data flow | Mermaid only; refused in Strict | Mermaid only; refused in Strict | Mermaid only; refused in Strict |
    | Containment (groups) | VPC/subnet references | VNet/subnet/resource-group references | network/subnetwork references |

    The three blank rows get per-cloud resources in step 1. On Mermaid, each relation is an ordinary edge with a label such as `-[tcp/443]->`.
12. **Sync and "nothing breaks"**:
    - non-cloud kinds are unchanged;
    - files without `tofu` re-save byte-identical;
    - Mermaid and Python output are unchanged by property edits;
    - CR-004 foreign shapes are allowed outside Strict and excluded from OpenTofu with a warning;
    - Apply of OpenTofu edits uses minimal Mermaid edits, matched by name.
13. **Security**:
    - never run code;
    - the only process is the optional `tofu fmt` via stdin, with a timeout and no network;
    - no provider downloads;
    - untrusted input caps;
    - secret-literal warnings;
    - exports never include brand decoration.
14. **Architecture**:
    - a new crate `alp-tofu` (lexer, parser, generator, catalogue loader; at layer 6, beside `alp-render`; no kind names);
    - catalogue data in `resources/tofu/{aws,azure,gcp}.json` keyed by icon code;
    - `PythonTarget`-like `CodeTarget`/capability hook `tofu_available()` on presets, not kinds;
    - `CodeLang::OpenTofu`;
    - `hcl_highlight.rs`;
    - `ExportFormat::OpenTofu`;
    - ADR-0029, written at implementation start;
    - a minimum-macOS check for any crate (prefer none).
15. **Milestones**:
    - **M-TOFU1**, phases T1–T7: research and ADR → sidecar and catalogue → generator, highlighter and Code tab side → inspector forms, typed connectors and Strict → reader and Redraw → folder export and fmt → by-eye pass, tests and docs.
    - **M-TOFU2**: full coverage from a committed offline provider-schema dump and an `xtask tofu-catalogue` generator; more relations (peering, private endpoints, DNS); `count`/`for_each` drawn as stacked shapes; modules opened as nested diagrams.
16. **Tests and acceptance**:
    - golden generator outputs per scenario;
    - paste round trip (generate → parse → same model);
    - kept blocks re-emitted byte-identical;
    - strict diagnostics;
    - sidecar old and new file compatibility;
    - fuzzing the HCL reader;
    - by-eye screenshots of the three Code tab sides.
17. **Open items and verification checklist**: everything not confirmed in step 1.

### 3. Hook it into the existing docs
- `Alpana_Specification.md`: a **CR-010** row in the Change Requests table (OpenTofu for HLD diagrams, pointing at `docs/OPENTOFU.md`), with a note on the §7.2 card labels, §7.6 toggle and §9.8 Python sections that a third format exists for the three presets.
- `docs/ENTERPRISE_HLD_SPEC.md`: a cross-reference line.
- `CLAUDE.md`: one bullet pointing to `docs/OPENTOFU.md`.
- Memory: the next CR is CR-011.

### 4. Commit and push (Haiku)
- One commit, "Docs: OpenTofu spec for AWS, Azure and GCP diagrams (CR-010)", ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Push to `main` (no CI needed for docs only, but run `cargo xtask ci` if any non-doc file changes). Play the Hero alert.

## Critical files
- New: `docs/OPENTOFU.md`.
- Edited: `Alpana_Specification.md` (CR-010 row), `docs/ENTERPRISE_HLD_SPEC.md`, `CLAUDE.md`, `.claude/settings.local.json` (step 0 only).
- Referenced in the spec, not changed now: `crates/alp-diagrams/src/architecture/*`, `crates/alp-core/src/{layout,kind}.rs`, `crates/alp-io/src/layout_block.rs`, `crates/alp-sync/src/{sidecar,document,python,python_parse,convert}.rs`, `crates/alp-app/src/main.rs`, `crates/alp-ui/src/{python_highlight,paste_dialog}.rs`, `resources/icon-packs/{presets,diagrams-map.tsv}`.

## Verification
- Every claim about OpenTofu v1.13 or the providers cites a fetched URL. Anything unverified is listed in §17.
- Every resource type in the catalogue tables is confirmed on the OpenTofu registry.
- The spec's code paths and function names exist (grep).
- The relative links in the markdown resolve.
- After the push, `git status -sb` is in sync with `origin/main`.
