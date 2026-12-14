//! Text → analysis: split off the layout block, parse the shared preamble, detect the diagram
//! type, resolve configuration, collect diagnostics and highlight spans (spec §4.4, §9.5, §9.6).
//!
//! This is pure and runs on the worker thread. Diagram-specific parsing joins in per kind
//! through `DiagramKind::parse` as each type is implemented.

use alp_core::kind::{DiagramKind, DiagramTypeId, ParseInput, ParseOutcome};
use alp_core::DiagramModel;
use alp_diagrams::{registry, Detection};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::lex::{highlight_all, LexConfig, LineComment};
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::{Diagnostic, HighlightSpan, Severity};
use std::sync::Arc;

/// Mermaid's default `maxTextSize` (spec §9.1).
pub const MAX_TEXT_SIZE: usize = 50_000;

/// What the pipeline learned about one version of the text.
#[derive(Clone)]
pub struct Analysis {
    /// Everything found, sorted by position.
    pub diagnostics: Vec<Diagnostic>,
    /// The detected diagram type, if any.
    pub kind: Option<DiagramTypeId>,
    /// Human-readable name of the detected type.
    pub kind_name: Option<&'static str>,
    /// Highlight spans, absolute byte offsets into the analysed text.
    pub highlight: Vec<HighlightSpan>,
    /// The semantic model, when the type has a parser and the source parsed.
    pub model: Option<Arc<dyn DiagramModel>>,
    /// The lossless syntax tree of the analysed text (preamble included).
    pub cst: Option<Arc<Cst>>,
    /// Statements understood but not modelled.
    pub passthrough: Vec<alp_mermaid_common::Span>,
}

impl std::fmt::Debug for Analysis {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Analysis")
            .field("kind", &self.kind)
            .field("diagnostics", &self.diagnostics.len())
            .field("has_model", &self.model.is_some())
            .finish()
    }
}

impl Analysis {
    /// Number of errors.
    pub fn errors(&self) -> usize {
        self.count(Severity::Error)
    }

    /// Number of warnings.
    pub fn warnings(&self) -> usize {
        self.count(Severity::Warning)
    }

    fn count(&self, s: Severity) -> usize {
        self.diagnostics.iter().filter(|d| d.severity == s).count()
    }

    /// True when the canvas must stay read-only (spec §2.5).
    pub fn has_errors(&self) -> bool {
        self.errors() > 0
    }
}

/// Split a file into the editable Mermaid body and the verbatim tail (blank separator line plus
/// the `%% @alpana` layout block). `body + tail == text`, so saving an unedited body writes the
/// original bytes back (release-gate invariant).
pub fn split_tail(text: &str) -> (&str, &str) {
    let (body, block) = alp_io::layout_block::split_layout_block(text);
    match block {
        Some(_) => text.split_at(body.len()),
        None => (text, ""),
    }
}

/// Effective configuration of `kind` for a parsed preamble (frontmatter, then directives).
fn effective_config(
    pre: &alp_mermaid_common::preamble::Preamble,
    kind: &dyn DiagramKind,
) -> EffectiveConfig {
    let fm = pre
        .frontmatter
        .as_ref()
        .map_or(serde_json::Value::Null, |f| f.config.clone());
    EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &fm,
            directives: &pre.directive_config,
            site: &serde_json::Value::Null,
        },
        &kind.defaults(),
    )
}

/// A detected kind and, for Grid Layout, its base kind.
type Detected = (&'static dyn DiagramKind, Option<&'static dyn DiagramKind>);

/// Detect the type of a document from its first statement and preamble (spec §9.6). For Grid
/// Layout the second value is the base kind whose header starts the document; it goes to
/// [`ParseInput::base`]. `Err` lists the supported header keywords.
fn detect_kind(
    pre: &alp_mermaid_common::preamble::Preamble,
    first_statement: &str,
) -> Result<Detected, Vec<&'static str>> {
    let reg = registry();
    let mut detection = reg.detect(first_statement, None);
    if let Detection::Known { id, .. } = &detection {
        if let Some(k) = reg.get(*id) {
            let eff = effective_config(pre, k);
            detection = reg.detect(first_statement, Some(eff.layout()));
        }
    }
    match detection {
        Detection::Known { id, base } => reg
            .get(id)
            .map(|k| (k, base.and_then(|b| reg.get(b))))
            .ok_or_else(Vec::new),
        Detection::Unknown { supported } => Err(supported),
    }
}

struct FirstStatement<'a> {
    start: usize,
    text: &'a str,
}

