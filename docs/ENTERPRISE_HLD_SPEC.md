# Enterprise Diagrams (HLD): AWS, Azure and Google Cloud

Status: **Draft for review** · Owner: product · Date: 2026-12-11
Appendices (generated, do not edit): [AWS icon codes](enterprise-hld/icons-aws.md) · [Azure icon codes](enterprise-hld/icons-azure.md) · [Google Cloud icon codes](enterprise-hld/icons-gcp.md)

This spec adds a gallery category **Enterprise Diagrams (HLD)** ("High Level Diagrams") with three diagrams: **Amazon Web Services**, **Microsoft Azure** and **Google Cloud**. Each one opens an `architecture-beta` document whose palette holds that vendor's official icons, plus basic shapes, arrows, curved and dotted connectors, and containers.

Read §1 for the decisions, §4 for the Mermaid that Alpana writes, and §10 for the three vendor profiles. §13 is the build plan. OpenTofu output and paste for these diagrams: [OPENTOFU.md](OPENTOFU.md) (CR-010).

---

## 1. Decisions

| # | Question | Decision | Consequence |
|---|---|---|---|
| D1 | Mermaid syntax | **`architecture-beta`** (Mermaid ≥ 11.1; Alpana pins 12.3) | The Architecture kind, which today only detects documents, becomes fully editable (§8). |
| D2 | Icon codes written into Mermaid | **Mermaid Chart style**: `<vendor>:<code>`, where `<code>` is the vendor's file name, normalised (§4.3) | They match Mermaid Chart (mermaid.ai), whose docs the brief cites. Only the AWS rule is confirmed by a published example (§2). |
| D3 | Features `architecture-beta` lacks (dotted and dashed lines, curved connectors, basic shapes). **Edge labels are native** (`a:R -[label]- L:b`, §2.4), so they are written into the Mermaid. | **Canvas-only styles in the `%% @alpana` sidecar** (§5). Basic shapes become an Alpana `shape:` icon pack (§5.4). | The Mermaid stays valid. Other Mermaid renderers draw those edges solid and straight and show the shapes as plain icons. Alpana and Alpana's exports show everything. |
| D4 | Where icons come from | **Bundled in `Alpana.app`**: a build step turns the zips in `ZipFiles/` into compressed icon packs (§6) | Works offline. The licence check (§12.2) gates release. |
| D5 | GCP source | **The Iconify `gcp` set only** (`@iconify-json/gcp` 1.2.3: 214 icons, authored by Google Cloud, Apache-2.0). Its icon names are the exact Mermaid codes (§2.5). The GCP zips are **not** used. | Codes match Mermaid Chart (`gcp:api` is in the set) and render in any Mermaid that registers `@iconify-json/gcp`. Newer products that aren't in the set (AlloyDB, Looker, Hyperdisk, …) aren't available. |

Repository rules this spec follows (CLAUDE.md):

- One file per diagram type (ADR-0007).
- No vendor names in kind files or shared code. Vendors are data (§6, §9).
- Brand colours come only from tokens.
- Untrusted-input rules apply.
- A minimum-macOS check comes before any new crate.
- An ADR comes before any change to rendering (§13.1).

---

## 2. Research findings

The brief asks for the "exact Mermaid code for each icon". There is no single open standard. A `pack:name` icon code means whatever the **registered icon pack** says it means:

