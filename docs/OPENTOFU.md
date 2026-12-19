# OpenTofu for Enterprise Diagrams (CR-010)


> **Status, 2026-12-18:** The Azure school-portal redraw now nests, labels and connects kept resources (`alp-tofu/src/import/proxy.rs`; tests `azure_portal`), and the code window follows the wireframe in part (CR-012). Open items: the [progress log](../OPENTOFU_PROGRESS_LOG.md) lists what is unverified by hand.

Status: **Draft for review** · Owner: product · Date: 2026-12-17
Builds on [ENTERPRISE_HLD_SPEC.md](ENTERPRISE_HLD_SPEC.md); spec-writing plan and owner Q&A in [OPENTOFU_PLAN.md](OPENTOFU_PLAN.md). Independent review: §19. Implementation plan: §20.

The AWS, Azure and Google Cloud diagrams (`architecture-beta` with a vendor preset) also produce and read **OpenTofu v1.13** code, next to Mermaid and Python. Drawing and setting properties generates OpenTofu; pasting OpenTofu redraws the canvas. See the [progress log](../OPENTOFU_PROGRESS_LOG.md) for implementation status. Section 5.1 defines the cross-cloud inspector contract.

## How to implement this draft

Start with D1–D10, then read the contract and acceptance cases for the assigned T-step (§§15–16, §20). The owner decisions in §19 are settled. D1–D10 are the governing decisions for this draft. The detailed rules below are proposed implementation defaults for review. Examples illustrate the rules. The historical plan is background only, including its tool and permission instructions.

Work on one T-step at a time. Check the current code and applicable repository instructions before editing. Record completed cases, commands and results, unresolved decisions and the next step in the handoff. If evidence conflicts with an owner decision, report the specific conflict and continue independent work. Never guess a provider field, permission or mapping to complete a scenario.

## 1. Decisions

| ID | Topic | Decision |
|---|---|---|
| D1 | Scope | The three vendor presets only; one cloud per diagram. Other vendors' icons are diagram-only. |
| D2 | Properties | Stored in the `%% @alpana` layout block. Mermaid stays valid. |
| D3 | Connectors | Network connectivity, IAM/identity, Dependency, Data flow (diagram only), Load-balancer target, Event trigger, Encryption key, Containment. |
| D4 | Coverage | M-TOFU1: 30–40 drawable resource types per cloud, companion (helper) resources not counted. M-TOFU2: full coverage. **Amended 2026-12-19:** breadth batches (about 30 more types per cloud, each checked against the provider schema and `tofu validate`) begin M-TOFU2, so the 30–40 bound no longer applies; the list is in `docs/opentofu/ICON_COVERAGE.md`. |
| D5 | Strict mode | "Strictly align with OpenTofu" turns on at once. Violations are marked on the canvas and in Problems, and OpenTofu output skips them. |
| D6 | Unmapped HCL | Draw what maps. Modules become a group. A known, single resource whose body cannot be modelled safely may have a canvas representation while its original declaration is kept verbatim; unsupported or unsafe declarations remain kept as text. Do not infer connections or instance counts that cannot be established. |
| D7 | Editing | The OpenTofu side is editable; changes apply only through the Redraw dialog. |
| D8 | CLI | Optional `tofu fmt` only, if `tofu` is on PATH or in the usual Homebrew/local install folders (§13). No init, validate or network. |
| D9 | Layout of code | One sectioned view; export writes `versions.tofu`, `providers.tofu`, `variables.tofu`, `main.tofu`, `outputs.tofu`. |
| D10 | Secrets | Literals allowed, each with a plain-text warning. The one-click fix is an `ephemeral` + `sensitive` variable feeding a write-only argument where one exists, else a `sensitive` variable with a "still stored in state" warning. |

## 2. Research baseline (2026-12-17)

These are the original research notes. Treat version numbers as candidate baselines pending T1 verification. Do not resolve “latest” during generation or tests.

