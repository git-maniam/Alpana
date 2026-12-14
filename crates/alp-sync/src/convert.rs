//! Changing the diagram type of a document (the type-switch command, ADR-0013, spec §5.5).
//!
//! Adding a shape of another diagram type turns the document into that type: the header is
//! replaced, the preamble (frontmatter, title, config, directives) is kept when the new type
//! still parses with it, and the old body stays in the file as `%%` comment lines below the new
//! header, so nothing is lost and the result is a valid document of the new type.
//!
//! Everything here goes through the registry and the [`DiagramKind`] trait; no kind is named.

use std::sync::OnceLock;

use alp_core::{DiagramKind, DiagramTypeId};
use alp_diagrams::registry;
use alp_mermaid_common::preamble::parse_preamble;

use crate::pipeline::analyze;

/// Prefix of a line that keeps a line of the old body.
const COMMENT: &str = "%% ";

/// Whether `body` analyses as `kind` with a model and without errors.
#[must_use]
pub fn is_valid_as(body: &str, kind: DiagramTypeId) -> bool {
    let a = analyze(body);
    a.kind == Some(kind) && a.model.is_some() && !a.has_errors()
}

/// The registered kind with this id.
#[must_use]
pub fn kind_named(id: &str) -> Option<&'static dyn DiagramKind> {
    registry()
        .all()
        .iter()
        .copied()
        .find(|k| k.id().as_str() == id)
}

/// The shortest document of `kind`: its header line, with the preamble the kind needs (a type
/// selected by config, such as a grid layout). Candidates in order: the first header keyword
/// alone, then the preamble and first statement of each template. `None` when no candidate
/// yields a model without errors (the kind has no parser).
#[must_use]
pub fn header_source(kind: &dyn DiagramKind) -> Option<String> {
    let mut candidates: Vec<String> = kind
        .header_keywords()
        .first()
        .map(|h| format!("{h}\n"))
        .into_iter()
        .collect();
    for t in kind.templates() {
        let start = parse_preamble(t.source).body_start.min(t.source.len());
        let end = t.source[start..]
            .find('\n')
            .map_or(t.source.len(), |i| start + i);
        let mut s = t.source[..end].to_owned();
        s.push('\n');
        candidates.push(s);
    }
    candidates.into_iter().find(|c| is_valid_as(c, kind.id()))
}

/// Whether `body` holds no more than a header: at most one non-blank line after the preamble.
/// Switching such a document needs no confirmation and keeps nothing as comments.
#[must_use]
pub fn is_header_only(body: &str) -> bool {
    let start = parse_preamble(body).body_start.min(body.len());
    body[start..]
        .lines()
        .filter(|l| !l.trim().is_empty())
        .count()
        <= 1
}

/// `text` with every non-blank line turned into a `%%` comment. A `%%{` inside is broken up to
/// `%% {`, so that Mermaid does not read a commented directive as a live one.
fn commented(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 8 + 8);
    for line in text.lines() {
        if !line.trim().is_empty() {
            out.push_str(COMMENT);
            out.push_str(&line.replace("%%{", "%% {"));
        }
        out.push('\n');
    }
    out
}

/// `body` changed to a document of `target` (see the module docs). `None` when `target` has no
/// header to switch to or no candidate result parses as `target` without errors.
#[must_use]
pub fn convert_source(body: &str, target: &dyn DiagramKind) -> Option<String> {
    let header = header_source(target)?;
    let hp = parse_preamble(&header).body_start.min(header.len());
    let (target_pre, header_line) = header.split_at(hp);
    let start = parse_preamble(body).body_start.min(body.len());
    let (old_pre, rest) = body.split_at(start);
    let kept = if is_header_only(body) {
        String::new()
    } else {
        commented(rest)
    };

    let mut candidates = Vec::with_capacity(2);
    if target_pre.is_empty() {
        let mut s = String::with_capacity(body.len() * 2 + header.len());
        s.push_str(old_pre);
        if !s.is_empty() && !s.ends_with('\n') {
            s.push('\n');
        }
        s.push_str(header_line);
        s.push_str(&kept);
        candidates.push(s);
    }
    // The old preamble may select another type (or the target needs its own): keep it as
    // comments too.
    let mut s = String::with_capacity(body.len() * 2 + header.len());
    s.push_str(&header);
    if !old_pre.trim().is_empty() {
        s.push_str(&commented(old_pre));
    }
    s.push_str(&kept);
    candidates.push(s);

    candidates.into_iter().find(|c| is_valid_as(c, target.id()))
}

/// The text of a document drawn from `graph` (pasted Python, spec §9.9), and the type it is.
///
/// The old preamble (frontmatter, directives) is kept. The text is written by `current` when that
/// type can write a graph and the result parses as that type without errors; otherwise by
/// Flowchart, which can write any graph. `None` if neither result parses.
#[must_use]
pub fn import_from_graph(
    body: &str,
    graph: &alp_core::ImportGraph,
    current: Option<&dyn DiagramKind>,
) -> Option<(DiagramTypeId, String)> {
    let start = parse_preamble(body).body_start.min(body.len());
    let old_pre = &body[..start];
    let fallback = kind_named("flowchart");
    current.into_iter().chain(fallback).find_map(|kind| {
        let text = kind.import_graph(graph)?;
        let mut with_pre = String::from(old_pre);
        if !with_pre.is_empty() && !with_pre.ends_with('\n') {
            with_pre.push('\n');
        }
        with_pre.push_str(&text);
        [with_pre, text]
            .into_iter()
            .find(|c| is_valid_as(c, kind.id()))
            .map(|c| (kind.id(), c))
    })
}

/// [`import_from_graph`] for a document with no type of its own: always a Flowchart.
#[must_use]
pub fn replace_from_graph(body: &str, graph: &alp_core::ImportGraph) -> Option<String> {
    import_from_graph(body, graph, None).map(|(_, text)| text)
}

/// Every registered kind with a non-empty palette and a header to switch to, in registry order:
/// the kinds whose shapes the palette offers under "Other Shapes". Computed once.
#[must_use]
pub fn switchable_kinds() -> &'static [&'static dyn DiagramKind] {
    static KINDS: OnceLock<Vec<&'static dyn DiagramKind>> = OnceLock::new();
    KINDS.get_or_init(|| {
        registry()
            .all()
            .iter()
            .copied()
            .filter(|k| k.palette().sections.iter().any(|s| !s.items.is_empty()))
            .filter(|k| header_source(*k).is_some())
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commenting_keeps_blank_lines_and_breaks_directives() {
        assert_eq!(commented("a\n\n  b\n"), "%% a\n\n%%   b\n");
        assert_eq!(
            commented("%%{init: {}}%%\n"),
            "%% %% {init: {}}%%\n",
            "a commented directive must not stay a directive"
        );
    }

    #[test]
    fn header_only_detection() {
        assert!(is_header_only(""));
        assert!(is_header_only("flowchart TD\n"));
        assert!(is_header_only("---\ntitle: T\n---\nflowchart TD\n\n"));
        assert!(!is_header_only("flowchart TD\n    A\n"));
    }

    #[test]
    fn every_switchable_kind_has_a_valid_header() {
        let kinds = switchable_kinds();
        assert!(kinds.len() > 10, "{}", kinds.len());
        for k in kinds {
            let h = header_source(*k).expect("header");
            assert!(is_valid_as(&h, k.id()), "{}: {h:?}", k.id());
        }
    }
}
