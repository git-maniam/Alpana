//! Minimal text edits for Architecture commands (`DiagramKind::plan_edits`, spec §10.3).
//!
//! Every statement is one line and keeps its `seq` through [`super::edits::apply`], so one plan
//! fits every command: apply the command to a copy, then compare the statements before and after
//! by `seq`.
//! - A statement whose canonical line changed: its statement span is replaced (indentation and a
//!   trailing `%%` comment stay).
//! - A statement that went: its whole line is deleted.
//! - A new statement: a new line after the last surviving statement of its family (groups,
//!   services, junctions, edges, alignments), else after the last one of an earlier family, else
//!   after the header, with that line's indentation.
//!
//! The plan is kept only if re-parsing the edited text gives the canonical form of the model
//! after the command ([`checked_plan`]); otherwise the engine regenerates the body.

use super::model::Architecture;
use super::parser;
use super::serialize::{align_line, edge_line, group_line, junction_line, service_line};
use super::syntax::HEADER;
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, ModelCommand, SerializeStyle};
use alp_core::plan_check::checked_plan;
use alp_core::ParseInput;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::{Span, TextEdit};
use alp_mermaid_common::preamble::parse_preamble;
use std::collections::{BTreeMap, HashMap};

/// Entry point used by the `DiagramKind` implementation.
pub fn plan(before: &dyn DiagramModel, cst: &Cst, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
    let m = before.as_any().downcast_ref::<Architecture>()?;
    let mut after = m.clone();
    after.apply(cmd).ok()?;
    let expected = after.serialize(&SerializeStyle::default());
    let edits = diff(m, &after, &cst.text, cst.eol())?;
    if edits.is_empty() {
        return None;
    }
    checked_plan(&cst.text, edits, &expected, canonical_of)
}

/// The canonical body of `text`, or `None` when it has errors or no model.
pub(super) fn canonical_of(text: &str) -> Option<String> {
    let pre = parse_preamble(text);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources { frontmatter: &empty, directives: &empty, site: &empty },
        &super::KIND.defaults(),
    );
    let input = ParseInput { src: text, body_start: pre.body_start, preamble: &pre, config: &cfg, base: None };
    match parser::parse(&input) {
        ParseOutcome::Parsed(out) => {
            if out.diagnostics.iter().any(|d| d.severity == alp_mermaid_common::Severity::Error) {
                return None;
            }
            out.model.map(|m| m.serialize(&SerializeStyle::default()))
        }
        ParseOutcome::NotYetImplemented => None,
    }
}

/// One statement: `(seq, family rank, canonical line, span)`.
type Stmt = (u32, u8, String, Span);

fn statements(m: &Architecture) -> Vec<Stmt> {
    let mut v: Vec<Stmt> = Vec::new();
    v.extend(m.groups.iter().map(|x| (x.seq, 0, group_line(x), x.span.clone())));
    v.extend(m.services.iter().map(|x| (x.seq, 1, service_line(x), x.span.clone())));
    v.extend(m.junctions.iter().map(|x| (x.seq, 2, junction_line(x), x.span.clone())));
    v.extend(m.edges.iter().map(|x| (x.seq, 3, edge_line(x), x.span.clone())));
    v.extend(m.aligns.iter().map(|x| (x.seq, 4, align_line(x), x.span.clone())));
    v
}

fn line_start(text: &str, pos: usize) -> usize {
    text[..pos.min(text.len())].rfind('\n').map_or(0, |i| i + 1)
}

/// End of the line containing `pos`, before its line break.
fn line_end(text: &str, pos: usize) -> usize {
    let pos = pos.min(text.len());
    match text[pos..].find('\n') {
        Some(i) => {
            let e = pos + i;
            if e > 0 && text.as_bytes()[e - 1] == b'\r' {
                e - 1
            } else {
                e
            }
        }
        None => text.len(),
    }
}

fn indent_of(text: &str, pos: usize) -> &str {
    let s = line_start(text, pos);
    let line = &text[s..];
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// End of the header line (after preamble), where new statements go when nothing precedes them.
fn header_end(text: &str) -> Option<usize> {
    let pre = parse_preamble(text);
    let at = pre.body_start + text.get(pre.body_start..)?.find(HEADER)?;
    Some(line_end(text, at))
}

fn diff(before: &Architecture, after: &Architecture, text: &str, eol: &str) -> Option<Vec<TextEdit>> {
    let old = statements(before);
    let new = statements(after);
    let new_by_seq: HashMap<u32, &Stmt> = new.iter().map(|s| (s.0, s)).collect();
    let old_seqs: HashMap<u32, &Stmt> = old.iter().map(|s| (s.0, s)).collect();
    let mut edits = Vec::new();
    for (seq, _, line, span) in &old {
        if span.end > text.len() || span.start > span.end {
            return None;
        }
        match new_by_seq.get(seq) {
            None => {
                let mut s = line_start(text, span.start);
                let mut e = text[span.end..].find('\n').map_or(text.len(), |i| span.end + i + 1);
                if e == text.len() && !text.ends_with('\n') && s > 0 {
                    // Last line without a break: take the break before it instead.
                    s -= if text[..s].ends_with("\r\n") { 2 } else { 1 };
                    e = text.len();
                }
                edits.push(TextEdit { range: s..e, new_text: String::new() });
            }
            Some(n) if n.2 != *line => edits.push(TextEdit { range: span.clone(), new_text: n.2.clone() }),
            Some(_) => {}
        }
    }
    // Insertions, in canonical order, grouped by anchor position.
    let surviving: Vec<&Stmt> = old.iter().filter(|s| new_by_seq.contains_key(&s.0)).collect();
    let mut inserts: BTreeMap<usize, String> = BTreeMap::new();
    for (seq, rank, line, _) in &new {
        if old_seqs.contains_key(seq) {
            continue;
        }
        let anchor = surviving
            .iter()
            .filter(|s| s.1 == *rank)
            .max_by_key(|s| s.3.start)
            .or_else(|| surviving.iter().filter(|s| s.1 < *rank).max_by_key(|s| s.3.start));
        let (pos, indent) = match anchor {
            Some(a) => (line_end(text, a.3.end), indent_of(text, a.3.start).to_owned()),
            None => (header_end(text)?, "    ".to_owned()),
        };
        let entry = inserts.entry(pos).or_default();
        entry.push_str(eol);
        entry.push_str(&indent);
        entry.push_str(line);
    }
    edits.extend(inserts.into_iter().map(|(pos, t)| TextEdit { range: pos..pos, new_text: t }));
    edits.sort_by_key(|e| (e.range.start, e.range.end));
    for w in edits.windows(2) {
        if w[1].range.start < w[0].range.end {
            return None;
        }
    }
    Some(edits)
}
