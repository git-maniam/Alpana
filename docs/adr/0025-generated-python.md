# 0025: Generated Python for every document

**Status:** accepted (extends `docs/DAC_SPEC.md` Python track; spec §7.6 and §9.8, CR#2)

Superseded in part by ADR-0026: the Python side is no longer read-only.

Python existed only for the Diagrams subset of a mixed canvas. The Code tab now offers Mermaid and
Python for every document.

## Decision

- **Read-only, generated.** Python is built from the validated model, never parsed back. Code and
  canvas stay the source of truth (ADR-0003).
- **`DiagramKind::python_target() -> PythonTarget { Unavailable, Graphviz, Diagrams }`**, default
  `Unavailable`, one line per kind in its own file (ADR-0007). Node-and-edge kinds are `Graphviz`
  (python `graphviz` package); Architecture and the Free Hand canvas are `Diagrams`.
- **Generator in `alp-sync` (`python::for_model`)**, built on `DiagramModel::elements()` (label,
  parent, endpoints, container flag) and `diagram_property("direction")`, so it never names a kind.
  It reuses `alp-dac`'s `literal`, `label` and icon map. No new crate: a per-kind override can be
  added later if class members or ER attributes are wanted.
- **Safety unchanged:** ASCII-quoted literals, generated identifiers, fixed class allowlist, nothing
  executed on open, rendering only on the Render button with the existing process limits.
- **Unavailable kinds** show a comment saying so; moving a kind to Graphviz is a one-file change.
- **Free Hand** keeps its Python toggle fixed and disabled; a selected block still gets its Mermaid
  editor.