/// The first line after the preamble that is not blank, a `%%` comment or a directive.
fn first_statement(body: &str, from: usize) -> Option<FirstStatement<'_>> {
    let mut pos = from.min(body.len());
    for line in body[pos..].split_inclusive('\n') {
        let t = line.trim();
        let is_comment = t.starts_with("%%") && !t.starts_with("%%{");
        if !t.is_empty() && !is_comment && !t.starts_with("%%{") {
            let lead = line.len() - line.trim_start().len();
            return Some(FirstStatement {
                start: pos + lead,
                text: t,
            });
        }
        pos += line.len();
    }
    None
}

/// Analyse the Mermaid body (without the layout tail), detecting the diagram type from the
/// registry.
pub fn analyze(body: &str) -> Analysis {
    analyze_inner(body, None)
}

/// Like [`analyze`] but with the diagram type fixed to `kind`: no detection, the kind's parser
/// runs on whatever the first statement is. Used by the document engine's tests to inject a toy
/// diagram type, and by embedders that know the type already.
pub fn analyze_with(body: &str, kind: &dyn DiagramKind) -> Analysis {
    analyze_inner(body, Some(kind))
}

fn analyze_inner(body: &str, forced: Option<&dyn DiagramKind>) -> Analysis {
    let reg = registry();
    let pre = parse_preamble(body);
    let mut diagnostics = pre.diagnostics.clone();
    let mut kind = None;
    let mut kind_name = None;
    let mut cfg_kind: Option<&dyn DiagramKind> = None;
    let mut model = None;
    let mut cst = None;
    let mut passthrough = Vec::new();

    match first_statement(body, pre.body_start) {
        None => diagnostics.push(Diagnostic::new(
            Severity::Warning,
            body.len()..body.len(),
            "empty-diagram",
            "No diagram found. Start with a header such as `flowchart TD`.",
        )),
        Some(first) => {
            let word_end = first
                .text
                .find(char::is_whitespace)
                .unwrap_or(first.text.len());
            let header_span = first.start..first.start + word_end;
            let mut base: Option<&'static dyn DiagramKind> = None;
            let resolved: Result<&dyn DiagramKind, Vec<&'static str>> = match forced {
                Some(k) => Ok(k),
                None => detect_kind(&pre, first.text).map(|(k, b)| {
                    base = b;
                    k
                }),
            };
            match resolved {
                Ok(k) => {
                    kind = Some(k.id());
                    cfg_kind = Some(k);
                    kind_name = Some(k.display_name());
                    let eff = effective_config(&pre, k);
                    let input = ParseInput {
                        src: body,
                        body_start: first.start,
                        preamble: &pre,
                        config: &eff,
                        base,
                    };
                    match k.parse(&input) {
                        ParseOutcome::NotYetImplemented => {
                            diagnostics.push(Diagnostic::new(
                                Severity::Info,
                                header_span,
                                "kind-not-implemented",
                                format!(
                                    "Recognised as a {} diagram. Canvas editing for this type is not implemented yet; the code is kept as written.",
                                    k.display_name()
                                ),
                            ));
                        }
                        ParseOutcome::Parsed(out) => {
                            let mut found = out.diagnostics;
                            // Semantic warnings for every kind. Some parsers already fold
                            // `validate()` into their own diagnostics; skip exact duplicates.
                            if let Some(m) = &out.model {
                                for d in m.validate() {
                                    let dup = found.iter().any(|x| {
                                        x.code == d.code
                                            && x.span == d.span
                                            && x.message == d.message
                                    });
                                    if !dup {
                                        found.push(d);
                                    }
                                }
                            }
                            diagnostics.extend(found);
                            model = out.model.map(Arc::from);
                            cst = out.cst.map(Arc::new);
                            passthrough = out.passthrough;
                        }
                    }
                }
                Err(supported) => {
                    let shown: Vec<_> = supported.iter().take(12).copied().collect();
                    diagnostics.push(Diagnostic::new(
                        Severity::Error,
                        header_span,
                        "unknown-diagram-type",
                        format!(
                            "Unknown diagram type `{}`. Expected a header such as {}, …",
                            &first.text[..word_end],
                            shown.join(", ")
                        ),
                    ));
                }
            }
        }
    }

    if body.chars().count() > MAX_TEXT_SIZE {
        diagnostics.push(Diagnostic::new(
            Severity::Warning,
            0..0,
            "max-text-size",
            format!("This diagram is over {MAX_TEXT_SIZE} characters; most Mermaid renderers will refuse it."),
        ));
    }

    let all_headers = reg.header_keywords();
    let lex_cfg = LexConfig {
        keywords: cfg_kind.map_or(&[][..], |k| k.keywords()),
        header_keywords: cfg_kind.map_or(&all_headers[..], |k| k.header_keywords()),
        line_comment: if kind.is_some_and(|k| k.as_str() == "zenuml") {
            LineComment::SlashSlash
        } else {
            LineComment::Percent
        },
    };
    let highlight = highlight_all(body, &lex_cfg);
    diagnostics.sort_by_key(|d| (d.span.start, d.severity));
    Analysis {
        diagnostics,
        kind,
        kind_name,
        highlight,
        model,
        cst,
        passthrough,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_validate_warnings_reach_diagnostics_for_every_kind() {
        let a = analyze("timeline\n    1 : a\n    section S\n    section S\n        2 : b\n");
        let codes: Vec<&str> = a.diagnostics.iter().map(|d| d.code).collect();
        assert!(codes.contains(&"period-before-section"), "{codes:?}");
        assert!(codes.contains(&"duplicate-section"), "{codes:?}");
    }

    #[test]
    fn validate_warnings_are_not_duplicated() {
        // Gantt folds `validate()` into its own parse diagnostics; the pipeline must not repeat it.
        let a = analyze("gantt\n    dateFormat YYYY-MM-DD\n    section S\n    A :a1, 2024-01-01, 2d\n    B :a1, 2024-01-03, 2d\n");
        let mut seen = std::collections::HashSet::new();
        for d in &a.diagnostics {
            assert!(
                seen.insert((d.code, d.span.start, d.span.end, d.message.clone())),
                "duplicate {d:?}"
            );
        }
    }

    #[test]
    fn detects_flowchart_and_parses_it() {
        let a = analyze("flowchart TD\n    A --> B\n");
        assert_eq!(a.kind.map(|k| k.as_str()), Some("flowchart"));
        assert!(!a.has_errors());
        assert!(a.model.is_some() && a.cst.is_some());
        assert!(!a
            .diagnostics
            .iter()
            .any(|d| d.code == "kind-not-implemented"));
    }

    #[test]
    fn every_registered_type_has_a_parser() {
        // All 33 types parse their own header-only document; none reports `kind-not-implemented`.
        for kind in registry().all() {
            let text = format!(
                "{}\n",
                kind.header_keywords().first().copied().unwrap_or("")
            );
            if kind.header_keywords().is_empty() {
                continue;
            }
            let a = analyze(&text);
            assert!(
                !a.diagnostics
                    .iter()
                    .any(|d| d.code == "kind-not-implemented"),
                "{} has no parser",
                kind.id().0
            );
        }
    }

    #[test]
    fn unknown_type_is_an_error_with_span() {
        let a = analyze("%% hi\nfoobar\n  x\n");
        assert!(a.has_errors());
        let d = a
            .diagnostics
            .iter()
            .find(|d| d.code == "unknown-diagram-type")
            .unwrap();
        assert_eq!(&"%% hi\nfoobar\n  x\n"[d.span.clone()], "foobar");
    }

    #[test]
    fn frontmatter_and_directives_are_skipped_before_detection() {
        let a = analyze("---\ntitle: T\n---\n%%{init: {'theme':'dark'}}%%\n%% c\nsequenceDiagram\n  A->>B: hi\n");
        assert_eq!(a.kind.map(|k| k.as_str()), Some("sequence"));
    }

    #[test]
    fn grid_layout_is_detected_from_config() {
        let a = analyze("---\nconfig:\n  layout: grid\n---\nflowchart TD\n  A --> B\n");
        assert_eq!(a.kind.map(|k| k.as_str()), Some("grid_layout"));
    }

    #[test]
    fn grid_layout_detection_passes_the_base_kind_to_the_parser() {
        let body = "---\nconfig:\n  layout: grid\n---\nflowchart TD\n  A --> B\n";
        let pre = parse_preamble(body);
        let (kind, base) = detect_kind(&pre, "flowchart TD").unwrap();
        assert_eq!(kind.id().as_str(), "grid_layout");
        assert_eq!(base.map(|b| b.id().as_str()), Some("flowchart"));
        let plain = parse_preamble("flowchart TD\n");
        let (kind, base) = detect_kind(&plain, "flowchart TD").unwrap();
        assert_eq!(kind.id().as_str(), "flowchart");
        assert!(base.is_none());
        assert!(detect_kind(&plain, "nonsense").is_err());
    }

    #[test]
    fn empty_is_a_warning_not_an_error() {
        let a = analyze("\n%% only a comment\n");
        assert!(!a.has_errors());
        assert!(a.diagnostics.iter().any(|d| d.code == "empty-diagram"));
    }

    #[test]
    fn split_tail_is_lossless() {
        let t = "flowchart TD\n  A --> B\n\n%% @alpana v1\n%% eJwDAAAAAAE=\n%% @end\n";
        let (b, tail) = split_tail(t);
        assert_eq!(format!("{b}{tail}"), t);
        let (b2, tail2) = split_tail("flowchart TD\n");
        assert_eq!((b2, tail2), ("flowchart TD\n", ""));
    }
}
