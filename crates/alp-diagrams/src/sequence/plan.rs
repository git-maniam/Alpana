//! Minimal text edits for Sequence commands (`DiagramKind::plan_edits`, spec §10.3).
//!
//! `apply` changes the item list; every item that survives keeps its CST node. The planner
//! compares the lists before and after: items that stay in order are left alone (or have their
//! statement replaced when its canonical text changed), items that left are deleted with their
//! comment block, and new or moved items are inserted as lines. The edited text is re-parsed and
//! compared with the model after the command ([`checked_plan`]); a plan that does not match
//! becomes `None` and the engine regenerates the body.

use super::model::{Item, ItemKind, Sequence};
use super::parser;
use super::serialize::item_lines;
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, ModelCommand, SerializeStyle};
use alp_core::plan_check::checked_plan;
use alp_core::ParseInput;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::{Cst, NodeId};
use alp_mermaid_common::diag::{Span, TextEdit};
use alp_mermaid_common::preamble::parse_preamble;
use std::collections::{HashMap, HashSet};

/// Entry point used by the `DiagramKind` implementation.
pub fn plan(before: &dyn DiagramModel, cst: &Cst, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
    let m = before.as_any().downcast_ref::<Sequence>()?;
    let mut after = m.clone();
    after.apply(cmd).ok()?;
    let expected = after.serialize(&SerializeStyle::default());
    let edits = diff(m, &after, cst)?;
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
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &super::KIND.defaults(),
    );
    let input = ParseInput {
        src: text,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    match parser::parse(&input) {
        ParseOutcome::Parsed(out) => {
            if out
                .diagnostics
                .iter()
                .any(|d| d.severity == alp_mermaid_common::Severity::Error)
            {
                return None;
            }
            out.model.map(|m| m.serialize(&SerializeStyle::default()))
        }
        ParseOutcome::NotYetImplemented => None,
    }
}

/// The canonical lines of every item (a duplicate declaration has none).
fn all_lines(m: &Sequence) -> Vec<Vec<String>> {
    let mut seen = HashSet::new();
    m.items.iter().map(|it| item_lines(m, it, &mut seen)).collect()
}

/// Indices into `values` of a longest strictly increasing subsequence.
fn lis(values: &[usize]) -> Vec<usize> {
    let mut tails: Vec<usize> = Vec::new();
    let mut prev: Vec<Option<usize>> = vec![None; values.len()];
    for (i, v) in values.iter().enumerate() {
        let pos = tails.partition_point(|t| values[*t] < *v);
        if pos > 0 {
            prev[i] = Some(tails[pos - 1]);
        }
        if pos == tails.len() {
            tails.push(i);
        } else {
            tails[pos] = i;
        }
    }
    let mut out = Vec::new();
    let mut cur = tails.last().copied();
    while let Some(i) = cur {
        out.push(i);
        cur = prev[i];
    }
    out.reverse();
    out
}

/// True when the text before `at` on its line is blank.
fn starts_line(text: &str, at: usize) -> bool {
    let ls = text[..at].rfind('\n').map_or(0, |i| i + 1);
    text[ls..at].chars().all(|c| c == ' ' || c == '\t')
}

/// True when only blanks or a comment follow `at` on its line.
fn ends_line(text: &str, at: usize) -> bool {
    let le = text[at..].find('\n').map_or(text.len(), |i| at + i);
    let rest = text[at..le].trim();
    rest.is_empty() || rest.starts_with("%%") || rest.starts_with('#')
}

/// Where lines go: before a surviving item, or after one.
#[derive(Clone, Copy)]
enum Anchor {
    Before(usize),
    After(usize),
}

