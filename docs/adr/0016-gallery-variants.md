# 0016: Gallery variants

**Status:** accepted (departs from spec §9.1; Enterprise Diagrams (HLD), M-HLD step 7b, spec `docs/ENTERPRISE_HLD_SPEC.md` §7)

The New Diagram gallery shows one card per diagram type, and a type's category is a property of the
type (`DiagramKind::category`). The vendor reference architectures (AWS, Azure, Google Cloud) are
three cards of one type, `architecture-beta`, in a category of their own, Enterprise Diagrams (HLD).

## Decision

- **A new trait method, not a wider `Template`.** `DiagramKind::gallery_variants()` returns
  `&'static [GalleryVariant]` (default empty): a name, a category, search synonyms and starters.
  `Template` is unchanged, so no other kind's template list changes.
- **A variant is the same type.** Creating one makes a document of the type (`kind.id()`), with the
  variant's starter text. Nothing else in the editor knows about variants.
- **The vendor cards live in the Architecture category** (revised after review: a separate
  "Enterprise Diagrams (HLD)" category was removed, `ALL` has 6 entries). A variant names its
  category, so a card can sit in any category.
- **Previews** are keyed by `(type, variant, template, appearance)`; without the variant number
  every vendor card would preview Architecture's own starter.
- **One source for starters.** The starters are the `corpus/architecture/x-hld-*.mmd` files,
  embedded with `include_str!`, so the conformance suite and the `mmdc` oracle check exactly what
  the gallery creates.
