# 0029: OpenTofu for the vendor diagrams

**Status:** accepted for implementation (CR-010; spec [OPENTOFU.md](../OPENTOFU.md) D1–D10)

## Decision

- **Crate.** New `alp-tofu` (catalogue loader, generator, HCL lexer and parser) depends on `alp-core`
  and is used by `alp-sync`. It never depends on `alp-diagrams` and names no diagram kind.
- **Data types** live in `alp-core` beside `LayoutSidecar`, so the sidecar, undo and saving need
  nothing from `alp-tofu`.
- **Storage.** `LayoutSidecar.tofu: Option<TofuSidecar>` is the `tofu` member of the layout block,
  written only when present. `TofuSidecar::V1` is the typed model; `TofuSidecar::Opaque` keeps any
  other JSON (a newer `version`, a shape this build cannot read, or one over the caps) unchanged and
  read-only. Unknown fields inside v1 structs are kept with `#[serde(flatten)]`.
- **Maps** are written in a fixed order (resources and links by model order, variables by name),
  so a file does not depend on editing history. HCL ordering is the generator's job (§8).
- **Reconciliation.** `tofu` follows only a recognisably identical element (id or label for nodes;
  ends and label for edges), never an ordinal match. Identical parallel edges with different
  relations are moved to `unresolved_links` when a text edit changes their number, or a canvas
  command reduces it. One change reaches every kind: a canvas delete now takes the deleted
  elements out of matching, so a surviving parallel edge keeps its own id and styles.
- **Keys** are Architecture layout keys. Reconciliation rewrites `resources` keys, `links` keys and
  each link's `source` and `target` through the same key map as positions, and drops entries of
  removed elements. `tofu` is part of `SideRest` and `same_content`, so it is undoable and dirties
  the file like any sidecar change.
- **Capability bridge.** The Architecture-specific view (nodes, parents, icons, edge keys, id
  allocation) is a `DiagramKind` method returning a type-neutral graph (ADR-0007). Availability
  follows the icon preset, not the kind.
- **Catalogue.** `resources/tofu/{aws,azure,gcp}.json`, keyed by provider resource type with a
  reverse icon index. Loaded and validated offline. Field facts come from the provider schema
  ([evidence](../opentofu/evidence-aws.md)) or cited provider documentation, never from memory.
- **Containment.** A catalogue argument marked `parent` is filled from the containing group:
  directly, or through a companion that itself has a `parent` argument (AWS subnet groups). Lists
  start with the parent; further members are explicit. Types attached the other way round (Azure
  private endpoints, virtual network rules) are M-TOFU2.
- **Untrusted data.** The generator writes only catalogue arguments and blocks and the catalogue's
  provider arguments; other stored members are reported, not written. Kept text is the exception
  and is flagged in the view.
- **Versions.** OpenTofu `~> 1.13.0`; `aws` 6.75.0, `azurerm` 5.16.0, `google` 8.12.0.
- **CLI.** Only the optional `tofu fmt -` (§13). No new third-party dependency.

## Consequences

- An older build keeps `tofu` as an unknown block field and writes it back.
- Every new field added to `LayoutSidecar` must be wired into `SideRest`, `same_content`,
  `render_tail` and `rebuild_sidecar`; missing one loses data silently (spec F1).