fn diff(b: &Sequence, a: &Sequence, cst: &Cst) -> Option<Vec<TextEdit>> {
    let text = &cst.text;
    let by_node: HashMap<NodeId, usize> = b
        .items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| it.node.map(|n| (n, i)))
        .collect();
    let old_of: Vec<Option<usize>> = a
        .items
        .iter()
        .map(|it| it.node.and_then(|n| by_node.get(&n).copied()))
        .collect();
    let with_old: Vec<(usize, usize)> = old_of
        .iter()
        .enumerate()
        .filter_map(|(i, o)| o.map(|o| (i, o)))
        .collect();
    let values: Vec<usize> = with_old.iter().map(|(_, o)| *o).collect();
    let kept_pairs: Vec<(usize, usize)> = lis(&values).into_iter().map(|k| with_old[k]).collect();
    let kept_after: HashSet<usize> = kept_pairs.iter().map(|(i, _)| *i).collect();
    let kept_before: HashSet<usize> = kept_pairs.iter().map(|(_, o)| *o).collect();
    let (lines_b, lines_a) = (all_lines(b), all_lines(a));
    let mut edits: Vec<TextEdit> = Vec::new();

    // Items that stayed: replace the statement when its canonical text changed.
    for (ai, oi) in &kept_pairs {
        if lines_b[*oi] == lines_a[*ai] {
            continue;
        }
        let old = &b.items[*oi];
        match lines_a[*ai].as_slice() {
            [one] if old.span.end > old.span.start => edits.push(TextEdit {
                range: old.span.clone(),
                new_text: one.clone(),
            }),
            _ => return None,
        }
    }
    // Items that left: delete their lines.
    for (oi, it) in b.items.iter().enumerate() {
        if kept_before.contains(&oi) {
            continue;
        }
        let node = it.node?;
        let span: Span = cst.node_span(node);
        if !starts_line(text, span.start) || !ends_line(text, span.end) {
            return None;
        }
        edits.push(cst.delete_node(node));
    }
    // Items that are new or moved: insert their lines.
    let unit_base = base_indent(b, cst);
    let mut depth = 0usize;
    let mut run: Vec<String> = Vec::new();
    let mut last_kept: Option<usize> = None;
    let flush = |run: &mut Vec<String>, anchor: Anchor, edits: &mut Vec<TextEdit>| -> Option<()> {
        if run.is_empty() {
            return Some(());
        }
        edits.push(insertion(b, cst, anchor, run)?);
        run.clear();
        Some(())
    };
    for (ai, it) in a.items.iter().enumerate() {
        if matches!(it.kind, ItemKind::Close | ItemKind::BoxClose) {
            depth = depth.saturating_sub(1);
        }
        let level = if matches!(it.kind, ItemKind::Branch(_)) { depth.saturating_sub(1) } else { depth };
        if kept_after.contains(&ai) {
            let oi = old_of[ai]?;
            flush(&mut run, Anchor::Before(oi), &mut edits)?;
            last_kept = Some(oi);
        } else {
            // A moved statement takes its comment lines along.
            if let Some(oi) = old_of[ai] {
                if let Some(node) = b.items[oi].node {
                    run.extend(trivia_lines(cst, node));
                }
            }
            for (k, l) in lines_a[ai].iter().enumerate() {
                let extra = if k > 0 { 1 } else { 0 };
                run.push(format!("{}{}", indent(&unit_base, level + extra), l));
            }
        }
        if matches!(it.kind, ItemKind::Open(_) | ItemKind::BoxOpen(_)) {
            depth += 1;
        }
    }
    let tail_anchor = match last_kept {
        Some(oi) => Anchor::After(oi),
        None => Anchor::After(usize::MAX),
    };
    flush(&mut run, tail_anchor, &mut edits)?;
    edits.sort_by_key(|e| (e.range.start, e.range.end));
    for w in edits.windows(2) {
        if w[1].range.start < w[0].range.end {
            return None;
        }
    }
    Some(edits)
}

/// The comment and blank lines in front of a statement (without the statement's own indent).
fn trivia_lines(cst: &Cst, node: NodeId) -> Vec<String> {
    let span = cst.node_span_with_trivia(node);
    let own = cst.node_span(node);
    let t = cst.text_of(span.start..own.start.max(span.start));
    let mut parts: Vec<&str> = t.split('\n').collect();
    parts.pop();
    parts.iter().map(|l| l.trim_end_matches('\r').to_owned()).collect()
}

/// The indentation unit: the first statement's indent, or four spaces.
fn base_indent(b: &Sequence, cst: &Cst) -> String {
    let first = b.items.iter().find_map(|it| it.node);
    match first {
        Some(n) => {
            let i = cst.indent_of(n);
            if i.is_empty() { "    ".to_owned() } else { i.to_owned() }
        }
        None => "    ".to_owned(),
    }
}

fn indent(unit: &str, level: usize) -> String {
    unit.repeat(level + 1)
}

/// The edit that inserts `lines` at `anchor`.
fn insertion(b: &Sequence, cst: &Cst, anchor: Anchor, lines: &[String]) -> Option<TextEdit> {
    let text = &cst.text;
    let eol = cst.eol();
    match anchor {
        Anchor::Before(oi) => {
            let node = b.items[oi].node?;
            let span = cst.node_span_with_trivia(node);
            if !starts_line(text, cst.node_span(node).start) {
                return None;
            }
            let at = span.start;
            let mut s = String::new();
            for l in lines {
                s.push_str(l);
                s.push_str(eol);
            }
            Some(TextEdit { range: at..at, new_text: s })
        }
        Anchor::After(oi) => {
            let end = match b.items.get(oi) {
                Some(Item { node: Some(_), span, .. }) => span.end,
                _ => b.header.end,
            };
            if !ends_line(text, end) {
                return None;
            }
            let joined = lines.join(eol);
            match text[end..].find('\n') {
                Some(i) => {
                    let at = end + i + 1;
                    Some(TextEdit { range: at..at, new_text: format!("{joined}{eol}") })
                }
                None => {
                    let at = text.len();
                    Some(TextEdit { range: at..at, new_text: format!("{eol}{joined}") })
                }
            }
        }
    }
}