> "Icons are used as `name:icon-name`, where `name` is the value used when registering the icon pack." — [Mermaid architecture docs](https://mermaid.js.org/syntax/architecture.html)

Open-source Mermaid ships five architecture icons: `cloud`, `database`, `disk`, `internet` and `server`. Anything else needs `mermaid.registerIconPacks([...])` ([icon config](https://mermaid.js.org/config/icons.html)). Mermaid's maintainers have declined to ship AWS, GCP or Azure packs because "these icons aren't open-source, and have trademark/licensing issues" ([issue #6109](https://github.com/mermaid-js/mermaid/issues/6109)).

The packs in the brief's links are **Mermaid Chart's** packs (mermaid.ai). Their full code lists are visible only in the Mermaid Chart editor's icon picker. Each page publishes one example:

| Vendor | Published example (verbatim) | Source |
|---|---|---|
| AWS | `service db(aws:arch-alexa-for-business)[Example] in api` and `icon: "aws:arch-alexa-for-business"` | [mermaid.ai/docs/icons/aws](https://mermaid.ai/docs/icons/aws.html) |
| Azure | `icon: "azure:10001-icon-service-key-vaults"` | [mermaid.ai/docs/icons/azure](https://mermaid.ai/docs/icons/azure.html) |
| GCP | `icon: "gcp:api"` | [mermaid.ai/docs/icons/google-cloud-platform](https://mermaid.ai/docs/icons/google-cloud-platform.html) |

The pages also write `n1{ icon: … }`. That is a typo for flowchart's `n1@{ icon: "…" }`, and it doesn't affect us because we use `architecture-beta`.

### 2.1 What the examples prove

- **AWS:** `arch-alexa-for-business` is the AWS file `Arch_Alexa-For-Business_48.svg`, lowercased, with `_` turned into `-` and the size suffix dropped. The same rule applied to the supplied set gives `Arch_AWS-Lambda_64.svg` → `aws:arch-aws-lambda`. **Confidence: high** for the 303 service icons (`Arch_…`). The same rule on resource icons gives `Res_Amazon-VPC_NAT-Gateway_48.svg` → `aws:res-amazon-vpc-nat-gateway`. **Confidence: medium**: it follows the rule, but no published example confirms it. Group and category icons have no published example. **Confidence: low.**
- **Azure:** the example's slug matches the rule "lowercase file stem" (`…-icon-service-key-vaults`). Its **number does not match the supplied files**: Key Vaults is `10245-icon-service-Key-Vaults.svg`, and `10001` is "All Resources". Either the doc example is wrong, or Mermaid Chart numbers its icons differently. We write the number from the official file (`azure:10245-icon-service-key-vaults`). **Confidence: medium.**
- **GCP:** `gcp:api` is an icon name in Iconify's `gcp` set, so the codes are that set's names, taken verbatim (§2.5). **Confidence: high.**

### 2.2 How this is handled

- Every code Alpana writes comes from a **generated table** (the appendices), not from hand typing.
- §6.4 adds an **alias table** per vendor, so a later correction (for example, Mermaid Chart's real Azure numbering) can be added without breaking saved files. Alpana reads both names and writes the preferred one.
- Codes with low confidence are labelled in the icon picker's tooltip, for example "Code inferred; may differ in Mermaid Chart".

### 2.3 Inventory of the supplied assets

| Zip | SVGs (after removing `__MACOSX`, sizes and `_Dark` duplicates) | Sets |
|---|---|---|
| `AWS Icons.zip` (asset package dated 07/31/2026) | **807** codes: 302 service, 466 resource, 13 group, 26 category. 50 have a dark variant. | `Architecture-Service-Icons`, `Resource-Icons`, `Architecture-Group-Icons`, `Category-Icons` |
| `Azure Icons.zip` | **645** codes (721 files; 76 appear in two folders, for example `00001-icon-service-Monitor.svg`) | 29 folders (`compute`, `networking`, `security`, …) |
| `GCP-products-icons.zip` + `GCP-category-icons.zip` | 45 icons (19 products, 26 categories). **Not used** (D5): GCP comes from `@iconify-json/gcp` (214 icons). **Removed from the repository** on 2026-12-12 (they stay in git history); only the AWS and Azure zips remain in `ZipFiles/`, because `cargo xtask icon-packs` (and its `--check` in CI) reads them. | — |

### 2.4 Findings from the Mermaid source code (checked 2026-12-11)

These come from the source, not the docs. They are from the `mermaid@12.3.0` tag (the version Alpana pins), `mermaid-cli@12.2.0` (the pinned oracle) and `main` (now `13.0.0-beta.5`). Where the 12.3 docs page and the 12.3 grammar disagree, the grammar is what actually runs. The docs page will be updated to match (CLAUDE.md ground rule: flag doc discrepancies).

**No vendor codes in the repository.** `git grep` finds no `aws:`, `azure:` or `gcp:` codes (only `logos:aws-*` in examples). The vendor packs exist only in Mermaid Chart (and, for GCP, in Iconify: §2.5), so O2 can't be settled from the source.

**The real v12.3 grammar** (`packages/parser/src/language/architecture/architecture.langium` and `arch.langium`), quoted verbatim:

```
Group:    'group' id=ID icon=ARCH_ICON? title=ARCH_TITLE? ('in' in=ID)? EOL
Service:  'service' id=ID (iconText=STRING | icon=ARCH_ICON)? title=ARCH_TITLE? ('in' in=ID)? EOL
Junction: 'junction' id=ID ('in' in=ID)? EOL
Edge:     lhsId=ID lhsGroup?=ARROW_GROUP? Arrow rhsId=ID rhsGroup?=ARROW_GROUP? EOL
Arrow:    LeftPort lhsInto?=ARROW_INTO? ('--' | '-' title=ARCH_TITLE '-') rhsInto?=ARROW_INTO? RightPort
Alignment: 'align' direction=('row' | 'column') members+=ID (members+=ID)+ EOL
terminal ARCH_ICON:  /\([\w-:]+\)/;
terminal ARCH_TITLE: /\[(?:"([^"\\]|\\.)*"|'([^'\\]|\\.)*'|[^\[\]\r\n]+)\]/;
```

What this changes compared with the docs page:

| Finding | Effect on this spec |
|---|---|
| **Edge labels exist**: `a:R -[calls]- L:b`, and with arrows `a:R -[calls]-> L:b`. | Edge labels are written into the Mermaid, not the sidecar (§4.1, §5). |
| **A service's icon is optional, and may be a text icon**: `service api "API"[Gateway]`, or `service x[Name]` with no icon (drawn as a dashed outline). | The palette gets a **Text service** item. The `shape:` pack stays for real shapes. |
| **Group icon and title are optional**: `group g`, `group g[Title]`. | The parser accepts every form. The serializer writes what the model has. |
| **Titles may be quoted**: `["a ] b"]` or `['…']`, with `\` escapes. | A title containing `]` is written quoted instead of being refused (§4.1). |
| `ARCH_ICON` is `[\w-:]+`. | All 1,545 generated codes fit. |
| **An unknown icon doesn't fail the render.** `getIconSVG` catches the error and draws `unknownIcon`, a blue 80×80 square with a white `?`. | `mmdc` passes even with a typo in an icon code. The oracle must detect the placeholder (§11.3). |

**mermaid-cli 12.2.0** (`src/index.js`):
- The command line has `--iconPacks <npm-packages…>` and `--iconPacksNamesAndUrls <prefix#url…>`. The README misspells the second as `--iconPacksAndUrls`.
- The `run()` API takes `parseMMDOptions.iconPacks: Record<string, URL>`. `file://` URLs are allowed and served through mermaid-cli's interceptor. This settles O3.

**Mermaid 13 (beta on `main`)** is relevant for forward compatibility:
- It accepts a bare `architecture` header as well as `architecture-beta`. Alpana keeps writing `architecture-beta`, which both versions accept.
- Its default layout is `compass`, and `layered` and `dagre` are also available. v12's fcose keys (`randomize`, `nodeSeparation`, `idealEdgeLengthMultiplier`, `edgeElasticity`, `numIter`, `seed`) and `fontSize` are **ignored**, with an `ARCHITECTURE_SETTINGS_IGNORED` warning.
- Labels read Markdown only inside a quoted string with backticks (``"`**bold**`"``).
- `registerIconPacks` keeps the same shape.
- `lineHops` draws hops where edges cross.
- It still has **no** dotted, dashed or curved edge syntax, so the decision on canvas-only styles stands.

### 2.5 Iconify sets (checked 2026-12-11)

Mermaid's icon packs *are* Iconify JSON (§2.4), so an Iconify set registered under its own prefix gives codes that are exactly `<prefix>:<icon name>`. Results from the Iconify API (`api.iconify.design`, 289 collections):

| Vendor | Iconify set | Icons | Licence | Use in this spec |
|---|---|---|---|---|
| **Google Cloud** | **`gcp`**, "Google Cloud Icons", author Google Cloud, npm `@iconify-json/gcp` 1.2.3 | 214 product icons, multicolour, 24×24 | **Apache-2.0** | **The GCP pack** (D5). It contains `api`, which matches Mermaid Chart's published `gcp:api`. |
| AWS | none for the architecture icons. `logos` has 67 brand-style AWS icons (`logos:aws-lambda`, `logos:aws-s3`, …), and `thesvg` / `thesvg-color` have a handful. | — | — | Not used. AWS stays on the Mermaid Chart-style codes from the official asset package (D2). |
| Azure | none for the service icons. Only logos (`logos:microsoft-azure`, `thesvg-color:azure-blob`, …). | — | — | Not used. Azure stays on the codes from the official icon package (D2). |

Because Mermaid reads `logos:` codes too, Alpana's existing offline `logos` subset (main spec §12.24) still lets a user write `logos:aws-lambda` by hand. Those icons are drawn, but they aren't in the AWS palette.

---

## 3. User experience

### 3.1 Gallery

- New sidebar category **Enterprise Diagrams (HLD)**, placed after **Architecture**.
- Three tiles, each rendered from its starter document like the other tiles:

| Tile | Header chip | Opens |
|---|---|---|
| Amazon Web Services | `architecture-beta` · AWS | AWS starter (§10.1) |
| Microsoft Azure | `architecture-beta` · Azure | Azure starter (§10.2) |
| Google Cloud | `architecture-beta` · GCP | GCP starter (§10.3) |

- Search synonyms: `aws, amazon, azure, microsoft, gcp, google cloud, hld, high level, cloud architecture, enterprise`.
- The plain **Architecture** tile stays in the Architecture category. It opens a preset-free document with only the built-in icons and the `shape:` pack.
- Every tile carries the β badge, because the syntax is beta.

### 3.2 Canvas

The editing paradigm is **FreeGraph with ports**, as spec §12.24 says.

- Every service and junction shows four ports, T, B, L and R. A connector snaps to the nearest port at each end and writes the port sides into the Mermaid.
- Dropping a service or group into a group writes `in <group>`.
- Dragging it out of the group removes `in <group>`.
- Groups nest.
- A group is drawn in the vendor's container style (§10). The icon sits at the top-left with the title beside it.
- Vendor icons resize only uniformly. Their aspect ratio is locked, they can't be rotated, flipped or cropped, and they keep their colours. The Azure terms require this, and we apply it to every vendor.
- A new service's label defaults to the icon's display name, for example `[Amazon EC2]`. The Azure terms require the product name near the icon.
- When a service is selected and several are aligned on the canvas, the lightbulb offers **Align as row** and **Align as column**, which write `align row|column` (Mermaid ≥ 11.16).

### 3.3 Palette

The palette is built from the preset's data (§9), never from code that names a vendor. Its sections, top to bottom:

1. **Search.** Matches icon name, code, category and the vendor's search synonyms.
2. **Common.** The vendor's curated list, about 24 to 30 icons (§10).
3. **Containers.** The vendor's group icons. AWS has 13. Azure and GCP use curated service icons as group icons, and GCP also uses icon-less groups (§10.2, §10.3).
4. **Connectors.**

   | Item | Writes to Mermaid | Writes to sidecar |
   |---|---|---|
   | Line | `a:R -- L:b` | — |
   | Arrow | `a:R --> L:b` | — |
   | Two-way arrow | `a:R <--> L:b` | — |
   | Labelled arrow | `a:R -[label]-> L:b` | — |
   | Dotted arrow | `a:R --> L:b` | `line: dotted` |
   | Dashed arrow | `a:R --> L:b` | `line: dashed` |
   | Curved arrow | `a:R --> L:b` | `curve: curved` |
   | Junction | `junction j1` | — |

5. **Basic shapes.** The `shape:` pack (§5.4).
6. **Built-in.** `cloud`, `database`, `disk`, `internet`, `server`. Also a **Text service** item (`service x "API"[Gateway]`) and a **No-icon service** item (`service x[Name]`), both native v12.3 syntax (§2.4).
7. **All <vendor> icons…** Opens the icon browser, a sheet with a category tree on the left and a searchable grid. It holds all 807, 645 or 214 icons, too many for a palette grid.

### 3.4 Inspector

- **Service:**
  - id, title and icon. The icon field is a picker with search, vendor tabs and categories.
  - Parent group.
  - Shape style, for `shape:` icons only: fill, stroke and text position. These go to the sidecar.
- **Group:** id, title, icon, parent group, and frame style (stroke, dash, fill tint), which goes to the sidecar.
- **Junction:** id and parent group.
- **Edge:**
  - From and to ports (T, B, L, R).
  - Arrow at the start or end.
  - `{group}` modifier at either end.
  - Label, written in the Mermaid as `-[label]-`.
  - Canvas-only: line (solid, dashed or dotted), curve (orthogonal, straight or curved), label position, width and colour.
- **Diagram tab:**
  - Preset (AWS, Azure, GCP or none). Changing it never rewrites icons; it only changes the palette.
  - The config keys from §12.24: `iconSize`, `fontSize`, `padding`, `randomize`, `nodeSeparation`, `idealEdgeLengthMultiplier`, `edgeElasticity`, `numIter` and `seed`. The fcose keys and `fontSize` sit in a collapsed **Mermaid 12 layout** section with the note "Ignored by Mermaid 13" (§2.4).
- **Canvas-only marking:** inspector fields that only affect Alpana show a small "Canvas only" tag. Hovering it shows: "Saved in Alpana's layout block. Other Mermaid renderers draw this edge solid and straight."

### 3.5 Status bar

When a document has canvas-only styles, the status bar shows a chip, for example **"4 canvas-only styles"**, next to "Valid Mermaid". Clicking it lists them and offers **Select all affected elements**.

---

## 4. Mermaid output

### 4.1 The grammar Alpana reads and writes

This is all of `architecture-beta` in the Mermaid 12.3 **grammar** (§2.4), which covers more than the docs page. The serializer emits nothing else.

```
architecture-beta
    group {id}(({icon}))?([{title}])? (in {parentId})?
    service {id}(({icon}) | "{text}")?([{title}])? (in {parentId})?
    junction {id} (in {parentId})?
    {id}({group})?:{T|B|L|R} (<)?(-- | -[{label}]-)(>)? {T|B|L|R}:{id}({group})?
    align row {id} {id} ...
    align column {id} {id} ...
```

`{group}` above is the literal modifier, as in `server{group}:B --> T:subnet{group}`. A labelled arrow looks like `alb:R -[HTTPS]-> L:app`.

- **Statement order:**
  1. Preamble: front matter (title, config) and `accTitle` / `accDescr` if set.
  2. Groups, parents before children.
  3. Services and junctions, in model order.
  4. Edges.
  5. `align` lines.

  The serializer indents with 4 spaces (§10.2 of the main spec).
- **Ids** match `[A-Za-z_][A-Za-z0-9_-]*`. Generated ids are taken from the icon: `ec2`, `ec2_2`, `lambda`. They never use the reserved words `group`, `service`, `junction`, `in`, `align`, `row` or `column`.
- **Titles and edge labels** go inside `[…]`.
  - Plain text is written bare.
  - Text containing `[`, `]` or a quote is written as a double-quoted string (`["a ] b"]`), with `"` and `\` escaped by `\`.
  - A line break is written as `<br>`, which both 12.3 and 13 draw. Raw newlines are refused.
- **Icons** go inside `(…)`. Every code Alpana writes matches `^[a-z0-9-]+(:[a-z0-9]+(-[a-z0-9]+)*)?$`, so it never contains `(`, `)`, spaces or `]` (§4.3).

### 4.2 Validation (Problems panel)

Spec §12.24 already defines these. Plus:

| Code | Level | Message |
|---|---|---|
| `arch.unknown-icon` | Warning | `aws:arch-amazon-ec3` is not in the bundled AWS pack. Quick fix: closest match. |
| `arch.unregistered-pack` | Info | `oracle:db` uses icon pack "oracle", which Alpana doesn't bundle. The canvas shows a placeholder. |
| `arch.alias-icon` | Info | An old or alternative code was read. Quick fix: rewrite to the preferred code (§6.4). |
| `arch.group-endpoint` | Error | A group id used as an edge endpoint. Use `{group}` on a member service instead. |

### 4.3 Icon code rules (generator, §6)

`slug(s)`:

1. Lowercase.
2. Replace `&` and `+` with ` and `.
3. Replace every run of characters other than `[a-z0-9]` with `-`.
4. Trim `-` from both ends.

| Vendor | Source file pattern | Mermaid code | Example | Confidence |
|---|---|---|---|---|
| AWS service | `Architecture-Service-Icons_*/Arch_<Cat>/<size>/Arch_<Name>_<size>.svg` | `aws:` + slug(`Arch_<Name>`) | `Arch_Amazon-EC2_64.svg` → `aws:arch-amazon-ec2` | High (matches the published example) |
| AWS resource | `Resource-Icons_*/Res_<Cat>/Res_<Name>_48[_Light\|_Dark].svg` | `aws:` + slug(`Res_<Name>`) | `Res_Amazon-VPC_NAT-Gateway_48.svg` → `aws:res-amazon-vpc-nat-gateway` | Medium |
| AWS group | `Architecture-Group-Icons_*/<Name>_32[_Dark].svg` | `aws:` + slug(`<Name>`) | `Virtual-private-cloud-VPC_32.svg` → `aws:virtual-private-cloud-vpc` | Low |
| AWS category | `Category-Icons_*/Arch-Category_<size>/Arch-Category_<Name>_<size>.svg` | `aws:` + slug(`Arch-Category_<Name>`) | → `aws:arch-category-compute` | Low |
| Azure | `Icons/<folder>/<NNNNN>-icon-service-<Name>.svg` | `azure:` + slug(stem) | `10021-icon-service-Virtual-Machine.svg` → `azure:10021-icon-service-virtual-machine` | Medium (slug matches; number unconfirmed) |
| GCP | `@iconify-json/gcp/icons.json`, key `<name>` | `gcp:` + `<name>` **verbatim** (no slugging) | `cloud-run` → `gcp:cloud-run`; `google-kubernetes-engine`; `vertexai` | High (Iconify names; matches `gcp:api`) |

**Which file is used:**

- AWS sizes: service icons use the 64 px SVG and category icons the 64 px SVG; resource icons use 48 px and group icons 32 px. All are vectors, so the size only picks the artwork variant.
- `_Dark` files: the dark-appearance variant of the **same code**. The code in Mermaid never changes; the canvas picks the variant (§7.3). The suffix comes in two orders, `Res_Users_48_Light` / `Res_Users_48_Dark` (the General resource icons) and `Arch_AWS-Marketplace_Light_64` / `Arch_AWS-Marketplace_Dark_64`; `_Light` and `_Dark` are stripped on either side of the size, so both give one code (`aws:res-users`, `aws:arch-aws-marketplace`). The dark file is picked with the same size preference as the light one. (The first prototype missed this and produced 48 bogus `…-48-light` codes; fixed in M-HLD.1.)
- Azure duplicates: the same file name in two folders is one code. The first folder alphabetically is its category, and the others are listed as "also in".
- The generator **fails the build** if two files map to the same code, or if a code breaks the pattern in §4.1.

---

## 5. Canvas-only styles (sidecar extension)

`architecture-beta` has no syntax for dotted, dashed or curved edges, colours or basic shapes (edge labels *are* native: §2.4). Alpana keeps these in the layout sidecar, next to geometry. This extends ADR-0003 ("code is the source of truth for semantics; the sidecar for geometry") to **presentation**, and needs ADR-0015 (§13.1).

### 5.1 Schema (Appendix E, v1, additive)

Appendix E says unknown fields are ignored, so files written by older Alpana versions stay valid.

```json
{
  "v": 1,
  "kind": "architecture",
  "preset": "aws",
  "pos":   { "alb": [420, 180, 80, 96] },
  "style": {
    "app→cache#0": { "line": "dotted", "curve": "curved", "labelT": "0.4" },
    "app→s3#0":    { "line": "dashed", "width": "2" },
    "vpc":         { "frame.stroke": "#7AA116", "frame.dash": "solid" },
    "note1":       { "shape.stroke": "#B7791F" }
  }
}
```

As built (ADR-0015): `style` is `{ key: { property: value } }` with **string** values and dotted names for nested concepts, so the engine stays kind-agnostic. The table below lists the properties Architecture reads.

| Key | Applies to | Values | Default |
|---|---|---|---|
| `preset` | document | `aws` \| `azure` \| `gcp` \| absent | absent. If missing, it is inferred from the most common icon prefix (§9.2). |
| `line` on an edge | edge | `solid` \| `dashed` \| `dotted` | `solid` |
| `curve` on an edge | edge | `orthogonal` \| `straight` \| `curved` | `orthogonal` |
| `labelT` on an edge | edge | 0..1, position of the native `-[label]-` along the route | 0.5 |
| `width` on an edge | edge | 1 \| 2 \| 3 | 1 |
| `color` on an edge | edge | `#RRGGBB` | theme edge colour |
| `frame.stroke`, `frame.dash`, `frame.fill` on a group | group | `#RRGGBB`; `solid`/`dashed`; `#RRGGBB` or `#RRGGBBAA` | vendor container style (§10) |
| `shape.stroke` on a `shape:` service | service using `shape:` only | `#RRGGBB` (built). `shape.fill` and `shape.text` (`inside`/`below`) and resizable shapes: step 7 | theme node colours, `inside` |

- **Edge keys** follow Appendix E: architecture edges have no ids, so the key is `from→to#k`. Here `from` and `to` are the ids as written left and right of `--`, and `k` is the index among parallel edges between them.
- **Vendor icon services carry no style keys.** Their colours are fixed by the vendor terms (§12.2).
- **Colours** in the sidecar are document data the user picks, not app chrome, so they don't break the brand-token rule. The colour picker's swatches come from theme tokens.

### 5.2 Lifecycle

- **Undo:** each style change is a `Command` whose inverse restores the previous value. It changes only the sidecar, so the Mermaid body stays byte-identical (§16.3 invariant).
- **Reconcile after a code edit (§10.4):** styles move with their element through the usual matching (id, then kind and endpoints, then ordinal). An edge whose endpoints change keeps its style only if the key still matches. Orphaned keys are dropped on the next save, and the Problems panel reports the count once.
- **Edited outside Alpana** (`hash` mismatch): styles whose keys still resolve are kept.

### 5.3 Fidelity rules

- **Alpana's canvas and its SVG, PNG and PDF exports** draw every canvas-only style.
- **Mermaid export** (copy as Mermaid, Markdown fence, `.mmd` without sidecar) drops canvas-only styles. A confirmation lists them first: "4 styles won't appear in other Mermaid renderers". The confirmation has a "Don't ask again" option.
- **Edge labels** are native Mermaid (`-[label]-`), so every renderer shows them. The meaning of a diagram never depends on the sidecar; only its look does.

### 5.4 The `shape:` icon pack (basic shapes)

Basic shapes are icons in an Alpana pack named `shape`, so the Mermaid stays valid architecture-beta:

```
service decide(shape:diamond)[Approve?]
service runbook(shape:document)[Runbook]
```

| Code | Shape | Code | Shape |
|---|---|---|---|
| `shape:rect` | rectangle | `shape:cylinder` | cylinder (store) |
| `shape:rounded` | rounded rectangle | `shape:document` | document |
| `shape:circle` | circle | `shape:note` | folded note |
| `shape:diamond` | diamond | `shape:person` | person |
| `shape:hexagon` | hexagon | `shape:queue` | horizontal cylinder |
| `shape:parallelogram` | parallelogram | `shape:cloud` | cloud outline |

- **In Alpana:** a `shape:` service is a **resizable** shape (any aspect ratio). Its title sits inside by default, it has fill and stroke, and the style is in the sidecar.
- **In other renderers:** it draws as a square outline icon with the title below. That is still a valid diagram, just a plainer one.
- **Pack source:** the SVGs are authored by Alpana in `resources/icon-packs/shape/` as 48×48 strokes with `currentColor`. Alpana owns them and may redistribute them.

---

## 6. Icon packs: generation and format

### 6.1 Layout

```
ZipFiles/                         vendor zips (committed; inputs)
resources/icon-packs/
  shape/*.svg                     Alpana-authored basic shapes
  presets/aws.toml                preset data (§9)
  presets/azure.toml
  presets/gcp.toml
  aliases/aws.tsv                 old/alt code → preferred code (§6.4)
  vendor/gcp/icons.json           unmodified copy of @iconify-json/gcp 1.2.3 icons.json, info.json and
  vendor/gcp/info.json            package.json (Apache-2.0); input. The version is read from package.json
  vendor/gcp/package.json
  vendor/gcp/LICENSE              Apache-2.0 text and attribution ("Google Cloud Icons", Google Cloud)
  generated/                      written by the generator; committed
    aws.json.gz                   Iconify JSON, gzip (deflate via flate2, mtime 0), see §6.3
    aws-dark.json.gz              AWS dark artwork under the same codes (prefix "aws-dark"); canvas only,
                                  never registered with Mermaid
    azure.json.gz
    gcp.json.gz
    shape.json.gz
    manifest.json                 packs, plus "<prefix>:<code>" → {name, set, category, also?, dark?, confidence}
docs/enterprise-hld/icons-*.md    the appendices (generated)
```

### 6.2 Generator: `cargo xtask icon-packs`

Steps:

1. Read each zip with the `zip` crate, without extracting to disk. Skip `__MACOSX/`, `._*`, `.DS_Store`, PNGs and PDFs.
2. Group files by code (§4.3). Pick the preferred size, and attach `_Dark` as the dark variant.
3. **Sanitise each SVG** with an allow-list:
   - Remove `<script>`, `<foreignObject>`, event attributes (`on*`), and `href` / `xlink:href` that aren't a local `#fragment`.
   - Remove external `url(...)` and `<style>` `@import`.
   - Rename every `id` to `<vendor>-<code>-<n>` (n is the document order in base 36, which is shorter than keeping the vendors' UUIDs), so icons on one page can't clash. Every reference follows: `url(#…)` in attributes, `style` and `<style>`, and `href` / `xlink:href`. A reference to an id that doesn't exist becomes `none` or is removed.
   - Prefix every class the same way, in `class=` and in `<style>` selectors: an inlined `<style>` applies to the whole page, so Azure's `.cls-1` would otherwise restyle the next icon.
   - Move the root `<svg>`'s presentation attributes (for example AWS's `fill="none"`) to a `<g>` wrapping the body; Iconify keeps only the body.
   - Drop `<title>`, `<desc>`, `<metadata>`, comments, `version`, `data-*` and whitespace (including a stray U+200B in one Azure file).
   - **Fail** on any element or attribute outside the allow-list (built from a survey of every supplied file), and on a DTD. A new vendor release that uses something unreviewed must be looked at, not silently mis-drawn.
   - The view box gives `width` and `height`; its origin must be `0 0`. One Azure file spells it `xviewBox`, so `width` / `height` are the fallback. Some Azure sizes are fractional (for example 13.989); Iconify accepts that.
4. Write Iconify JSON: `{ "prefix": "aws", "icons": { "<code>": { "body": "<inner svg>", "width": W, "height": H } }, "info": {...} }`. This is the format `registerIconPacks` takes, so the same file serves the canvas, the oracle and exports (§11).
5. **GCP is not read from a zip.** The generator reads `vendor/gcp/icons.json` (`@iconify-json/gcp` 1.2.3), keeps every icon name unchanged, and still runs step 3's sanitiser and id renaming on each `body`. It records the package version and licence in `manifest.json`.
6. **Dark variants** go to a separate pack, `aws-dark`, under the same codes. Iconify JSON has no slot for a variant, and a key like `<code>--dark` would break Iconify's name pattern.
7. Write `manifest.json` and the Markdown appendices.
8. **Determinism:** codes are sorted and the output is byte-identical across runs. `cargo xtask icon-packs --review` writes `target/icon-review.html` (every icon with its code, AWS dark variants, the alias table; not committed because it inlines vendor artwork) and opens it. `cargo xtask ci` runs `cargo xtask icon-packs --check` first, which regenerates in memory and fails on any difference. Packs are compared after decompression, so a change of deflate backend can't fail the check.

`docs/enterprise-hld/gen_icon_tables.py` is the Python prototype that produced the first appendices. The Rust generator (`xtask/src/icon_packs.rs`, sanitiser in `xtask/src/icon_packs/svg.rs`) reproduces its appendices byte for byte, so `--check` against the committed appendices is the parity test. When the rules change, change both and confirm that `python3 -I docs/enterprise-hld/gen_icon_tables.py ZipFiles <dir> resources/icon-packs/vendor/gcp/icons.json` writes the same files.

### 6.3 Size budget

All the source SVGs together are about 16 MB uncompressed for AWS and 2 MB for Azure; the GCP Iconify JSON is already compact. The budget is **≤ 3 MB in total** in the bundle.

- **Measured in M-HLD.1 (2026-12-11): 1.5 MB.** `aws.json.gz` 769 KiB (2.3 MiB raw), `azure.json.gz` 384 KiB (1.6 MiB raw), `gcp.json.gz` 48 KiB, `aws-dark.json.gz` 30 KiB, `shape.json.gz` < 1 KiB, and `manifest.json` 0.3 MB uncompressed.
- Packs are decompressed lazily, on first use of a prefix.
- **Compression is gzip (deflate) through `flate2`**, which the workspace already uses. zstd was dropped: deflate is well within budget and adds no crate.

### 6.4 Aliases

`aliases/<vendor>.tsv` maps `alternative-code<TAB>preferred-code`. The parser resolves aliases, and the canvas draws the icon. The Problems panel offers **Use preferred code**, a minimal text edit of just the `(…)` span. Expected uses:

- Mermaid Chart's real Azure codes, once confirmed (§15, O2).
- Renames between AWS asset-package releases.
- **Generated today:** `aliases/aws.tsv` holds the 49 codes the first prototype derived from AWS `_Light` file names (O12). The generator writes it, and `--check` covers it.

---

## 7. Rendering on the canvas

### 7.1 Crate

A new crate, **`alp-icons`**, at layer 6 next to `alp-render`. It has three parts:

- **Registry:** `prefix → pack` and `resolve("aws:arch-amazon-ec2") -> Option<Resolved>` (preferred code, light artwork, optional dark artwork; aliases followed). **As built:** the packs are embedded in the binary by `build.rs` (`include_bytes!`) rather than loaded from the bundle's Resources: there is no runtime resource lookup in Alpana, and tests, screenshots and the bundle behave the same. Each prefix is decompressed on first use.
- **Rasteriser** (feature `raster`): SVG → straight-alpha RGBA at the requested pixel size, using `resvg` / `usvg` / `tiny-skia` (pure Rust). The dark-appearance rule (§7.3) is `Resolved::pick`, shared by canvas and export.
- **Cache:** **as built**, the LRU (64 MB, keyed by code, size bucket, artwork, plate and colours) is in the canvas and holds egui textures; `alp-icons` is stateless (ADR-0014).

`alp-render` gains `Prim::Icon { code, rect, dark, tint, plate }`. The canvas turns it into an egui texture. SVG export (in `alp-render`'s `to_svg`) writes each distinct artwork once as a `<symbol>` and places it with `<use>`, so exports stay vector and ids never repeat. PNG export composites icon rasters into its buffer (on top of other shapes).

### 7.2 Dependencies and ADR

ADR-0014 adds `resvg`, `usvg` and `tiny-skia`. The generator's `zip` and `roxmltree` are xtask-only (host tools, never shipped; zstd was dropped, §6.3). Before merging:

1. `cargo xtask check-minos` on both slices: 10.12 for x86_64, 11.0 for arm64.
2. `cargo deny` for licences. resvg and tiny-skia are MIT or Apache.
3. Record the pinned versions.

These crates use no Metal and no system frameworks.

### 7.3 Drawing rules

- An icon keeps its aspect ratio inside its slot. Its default size is `architecture.iconSize`, Mermaid's default 80.
- In dark appearance, Alpana uses the `_Dark` variant when there is one. Otherwise it draws the light icon on a light rounded backing plate, which keeps the icon unchanged as the terms require.
- When an icon is missing (unknown code or unregistered pack), Alpana draws a neutral placeholder: a dashed square with `?` and the code in small text.
- Group frames are a rectangle with the icon at the top-left (24 px) and the title to its right. The style comes from the preset (§10) or the sidecar.
- Curved edges are a cubic Bézier between the port points, with control points 0.4 × the distance out along each port's normal. Dotted is 1.5 px dots with 3 px gaps, and dashed is 6 px dashes with 4 px gaps, the same as the existing `alp-graphlike/icons.rs` dash table.

---

## 8. The Architecture kind (`crates/alp-diagrams/src/architecture.rs`)

Today the kind is a stub that only detects documents. This feature makes it a full FreeGraph kind. Because it will be larger than about 1,500 lines, it uses the folder layout like the Structured kinds: `architecture.rs` holds the `//!` header and the `DiagramKind` impl, and `architecture/{cst,parse,serialize,edits,layout,scene,palette,inspector}.rs` hold the rest.

| Part | Content |
|---|---|
| CST and parser | Lossless, using the `alp-mermaid-common` preamble. Follows the 12.3 Langium grammar in §2.4 exactly. One node per statement, with spans for id, icon or text icon, title, `in` target, ports, arrows, edge label and `{group}`. Accepts the bare `architecture` header as a warning, because Mermaid 13 accepts it and 12.3 rejects it. Caps: recursion depth 1,000, input 10 MB. |
| Model | Groups (tree), services, junctions, edges with ports, arrows and group flags, and aligns. Icon codes are kept as written. Aliases resolve only for drawing. |
| Serializer | Canonical order (§4.1). Round-trip invariant: an unchanged document re-saves byte-identical. |
| Edit planner | Minimal edits: rename, retitle, change icon (`(…)` span only), move into or out of a group (`in …` span), flip ports or arrows, add or remove a statement, add or remove `align`. |
| Layout | Mermaid uses fcose, which we can't reproduce exactly. Alpana uses its layered engine (ADR-0011) seeded by port sides: an R→L edge puts the target to the right, a B→T edge puts it below. Aligns are hard constraints, and groups are compound nodes. **Positions are the sidecar's job**, so Mermaid's own layout only matters for other renderers. |
| Scene | Icons (§7), group frames, junction dots, edges with port-side exits and the canvas-only styles. |
| Palette and inspector | Data-driven from the active preset (§9). |

The `//!` header lists the supported syntax (all of §4.1) and the unsupported syntax: none in 12.3. It also notes that line styles, curves and shape styling are canvas-only and live in the sidecar; edge labels are native `-[label]-`.

---

## 9. Presets and the gallery category

### 9.1 Core changes (`alp-core`)

```rust
// kind.rs
pub enum GalleryCategory { …, Architecture, EnterpriseHld, Planning, … }
// ALL becomes [GalleryCategory; 7]; label(EnterpriseHld) = "Enterprise Diagrams (HLD)"
// (Fluent key gallery-category-enterprise-hld; the sidebar dot uses a new semantic token
//  category.enterprise mapped to an existing brand colour in tokens.json — no new hex).

pub struct Template {
    pub name: &'static str,
    pub source: &'static str,
    /// Shown as its own gallery tile in this category instead of under the kind's category.
    pub category: Option<GalleryCategory>,
    /// Preset id stored in the sidecar (`"aws"`); drives palette and container style.
    pub preset: Option<&'static str>,
    pub synonyms: &'static [&'static str],
}
```

- The gallery lists kinds as before. It also lists every template with `category: Some(_)` as its own tile in that category.
- The test that checks category labels (`kind.rs`, around line 520) is updated to cover 7 categories.

### 9.2 Preset data (`resources/icon-packs/presets/<id>.toml`)

```toml
id = "aws"
display_name = "Amazon Web Services"
gallery_category = "enterprise-hld"
packs = ["aws", "shape"]           # built-in icons are always available
starter = "aws-starter.mmd"        # §10.1
synonyms = ["aws", "amazon", "hld", "cloud architecture"]
container_style = "from-group-icons"   # §10.1

[[palette.common]]                 # order = palette order
code = "aws:arch-amazon-ec2"
# … (lists in §10)
```

- `alp-icons` loads the presets. The Architecture kind's `templates()` builds its `Template`s from them, so **no Rust file names a vendor**. Adding a fourth cloud is a new zip plus one TOML file.
- **Preset on reopen:** the sidecar's `preset` wins. Without a sidecar (a file from elsewhere), the preset is the prefix that more than half of the non-built-in icons use. Otherwise there is none.

---

## 10. Vendor profiles

Every code below appears in the generated appendices. A test asserts that every code in each preset's TOML exists in the pack.

### 10.1 Amazon Web Services

**Common palette (30):**

| Area | Codes |
|---|---|
| Clients | `aws:res-users`, `aws:res-user`, `aws:res-client`, `aws:res-mobile-client`, `aws:res-internet` |
| Edge | `aws:arch-amazon-route-53`, `aws:arch-amazon-cloudfront`, `aws:arch-aws-waf`, `aws:arch-aws-shield`, `aws:arch-aws-certificate-manager` |
| Network | `aws:arch-elastic-load-balancing`, `aws:res-amazon-vpc-nat-gateway`, `aws:res-amazon-vpc-internet-gateway`, `aws:arch-aws-transit-gateway`, `aws:arch-aws-direct-connect`, `aws:arch-aws-site-to-site-vpn` |
| Compute | `aws:arch-amazon-ec2`, `aws:arch-amazon-ec2-auto-scaling`, `aws:arch-aws-lambda`, `aws:arch-amazon-elastic-container-service`, `aws:arch-amazon-elastic-kubernetes-service`, `aws:arch-aws-fargate` |
| Data | `aws:arch-amazon-rds`, `aws:arch-amazon-aurora`, `aws:arch-amazon-dynamodb`, `aws:arch-amazon-elasticache`, `aws:arch-amazon-simple-storage-service`, `aws:arch-amazon-redshift` |
| Integration | `aws:arch-amazon-api-gateway`, `aws:arch-amazon-simple-queue-service`, `aws:arch-amazon-simple-notification-service`, `aws:arch-amazon-eventbridge`, `aws:arch-aws-step-functions` |
| Security and operations | `aws:arch-amazon-cognito`, `aws:arch-aws-identity-and-access-management`, `aws:arch-aws-key-management-service`, `aws:arch-aws-secrets-manager`, `aws:arch-amazon-cloudwatch` |
| AI | `aws:arch-amazon-bedrock`, `aws:arch-amazon-sagemaker-ai` |

(The "Common" section shows the first 30 in this order. The rest are one click away under "More common".)

**Containers:**
- `aws:aws-cloud` (dark variant included)
- `aws:region`
- `aws:virtual-private-cloud-vpc`
- `aws:public-subnet`
- `aws:private-subnet`
- `aws:auto-scaling-group`
- `aws:aws-account`
- `aws:corporate-data-center`
- `aws:server-contents`
- `aws:ec2-instance-contents`
- `aws:spot-fleet`
- `aws:aws-iot-greengrass-deployment`
- `aws:aws-cloud-logo`

**Container style:** the group frame's stroke colour is taken by the generator from the dominant fill of the group icon's SVG and stored in `manifest.json`. That way the AWS group colours come from AWS's own artwork and aren't hand-copied. Region and AWS Cloud frames are dashed; the others are solid.

**Starter (`aws-starter.mmd`):**

```mermaid
architecture-beta
    service users(aws:res-users)[Users]
    group cloud(aws:aws-cloud)[AWS Cloud]
    group vpc(aws:virtual-private-cloud-vpc)[VPC] in cloud
    service alb(aws:arch-elastic-load-balancing)[Application Load Balancer] in vpc
    service app(aws:arch-amazon-ec2)[Amazon EC2] in vpc
    service db(aws:arch-amazon-rds)[Amazon RDS] in vpc

    users:R --> L:alb
    alb:R --> L:app
    app:R --> L:db
```

**Full example: three-tier web application** (corpus file `corpus/enterprise-hld/aws-three-tier.mmd`):

```mermaid
architecture-beta
    service users(aws:res-users)[Users]
    group cloud(aws:aws-cloud)[AWS Cloud]
    service dns(aws:arch-amazon-route-53)[Amazon Route 53] in cloud
    service cdn(aws:arch-amazon-cloudfront)[Amazon CloudFront] in cloud
    service waf(aws:arch-aws-waf)[AWS WAF] in cloud
    group region(aws:region)[us-east-1] in cloud
    service s3(aws:arch-amazon-simple-storage-service)[Amazon S3] in region
    group vpc(aws:virtual-private-cloud-vpc)[VPC] in region
    group pub(aws:public-subnet)[Public subnet] in vpc
    group priv(aws:private-subnet)[Private subnet] in vpc
    service alb(aws:arch-elastic-load-balancing)[Application Load Balancer] in pub
    service nat(aws:res-amazon-vpc-nat-gateway)[NAT gateway] in pub
    service app(aws:arch-amazon-ec2)[Amazon EC2] in priv
    service cache(aws:arch-amazon-elasticache)[Amazon ElastiCache] in priv
    service db(aws:arch-amazon-aurora)[Amazon Aurora] in priv
    service note1(shape:note)[Multi-AZ in production]

    users:R -[HTTPS]-> L:dns
    dns:R --> L:cdn
    cdn:R --> L:waf
    waf:B --> T:alb
    alb:R --> L:app
    app:R -[SQL]-> L:db
    app:B -[session reads]-> T:cache
    app:T -[egress]-> B:nat
    cdn:B -[static assets]-> T:s3
    db:B -- T:note1
```

The sidecar style for this example (JSON before compression). Only the look is stored here; the labels are in the Mermaid above.

```json
"style": {
  "app→cache#0": { "line": "dotted", "curve": "curved" },
  "cdn→s3#0":    { "line": "dashed" },
  "db→note1#0":  { "line": "dotted" }
}
```

### 10.2 Microsoft Azure

**Common palette (30):**

| Area | Codes |
|---|---|
| Clients | `azure:10230-icon-service-users`, `azure:10783-icon-service-browser` |
| Edge | `azure:10073-icon-service-front-door-and-cdn-profiles`, `azure:10064-icon-service-dns-zones`, `azure:10065-icon-service-traffic-manager-profiles`, `azure:10076-icon-service-application-gateways`, `azure:10084-icon-service-firewalls` |
| Network | `azure:10061-icon-service-virtual-networks`, `azure:02742-icon-service-subnet`, `azure:10062-icon-service-load-balancers`, `azure:10063-icon-service-virtual-network-gateways`, `azure:10079-icon-service-expressroute-circuits`, `azure:02579-icon-service-private-endpoints`, `azure:10067-icon-service-network-security-groups`, `azure:02422-icon-service-bastions` |
| Compute | `azure:10021-icon-service-virtual-machine`, `azure:10035-icon-service-app-services`, `azure:10029-icon-service-function-apps`, `azure:10023-icon-service-kubernetes-services`, `azure:02989-icon-service-container-apps-environments`, `azure:10105-icon-service-container-registries`, `azure:01007-icon-service-static-apps` |
| Data | `azure:10130-icon-service-sql-database`, `azure:10121-icon-service-azure-cosmos-db`, `azure:10086-icon-service-storage-accounts`, `azure:10137-icon-service-cache-redis`, `azure:10131-icon-service-azure-database-postgresql-server`, `azure:00606-icon-service-azure-synapse-analytics`, `azure:10126-icon-service-data-factories` |
| Integration | `azure:10042-icon-service-api-management-services`, `azure:10836-icon-service-azure-service-bus`, `azure:00039-icon-service-event-hubs`, `azure:10206-icon-service-event-grid-topics`, `azure:02631-icon-service-logic-apps` |
| Security and operations | `azure:10245-icon-service-key-vaults`, `azure:10227-icon-service-managed-identities`, `azure:10231-icon-service-entra-id-protection`, `azure:00001-icon-service-monitor`, `azure:00012-icon-service-application-insights`, `azure:00009-icon-service-log-analytics-workspaces` |
| AI | `azure:03438-icon-service-azure-openai`, `azure:03513-icon-service-ai-studio`, `azure:10162-icon-service-cognitive-services` |

**Containers:** Azure has no separate group-icon set, so these service icons are used as group icons:
- `azure:10011-icon-service-management-groups`
- `azure:10002-icon-service-subscriptions`
- `azure:10007-icon-service-resource-groups`
- `azure:10061-icon-service-virtual-networks`
- `azure:02742-icon-service-subnet`

**Container style:** a solid 1 px frame with a light tint, in the theme's neutral colours. Subnets are dashed.

**Note:** the supplied zip has no plain "Microsoft Entra ID" icon, only Entra sub-features. This is open item O4.

**Starter:**

```mermaid
architecture-beta
    service users(azure:10230-icon-service-users)[Users]
    group rg(azure:10007-icon-service-resource-groups)[Resource group]
    service web(azure:10035-icon-service-app-services)[App Service] in rg
    service sql(azure:10130-icon-service-sql-database)[SQL Database] in rg
    service kv(azure:10245-icon-service-key-vaults)[Key Vault] in rg

    users:R --> L:web
    web:R --> L:sql
    web:B --> T:kv
```

**Full example: zone-redundant web app** (`corpus/enterprise-hld/azure-web-app.mmd`):

```mermaid
architecture-beta
    service users(azure:10230-icon-service-users)[Users]
    service fd(azure:10073-icon-service-front-door-and-cdn-profiles)[Front Door]
    group sub(azure:10002-icon-service-subscriptions)[Production subscription]
    group rg(azure:10007-icon-service-resource-groups)[rg-web-prod] in sub
    group vnet(azure:10061-icon-service-virtual-networks)[VNet] in rg
    group appsn(azure:02742-icon-service-subnet)[App subnet] in vnet
    group datasn(azure:02742-icon-service-subnet)[Data subnet] in vnet
    service agw(azure:10076-icon-service-application-gateways)[Application Gateway] in vnet
    service app(azure:10035-icon-service-app-services)[App Service] in appsn
    service func(azure:10029-icon-service-function-apps)[Function App] in appsn
    service sql(azure:10130-icon-service-sql-database)[SQL Database] in datasn
    service redis(azure:10137-icon-service-cache-redis)[Cache for Redis] in datasn
    service sb(azure:10836-icon-service-azure-service-bus)[Service Bus] in rg
    service kv(azure:10245-icon-service-key-vaults)[Key Vault] in rg
    service ai(azure:00012-icon-service-application-insights)[Application Insights] in rg

    users:R -[HTTPS]-> L:fd
    fd:R --> L:agw
    agw:R --> L:app
    app:R --> L:sql
    app:B --> T:redis
    app:T -[orders]-> B:sb
    sb:R --> L:func
    func:B --> T:sql
    app:L -[managed identity]- R:kv
    app:T -[telemetry]- B:ai
```

Sidecar style: `app→kv#0` is `{ "line": "dashed" }`, and `app→ai#0` is `{ "line": "dotted" }`.

### 10.3 Google Cloud

All codes are names from the Iconify `gcp` set (§2.5), written verbatim. The full list is in the GCP appendix.

**Common palette (30):**

| Area | Codes |
|---|---|
| Edge and network | `gcp:cloud-load-balancing`, `gcp:cloud-cdn`, `gcp:cloud-armor`, `gcp:cloud-dns`, `gcp:cloud-nat`, `gcp:cloud-vpn`, `gcp:cloud-interconnect` |
| Compute | `gcp:compute-engine`, `gcp:google-kubernetes-engine`, `gcp:cloud-run`, `gcp:cloud-functions`, `gcp:app-engine` |
| Data | `gcp:cloud-sql`, `gcp:cloud-spanner`, `gcp:firestore`, `gcp:bigtable`, `gcp:memorystore`, `gcp:cloud-storage`, `gcp:bigquery` |
| Integration and analytics | `gcp:pubsub`, `gcp:dataflow`, `gcp:dataproc`, `gcp:cloud-composer`, `gcp:apigee-api-platform`, `gcp:cloud-api-gateway`, `gcp:data-studio` |
| Security and operations | `gcp:identity-and-access-management`, `gcp:secret-manager`, `gcp:key-management-service`, `gcp:cloud-monitoring`, `gcp:cloud-logging` |
| AI | `gcp:vertexai` |

The rest of the 214 icons are in **All Google Cloud icons…**.

**Containers:**
- built-in `cloud` for "Google Cloud"
- `gcp:project` for a project
- `gcp:virtual-private-cloud` for a VPC
- **no icon** for tier groups (`group app[Application tier]`), which is native v12.3 syntax (§2.4)

**Container style:** a solid frame with a light neutral tint. Nested groups step the tint down by one level.

**Starter:**

```mermaid
architecture-beta
    service users(internet)[Users]
    group project(gcp:project)[Google Cloud project]
    service run(gcp:cloud-run)[Cloud Run] in project
    service sql(gcp:cloud-sql)[Cloud SQL] in project
    service gcs(gcp:cloud-storage)[Cloud Storage] in project

    users:R --> L:run
    run:R --> L:sql
    run:B --> T:gcs
```

**Full example: data platform** (`corpus/enterprise-hld/gcp-data-platform.mmd`):

```mermaid
architecture-beta
    service users(internet)[Users]
    group gc(cloud)[Google Cloud]
    service lb(gcp:cloud-load-balancing)[Cloud Load Balancing] in gc
    service apigee(gcp:apigee-api-platform)[Apigee API Platform] in gc
    group vpc(gcp:virtual-private-cloud)[VPC] in gc
    group app[Application tier] in vpc
    service run(gcp:cloud-run)[Cloud Run] in app
    service gke(gcp:google-kubernetes-engine)[Google Kubernetes Engine] in app
    group data[Data tier] in gc
    service spanner(gcp:cloud-spanner)[Cloud Spanner] in data
    service ps(gcp:pubsub)[Pub/Sub] in data
    service gcs(gcp:cloud-storage)[Cloud Storage] in data
    service bq(gcp:bigquery)[BigQuery] in data
    service ds(gcp:data-studio)[Data Studio] in gc
    service vertex(gcp:vertexai)[Vertex AI] in gc
    junction j1 in data

    users:R -[HTTPS]-> L:lb
    lb:R --> L:apigee
    apigee:R --> L:run
    run:B --> T:gke
    run:R -[reads/writes]-> L:spanner
    gke:R -[events]-> L:ps
    ps:R --> L:j1
    j1:T --> B:gcs
    j1:R --> L:bq
    bq:R -[dashboards]-> L:ds
    bq:B -[features]-> T:vertex
```

Sidecar style: `ps→j1#0` is `{ "line": "dashed" }`, and `bq→vertex#0` is `{ "curve": "curved" }`.

---

## 11. Code tab, exports and oracle

### 11.1 Code tab

- **Completion:** inside `(` after `service <id>` or `group <id>`, completion offers prefixes (`aws:`, `azure:`, `gcp:`, `shape:` and the built-ins). After a prefix it offers codes, ranked by fuzzy match on code and display name, with a small icon preview in the popup.
- **Hover** on an icon code shows the icon, its display name, category, source file and confidence (§2.1).
- Diagnostics are as in §4.2.

### 11.2 Exports

| Export | Icons | Canvas-only styles | Notes |
|---|---|---|---|
| SVG | Sanitised SVG body inlined, each id prefixed | Yes | Vector output. No brand decoration (Appendix F.11). |
| PNG / PDF | Rasterised at export DPI | Yes | |
| `.mmd` (save) | Codes only | In the sidecar | Normal save. |
| Copy Mermaid / Markdown fence | Codes only | Dropped, after a confirmation (§5.3) | |
| **Mermaid + icon packs** (new, File ▸ Export) | Writes `<name>.mmd` plus `<name>.icons/<prefix>.json`, which holds only the icons the diagram uses, and `README.md` with registration snippets | Dropped | Makes the file render in mermaid-cli and web pages (§11.3). |

The README written by the **Mermaid + icon packs** export contains:

```js
mermaid.registerIconPacks([
  { name: 'aws',   loader: () => fetch('./diagram.icons/aws.json').then((r) => r.json()) },
  { name: 'shape', loader: () => fetch('./diagram.icons/shape.json').then((r) => r.json()) },
]);
```

It also contains the mermaid-cli invocation, `mmdc -i diagram.mmd -o diagram.svg --iconPacksNamesAndUrls "aws#file:///abs/path/diagram.icons/aws.json"`. The flag name was checked in mermaid-cli 12.2.0 `src/index.js` (§2.4); the README's `--iconPacksAndUrls` is a typo. The exported JSON is a subset of the vendor's artwork, distributed only as part of an architecture diagram. For Azure that is the permitted use (§12.2). For AWS it depends on O5. The GCP set is Apache-2.0, so redistribution is allowed with attribution.

### 11.3 Oracle (`tools/oracle/render.mjs`)

Release gate §16.3 requires every serializer output to pass `mmdc`.

- `render.mjs` decompresses the generated packs to a temp dir and passes them to the existing call:

  ```js
  await run(f, join(out, "o.svg"), {
    puppeteerConfig: { args: ["--no-sandbox"], headless: "shell" },
    quiet: true,
    parseMMDOptions: {
      iconPacks: {
        aws:   pathToFileURL(join(packs, "aws.json")),
        azure: pathToFileURL(join(packs, "azure.json")),
        gcp:   pathToFileURL(join(packs, "gcp.json")),
        shape: pathToFileURL(join(packs, "shape.json")),
      },
    },
  });
  ```

  This was verified in mermaid-cli 12.2.0: `iconPacks: Record<string, URL>`, with `file:` URLs routed through its interceptor.
- **An unknown icon renders as a placeholder, not an error** (§2.4). So the oracle **parses the output SVG** and fails if it contains the `unknownIcon` body: an 80×80 `rect` with `fill: #087ebf` followed by a `<tspan>?</tspan>`. A corpus file that uses an unbundled pack on purpose opts out by listing the code in `expected.json` under `allowUnknownIcons`.
- `ALPANA_KIND=architecture cargo test -p alp-sync --test oracle_kinds -- --ignored` covers the corpus files in §13.3.

---

## 12. Security and licensing

### 12.1 Security (main spec ground rules)

- Mermaid text can refer to icons **only by code**. There is no inline SVG, no `img:` and no URL fetching. Unknown packs draw a placeholder and never trigger a network request.
- Vendor SVGs are sanitised at build time (§6.2) and parsed by `usvg`, which runs no scripts and loads no external resources. `usvg` is configured to refuse external `href`s and remote fonts.
- Fuzz target: `fuzz_architecture_parse`, built with cargo-fuzz like the other kinds.

### 12.2 Licensing and trademark: a release blocker

| Vendor | Terms in the supplied zip | Summary (Azure quoted from `Microsoft_Terms_of_Use.pdf` and `Azure_Icons_FAQ.pdf`) |
|---|---|---|
| Azure | Yes | "Microsoft permits the use of these icons in architectural diagrams, training materials, or documentation. You may copy, distribute, and display the icons only for the permitted use… Don't crop, flip or rotate icons. Don't distort or change icon shape… Don't use Microsoft product icons to represent your product or service." The FAQ adds that "the full name of the service should always appear near the icon". |
| AWS | **No terms file in the zip** | Checked 2026-12-12 against AWS's published pages (summary, not legal advice). The icons page says "We allow customers and partners to use these toolkits and assets to create architecture diagrams" and "You can also put icons in materials like whitepapers, presentations, data sheets, and posters." The Trademark Guidelines (https://aws.amazon.com/trademark-guidelines/, last updated 2026-11-05) forbid altering the images ("changing the proportion, color, or font"), implying sponsorship, and using the marks in a product's name, and say: "Any use of the AWS Marks or Program Content outside the scope of the foregoing licenses requires Licensor's prior written permission." **Nothing found grants bundling the icons inside a third-party application.** O5 stays open: ask trademarks@amazon.com for written permission, or use the import-on-first-use fallback below. |
| GCP | Not from the zip: the Iconify `gcp` set declares **Apache-2.0**, author Google Cloud (`info.json` of `@iconify-json/gcp` 1.2.3) | Redistribution is allowed. Ship the Apache-2.0 text and attribution in `vendor/gcp/LICENSE` and in Acknowledgements. Trademark use is still limited to depicting Google Cloud products. |

What Alpana does about it:

- Uniform scaling only, no recolouring, and a default label of the product name (§3.2, §7.3).
- The About window ▸ Acknowledgements lists each pack: its source, version or date, and owner. This text is not shown in diagrams or exports, following Appendix F.11.
- Alpana's own marketing must never use the vendor icons as Alpana's icons.
- If O5 shows that bundling isn't allowed for a vendor, that vendor falls back to **import on first use**. That means Preferences ▸ Icon Packs ▸ Import zip, which runs the same generator inside the app. The rest of the design doesn't change.

---

## 13. Implementation plan

### 13.1 ADRs

- **ADR-0014: Vector icons on the canvas.** Covers `alp-icons`, resvg and tiny-skia, the texture cache, `Prim::Icon` and the minimum-macOS evidence.
- **ADR-0015: Canvas-only presentation in the sidecar.** Extends ADR-0003 and Appendix E (`preset`, `style`), and records the fidelity rules in §5.3.
- **ADR-0016: Gallery presets.** Covers `Template.category` and `preset`, the 7th category, data-driven vendor presets, and the "no vendor names in Rust" rule.

### 13.2 Milestone M-HLD (each step ends green on `cargo xtask ci`)

| Step | Work | Main files |
|---|---|---|
| 1 | Icon-pack generator, sanitiser, `manifest.json`, appendices, the `--check` CI gate. Measure the bundle size. | `xtask/src/icon_packs.rs`, `resources/icon-packs/**` |
| 2 | `alp-icons` crate: registry, aliases, rasteriser, cache. ADR-0014. | `crates/alp-icons/**`, `alp-render` (`Prim::Icon`) |
| 3 | Architecture parser and CST, model, serializer, round-trip and conformance. | `alp-diagrams/src/architecture.rs` and `architecture/` |
| 4 | Edit planner (minimal edits), commands, undo. | `architecture/edits.rs` |
| 5 | Layout seeded by ports, groups as compounds, `align`, scene and port interaction. | `architecture/layout.rs`, `scene.rs`, `alp-canvas` |
| 6 | Sidecar `preset` and `style`, the canvas-only styles, the status chip, reconcile. ADR-0015. | `alp-io` (sidecar), `alp-sync`, `alp-ui` |
| 7 | Gallery category, presets, palette, icon browser, inspector. ADR-0016. | `alp-core/kind.rs`, `alp-ui` (gallery, palette, inspector), `presets/*.toml`, Fluent strings |
| 8 | Code tab completion, hover and diagnostics. | `alp-ui` code editor, `alp-mermaid-common` analysis |
| 9 | Exports (SVG inline, Mermaid + icon packs), oracle registration, V1. | `alp-export`, `tools/oracle/render.mjs` |
| 10 | Acknowledgements, licence check (O5), screenshots through `ALPANA_SCREENSHOT` in both appearances. | About window, docs |

### 13.3 Tests

- **Generator:** deterministic output. The code lists equal the Python prototype's. No duplicate codes. Every code matches the pattern. Every preset code exists. Sanitiser cases: a script, an external href, an `on*` attribute.
- **Corpus:** `corpus/architecture/` (the official examples, already present) plus the six §10 diagrams as hand-written `corpus/architecture/x-hld-{aws,azure,gcp}-{starter,…}.mmd` (corpus folders are per kind id, and `x-` files are never overwritten by `cargo xtask corpus`).
- **Conformance:** `ALPANA_KIND=architecture cargo test -p alp-sync --test conformance` covers parse, byte-identical round trip and minimal edit for each command.
- **Oracle:** every corpus file and every starter renders in `mmdc`, with the packs registered and no placeholder for a bundled code.
- **Snapshot tests (`insta`):** the scene for each vendor example in light and dark, and the placeholder for an unknown icon.
- **Performance:** 300 icon services pan and zoom within the frame budget of `cargo bench -p alp-canvas --bench frame`, with a warm cache. A cold first draw of 300 distinct icons takes 150 ms or less.

---

## 14. Acceptance criteria

1. The gallery shows **Enterprise Diagrams (HLD)** with three tiles. Each opens a valid `architecture-beta` document that renders in `mmdc` with the packs registered.
2. Dragging any of the AWS (807), Azure (645) or GCP (214) icons onto the canvas writes `service <id>(<vendor>:<code>)[<Name>]`, with the code from the appendix exactly.
3. Ports, groups (nested), junctions, arrows (`-->`, `<--`, `<-->`, `--`), `{group}` and `align` all round-trip, and canvas edits change only the affected lines.
4. Edge labels are written as native `-[label]-` and render in `mmdc`. Dotted, dashed and curved connectors and basic-shape styling work on the canvas and in SVG and PNG export; the Mermaid body is unchanged by them, and the status chip counts them.
5. An unchanged document re-saves byte-identical. An unknown icon shows a placeholder and a Problems entry, and never makes a network request.
6. Vendor icons can't be distorted, rotated or recoloured.
7. `cargo xtask ci` passes, including the generator `--check`, minimum-macOS and the oracle.

---

## 15. Open items and risks

| # | Item | Owner | Blocks |
|---|---|---|---|
| O1 | ~~GCP codes.~~ **Resolved** (§2.5): the Iconify `gcp` set's names, which include Mermaid Chart's `gcp:api`. | — | — |
| O2 | **Azure numbering.** The doc example `10001-…-key-vaults` doesn't match the official file `10245-…`. Confirm in the Mermaid Chart picker. If their numbers differ, switch the preferred code and keep ours as aliases. | Product | Mermaid Chart compatibility only |
| O3 | ~~mermaid-cli 12.2.0's icon-pack option.~~ **Resolved** (§2.4, §11.3): `parseMMDOptions.iconPacks` and `--iconPacksNamesAndUrls`. | — | — |
| O4 | The Azure zip has no general "Microsoft Entra ID" icon. Source it from the latest Azure icon set if it's needed. | Product | — |
| O5 | **AWS licence terms** for bundling the icons inside an application. GCP is settled (Apache-2.0). **Checked 2026-12-12 (§12.2): AWS permits using the icons to make architecture diagrams but grants nothing explicit for redistribution inside an application, so written permission is needed.** **Decided by the owner on 2026-12-14: keep bundling the AWS pack.** No written permission is on file, so the risk is accepted by the owner; the fallback (import on first use) stays available. | Product / legal | Decided (fallback in §12.2) |
| O11 | The Iconify `gcp` set (214 icons) appears to be an older generation of Google's product icons: it has `data-studio` (since renamed Looker Studio) and no AlloyDB. Newer products in the supplied zip (AlloyDB, Looker, Hyperdisk, Mandiant, AI Hypercomputer, Distributed Cloud, Security Operations, Threat Intelligence) aren't available until Iconify adds them. When `@iconify-json/gcp` updates, bump the vendored copy and regenerate. | Product | — |
| O12 | ~~AWS `_Light`/`_Dark` naming.~~ **Decided 2026-12-11 (user): keep the short codes** (`aws:res-users`, `aws:arch-aws-marketplace`), one per icon. The 49 naive codes from the first prototype (`aws:res-users-48-light`, …) stay as aliases in `resources/icon-packs/aliases/aws.tsv`, so documents using them resolve and **Use preferred code** rewrites them. If Mermaid Chart's own pack ever proves to use the naive names, add those as aliases too; the short codes stay preferred. | — | — |
| O6 | Mermaid renders architecture with fcose, and Alpana uses a layered layout seeded by ports, so other renderers will place nodes differently. This is accepted, because the sidecar holds Alpana's geometry. | — | — |
| O7 | `architecture-beta` is beta and may change incompatibly. Pin to the 12.3 docs, and re-check at each Mermaid bump with `cargo xtask corpus`. | Engineering | — |
| O8 | Canvas-only styles (line, curve, shapes) don't survive outside Alpana. Labels are native, so meaning is never lost. Revisit if Mermaid adds edge styles to architecture (none in 13.0 beta). | Product | — |
| O9 | **Mermaid 13** (beta on `main`) ignores v12's fcose keys and lays out with `compass`. When Alpana moves its pin to 13: hide the fcose keys, add `layout: compass \| layered \| dagre`, and re-run the corpus. | Engineering | Next Mermaid bump |
| O10 | Update `Alpana_Specification.md` §12.24 to match the 12.3 grammar: edge labels, text icons, optional icon and title, quoted titles. Today it follows the docs page, which omits these. | Engineering | Step 3 |

---

## 16. Handoff bookmark (implementation status)

Updated at every step boundary and committed, so work can resume with "Restart from last point".

**Last updated:** 2026-12-12, after M-HLD step 7 (next: step 8).

**Open at wind-up (2026-12-13):** O5 (AWS icon bundling rights) is still a release blocker, and the sidebar label "Enterprise Diagrams (HLD)" is clipped at narrow widths. Other pending items are in `docs/DAC_SPEC.md` "Pending work".

| Step | Status |
|---|---|
| 1 Icon-pack generator | **Done** (`b27f602`, `65fcc95`; test-build fixes for other kinds in `58fdc7d`). `cargo xtask icon-packs [--check]` (`xtask/src/icon_packs.rs`, sanitiser `xtask/src/icon_packs/svg.rs`). It writes `resources/icon-packs/generated/*` and the appendices, and `cargo xtask ci` runs `--check` first. The 12 `shape:` SVGs are in `resources/icon-packs/shape/` and GCP inputs in `resources/icon-packs/vendor/gcp/`. Bundle 1.5 MB (§6.3). The AWS `_Light`/`_Dark` naming fix is in both the prototype and the generator (807 AWS codes; 49 old codes are aliases; short codes confirmed by the user, O12). `--review` builds the icon review page. The sanitiser fails on `#id` selectors in `<style>`. |
| 2 `alp-icons` crate, `Prim::Icon`, ADR-0014 | **Done.** `crates/alp-icons` (registry, aliases, appearance rule, resvg rasteriser), `Prim::Icon` with SVG export (`<symbol>`/`<use>`), canvas textures + LRU + placeholder (`alp-canvas/src/icons.rs`), PNG-export compositing. All 3,356 light/dark renders pass; cold draw of 300 icons 33–56 ms (budget 150). Dark artwork ids now `<prefix>-dark-<code>-`. |
| 3 Architecture parser, CST, model, serializer | **Done.** `crates/alp-diagrams/src/architecture/` (`syntax`, `parser`, `model`, `serialize`, `layout`, `scene`, `tests_parse`): the full 12.3 grammar with a lossless CST, Mermaid's database checks as errors, icon warnings, canonical serializer, a first layered layout (groups as clusters) with port-based routes, and a scene with real icons. Conformance green for all 12 corpus files, including the six `x-hld-*` vendor diagrams. |
| 4 Edit planner | **Done.** `architecture/edits.rs` (atomic `apply`: add/remove service, group, junction; label, icon; connect, reconnect, reparent; edge label, sides, arrows; batch) and `architecture/plan.rs` (one generic plan: statements matched by `seq`, changed lines rewritten in place keeping indentation and `%%` comments, removed lines deleted, new lines after the last statement of their family; verified by `checked_plan`). New ids avoid reserved words and Mermaid's lexer traps. 12 edit tests. |
| 5 Layout seeded by ports, built-in icons | **Done.** `builtin` pack (Mermaid's six built-in icons, MIT, `resources/icon-packs/builtin/`; the registry answers unprefixed names such as `cloud` through it). Layout (`architecture/layout.rs`): Mermaid's method, where `a:R -- L:b` puts `b` right of `a`; components walked on a grid and packed in rows; `align row\|column`; group frames derived from their members (they follow a dragged node on `reroute`); a separation pass moves overlapping sibling groups and services apart; incremental placement for new nodes. 5 layout tests. Screenshots of all six vendor files and the official examples taken. Port dragging on the canvas is **not** built: it moves to step 7 with the inspector's side pickers. |
| 6 Sidecar presets and canvas-only styles | **Done** (ADR-0015). Layout block gains optional `preset` and `style` (generic string maps; Appendix E updated); `DocumentEngine::set_style` / `set_preset` / `styles` / `preset` (undoable, sidecar only, Mermaid text byte-identical); styles follow elements through code edits and orphans drop; `SceneContext::styles`; Architecture draws `line` dotted/dashed, `curve` straight/curved, `width`, `color`, `labelT`, group `frame.*`, `shape.stroke`. Tests: 5 scene, 4 engine, 1 codec. **Not built, moved to step 7:** controls that set styles, the preset status chip (needs preset display names), `shape.fill`/`shape.text`, resizable `shape:` services, curved hit-testing. |
| 7 Gallery category, presets, palette, icon browser, inspector | **Done** (7a `26f9a9f`, `edc196a`; 7b ADR-0016). Palette tiles draw real icons; `architecture/palette.rs`; presets JSON; inspector `style.*` route; preset chip; drop-into-group tests. Gallery: `GalleryCategory::EnterpriseHld` (ALL = 7), `DiagramKind::gallery_variants()` returns `GalleryVariant`s (AWS, Azure, GCP; two starters each from the `x-hld-*` corpus files), preview key has a variant number. **Known polish:** the sidebar label "Enterprise Diagrams (HLD)" is clipped at the window's width. |
| 8 Code tab completion, hover, diagnostics | **Done.** `DiagramKind::complete/hover` (alp-core), `architecture/assist.rs` (prefix and code completion ranked by code and display name, hover with icon, category, set, confidence), completion popup and hover in `alp-ui/src/code_editor.rs` (Up/Down/Enter/Tab/Esc), diagnostics `unknown-icon` (fix: closest code), `icon-alias` (fix: preferred code), `unregistered-pack` (Info). |
| 9 Exports, oracle | **Done.** `tools/oracle/render.mjs` registers the aws/azure/gcp/shape packs and fails on a Mermaid error diagram or (architecture only) an unknown-icon placeholder; `Registry::export_pack`; `alp-export::mermaid_with_icon_packs` and the Export dialog's *Mermaid + icon packs* filter (with the style-drop confirmation); SVG/PNG export already carry icons and styles. Full oracle green. |
| 10 Acknowledgements, licence, screenshots | **Done** except O5. About panel credits (`about_metadata` in alp-app); AWS terms checked 2026-12-12 (§12.2): bundling is not granted, so **O5 remains a release blocker**. |

> **Stale (checked 2026-12-19, [CR-013 audit](CR-013_AUDIT.md)):** step 7 and later steps are built (steps 8 to 10 are marked Done in the table above; commits `26f9a9f`, `edc196a`, `71925d6`). The bookmark below is kept as history.

**Next actions (step 7), paused by the user at 75% of the token quota (resume with "Restart from last point").** Step 6 is committed (`79ae669`); step 7 has not been started and no step 7 code exists. Split it into 7a and 7b and checkpoint after each. Decisions already made (advisor review):

*7a: palette, inspector, status chip (do first; it is what the user asked for).*
1. **Palette tiles must draw real icons.** `alp-ui/src/palette.rs` `paint_prims` skips `Prim::Icon` (step 2). Make a textured icon painter in `alp-canvas/src/icons.rs` public (for example `pub fn icon_shapes(ctx, screen_rect, code, dark, tint, plate) -> Vec<Shape>`) and call it from the palette's tile painting. `alp-ui` depends on `alp-canvas`; check it also depends on `alp-icons`.
2. **Architecture palette** (`architecture/palette.rs`, new; `palette()`, `icon_scene()`, `inspector_schema()`): built once (`OnceLock`) and cloned. Sections: Basic (service, group, junction, the `shape:*` shapes), then curated "common" sections per vendor, then one collapsed section per vendor category for the full set ("AWS: Compute", …). Items: `icon_shape` = the code, `AddElement { kind: service, props: icon, label }`, `syntax_hint` = the code, `aliases` = the display name (so "ec2" finds the tile). Check whether `palette()` runs every frame, and note that `other_palettes` shows every kind's palette under "Other Shapes" in other kinds' documents, so the 1,678 icons must stay in collapsed, lazily rendered sections.
3. **Data in JSON, not TOML** (no `toml` dependency): `resources/icon-packs/presets/{aws,azure,gcp}.json` = display name, common-service codes (a test checks every code resolves), starter files. Embed through `alp-icons/build.rs`, with `manifest.json` (names, categories) embedded and exposed as `Registry::meta(code)`.
4. **Inspector to `set_style`:** `InspectorEdit` has only Element, Diagram, Config and Title, so add a kind-agnostic route: a field key prefix `style.` (for example `style.line`) goes to `engine.set_style(id, prop, value)`, and the read side takes `style.*` values from `engine.styles()[layout_key]` instead of `model.property()`. Fields: line, curve, width, colour, label position, group frame; `icon`, `label`, `from_port`/`to_port`, arrows via `SetProperty`.
5. **Preset chip:** show it from the most common icon prefix in the document (spec §5.1 default); store `preset` only when the user picks one. Never call `set_preset` on Create (it would make a new document dirty and undo would remove it). Status bar code: `alp-app/src/main.rs` `status_bar` (~764), engine = `self.editor.engine()`.
6. **Dropping into a group:** group frames are derived, so a service dropped inside a frame without `in group` makes the frame jump. Give Architecture the container hit-test that Flowchart uses (`placement_command`; find how the canvas passes a container as `parent`), with a test. Decide whether dragging a group moves its members (today it snaps back).
7. **Gate for 7a:** a non-empty palette enables conformance check 8 on every corpus file: `ALPANA_KIND=architecture cargo test -p alp-sync --test conformance`. Run the oracle for Architecture only (the all-kinds oracle takes over 14 minutes and checks nothing changed). Haiku takes screenshots of the palette (light and dark) and they are the real check.

*Code facts for 7a (scout, 2026-12-12):*
- The palette is cloned every frame (`alp-ui/src/editor/ui.rs:56`), but the cache rebuilds it only when the kind or revision changes (`editor/source.rs:90-101`); `other_palettes` (source.rs:100) is cached too. So build the Architecture palette once and keep the 1,678 icons in collapsed sections. Sections are `egui::CollapsingHeader` with `default_open` true (`palette.rs:244, :269, :345`); whether egui skips building a closed body is unverified, so test the cost.
- Palette tile painting: `paint_item_icon` (`palette.rs:806`) → `paint_scene_icon` (:890) → `paint_prims` (:936), which ignores `Prim::Icon` (:1004) and has only a `Painter` (no textures unless `Painter::ctx()` is used). `alp-ui` depends on `alp-canvas` but **not** on `alp-icons`.
- Drops: `place_action` (`ui.rs:189`) passes `parent: None`. The real drop is `alp-canvas/src/view/overlay.rs:284-310`: `drop_hint_at` gives `AddFromPalette { parent: Some(container) }` from `container_at` (`view/mod.rs` ~535), where a container is an element of class `Container`. So Architecture groups probably already get the right parent if the group's `ElementClass` is `Container` (`is_container: true` is set in `elements()`); verify with a test. Items' props go verbatim into `ModelCommand::AddElement` (`actions.rs:94-104`, `add_spec` :197).
- Inspector: `InspectorPanel::show` (`inspector.rs:335`) gets values from closures built at `editor/ui.rs:148-149` (`model.property`, `diagram_property`), not the engine; sections apply by `applies_to` kinds (`inspector.rs:429`); edits are `InspectorEdit::{Element, Diagram, Config, Title}` mapped in `editor/inspect.rs:17`. A `style.*` key route needs a change in `ui.rs:148` (read from `engine.styles()`) and `inspect.rs` (call `engine.set_style`).

*7b: gallery.*
8. **Do not extend `Template`** (every kind's list would change). Add a trait method returning gallery variants (category, name, starters) and record that in ADR-0016 (a departure from §9.1).
9. `GalleryCategory::EnterpriseHld` (ALL = 7): the hue comes from `resources/brand/tokens.json` (brand rule); update `every_category_has_its_own_hue` (`alp-ui/tests/gallery.rs`), `gallery_categories_match_spec_7_2` (`alp-diagrams/src/registry.rs`), main spec §7.2, the `ALPANA_GALLERY_CATEGORY` index in `alp-app/src/main.rs`, and `alp-ui/src/gallery.rs` (hue table :39, groups :311, sidebar :512).
10. **Preview cache key** is `(kind, template index, dark)`: add the variant, or every vendor tile previews Architecture's own starter. Tiles must be real gallery entries so the "every kind with a parser has a rendered preview" test covers them.
11. One source for the starters: the `x-hld-*` corpus files (copy into `presets/starters/` only with an equality test). ADR-0016.

*Moved out of step 7 (not needed for either half; do later or drop):* resizable `shape:` services, `shape.fill`, `shape.text`, curved-edge hit-testing.

**Gotchas found so far:**
- Engine `render_tail` / `same_content` must consider every new sidecar field, or a change in it is silently not saved (found and fixed in step 6).
- **Dark appearance is unreadable for Mermaid-themed scenes** (service titles, edge lines, labels use the `default` Mermaid theme's dark ink on the dark canvas). App-wide, seen first in Sequence; not specific to Architecture. Needs a decision: map the app appearance to a Mermaid theme in `SceneContext`, or tint scenes.
- Text icons are `service x "λ"[T]` (a bare STRING in the 12.3 grammar), not `("λ")`.
- Settled with `mmdc` 12.2 (Node 26 installed via Homebrew; oracle set up in `tools/oracle`): ids starting with a capital L/R/T/B or with `title` are rejected (now the `id-split` error, unit-tested; mmdc draws an error diagram with exit 0, which the oracle does not yet detect: add the SVG check in step 9, §11.3), digit-first ids are fine, text icons are `service x "λ"`, an edge to a group crashes the renderer. `mmdc` exits 0 on a syntax error (it draws an error diagram): check the SVG for "Syntax error". Oracle green for every architecture file.
- Built-in icons (`cloud`, `database`, `disk`, `internet`, `server`) show the `?` placeholder until bundled (step 5).
- `cargo-deny` isn't installed locally (CI runs it).
- Packs are gzip, not zstd.
- Ids in bodies are renamed to `<prefix>-<code>-<n>`.
- The `aws-dark` pack must never be registered with Mermaid.
- **CI is red for a reason outside M-HLD:** `alp-ui` `theme::tests::contrast_meets_wcag_aa_except_documented_pairs` fails. Since the theme overhaul (`9de602b`), light-mode `success` is 3.30:1 on `canvasBg` and `editorBg` (AA needs 4.5:1). It needs a brand-token decision from the user; don't add an exception silently. Workspace clippy and every other test pass locally.

## Sources

- Mermaid architecture syntax: https://mermaid.js.org/syntax/architecture.html
- Mermaid icon-pack registration: https://mermaid.js.org/config/icons.html
- Mermaid Chart icon docs: https://mermaid.ai/docs/icons/aws.html, https://mermaid.ai/docs/icons/azure.html, https://mermaid.ai/docs/icons/google-cloud-platform.html
- Maintainers on vendor icon packs: https://github.com/mermaid-js/mermaid/issues/6109
- Mermaid source, tag `mermaid@12.3.0`: `packages/parser/src/language/architecture/{architecture,arch}.langium`, `packages/mermaid/src/rendering-util/icons.ts`, `packages/mermaid/src/diagrams/architecture/architectureIcons.ts` (https://github.com/mermaid-js/mermaid)
- Mermaid `main` (13.0.0-beta.5): `.changeset/architecture-*.md`, `mermaid-icons.md`, `e2e/diagrams/architecture/**`
- mermaid-cli source, tag `12.2.0`: `src/index.js` (https://github.com/mermaid-js/mermaid-cli)
- Iconify: https://icon-sets.iconify.design/gcp/ (API `https://api.iconify.design/collection?prefix=gcp`), npm `@iconify-json/gcp` 1.2.3; searches for `aws`, `azure` and `google cloud` on https://icon-sets.iconify.design
- Vendor icon pages: https://aws.amazon.com/architecture/icons/, https://learn.microsoft.com/en-us/azure/architecture/icons/, https://cloud.google.com/icons
- Supplied assets: `ZipFiles/*.zip`, including `Azure_Public_Service_Icons/Microsoft_Terms_of_Use.pdf` and `Azure_Icons_FAQ.pdf`