- OpenTofu candidate v1.13.11 (2026-11-30). Licence MPL-2.0. HCL is OpenTofu's fork of `hcl/v2` 2.20.1. [Releases](https://github.com/opentofu/opentofu/releases), [go.mod](https://github.com/opentofu/opentofu/blob/v1.13.11/go.mod)
- Candidate provider versions include `hashicorp/aws` 6.75.0, `azurerm` 5.16.0, `google` 8.12.0. Default registry is `registry.opentofu.org`. [Requirements](https://opentofu.org/docs/v1.13/language/providers/requirements/)
- A `.tofu` file makes OpenTofu ignore the `.tf` with the same base name. Override files are `*_override.tf|tofu`. [Files](https://opentofu.org/docs/v1.13/language/files/)
- `tofu fmt -` reads stdin. [fmt](https://opentofu.org/docs/v1.13/cli/commands/fmt/)
- Style: two-space indent, aligned `=`, meta-arguments first, arguments before blocks. [Style](https://opentofu.org/docs/v1.13/language/syntax/style/)
- Identifiers: letters, digits, `_`, `-`; no leading digit. [Syntax](https://opentofu.org/docs/v1.13/language/syntax/configuration/). Literal `${` and `%{` are written `$${` and `%%{`. [Strings](https://opentofu.org/docs/v1.13/language/expressions/strings/)
- `lifecycle.enabled` (1.11) cannot be combined with `count` or `for_each`. [enabled](https://opentofu.org/docs/v1.13/language/meta-arguments/enabled/). `lifecycle.destroy` is new in 1.12. [1.12](https://opentofu.org/docs/v1.12/intro/whats-new/)
- Sensitive values are still plain text in state and plan; ephemeral values are never stored. [Ephemerality](https://opentofu.org/docs/v1.13/language/ephemerality/), [write-only](https://opentofu.org/docs/v1.13/language/ephemerality/write-only-attributes/)
- A provider `for_each` needs an `alias`; `version` inside `provider` is deprecated. [Providers](https://opentofu.org/docs/v1.13/language/providers/configuration/)
- 1.13 removes WinRM connections and adds experimental symbol libraries. [1.13.0](https://opentofu.org/blog/opentofu-1-13-0/)
- Provider "required" arguments are not enough for a usable resource: `aws_instance`, `aws_lb` and `aws_security_group` list none. Sources: provider docs at the tags above (`website/docs/r/` in each `hashicorp/terraform-provider-*` repository).

## 3. Use cases

| ID | Use case | Result |
|---|---|---|
| UC-T1 | Start a vendor diagram | OpenTofu side shows provider and versions |
| UC-T2 | Place a resource, fill required properties | Block appears; missing arguments are listed |
| UC-T3 | Draw network connectivity | Rules with ports, protocol, direction |
| UC-T4 | Grant access | Role, policy or role assignment |
| UC-T5 | Nest in VPC/VNet/subnet/resource group | Reference arguments set |
| UC-T6 | Turn Strict on or off | Violations marked or cleared; nothing deleted |
| UC-T7 | View, edit, apply OpenTofu | Redraw dialog, then canvas update |
| UC-T8 | Paste `.tf`/`.tofu` | Drawn / kept / ignored review, then canvas |
| UC-T9 | Export a folder | The five files |
| UC-T10 | Format with `tofu fmt` | Formatted text when `tofu` is present, or non-destructive error shown on failure |
| UC-T11 | Fix a violation | One-click fix, Problem clears |
| UC-T12 | Reopen in an older build | Diagram opens; `tofu` data survives a save |

## 4. User scenarios

**S1, AWS three-tier.** Pick Amazon Web Services. Drag a VPC group, two subnets, a load balancer, EC2, RDS and S3. The inspector asks for CIDRs, AMI, instance type and database class. Draw ALB → EC2 as *Network* (tcp 443) and EC2 → RDS (tcp 5432); draw EC2 → S3 as *IAM* (read). Canvas labels read `tcp/443`, `tcp/5432`, `s3:read`. OpenTofu shows security groups and ingress rules, an IAM role, policy and instance profile, and the database password as an ephemeral variable feeding `password_wo`. Python output is unchanged by the properties.

**S2, Azure AKS with Key Vault.** A resource group contains a VNet, subnet, AKS and Key Vault. AKS → Key Vault *IAM* (secrets user) produces `azurerm_role_assignment` with the cluster identity; Key Vault gets `rbac_authorization_enabled = true`.

**S3, GCP Cloud Run with Cloud SQL.** Cloud Run → Cloud SQL *IAM* produces a service account and `google_project_iam_member`; if T1 verifies both write-only inputs, one ephemeral variable supplies the database password and the Secret Manager version independently. Otherwise use D10 for each field. Never generate a reference that reads back a write-only value.

**S4, paste a module-based file.** The review lists drawn resources, two modules as groups, and variables, locals, outputs and data sources as *kept*. Apply draws the canvas. Exporting re-emits kept blocks byte for byte.

**S5, Strict on in a mixed diagram.** A free arrow, a Python-only shape (CR-004) and a GitHub icon get markers. Problems offers "Choose relation" for the arrow. The status chip reads "3 items not in OpenTofu".

## 5. UX

- **Gallery:** an "OpenTofu" format label on the three vendor cards, from a new semantic token in `resources/brand/tokens.json`.
- **Palette:** Strict shows only mappable items, plus a section **Infrastructure Connectors**.
- **Inspector:** a form per resource type, asked fields first with markers, defaults and inline checks (CIDR, port range, name); a **Relation** field on edges; the **Strictly align with OpenTofu** toggle on the Diagram tab (also in the Code toolbar).
- **Code tab redesign (Mermaid, Python and OpenTofu):** redesign the three code views together, following the approved [light and dark wireframes](design/code-window-wireframe.html). OpenTofu uses five independently editable section editors (`versions.tofu`, `providers.tofu`, `variables.tofu`, `main.tofu`, `outputs.tofu`) with non-editable filename headings. Edits remain drafts until one final Apply validates the combined sections. After validation, the user chooses whether to redraw the canvas from the applied code or roll back the draft; Discard also abandons unapplied edits. Keep one shared draft model and Apply/Discard state.
- **Preview pane (OpenTofu side):** a resource summary (type, name, count, missing arguments), not a drawing.
- **Status chip** and Problems codes `tofu.*`.

### 5.1 Element and Diagram OpenTofu forms (owner requirement, T4)

Apply this contract to **AWS, Azure and Google Cloud**. The three clouds share the same
interaction and persistence rules. The active provider schema determines the fields.
A region-only control or a read-only code preview does not complete T4.

| Right inspector | What the user edits | Storage in the §7 sidecar | Generated destination |
|---|---|---|---|
| **Element → OpenTofu** | One selected, mapped infrastructure node or group | `tofu.resources[layout_key].args` and `.blocks` | Its own `resource` in `main.tofu` |
| **Diagram → OpenTofu** | The active cloud provider, even while a node is selected | `tofu.provider` | The provider block in `providers.tofu` |

1. **Discover fields.** Show every applicable required argument and required nested block,
   then the catalogue's commonly used inputs. Mark provider requirements separately from
   recommended inputs. Show type hints, existing values and missing inputs. Reflect derived
   references without silently overriding an edit. If an icon has several possible resource
   types, ask which one before editing. Never apply a draft to a different selection, document
   or provider. Multi-selection must not write to several resources implicitly.
2. **Examples.** EC2 exposes AMI, instance type, subnet, security groups and instance profile.
   Azure VM asks for Linux or Windows, then shows that type's name, resource group, location,
   size, network interfaces and OS disk. Compute Engine includes name, machine type, boot disk
   and network interfaces. Diagram fields include AWS region, Azure subscription ID and
   Google Cloud project and region. Keep Azure location on the resource. Generate AzureRM
   `features {}` once. Never invent IDs, regions or credentials.
3. **Add properties as JSON** is available in **both** sections. Accept a nonempty JSON object
   of extra argument names and literal values. For example, add
   `{"monitoring":true,"tags":{"Environment":"dev"}}` on EC2, or `{"profile":"engineering"}`
   on an AWS diagram. Each key becomes its own editable field immediately and generates one
   typed HCL argument. A map remains a map. Do not emit a quoted JSON blob. Reuse the normal
   field editor to change or clear a value. Clearing an optional extra removes its generated
   argument and field. A cleared required input stays visible and missing.
4. **Validate before writing.** “Extra” means absent from the initial form but writable in the
   pinned schema for this exact type and scope. Reject the whole addition on a duplicate,
   existing value, malformed JSON, wrong type, unknown or computed-only argument, secret,
   write-only field, raw HCL, meta-argument or unsupported block. Identify the offending field
   without repeating its value. Preserve the draft on error. Follow D10 for secrets. Treat
   interpolation-like strings as literals (§8). Never execute expressions or accept a pasted
   sidecar as an edit. Preserve unrelated or future data (§7).
5. **Commit atomically.** One submission is one undo step. Refresh the form, generated files
   and missing-field summary together. Keep Mermaid source unchanged. Apply A17 before edits.
   Values and custom fields survive deselection, switching tabs, save/reopen and rename.
   Opening the inspector alone must not materialize a resource or dirty the diagram.
6. **Repeated blocks.** Give each instance its own numbered fields. Allow adding and
   removing instances within the pinned schema bounds. Preserve sibling values and block
   order through save, reopen, undo and redo. Opening a form may show required placeholders
   without writing them. Emit each instance as an HCL block. For example, two EC2 EBS disks
   generate two `ebs_block_device` blocks.
7. **Containment.** Show the same parent references as the generated HCL. Derived scalar
   references are read-only. Keep user-entered additional IDs editable for lists. For a
   VM inside a subnet, only the primary interface inherits that subnet. Keep this interface
   in place while the VM remains inside the group. Other interfaces can use explicit subnets.

## 6. Usability guidelines

1. Never lose user text. Show any normalisation of mapped HCL in the Redraw diff.
2. Show every generated change before it applies.
3. Asked fields come first.
4. Explain errors in plain language. Offer a one-click fix when unambiguous, otherwise focus the affected field or source span.
5. Keyboard and VoiceOver labels on every control.
6. Proper Case labels; provider argument names in monospace.
7. No blocking dialogs except Redraw, secret warnings, overwrite on export and a Mermaid export that drops `tofu` data.
8. Follow the CR-004 and CR-006 patterns.

## 7. Data model and storage

Persist optional `tofu` in `%% @alpana`. Omit it when all values are defaults. Opening a vendor diagram or viewing generated defaults must leave the document clean. Example fragment for two AWS groups, with the subnet inside the VPC:

```json
{
  "tofu": {
    "version": 1,
    "cloud": "aws",
    "strict": false,
    "provider": {"region": {"kind": "string", "value": "us-east-1"}},
    "variables": {},
    "resources": {
      "main": {"type": "aws_vpc", "name": "main", "args": {
        "cidr_block": {"kind": "string", "value": "10.0.0.0/16"}
      }},
      "app": {"type": "aws_subnet", "name": "app", "args": {
        "cidr_block": {"kind": "string", "value": "10.0.1.0/24"}
      }}
    },
    "links": {},
    "unresolved_links": [],
    "kept": []
  }
}
```

- Default Strict to off. The active cloud is the one the existing palette scope rule returns (`palette::scope_of` in `crates/alp-diagrams/src/architecture/palette.rs`): an explicit `sidecar.preset`, else the vendor with most icons, ties going to the earlier preset (`aws`, `azure`, `gcp`), else none (OpenTofu unavailable). Do not write a second inference rule; map its display name back to the preset id. If a stored `tofu.cloud` and `sidecar.preset` disagree, the preset wins for the palette, generation is disabled and `tofu.conflict` is raised; no data is deleted. Lock it at the first non-empty result without mutating the sidecar (preserving clean-open), and persist it as `tofu.cloud` with the first `tofu` write; with no `sidecar.preset`, a stored `tofu.cloud` then governs. Subsequent additions from other vendors never flip the cloud and remain diagram-only per D1.
- Provider fields follow the preset catalogue. Arguments use tagged values for strings, booleans, numbers (decimal text), lists, objects, variables (`{"kind": "var", "name": "..."}`), and references. A reference stores a validated address and attribute path. Nested blocks use ordered `blocks` entries with type, labels, args and child blocks. Omission differs from explicit null. Never interpret inspector strings as expressions.
- A node with no `resources` entry is an implicit resource when its icon maps to exactly one drawable type of the active cloud: catalogue defaults, HCL name derived from the Mermaid ID by the rule below, nothing persisted until a `tofu` write. An icon with several types is unmapped until one is picked (`tofu.type_needed`). An edge with no `links` entry has **no relation** and no default: it generates nothing, warns outside Strict and is excluded in Strict (`tofu.unmapped_edge`). Edges with a junction or `{group}` endpoint are unmapped in M-TOFU1.
- Persist D10 variables in `tofu.variables` (`{"type": "string", "ephemeral": bool, "sensitive": bool, "description": "..."}`, always without `default`) and track verified write-only rotation counters (such as `password_wo_version`) as explicit integer entries in `resources[k].args`.
- **Decoupled Mermaid ID vs HCL name:** Resource map keys are Architecture layout keys (valid `architecture-beta` Mermaid IDs under `architecture::syntax::is_valid_id`, avoiding leading `L`/`R`/`T`/`B`, `title*`, trailing `-`, and reserved keywords). Each resource stores its own HCL `name` separately.
  - When created on the canvas, allocate the HCL `name` once from the Mermaid ID (replacing characters outside ASCII letters, digits, `_` and `-` with `_`, prefixing a leading digit with `_`), allocating in source order with `_2`, `_3`, … on collision within a resource type after reserving existing and kept addresses.
  - When imported from HCL, preserve valid imported HCL names verbatim in `resources[k].name`, and derive a valid unique Mermaid ID via `fresh_id` whenever the HCL name violates Mermaid's `architecture-beta` lexer rules. A title change never renames a resource; a Mermaid ID edit updates layout keys while retaining the HCL `name`.
- Each link stores `relation`, semantic `source` (initiator/principal) and `target` (destination/resource) layout keys (independent of Mermaid left/right written order or arrow reversal) and typed `args`. Use Architecture’s `edge_key` (`a→b#0`, `a→b#1` in written order) for layout storage and reconcile parallel links across text edits by `(source, target, port_pair, label)`; the text does not carry the relation, so it cannot be a match key. `edge_key` renumbers: after `a→b#0` is deleted the survivor becomes `a→b#0`, so metadata moves with the matched edge to its new key. If edges with identical text carry different metadata and one is removed or changed by text, move all of their metadata to `tofu.unresolved_links` and suppress affected generation until resolved (`tofu.ambiguous_link`). Never transfer permissions by ordinal alone.
- `tofu` metadata never follows an ordinal-only element match (the last step of canvas reconciliation). On load and after every reconcile, a `resources[k]` entry applies only if its `type` is in the type list of node `k`'s current icon; otherwise keep the entry as unresolved, generate nothing from it or its links, and raise `tofu.type_mismatch`.
- Each kept entry records its exact UTF-8 text, original order, destination section and any declared address. A module group links to one kept entry. If `tofu.version > 1` (unknown future sidecar schema), retain the entire `tofu` JSON subtree as an opaque, read-only `serde_json::Value` preserved across save, undo (`SideRest`) and title/layout edits, and disable OpenTofu generation, property edits and Strict toggles with an upgrade notice (no derived generation, migration or silent reset). Preserve unknown fields via `#[serde(flatten)]` on v1 structs and via `BlockExtras.extra` for older readers.
- Wire through `alp-core/src/layout.rs` → `alp-io/src/layout_block.rs` → `alp-sync/src/sidecar.rs` (both directions) and, in `alp-sync/src/document.rs` (paths under `crates/`), include `tofu` in `SideRest`, `same_content`, the empty-sidecar early return of `render_tail` and the sidecar remap that rebuilds `LayoutSidecar` with `..default()`. Missing either of the last two silently drops data. The remap must not copy `tofu` unchanged: rewrite `resources` keys, `links` keys and each link's `source` and `target` through the same key map as positions, including `edge_key` renumbering. When “store layout in file” is off, a `tofu` edit cannot be saved: ask to turn the setting on before the first edit, and keep showing `tofu.not_persisted` if declined. Test older-reader preservation as JSON value equality via `BlockExtras.extra`. Compare files without OpenTofu against pre-change writer output byte for byte.

## 8. Generation

- Canonical `tofu fmt` style, deterministic: an unchanged model gives identical text. Align `=` across each contiguous group of single-line attribute lines unbroken by blank lines, `#` comments or nested blocks (padding each key to `max_key_len + 1`). A line whose value opens a multiline `[` or `{` literal is not padded and ends the group (verified with `tofu fmt` 1.13.11; goldens in [opentofu/fmt-goldens](opentofu/fmt-goldens/)).
- Route generated declarations strictly into the five D9 sections (`versions`, `providers`, `variables`, `main`, `outputs`): `terraform` → `versions.tofu`, `provider` → `providers.tofu`, `variable` → `variables.tofu`, generated `resource`s (primary + companion) → `main.tofu`, `output` → `outputs.tofu`. Within every section, emit **all generated blocks first**, followed by **all kept entries routed to that section in their exact original relative source order**. Route kept `locals`, `data`, `module`, kept `resource`, `ephemeral`, `import`, `moved`, `removed` and `check` blocks to `main.tofu` in their original order.
- Target 1.13.x with `required_version = "~> 1.13.0"` ([version constraints](https://opentofu.org/docs/language/expressions/version-constraints/)). Use explicit `hashicorp/aws`, `hashicorp/azurerm` or `hashicorp/google` sources. Keep the provider major bounds (6, 5, 8 respectively) and set one minimum per cloud from the catalogue (the lowest version verified for **all** its fields, constant for an app release, not per diagram): write `"~> <major>.<minor>"` when patch is `0` (covering `>= X.Y.0, < {X+1}.0.0`) or `">= <major>.<minor>.<patch>, < {major+1}.0.0"` when patch is non-zero.
- References are expressions (`aws_vpc.main.id`), never copied literals.
- Provider block: `region` (AWS), `project` and `region` (GCP) are asked fields with no default (`# TODO` and `tofu.missing_argument` when empty). AzureRM asks for `subscription_id` and always emits `features {}` (§5.1).
- M-TOFU1 generates no `output` blocks. A generated `variable` emits `type`, `description`, `sensitive`, `ephemeral` in that order, omitting false flags.
- A node has one visual parent, but some arguments need several targets (load balancer subnets, DB subnet group `subnet_ids`). Such arguments are typed reference **lists** chosen in the inspector. The containment parent is always the first member and cannot be removed there; further members are explicit. Missing members raise `tofu.missing_argument`; never pick them automatically.
- Companion resources are implicit: security group per endpoint, instance profile, target group attachment, S3 encryption resource. Name companions deterministically from owner address + role (`<owner_name>_<role>`, deduplicated `_2`, `_3` against existing and kept addresses). Use one S3 bucket notification resource per bucket (§17). Group destinations as nested blocks. If an imported configuration already owns that bucket, require an explicit merge or keep the new edge in `tofu.unresolved_links`.
- Secrets follow D10. Use only catalogue-verified write-only and rotation fields. Never derive field names by suffix. The fix removes the literal, creates a uniquely named variable (`<resource_hcl_name>_<arg_name>`, deduplicated `_2`, `_3`) without a default in `tofu.variables`, sets any verified `_wo_version` counter (defaulting to `1` on creation and incrementing explicitly on user rotation), and never writes a value file.
- A mapped resource missing required input stays visible in both modes with a `# TODO` and a Problem per missing field. Omit the invalid argument. An asked field alone is a prompt. Distinguish incomplete output from unmappable elements (§11).
- For generated resources in `main.tofu` (including companions), repeatedly emit the lexicographically smallest full `(type, name)` address whose containment parent and generated resource-reference dependencies have all already been emitted or are absent (Kahn topological sort with lexicographic tie-breaking). Reject containment cycles with a Problem. Sort generated `variable` and `output` declarations lexicographically by name and emit attributes in catalogue field order.
- Write UTF-8, LF and one final newline for non-empty generated text. Escape strings in this exact way: `\"`, `\\`, `\n`, `\r`, `\t`; `\uXXXX` only for the other code points in `U+0000`–`U+001F` and `U+007F`–`U+009F`, and for the invisible and bidirectional controls `U+200B`–`U+200F`, `U+2028`–`U+202E`, `U+2066`–`U+2069` and `U+FEFF` (so pasted labels cannot disguise exported code); write every other character, including non-ASCII and non-BMP, literally (never emit `\b`, `\f`, `\0` or `\xNN`; accept `\UXXXXXXXX` on read), and double literal template openers `${` → `$${` and `%{` → `%%{` (so an input containing `$${x}` becomes `$$${x}` and decodes back cleanly). Preserve kept bytes including internal line endings.
- Use one section model for the Code tab preview and D9 export. Render the Code tab's editable OpenTofu view as five stacked section editors (one per D9 file, empty sections shown cleanly) separated by non-editable filename headings, sharing one draft model and unified Apply/Discard/Paste review (pasting a concatenated multi-file buffer into any section parses and routes all blocks without requiring private markers). Write all five D9 files on export, zero bytes when unused (§13 warns explicitly if an empty `.tofu` file would shadow an existing `.tf` file). Between declarations ensure one blank line by adding only missing separators. Never trim kept bytes.
- Preserve imported `terraform` and `provider` blocks carefully: treat an imported `terraform` block whose contents are only the preset's `required_version` and `required_providers` constraint, or only that `required_version` (the form generated beside a kept `required_providers`), or an unaliased preset `provider` block whose attributes are all representable in `tofu.provider`, as **Model-owned** (preserving editable Inspector fields and round-tripping exports cleanly). Any non-canonical `terraform` block (e.g. `backend`, extra providers) or non-canonical/aliased `provider` block goes to `kept`. Surface conflicts (such as an imported provider constraint incompatible with used fields, or a kept default unaliased `provider` that duplicates the model's provider) with a diagnostic before commit (`tofu.conflict`); when a kept `terraform` block declares `required_providers`, omit `required_providers` from the generated block (OpenTofu rejects a second one; T1 verifies) and report a missing preset provider entry; a kept `terraform` block without it (for example `backend` only) coexists with the generated block; when a kept default unaliased `provider` owns the block, suppress generating a second default `provider` and mark Inspector provider settings read-only.
- Byte preservation applies to each kept span. Cross-file ordering and whitespace between spans may change. For a declaration starting a line, its kept span begins at the first character of its first line (preserving leading indentation) and ends after its line terminator if present. For multiple declarations sharing one line, split cleanly at exact token boundaries without overlap, omitting leading indentation only on continuation slices and appending a trailing LF on export if the last byte of a kept span lacks a line ending. Attach contiguous leading `#`/`//` comments and same-line trailing comments to their declaration. Detached comments belong to the following declaration's section, or `main.tofu` at EOF. Assign each input byte to at most one span, and insert missing blank-line separators outside kept spans so a trailing line comment never swallows the next block.

### 8.1 Five-file AWS example

For §7, use a test catalogue with an AWS minimum of 6.75.0. This fixes the fixture independently of the eventual production minimum. Each nonempty file in this example ends in exactly one LF. Use a single blank line between blocks. Both `variables.tofu` and `outputs.tofu` are zero bytes.

**`versions.tofu`**

```hcl
terraform {
  required_version = "~> 1.13.0"

  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "~> 6.75"
    }
  }
}
```

**`providers.tofu`**

```hcl
provider "aws" {
  region = "us-east-1"
}
```

**`main.tofu`**

Containment derives the following resource section. Do not store a second editable copy of the derived reference.

```hcl
resource "aws_vpc" "main" {
  cidr_block = "10.0.0.0/16"
}

resource "aws_subnet" "app" {
  vpc_id     = aws_vpc.main.id
  cidr_block = "10.0.1.0/24"
}
```

## 9. Reading OpenTofu

- A hand-written safe-subset HCL lexer and parser, in the style of `python_parse.rs`. Nothing is evaluated.
- Accept one UTF-8 HCL buffer up to 10 MiB (10,485,760 bytes), depth 64 and 2,000 resource declarations inclusive, counting kept resources. Check the complete serialised layout against `alp_io`’s existing `MAX_PAYLOAD_BYTES` before commit, including non-Tofu data. Reject overflow atomically. Never truncate.
- Recognise comments, quoted strings, template boundaries and heredocs before counting braces. Parse literal values, simple traversals, nested blocks and static dependency lists. If boundaries are uncertain, strings are unterminated or addresses duplicate, disable Redraw and show the location. A successful subset parse makes no claim of provider validity.
- Classify complete declarations using the table below **before** creating any nodes or edges. Infer relations in a second pass over uniquely resolved addresses. A reference becomes a connector only through an inverse catalogue rule or explicit `depends_on`. Preserve other representable traversals as typed references. Never guess a grant from an attribute name.
- Keep the entire enclosing top-level block when any part cannot be represented losslessly, including unknown expressions, aliases without mappings, foreign resources, `count`, `for_each`, dynamic blocks and unsupported comments. Never emit a partial duplicate. Keep standalone comments and trailing text. Include leading comments with their block. Modules get one group and one verbatim declaration, with no source fetch.
- Review counts each top-level declaration once and reports separate, unambiguous buckets per D6: `drawn_resources` (model-owned mapped nodes/groups), `drawn_modules` (group proxies on canvas whose source stays in `kept`), `kept_only` (`"kept, not drawn"` verbatim declarations), `ignored` (input stored nowhere: always 0 for a successful parse; blank lines are not counted, and a detached comment is part of the declaration it attaches to), and `removals`. Report reasons for kept blocks and show additions, updates and removals before Redraw.
- For a buffer containing only kept declarations, explicitly show any proposed removals. Empty input requires an explicit clear action before it can remove mapped content.
- Add a dedicated `Review::OpenTofu` variant in `alp_ui::paste_dialog::Review` and an OpenTofu payload in `alp_app`'s `PendingPaste` (do **not** route OpenTofu paste through `ImportGraph` / `convert::import_from_graph`, which discards properties, relations and kept spans); reuse the `begin_paste` / `resolve_paste` modal lifecycle and `ADR-0026` thresholds.
- Routing: text pasted or applied on the OpenTofu side is always parsed as HCL; the `looks_like_python` sniff does not run there. Paste on the Mermaid and Python sides is unchanged. An OpenTofu Redraw edits the Mermaid through model commands in one transaction; it never calls `set_source_dropping_foreign`, and leaves foreign shapes and the Python state alone.

### 9.1 Import precedence

Use the first matching row. A declaration has exactly one output owner. A visual proxy never emits a second copy.

| Condition | Canvas and stored representation | Owner on export |
|---|---|---|
| Invalid boundaries, duplicate address or cap exceeded | No change to the committed document | Previous document |
| Module call, including a repeated module | One group linked to the kept call, no expansion | Kept span |
| Unsupported body, even on a known type | No node or inferred edges for that declaration | Kept span |
| Canonical `terraform` or default preset `provider` block | Model (`tofu.provider` / preset constraints); no spurious kept block | Model |
| Known, fully representable resource of the active preset | Node or group with typed fields (`resources[k].name` preserved, Mermaid ID sanitized) | Model |
| Companion with a unique, complete inverse mapping | Part of the relation, with its original address retained | Relation |
| Other companion, custom/aliased `terraform`/`provider`, unknown type, other cloud, or other declaration | Kept only | Kept span |

For a type that can be both a standalone node and a companion, fold it only when the complete pattern regenerates the same declarations. Otherwise preserve the standalone node when representable. Non-canonical `terraform` and `provider` blocks are kept verbatim: do not silently rewrite their settings through the inspector, and surface conflicts with generated requirements before commit.

### 9.2 Mixed-input test fixture

Paste into an empty AWS preset with the §8.1 test catalogue and region set to `us-east-1`. The forward reference and heredoc are deliberate.

```hcl
resource "aws_subnet" "app" {
  vpc_id     = aws_vpc.main.id
  cidr_block = "10.0.1.0/24"
}

# Keep this comment with the resource.
resource "aws_instance" "workers" {
  for_each = var.workers
  user_data = <<-END
    } // this is data
  END
}

resource "aws_vpc" "main" {
  cidr_block = "10.0.0.0/16"
}

module "audit" {
  source = "./audit"
}
```

Expected review on the original input: **2 resources drawn, 1 module group drawn (kept verbatim), 1 kept only, 0 ignored**. Draw the VPC and subnet nested groups plus the module proxy. Resolve the forward VPC reference without a duplicate Dependency edge. Report the worker as kept due to `for_each`. Never open `./audit`. In `main.tofu`, expect the §8 pair first, then the exact worker span with its comment, then the exact module span. Re-importing all five generated files recognizes the canonical `versions.tofu` and `providers.tofu` headers as Model-owned (`0` new kept entries) and exporting again produces the exact same five byte sequences.

## 10. Resource catalogue (M-TOFU1)

These tables are a research checklist. Shorthand, ellipses and grouped rows are never valid lookup keys. At T1 expand each into exact provider types and icon IDs, distinguishing drawable types from companions. Record evidence per type (provider version, tagged source URL, verified fields and gaps). Publish counts per cloud for each category.

Each catalogue record needs a unique full type, preset, icon or companion status, group/service role, ordered fields with value types and nesting, required/conditional/asked flags, defaults, validation, reference targets, secret handling and supported relations. Index icons to **lists** of types. When several match, show a type picker and persist the selection. Validate all references, icon IDs and unique keys offline.

Columns: resource type (provider prefix omitted), icon code (`–` means a companion with no icon of its own), provider-required arguments. `[x]` is a nested block; *wo* marks a write-only secret. The shipped catalogue adds an **asked** list per type (for example `ami`, `instance_type`).

### 10.1 AWS (`aws_`, icons `aws:`)

`resources/tofu/aws.json` is authoritative and supersedes this table where they differ: 31 drawable types and 23 companions (including `aws_elasticache_subnet_group`, not in the table). `aws_launch_template` and `aws_route53_record` are companions; both Route 53 icons mean the zone; the ECS and IAM icons ask for a type; common icons without a type stay unmapped.

| Type | Icon | Required |
|---|---|---|
| vpc | virtual-private-cloud-vpc (group; `arch-amazon-virtual-private-cloud` service icon mapped in T2) | none |
| subnet | private-subnet, public-subnet (groups; the icon never implies routes or public IPs) | vpc_id |
| internet_gateway / nat_gateway | res-amazon-vpc-internet-gateway / res-amazon-vpc-nat-gateway | none |
| eip | res-amazon-ec2-elastic-ip-address | none |
| route_table, route_table_association | – | vpc_id; route_table_id |
| security_group | – | none |
| vpc_security_group_ingress_rule / egress_rule | – | ip_protocol, security_group_id |
| lb | arch-elastic-load-balancing | none; one of `subnets` or `subnet_mapping` (§17) |
| lb_target_group, lb_target_group_attachment, lb_listener | – | none; target_group_arn, target_id; load_balancer_arn, [default_action] |
| instance | arch-amazon-ec2 | none |
| launch_template, autoscaling_group | arch-amazon-ec2-auto-scaling | none; min_size, max_size |
| lambda_function (+ permission, event_source_mapping) | arch-aws-lambda | function_name, role |
| ecs_cluster, ecs_service | arch-amazon-elastic-container-service | name; name, cluster (verify launch args in T1) |
| eks_cluster | arch-amazon-elastic-kubernetes-service | name, role_arn, [vpc_config] |
| db_subnet_group | – | subnet_ids |
| ecs_task_definition | – | family, container_definitions |
| db_instance / rds_cluster | arch-amazon-rds / arch-amazon-aurora | instance_class (*wo* password_wo) / engine (*wo* master_password_wo) |
| dynamodb_table | arch-amazon-dynamodb | name, hash_key, [attribute] |
| elasticache_replication_group | arch-amazon-elasticache | replication_group_id, description (*wo* auth_token_wo) |
| s3_bucket (+ sse configuration, notification) | arch-amazon-simple-storage-service | none; bucket, [rule]; bucket |
| cloudfront_distribution | arch-amazon-cloudfront | enabled, [origin, default_cache_behavior, restrictions, viewer_certificate] |
| route53_zone, route53_record | arch-amazon-route-53, res-amazon-route-53-hosted-zone | name; zone_id, name, type |
| wafv2_web_acl | arch-aws-waf | scope, [default_action, visibility_config] |
| acm_certificate | arch-aws-certificate-manager | domain_name (*wo* private_key_wo) |
| apigatewayv2_api | arch-amazon-api-gateway | name, protocol_type |
| sqs_queue / sns_topic (+ subscription) | arch-amazon-simple-queue-service / arch-amazon-simple-notification-service | none / none; topic_arn, protocol, endpoint |
| cloudwatch_event_rule, event_target | arch-amazon-eventbridge | none; rule, arn |
| sfn_state_machine | arch-aws-step-functions | definition, role_arn |
| iam_role, iam_policy, role_policy_attachment, instance_profile | res-aws-identity-access-management-role | assume_role_policy; policy; role, policy_arn; none |
| kms_key | arch-aws-key-management-service | none |
| secretsmanager_secret, secret_version | arch-aws-secrets-manager | none; secret_id (*wo* secret_string_wo) |
| ec2_transit_gateway | arch-aws-transit-gateway | none |

### 10.2 Azure (`azurerm_`, icons `azure:`)

N = name, RG = resource_group_name, L = location. Icon codes are `<number>-icon-service-<name>`.

`resources/icon-packs/generated/manifest.json` currently sets `"set": "Group"` on AWS group frames only (`Azure` and `Google Cloud` have zero `Group`-set entries). T2 must register an explicit OpenTofu container allowlist in `architecture/palette.rs` so dragging `resource_group`, `virtual_network` and `subnet` creates Mermaid `group` elements rather than leaf `service` nodes.

| Type | Icon | Required |
|---|---|---|
| resource_group | 10007-…-resource-groups (group) | N, L |
| virtual_network / subnet | 10061-…-virtual-networks / 02742-…-subnet (groups) | N,RG,L,address_space / N,RG,virtual_network_name,address_prefixes |
| network_security_group, rule, subnet association | 10067-…-network-security-groups | N,RG,L; +protocol, access, priority, direction; subnet_id, network_security_group_id |
| application_security_group | 10244-…-application-security-groups | N,RG,L |
| public_ip / nat_gateway | 10069-…-public-ip-addresses / 10310-…-nat | N,RG,L,allocation_method / N,RG,L |
| application_gateway | 10076-…-application-gateways | N,RG,L,[sku, gateway_ip_configuration, frontend_ip_configuration, frontend_port, backend_address_pool, backend_http_settings, http_listener, request_routing_rule] (expand exact subfields in T1) |
| lb, backend pool, NIC association | 10062-…-load-balancers | N,RG,L; N,loadbalancer_id |
| linux/windows_virtual_machine, network_interface | 10021-…-virtual-machine, 10080-…-network-interfaces | N,RG,L,size,network_interface_ids,[os_disk]; N,RG,L,[ip_configuration] |
| linux_virtual_machine_scale_set | 10034-…-vm-scale-sets | N,RG,L,sku,admin_username,[network_interface, os_disk] |
| kubernetes_cluster | 10023-…-kubernetes-services | N,RG,L,[default_node_pool, node_provisioning_profile] (§17) |
| container_app_environment, container_app | 02989-…-container-apps-environments | N,RG,L; N,RG,container_app_environment_id,revision_mode,[template] |
| service_plan / linux_web_app | 00046-…-app-service-plans / 10035-…-app-services | N,RG,L,os_type,sku_name / N,RG,L,service_plan_id,[site_config] |
| linux_function_app (flex: function_app_flex_consumption) | 10029-…-function-apps | N,RG,L,service_plan_id,[site_config] |
| storage_account, storage_container | 10086-…-storage-accounts, 10839-…-storage-container | N,RG,L,account_tier,account_replication_type; N,storage_account_id |
| mssql_server, mssql_database | 10132-…-sql-server, 10130-…-sql-database | N,RG,L,version (*wo*); N,server_id |
| postgresql_flexible_server | 10131-…-azure-database-postgresql-server | N,RG,L (*wo*) |
| cosmosdb_account | 10121-…-azure-cosmos-db | N,RG,L,offer_type,[consistency_policy, geo_location] |
| managed_redis (preferred), redis_cache | 03675-…-azure-managed-redis, 10137-…-cache-redis | N,RG,L,sku_name; +capacity, family |
| key_vault, key_vault_key | 10245-…-key-vaults | N,RG,L,sku_name,tenant_id,rbac_authorization_enabled; N,key_vault_id,key_type,key_opts |
| user_assigned_identity, role_assignment | 10227-…-managed-identities | N,RG,L; scope, principal_id, role name or id |
| servicebus_namespace / eventhub_namespace | 10836-…-azure-service-bus / 00039-…-event-hubs | N,RG,L,sku |
| eventgrid_system_topic, event_subscription | 02073-…-system-topic, 10221-…-event-grid-subscriptions | N,RG,L,topic_type; N,scope |
| api_management | 10042-…-api-management-services | N,RG,L,publisher_name,publisher_email,sku_name |
| cdn_frontdoor_profile / dns_zone | 10073-…-front-door-and-cdn-profiles / 10064-…-dns-zones | N,RG,sku_name / N,RG |
| firewall | 10084-…-firewalls | N,RG,L,sku_name,sku_tier |
| log_analytics_workspace / application_insights | 00009-…-log-analytics-workspaces / 00012-…-application-insights | N,RG,L / +application_type |
| disk_encryption_set, storage_account_customer_managed_key | 00398-…-disk-encryption-sets | N,RG,L,[identity],key_vault_key_id; storage_account_id,key_vault_key_id |

### 10.3 Google Cloud (`google_`, icons `gcp:`)

As with Azure, `manifest.json` has zero `Group`-set GCP icons, so T2 must register `compute_network` and `compute_subnetwork` in the container allowlist (`group` elements on canvas).

| Type | Icon | Required |
|---|---|---|
| compute_network / compute_subnetwork | virtual-private-cloud (group) / cloud-network (Subnet group only, keep ordinary services unmapped) | name / name, network (and `ip_cidr_range` conditional check in T1) |
| compute_firewall | cloud-firewall-rules | name, network |
| compute_router, router_nat | cloud-router, cloud-nat | name; name, router, source_subnetwork_ip_ranges_to_nat |
| compute_address | cloud-external-ip-addresses | name |
| compute_instance, instance_template, region_instance_group_manager | compute-engine | name, machine_type, [boot_disk, network_interface]; machine_type, [disk, network_interface]; name, base_instance_name, [version] |
| compute_backend_service, url_map, target_https_proxy, global_forwarding_rule, region_network_endpoint_group | cloud-load-balancing | name; name; name, url_map; name; name, region |
| container_cluster, container_node_pool | google-kubernetes-engine | name; cluster |
| cloud_run_v2_service | cloud-run | name, location, [template] |
| cloudfunctions2_function | cloud-functions | name, location |
| sql_database_instance, sql_database, sql_user | cloud-sql | database_version, [settings.tier] required unless `clone` (*wo* root_password_wo); name, instance; name, instance (*wo* password_wo) |
| spanner_instance / bigtable_instance | cloud-spanner / bigtable | config, display_name / name, [cluster] |
| firestore_database / redis_instance | firestore / memorystore | name, location_id, type / name, memory_size_gb |
| storage_bucket, storage_bucket_iam_member | cloud-storage | name, location; bucket, role, member |
| bigquery_dataset, bigquery_table | bigquery | dataset_id; dataset_id, table_id |
| pubsub_topic, pubsub_subscription | pubsub | name; name, topic |
| eventarc_trigger | eventarc | name, location, [matching_criteria, destination] |
| service_account, project_iam_member | identity-and-access-management | account_id; project, role, member |
| kms_key_ring, kms_crypto_key, kms_crypto_key_iam_member | key-management-service | name, location; name, key_ring; crypto_key_id, role, member |
| secret_manager_secret, secret_manager_secret_version | secret-manager | secret_id, [replication]; secret (*wo* secret_data_wo) |
| dns_managed_zone | cloud-dns | name, dns_name |
| compute_security_policy | cloud-armor | name |

`google_api_gateway_api` is left out: it needs the `google-beta` provider.

## 11. Connector semantics

The catalogue maps (source type, target type, relation) to resources and arguments, so no code is special-cased per pair.

| Relation | AWS | Azure | GCP |
|---|---|---|---|
| Network | security group ingress and egress rules | NSG rules or application security groups | `compute_firewall` with tags or service accounts |
| IAM | role, policy, instance profile | managed identity + `role_assignment` | service account + `*_iam_member` |
| Load-balancer target | `lb_listener` → `lb_target_group` + attachment | backend pool + NIC association; App Gateway inline | `backend_service.backend.group` + URL map, proxy, forwarding rule |
| Event trigger | `lambda_event_source_mapping`, `sns_topic_subscription`, `cloudwatch_event_target` + `lambda_permission`, `s3_bucket_notification` | `eventgrid_event_subscription` | `eventarc_trigger`, `pubsub_subscription` push |
| Encryption key | per-resource argument (`kms_key_id`, `kms_master_key_id`, …); S3 SSE resource | `customer_managed_key`, `key_vault_key_id`, `disk_encryption_set` | `kms_key_name`, `kms_key_self_link`, … |
| Dependency | `depends_on` | `depends_on` | `depends_on` |
| Data flow | Mermaid only; refused in Strict | same | same |
| Containment (groups) | VPC and subnet references | resource group, VNet, subnet | network and subnetwork |

Google IAM is offered only where the grant is documented at that level: a bucket (bucket IAM member) or Cloud SQL (project IAM member).

Containment uses Architecture parent membership. Other relations use ordinary edges between `service` or `junction` endpoints (`architecture/edits.rs` forbids edges terminating directly on a `group` ID; edges never target a group directly) with labels such as `tcp/443`. Labels are presentation only. A free edge with that label never authorises a firewall rule.

- Define each supported tuple with direction, typed inputs, prerequisites, exact output arguments, companion ownership and inverse recognition fixture. Network runs from initiator (`tofu.links[k].source`) to destination (`target`) and requires protocol and applicable port range (TCP/UDP 1–65535, start ≤ end). IAM runs from principal (`source`) to resource (`target`) and requires an explicit grant. A Dependency A → B adds B to A’s `depends_on`. Reject self-dependencies and cycles with a path.
- Derive companions from the current owners. Share by catalogue-defined key, deduplicate identical rules and remove generated companions after their last owner disappears. Never delete user declarations by pattern matching. On import fold only complete, unambiguous generated patterns. Preserve ambiguous blocks. An explicit field conflicting with a derived value requires resolution before Apply.
- Outside Strict, retain unsupported items with warnings and omit their effects. In Strict, hide unmappable items in the Palette and mark any existing or text/paste-introduced unsupported elements immediately on the canvas and in Problems (never crash or reject valid Mermaid parses). Skip affected items, incident rules and unneeded companions; never emit a generated reference to an omitted address. When a mappable node sits inside an unmappable group (such as `aws:aws-cloud` or `aws:region` in built-in starters), exclude the unmappable group and promote the mappable node's containment to its nearest enclosing mappable ancestor (or root if none). Count distinct excluded canvas items, excluding generated helpers and kept text. Turning Strict off clears Strict markers and restores available choices without changing the graph.

## 12. Sync and compatibility

- Other diagram kinds are unchanged; files without `tofu` retain the existing writer behaviour (§7).
- OpenTofu-only property edits change only the sidecar and OpenTofu view. Changes to visible nodes, containment or edge labels use normal Mermaid and Python synchronisation.
- CR-004 foreign shapes are allowed outside Strict and left out of OpenTofu with a warning.
- Exporting or copying Mermaid without the layout block drops all `tofu` data, including kept blocks. Confirm first and name what will be lost (as ENTERPRISE_HLD_SPEC §5.3 does for styles).
- The committed document drives generation. Typing and formatting edit a draft only. Apply always opens Redraw. For paste follow [ADR-0026](adr/0026-paste-and-redraw.md) thresholds and restore the pre-paste text and caret on Keep. Cancelling manual Apply retains the draft. Discard regenerates from the current document.
- Match by full `(type, name)` within the active preset (and never rewrite an imported HCL `name` when sanitizing its Mermaid layout ID). Preserve matched positions, styles and unrelated diagram-only items. Treat an unmatched rename as a reviewed removal and addition. Replace the reviewed OpenTofu scope, including kept entries, in one undoable transaction. Never fall back to Flowchart.
- Retain drafts across Code-side switches (`Mermaid`, `Python`, `OpenTofu`). If the document changes underneath a draft, invalidate stale reviews and require a fresh diff before Redraw. Never silently overwrite drafts on save, close or preset change: warn and ask to Apply, Discard or Cancel before closing a tab with unapplied OpenTofu edits, and on Save persist only the committed document while retaining the in-memory draft (flagging unsaved draft changes). Export only committed content and surface a banner identifying unapplied draft edits.

### 12.1 State transitions

| Event | Draft | Document and undo |
|---|---|---|
| Edit or successful Format | Replace editor text only | Unchanged |
| Apply or qualifying paste | Snapshot draft and document revision for review | Unchanged |
| Redraw at matching revision | Regenerate from accepted model | One undo entry for the complete diff, none for a no-op |
| Redraw after document or draft changed | Preserve the latest draft and recompute review | Reject the stale transaction |
| Cancel, parse failure or limit failure | Retain editable input, except explicit Keep old code on paste | Unchanged |
| Undo or redo after Redraw | Refresh clean view or mark a newer draft stale | Restore body, layout, links, kept bytes and Strict together |

A review must highlight a transition from a drawn resource to a kept declaration at the same address. Remove its old generated representation only on acceptance. Include affected links and orphaned helpers in the diff. An unchanged draft must never remove a diagram-only element.

## 13. Security

- Never run pasted code. The only process is the optional `tofu fmt -` over stdin, with a timeout.
- No network and no provider downloads. Run only on explicit request, without a shell, in an isolated empty directory with `env_clear()` (passing only an explicit minimal `PATH`/`TMPDIR` allowlist so `TF_CLI_ARGS*`, `TF_DATA_DIR`, `TF_PLUGIN_CACHE_DIR`, `TF_CLI_CONFIG_FILE` and proxy variables cannot take effect). Bound runtime to 5 seconds and output to 10 MiB. On failure preserve the draft and show the error without echoing secret values. Locate `tofu` from `PATH` (with read-only fallback checks in `/opt/homebrew/bin/tofu` and `/usr/local/bin/tofu` for macOS GUI launches); if absent, disable the Format action with a tooltip naming the missing binary. Never alter kept spans during formatting: parse the draft, send only the non-kept declarations to the formatter one section at a time, and reassemble around the untouched kept spans. Decline with the parse location if the draft does not parse.
- Never echo secret values in Problems, logs, telemetry, snapshots, Redraw diff previews or formatter errors. Warn that literals can survive in the diagram, exported HCL and in-memory undo history. Kept text is uninspected and may contain secrets.
- Input caps (§9); secret-literal warnings (D10).
- The layout block is deflate + base64, so literals and kept text inside a saved `.mmd` are readable by anyone with the file but **invisible to text search and to secret scanners** in Git hosting. The D10 warning and the paste review must say so.
- Kept HCL can run programs when the user later applies the export. The review and export dialogs flag `provisioner`, `data "external"` and remote `module` sources in kept text (by token, not evaluation). Export also warns about `*_override.tf|tofu` files in the target folder.
- Export warns and confirms before writing into a folder with `.tf` or `.tofu` files, explicitly highlighting same-base-name `.tf` shadowing (including zero-byte `variables.tofu` / `outputs.tofu` hiding `variables.tf` / `outputs.tf`).
- List exact target paths before overwrite. Check `symlink_metadata` on each of the five **target file paths** (not parent OS symlinks like `/var` or `/tmp` on macOS) and refuse symlink targets. Stage all five files as unique temp siblings, snapshot any pre-existing target files before the first replacement, and restore all replaced targets from those backups if a later rename fails (reporting recovery backup paths if rollback fails). Preserve unrelated files. Exports carry no brand decoration.

## 14. Architecture

- New crate `alp-tofu` (lexer, parser, generator, catalogue loader) above `alp-core`, used by `alp-sync`, without depending on `alp-diagrams` or naming a diagram kind. The serde types of `tofu` live in `alp-core` beside `LayoutSidecar`.
- The Architecture-specific bridge (nodes, parents, icons, edge keys, ID allocation, valid-ID test) is a capability on `DiagramKind`, implemented in `architecture.rs`, that returns a type-neutral graph; shared crates never call `architecture::` items (ADR-0007).
- Data in `resources/tofu/{aws,azure,gcp}.json`, keyed by full provider resource type with a reverse icon index (§10). The container icon list that `palette.rs` needs goes in `resources/icon-packs/presets/*.json`, so `alp-diagrams` does not depend on the catalogue. Existing `service` nodes with those icons stay services without children.
- Availability follows the preset (`alp_icons::presets`), not the kind, unlike `DiagramKind::python_target`.
- `CodeLang::OpenTofu` and `ExportFormat::OpenTofu` (`crates/alp-app/src/main.rs`); `hcl_highlight.rs` beside `python_highlight.rs`.
- ADR-0029 at implementation start. Prefer no new third-party dependencies; any must support macOS 12.

### Implementation status (2026-12-18)

- T4 is complete except the items under Not built. Slices 1–8 are done (see [OPENTOFU_PROGRESS_LOG.md](../OPENTOFU_PROGRESS_LOG.md)).
- Done: Azure and GCP "one of" rules (exclusive alternatives reported as a conflict).
- Done: relations on a selected connection. Depends on (all clouds, `depends_on`, cycles refused). AWS Network (security group per end, ingress and egress rule). AWS IAM (role, instance profile, policy, attachment; actions and ARN suffixes typed by the user; principals EC2 and Lambda). Azure IAM (role assignment from a system-assigned identity, scoped to the target; Key Vault gets `rbac_authorization_enabled`; principals VM, AKS, web app, function app). Google IAM (service account; principals Compute Engine and Cloud Run; offered for a Storage bucket target, granted on the bucket, or a Cloud SQL target, granted on the whole project with a warning in the inspector).
- Done: secrets are only written as variables. Strict toggle on the Diagram tab with filtered palette, `tofu.*` Problems entries and a status chip. Azure resources follow their containing resource group, and AKS its subnet, by reference.
- Done: S1–S3 example goldens in `docs/opentofu/goldens/`. `tofu validate` passed by hand with the earlier S1–S3 versions; a test checks `tofu fmt`.
- Done later the same day: load-balancer target from `aws_lb` to `aws_instance` (listener, target group, attachment, security group rules; no client ingress rule is ever added).
- Done in T4 (2026-12-18): a second subnet is picked in the inspector (A20); event trigger from an S3 bucket to Lambda with one notification per bucket (A11); Strict canvas markers and the Infrastructure Connectors palette section; encryption key on AWS; network rules on Google Cloud (tagged firewall); load-balancer targets that are functions or Auto Scaling groups, and a health check; Google IAM grants on a topic, secret or dataset; a secret's value from a shared ephemeral variable (S3).
- Built after the T7 pass: S3 to SQS and SNS events; encryption keys on Azure (storage account and disk encryption set, through a Key Vault role assignment) and Google Cloud (Cloud Functions, Memorystore, Firestore, GKE); Azure network rule read back as a network link; AWS load-balancer private IP targets (private addresses only).
- Cloud Run encryption connections now set `template.encryption_key` while retaining other template fields. Google service-agent grants still require manual configuration.
- AWS private IP targets can use the shared availability-zone setting `all` for targets outside the VPC. Individual target choices are not editable.
- AWS node-target links can generate multiple listeners on distinct ports. Two EC2 target links have been tested through import; Lambda and Auto Scaling target configurations remain as text when imported. IP targets have one shared listener.
- Built 2026-12-19: Redraw reconstructs Lambda and Auto Scaling target links (see the progress log).
- Not built: Google key grants (no `google_project_service_identity` in the pinned schema; the generator writes no data blocks); encryption keys for Bigtable, Secret Manager, BigQuery tables, Compute disks and templates, Azure VM and scale-set disks, and Azure SQL, Cosmos DB, PostgreSQL, Service Bus, Redis and AKS (identity choice or a versionless key id); individual IP target availability-zone choices, Azure and Google IP-target variants, and multiple IP-target listeners.
- Remaining work is sequenced in the [progress log](../OPENTOFU_PROGRESS_LOG.md#in-progress). Nested encryption is to be added per verified target, Google key grants per verified service identity, and multiple IP-target listeners with a repeated model and round-trip coverage. These are directions for future slices, not implemented support.
- T5: reader, review, one-step Redraw and the five editors with Apply are built and their acceptance cases pass. The fuzz run passed on 2026-12-18 (6,201,578 runs, no crash), so T5 is complete.
- T6 (2026-12-18): export of the five files into a chosen folder (`alp-export/src/tofu.rs`: staging, backup and rollback, symlink refusal, shadow and override warnings, optional `tofu fmt -`), `ExportFormat::OpenTofu`, the A26 confirmation before a Mermaid export that drops the layout block, and a notice for unapplied draft edits. A8, A26, symlink refusal and byte-identical re-export pass.
- T7 (in progress): screenshots of the three Code sides and the link fields were checked by eye in both appearances; a stray type label on connection forms and an unlabelled JSON box were fixed. Untested cases are listed in `OPENTOFU_PROGRESS_LOG.md`.

## 15. Milestones

- **M-TOFU1:** T1 ADR and catalogue check → T2 sidecar and catalogue → T3 generator, highlighter, Code side → T4 inspector forms, connectors, Strict → T5 reader and Redraw → T6 folder export and fmt → T7 by-eye pass, tests, docs.
- **M-TOFU2:** full coverage from a committed offline provider-schema dump and `cargo xtask tofu-catalogue`; more relations (peering, private endpoints, DNS); `count`/`for_each` drawn as stacked shapes; modules opened as nested diagrams.

### Completion criteria by step

Work order, entry criteria and tests per step are in §20.

| Step | Evidence required before handoff |
|---|---|
| T1 | ADR-0029 records boundaries, crate layering and decisions. Resolve §17 with sources or flag affected rows as blocked. Freeze version ranges, separate drawable vs companion counts and supported connector tuples before implementing them. |
| T2 | Load and validate all catalogues offline. Round-trip §7, migrate keys, undo and reopen with the prior reader. |
| T3 | Generate the §8 fixture, provider headers and summary for each preset. Verify unavailability on other diagrams. |
| T4 | Demonstrate S1–S3 and S5, including shared companions, permission removal and diagnostics. |
| T5 | Demonstrate S4, malformed input, cancellation, stale reviews and lossless kept text. |
| T6 | Compare all five exported files with the section model. Exercise overwrite failure and optional formatter paths. |
| T7 | Run workspace regressions, review screenshots, keyboard navigation and VoiceOver, update documentation and report any untested cases. |

## 16. Tests and acceptance

- Golden generator output for S1–S3.
- Generate → parse → regenerate gives identical canonical HCL for supported fixtures. Compare addresses, typed values and relation semantics separately. HCL alone cannot recover canvas positions, Strict preference or internal keys.
- Kept blocks re-emitted byte for byte.
- Strict diagnostics; old and new sidecar compatibility.
- Fuzzing of the HCL reader.
- Every catalogue icon code exists in the generated packs.
- By-eye screenshots of the three Code tab sides.

### Required regression cases

| Case | Action | Expected result |
|---|---|---|
| A1 | Open a legacy AWS diagram (no sidecar), then a generic Architecture diagram; then drop Azure icons on the legacy AWS diagram | Only AWS offers OpenTofu. Neither acquires sidecar data on view. Mixed Azure additions stay diagram-only and never flip the active cloud to Azure. |
| A2 | Delete the first of two parallel rules (`a→b#0`), undo, redo and reopen | The survivor is re-keyed to `a→b#0` and keeps its own ports and grant; the deleted rule's grant is gone. |
| A3 | Paste a VPC, an unsupported resource containing a heredoc with `}`, and a module | One resource and one group drawn. Both preserved declarations appear exactly once on export. |
| A4 | Apply two resources with the same name and different types, then repeat with identical addresses | First pair stays distinct. Second review blocks with `tofu.duplicate_address`. |
| A5 | Try each §9 limit at its boundary and one over, holding other limits in range | Boundary passes that check (pad the byte-cap input with blank lines, which are not stored, so the layout payload cap is not hit first; test that cap separately), and the saved file reopens. Overflow gives `tofu.limit` with no partial mutation. |
| A6 | Enable Strict in S5 with a fourth, mapped but incomplete resource | Three exclusions, plus a separate `tofu.missing_argument` and TODO. Undo restores the prior state. |
| A7 | Fix a synthetic literal with and without verified write-only support, save, reopen and undo | No literal in new output, Redraw diffs or diagnostics. Verify D10 variable flags, `_wo_version` persistence across save/reopen and fallback warning. |
| A8 | Simulate absent, failing and hanging formatter, then a failed second file replacement | Draft and previous files survive. No unexpected process or network calls. |

Attach each Problem to a canvas key or source span with severity, stable code and actionable text. The codes are a closed set: errors `tofu.parse`, `tofu.duplicate_address`, `tofu.limit`, `tofu.cycle` (includes self-dependency), `tofu.conflict`, `tofu.invalid_value` (CIDR, port or range, name, group endpoint on a relation); warnings `tofu.missing_argument`, `tofu.type_needed`, `tofu.type_mismatch`, `tofu.unmapped`, `tofu.unmapped_edge`, `tofu.ambiguous_link`, `tofu.secret_literal`, `tofu.unsafe_kept` (the §13 kept-text flags), `tofu.not_persisted`, `tofu.future_version`, `tofu.format_failed`. Adding one needs a spec change. Test codes and locations independently of translated wording. Run `cargo test -p alp-tofu` once the crate exists, the affected integration packages with `cargo test -p <package>`, and `cargo test --workspace` at T7. Record manual checks separately.

### Additional cross-feature checks

| Case | Action | Expected result |
|---|---|---|
| A9 | Run §9.2 twice, once with LF and once with CRLF in kept spans | Exact counts on first review, one owner per address, identical second export for each run |
| A10 | Start a review, move a group, then accept the stale review | No overwrite or undo entry. A fresh review retains the moved position. |
| A11 | Add two S3 notification targets, remove one, then remove the last | One configuration with two destinations, then one destination, then no generated configuration. Imported configuration survives. |
| A12 | Enter literal `${var.name}`, `%{ if x }`, `é`, an emoji and `U+202E` through a string field, then import the output | Emit `$${var.name}` and `%%{ if x }` inside quotes. `é` and the emoji are literal and `U+202E` is `\u202E`. Recover the original strings without creating a reference or directive. |
| A13 | Load a future sidecar version (`tofu.version: 2`), edit an unrelated title and save | Opaque JSON survives byte-equivalently. No derived generation, migration or silent reset. |
| A14 | Import `aws_lb.LB`, `aws_s3_bucket.Logs`, `aws_subnet.in` and `aws_vpc.my-vpc` | Mermaid IDs `lb`, `logs`, `n_in`, `my-vpc` (kept if valid, else the Architecture `fresh_id`), no ID diagnostics, and exact original HCL names on export. |
| A15 | Drag Azure/GCP group containers (`resource_group`, `virtual_network`, `subnet`, `compute_network`, `compute_subnetwork`) and nest children inside | Palette creates `group` elements (not `service`); nesting emits Mermaid `in <parent>` and HCL references. |
| A16 | Enable Strict on a built-in AWS Three-tier starter containing `aws:aws-cloud` and `aws:region`, and paste unmappable code while Strict is ON | Unmappable groups and nodes excluded cleanly; both subnet groups stay mapped; mappable children promote to the nearest mappable ancestor and Strict never blocks Mermaid parsing. |
| A17 | On a fresh diagram with no layout block, change one resource argument, save, reopen; repeat after a text rename and after "store layout in file" is off | The value survives the first two. With the setting off the user is asked, never silently losing data. |
| A18 | In an older build (or by text), delete `db` with an IAM link and add an unrelated node `db` with another icon; reopen | `tofu.type_mismatch`; no grant or argument applies to the new node. |
| A19 | Paste a `terraform` block with only `backend`, then (into a new document) one with `backend` and `required_providers`; re-import each export | Exactly one `required_providers`; kept blocks byte-identical; re-import adds 0 kept entries and exports the same bytes. |
| A20 | S1 with one, then two subnets selected for the load balancer and database | One raises `tofu.missing_argument`; two produce the lists in stable order. |
| A21 | Check the dependency graph of `alp-tofu` in `cargo xtask ci` | `alp-diagrams` is absent. |
| A22 | Generate from the built-in three-tier starter with no `tofu` data | Exactly the implicit resources of §7 with TODOs; no edge generates anything; viewing leaves the document clean. |
| A23 | Open a diagram with one AWS and one Azure icon and no preset; edit, save, add two Azure icons, reopen | AWS (tie order) and it stays AWS. A disagreeing `sidecar.preset` raises `tofu.conflict` and deletes nothing. |
| A24 | Paste on the OpenTofu side a resource with a heredoc containing `import diagrams` and a `provisioner "local-exec"` | Parsed as HCL, kept, flagged `tofu.unsafe_kept` in review and export; foreign shapes remain. |
| A25 | Two catalogue builds; generate variables (ephemeral, sensitive) and provider blocks with and without a region | Identical version constraint per cloud whatever resources are used; `type`, `description`, `sensitive`, `ephemeral` order; no region default and no `output`. |
| A26 | Export Mermaid without the layout block from a diagram with `tofu` data; cancel, then accept | A confirmation names the loss; cancel writes nothing. |
| A27 | On each cloud, select a compute node, edit required inputs, switch to Diagram and back | §5.1 fields match the chosen type and provider. Only the intended resource or provider changes. Resolve ambiguous types explicitly. |
| A28 | Add typed JSON at both scopes on all three clouds, edit, undo/redo, rename, reopen and clear | Each extra appears as a field and exactly once in the right file. Types survive. No Mermaid edits. A17 applies. |
| A29 | Mix a valid property with an invalid, duplicate, secret, computed or executable one. Switch documents with a pending draft | No partial change, no leak or execution, useful error. No draft crosses documents. |
| A30 | Add two EC2 disks and remove the first. Add a GCP interface inside a subnet. Try a third Azure Application Gateway IP configuration | Disk values stay separate. Only the first interface inherits the subnet. The two-instance Azure limit is enforced. Check undo and reopen. |

### Decision coverage

| Decisions | Required evidence |
|---|---|
| D1–D2 | A1 and A13, plus save/reopen of §7 retaining layout and typed values, plus `alp-diagrams` + `mmdc` validation after HCL arg and `A14` edits |
| D3 | Every relation in §11 (supported/unsupported pair per cloud), reversed arrow direction, port-range bounds (`0`, `65536`, `start > end`), cycle detection and group-endpoint rejection; Data flow no-op |
| D4 | T1 counts and T2 catalogue validation, reporting drawable and companion totals separately (explaining any companion expansion beyond 45) |
| D5 | S5, A6 and A16, including toggling off, pasting unsupported items and undoing |
| D6 | A3 and A9, including exact byte comparison and `0` spurious kept headers on re-import of §8.1 output |
| D7 | A10, every §12.1 transition (including cancellation and undo), and Save/Close draft preservation prompts |
| D8 | A8 plus a successful formatter stub verifying argv (`fmt -`), sanitized env and 1 invocation on explicit request |
| D9 | §8.1 exact filenames and bytes, A8 5-file backup/rollback and empty-`.tofu` vs existing `.tf` shadowing confirmation |
| D10 | A7 with one warning per literal, redacted Redraw diffs and persistence across save/reopen |

## 17. Provider evidence and open items

Resolve the following in T1 before declaring the affected mappings ready. The §10 lists and S1–S3 alone are insufficient evidence for provider-valid output. Record any remaining gaps with their affected scenario and fallback behaviour. Do not mark a blocked scenario complete.

### 17.1 Targeted checks against tagged provider documentation

These checks cover the listed fields only. They do not certify the remaining arguments, alternative configurations or runtime compatibility.

| Tagged source | Confirmed detail | Implementation consequence |
|---|---|---|
| [AzureRM 5.16.0 AKS](https://raw.githubusercontent.com/hashicorp/terraform-provider-azurerm/v5.16.0/website/docs/r/kubernetes_cluster.html.markdown) | Both `default_node_pool` and `node_provisioning_profile` are required blocks. | S2 must include both. Validate nested fields independently. |
| [AWS 6.75.0 S3 notifications](https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/s3_bucket_notification.html.markdown) | Multiple destinations share one bucket configuration. | Aggregate by bucket, as tested in A11. |
| [RDS instance](https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/db_instance.html.markdown), [DB subnet group](https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/db_subnet_group.html.markdown) | The instance supports `password_wo`. The subnet group requires `subnet_ids`. | In S1 distinguish the subnet group from the instance and its password input. |
| [ECS task definition](https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/ecs_task_definition.html.markdown), [Auto Scaling group](https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/autoscaling_group.html.markdown), [WAF ACL](https://raw.githubusercontent.com/hashicorp/terraform-provider-aws/v6.75.0/website/docs/r/wafv2_web_acl.html.markdown) | Task definitions require `family` and `container_definitions`. Scaling groups require both size bounds. ACLs require scope, default action and visibility configuration. | Check alternative launch sources and nested requirements before enabling generation. |
| [Google 8.12.0 service account](https://raw.githubusercontent.com/hashicorp/terraform-provider-google/v8.12.0/website/docs/r/google_service_account.html.markdown), [KMS IAM](https://raw.githubusercontent.com/hashicorp/terraform-provider-google/v8.12.0/website/docs/r/google_kms_crypto_key_iam.html.markdown) | A service account requires `account_id`. A crypto key IAM member requires `crypto_key_id`, `role` and `member`. | Distinguish singular membership from an authoritative binding or policy. |
| [Cloud SQL](https://raw.githubusercontent.com/hashicorp/terraform-provider-google/v8.12.0/website/docs/r/sql_database_instance.html.markdown), [Secret Manager version](https://raw.githubusercontent.com/hashicorp/terraform-provider-google/v8.12.0/website/docs/r/secret_manager_secret_version.html.markdown) | The respective write-only fields are `root_password_wo` and `secret_data_wo`, with separate `_wo_version` counters. | S3 must select a compatible database engine and track each rotation explicitly. |
| [URL map](https://raw.githubusercontent.com/hashicorp/terraform-provider-google/v8.12.0/website/docs/r/compute_url_map.html.markdown), [global forwarding rule](https://raw.githubusercontent.com/hashicorp/terraform-provider-google/v8.12.0/website/docs/r/compute_global_forwarding_rule.html.markdown), [backend service](https://raw.githubusercontent.com/hashicorp/terraform-provider-google/v8.12.0/website/docs/r/compute_backend_service.html.markdown), [GKE](https://raw.githubusercontent.com/hashicorp/terraform-provider-google/v8.12.0/website/docs/r/container_cluster.html.markdown) | Each requires a name. | Name alone is insufficient evidence for a working topology. Verify conditional targets, backend groups and cluster configuration. |

Independent re-check (2026-12-17): the Cloud SQL page (quoted) has `root_password_wo` / `root_password_wo_version` (password required for MS SQL Server only), `region` optional and `settings` required unless `clone`; the `aws_lb` page requires one of `subnets` or `subnet_mapping`. Confirmed: the [string escapes](https://opentofu.org/docs/v1.13/language/expressions/strings/) and [`.tofu` precedence](https://opentofu.org/docs/v1.13/language/files/). The AWS `aws_lb` page states no two-AZ rule; T1 needs another source. The AzureRM AKS and Key Vault pages and the AWS `db_instance` page could not be fetched, so the AKS row above and every Key Vault and RDS field remain **unverified by this review**.

### 17.2 Remaining T1 work (blocking S1–S3 and T2+)

**Schema evidence (2026-12-17).** Every §10 type exists in the pinned providers. Required blocks and write-only fields are recorded for [AWS](opentofu/evidence-aws.md), [AzureRM](opentofu/evidence-azurerm.md) and [Google](opentofu/evidence-google.md). Where these differ from §10, the schema wins:

- `aws_ecs_service` requires only `name` (not `cluster`).
- `azurerm_virtual_network.address_space` and `azurerm_subnet.address_prefixes` are not schema-required. Treat them as asked.
- `azurerm_kubernetes_cluster.identity` is not schema-required.
- `azurerm_function_app_flex_consumption` also requires `runtime_name`, `runtime_version`, the three `storage_*` arguments and `[site_config]`.
- `google_compute_instance_template` requires `[disk]` but not `network_interface`.

The schema cannot express conflicts, at-least-one or paired-argument rules, built-in role names or topology rules (such as subnet counts). Those items below remain open.

Before declaring **T1** complete or implementing `S1`–`S3`, verify and freeze the following unverified provider facts in ADR-0029 and the offline catalogues:

- **Full §10 & §11 audit:** Check every §10 row against the chosen provider version (exact names, conditional arguments, conflicts, computed attributes, rotation fields and companion lifetimes) and verify every supported §11 `(source_type, target_type, relation)` tuple.
- **Container & icon resolution:** Resolve palette/manifest container classification for Azure (`resource_group`, `virtual_network`, `subnet`) and GCP (`compute_network`, `compute_subnetwork`, which lacks a dedicated `Group` icon in `manifest.json`), plus companion-only vs drawable status for AWS route tables, security groups and target groups. Do not invent icon IDs.
- **S1 (AWS three-tier)** [Pinned provider and AWS service checks](adr/0029-opentofu.md#aws-three-tier-constraints) cover the creation path. T4 still needs conditional validation, companions and connector generation.
- **S2 (Azure AKS + Key Vault) gaps:** Verify mandatory `provider "azurerm" { features {} }` block; `azurerm_kubernetes_cluster` (`identity`, `dns_prefix`, and whether `kubelet_identity[0].object_id` vs `identity[0].principal_id` grants Key Vault secret access); `azurerm_key_vault` (`tenant_id` source via `data.azurerm_client_config` or user input, exact `rbac_authorization_enabled` arg in 5.16.0); `azurerm_role_assignment` exact built-in role name (`"Key Vault Secrets User"`); `azurerm_virtual_network.address_space` & `azurerm_subnet.address_prefixes`; and AKS subnet attachment (`default_node_pool.vnet_subnet_id`).
- **S3 (GCP Cloud Run + Cloud SQL) gaps:** Verify `provider "google" { project region }` fields; `google_cloud_run_v2_service` required `template` containers & `template.service_account`; `google_project_iam_member` exact role (`roles/cloudsql.client`) & `"serviceAccount:..."` `member` syntax; `google_secret_manager_secret` required `replication { auto {} }` block; and `google_sql_database_instance` / `google_secret_manager_secret_version` exact `_wo_version` argument names and engine compatibility.
- **Concrete fixtures & fallback tracking:** For S1–S3 supply concrete non-secret fixture inputs, expected addresses, grants, ports, outputs and diagnostics. Record which values the user supplies. Never infer public access, wildcard permissions or a default credential. For each unresolved item record the affected step, evidence still needed and safe blocked behaviour.

## 18. Independent review checklist

Review the draft without relying on prior conversation. Cite the section and smallest failing input for each finding. Separate blocking contradictions from implementation choices and missing evidence. For each blocker propose one correction and one regression case.

1. Can two implementations derive identical files from §§7–9, including ordering, headers, escaping and preserved spans?
2. Can a paste, redraw, undo, preset change or failed export lose text, transfer a grant or create duplicate declarations?
3. Which S1–S3 outputs still depend on provider facts that §17 has not established?
4. Does each D1–D10 decision have an observable acceptance check? Identify any rule that quietly changes an owner decision.
5. Which T-step can start now, and what exact evidence would unblock the next one?

## 19. Independent review findings (2026-12-17)

Method: §18, checked against the repository at `ffbc7cb` and the sources in §17. Every icon code in §10 exists in the generated manifest (the GCP "generic subnet group" is not an icon). "Applied" means the correction is now in the text above as a proposed default; nothing is implemented or tested.

| ID | Severity | Section | Smallest failing input | Correction | Test |
|---|---|---|---|---|---|
| F1 | Blocker | §7 | Edit one argument on a document with no layout block: `render_tail` and the reconcile remap drop unknown sidecar members | Applied: all wiring points, setting-off rule | A17 |
| F2 | Blocker | §7 | Delete `db` and add another `db` outside the app: arguments and grants move to it | Applied: type check, no ordinal match | A18 |
| F3 | Blocker | §4, §8, §10 | S1: one node has one parent, but load balancer and DB need two subnets | Applied: reference lists | A20 |
| F4 | Blocker | §8, §9.1 | Paste `terraform { required_providers {…} backend "s3" {} }`: two `required_providers` on export | Applied | A19 |
| F5 | Blocker | §7, §14 | `alp-tofu` must not depend on `alp-diagrams`, yet calls `architecture::syntax` | Applied: layer fixed, capability bridge | A21 |
| F6 | Blocker | §10.1 | Built-in three-tier starter in Strict: `aws:public-subnet` unmapped, ALB and NAT lose their subnet | Applied | A16 |
| F7 | Blocker | §7, §11 | A typed or starter node or edge with no sidecar entry: undefined whether it generates | Applied: implicit resource, no default relation | A22 |
| F8 | High | §13, D10 | A literal password saved in `.mmd` is compressed and passes secret scanning | Applied: disclosure. Owner: persist them | A7 |
| F9 | High | §13 | Paste a `provisioner "local-exec"`; export re-emits it unflagged | Applied: flag | A24 |
| F10 | High | §7, §14 | Spec inferred the cloud differently from `palette::scope_of`; an unpersisted lock can flip on reopen | Applied | A23 |
| F11 | High | §7, §16 | A2 expected key `a→b#1`, which cannot exist; matching on `relation` is impossible from text | Applied | A2 |
| F12 | High | §9, §12 | HCL containing a line `import graphviz` in a heredoc is routed to Python; reused paste path drops foreign shapes | Applied | A24 |
| F13 | High | §8 | Label `é` or an emoji: literal or escaped, both allowed | Applied | A12 |
| F14 | High | §8 | Two builds pick different provider minimums or region defaults | Applied | A25 |
| F15 | Medium | §9, §16 | 10 MiB of kept text exceeds the 10 MiB layout payload, so A5 cannot pass | Applied: fixture | A5 |
| F16 | Medium | §9 | `ignored` count with blank lines and detached comments undefined | Applied | A3 |
| F17 | Medium | §13 | "Format only generated blocks" has no span ownership on an unparsed draft | Applied | A8 |
| F18 | Medium | §12 | Export Mermaid only: all properties lost silently | Applied: confirmation | A26 |
| F19 | Medium | §16 | Three codes named; tests assert stable codes | Applied: closed set | §16 |
| F20 | Medium | §8 | Variable attribute order and whether outputs are generated unstated | Applied | A25 |
| F21 | Medium | §16 | A14 gave no expected IDs | Applied | A14 |

**Owner decisions** (accepted by the owner, 2026-12-17; these supersede the earlier Q&A where they differ):

| ID | Decision |
|---|---|
| O1 | 30–40 drawable types per cloud in M-TOFU1; companions not counted (D4, amended: breadth batches go beyond it) |
| O2 | Secret fix: ephemeral variable and write-only argument where verified, else `sensitive` variable (D10) |
| O3 | Find `tofu` on PATH, then the two fixed install folders (§13) |
| O4 | Confirmation dialogs for export overwrite and for a Mermaid export that drops `tofu` data |
| O5 | Mermaid ID and HCL name are stored separately (§7) |
| O6 | Canonical `terraform` and default `provider` blocks fold into the model; all others are kept verbatim (§8) |
| F8 | Secret literals are saved in the diagram, with the §13 warning |

**Missing evidence:** §17.2, plus the three pages noted in §17. **Untested:** `=` alignment around multiline values, and `$$${` decoding, against `tofu` itself (not installed here); T3 must golden-test both.

## 20. Implementation plan

**Answer to §18.5:** the sidecar half of T2 (types, persistence, A17, A18 with a stub catalogue) and ADR-0029 can start now. Catalogue data and T3 onwards for a cloud wait for that cloud's §17.2 evidence. Do AWS first; a blocked cloud does not block the others. Paths are under `crates/` unless shown. Each step ends with `cargo test -p` for the packages it touched, its §16 cases, and a handoff note.

| Step | Entry | Work, in order | Exit |
|---|---|---|---|
| T1 | — | `docs/adr/0029-opentofu.md` (layering, capability bridge, data model). Fetch and freeze §17.2 facts and provider minimums; write `tofu fmt` golden inputs | Evidence table per type; blocked rows listed |
| T2a | ADR-0029 | `alp-core/src/layout.rs` types; `alp-io/src/layout_block.rs`; `alp-sync/src/sidecar.rs`, `document.rs` (all §7 wiring points); tests for old readers, byte identity, undo, key remap, future version; A18 with a two-type stub catalogue | A13, A17, A18, `cargo test -p alp-sync` |
| T2b | T2a, T1 per cloud | `alp-tofu` catalogue loader and validator; `resources/tofu/aws.json` first; container list in presets and `architecture/palette.rs`; capability on `DiagramKind` | All icon codes and references validate offline; A1, A15, A21–A23 |
| T3 | T2b | `alp-tofu` generator and section model; `alp-ui/src/hcl_highlight.rs`; `CodeLang::OpenTofu` and resource-summary pane in `alp-app/src/main.rs`; token in `resources/brand/tokens.json`; Fluent strings | §8.1 bytes, per-preset headers, `$$${` and alignment goldens |
| T4 | T3 | Both inspector scopes and JSON fields (§5.1, A27–A30); relations and companions; Strict; Problem codes; secret fix | S1–S3 goldens, A2, A6, A7, A11, A16, A20, A25 |
| T5 | T3 | `alp-tofu` lexer and parser with caps and fuzz target; `Review::OpenTofu` in `alp-ui/src/paste_dialog.rs`; reconcile and one-transaction Redraw | A3–A5, A9, A10, A12, A14, A19, A24; fuzz run |
| T6 | T5 | Five-file export with staging and rollback; `ExportFormat::OpenTofu`; optional `fmt`; Mermaid-export confirmation | A8, A26, export byte comparison, symlink refusal |
| T7 | T4–T6 | Screenshots of the three Code sides, keyboard and VoiceOver pass, `README`/`CLAUDE.md`, `cargo xtask ci` | Untested cases reported |

Risks: provider evidence is the critical path; `crates/alp-app/src/main.rs` is large and shared by T3, T5 and T6, so run those serially.
