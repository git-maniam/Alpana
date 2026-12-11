//! Minimal text edits for GitGraph commands (`DiagramKind::plan_edits`, spec §10.3).
//!
//! One planner serves every command: apply the command to a copy of the model, then compare the
//! statement lists. Statements keep their `origin` (their index in the parsed text), so the
//! difference is exact: statements that no longer exist are deleted with their line, new ones
//! (and moved ones, written afresh) are inserted as lines before the next statement that stayed,
//! and a statement whose attributes changed gets token-level edits. Everything else is
//! byte-identical. The result is verified by [`checked_plan`]: the edited text must re-parse to
//! the canonical text of the model after the command, else the engine regenerates the body.

use super::model::{Body, Cmd, GitGraph, Stmt};
use super::parser;
use super::serialize::{cmd_text, stmt_lines};
use super::syntax::{name_text, quoted};
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, ModelCommand, SerializeStyle};
use alp_core::plan_check::checked_plan;
use alp_core::ParseInput;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::TextEdit;
use alp_mermaid_common::preamble::parse_preamble;
use std::collections::{BTreeMap, HashSet};

/// Entry point used by the `DiagramKind` implementation.
pub fn plan(before: &dyn DiagramModel, cst: &Cst, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
    let b = before.as_any().downcast_ref::<GitGraph>()?;
    let mut after = b.clone();
    after.apply(cmd).ok()?;
    let expected = after.serialize(&SerializeStyle::default());
    let edits = diff(b, &after, &cst.text, cst.eol())?;
    if edits.is_empty() {
        return None;
    }
    checked_plan(&cst.text, edits, &expected, canonical_of)
}

/// The canonical body of `text`, or `None` when it has errors or no model.
pub(super) fn canonical_of(text: &str) -> Option<String> {
    let pre = parse_preamble(text);
    let fm = pre
        .frontmatter
        .as_ref()
        .map_or(serde_json::Value::Null, |f| f.config.clone());
    let site = serde_json::Value::Null;
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &fm,
            directives: &pre.directive_config,
            site: &site,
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

/// Indices (into `seq`) of a longest strictly increasing subsequence of the `Some` values.
fn longest_increasing(seq: &[Option<usize>]) -> HashSet<usize> {
    let mut tails: Vec<usize> = Vec::new(); // indices into seq
    let mut prev: Vec<Option<usize>> = vec![None; seq.len()];
    for (i, v) in seq.iter().enumerate() {
        let Some(v) = v else { continue };
        let pos = tails.partition_point(|t| seq[*t].is_some_and(|x| x < *v));
        if pos > 0 {
            prev[i] = Some(tails[pos - 1]);
        }
        if pos == tails.len() {
            tails.push(i);
        } else {
            tails[pos] = i;
        }
    }
    let mut out = HashSet::new();
    let mut cur = tails.last().copied();
    while let Some(i) = cur {
        out.insert(i);
        cur = prev[i];
    }
    out
}

/// The byte range of the line of `s` (line start to the start of the next line) when the
/// statement is alone on it (a trailing comment belongs to it).
fn own_line(text: &str, s: &Stmt) -> Option<(usize, usize)> {
    let start = text[..s.span.start].rfind('\n').map_or(0, |i| i + 1);
    if !text[start..s.span.start].bytes().all(|b| matches!(b, b' ' | b'\t')) {
        return None;
    }
    let line_end = text[s.span.end..].find('\n').map_or(text.len(), |i| s.span.end + i);
    let rest = text[s.span.end..line_end].trim();
    if !(rest.is_empty() || rest.starts_with("%%")) {
        return None;
    }
    Some((start, (line_end + 1).min(text.len())))
}

/// Where a line inserted before statement `o` goes: its line start, moved above the comment
/// lines that sit directly on top of it.
fn anchor_start(b: &GitGraph, text: &str, o: usize) -> Option<usize> {
    let (mut start, _) = own_line(text, &b.stmts[o])?;
    let mut j = o;
    while j > 0 {
        let prev = &b.stmts[j - 1];
        if !matches!(prev.body, Body::Comment(_)) {
            break;
        }
        let Some((ps, pe)) = own_line(text, prev) else { break };
        if pe != start {
            break;
        }
        start = ps;
        j -= 1;
    }
    Some(start)
}

fn indent_of(text: &str, at: usize) -> &str {
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let n = text[start..]
        .bytes()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    &text[start..start + n]
}

/// The text of a statement that is written again: the original when it did not change.
fn rewritten(b: &GitGraph, text: &str, s: &Stmt) -> Vec<String> {
    if let Some(o) = s.origin {
        let old = &b.stmts[o];
        if old.body == s.body && old.trail == s.trail && !matches!(s.body, Body::Meta(_)) {
            return vec![text[old.span.start..old.span.end].to_owned()
                + &old
                    .trail
                    .as_ref()
                    .map_or(String::new(), |t| format!("  {t}"))];
        }
    }
    stmt_lines(s)
}

fn diff(b: &GitGraph, a: &GitGraph, text: &str, eol: &str) -> Option<Vec<TextEdit>> {
    let mut edits: Vec<TextEdit> = Vec::new();
    if a.header != b.header && a.header.text() != text.get(b.header.span.clone())? {
        edits.push(TextEdit {
            range: b.header.span.clone(),
            new_text: a.header.text(),
        });
    }
    let seq: Vec<Option<usize>> = a.stmts.iter().map(|s| s.origin).collect();
    let stay = longest_increasing(&seq);
    let kept: HashSet<usize> = stay.iter().filter_map(|i| seq[*i]).collect();
    // Deleted and moved statements leave their lines.
    for (o, s) in b.stmts.iter().enumerate() {
        if kept.contains(&o) {
            continue;
        }
        if !matches!(s.body, Body::Cmd(_)) {
            return None;
        }
        let (from, to) = own_line(text, s)?;
        edits.push(TextEdit {
            range: from..to,
            new_text: String::new(),
        });
    }
    // Statements that stayed but changed.
    for i in &stay {
        let (new, o) = (&a.stmts[*i], seq[*i]?);
        let old = &b.stmts[o];
        if new.body != old.body {
            edits.extend(stmt_edits(text, old, new)?);
        }
        if new.trail != old.trail {
            return None;
        }
    }
    // New and moved statements become lines before the next statement that stayed.
    let mut groups: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    let mut at_end: Vec<String> = Vec::new();
    let mut indents: BTreeMap<usize, String> = BTreeMap::new();
    for (i, s) in a.stmts.iter().enumerate() {
        if stay.contains(&i) {
            continue;
        }
        if !matches!(s.body, Body::Cmd(_)) {
            return None;
        }
        let lines = rewritten(b, text, s);
        let anchor = (i + 1..a.stmts.len()).find(|j| stay.contains(j));
        match anchor.and_then(|j| seq[j]) {
            Some(o) => {
                let pos = anchor_start(b, text, o)?;
                indents
                    .entry(pos)
                    .or_insert_with(|| indent_of(text, b.stmts[o].span.start).to_owned());
                groups.entry(pos).or_default().extend(lines);
            }
            None => at_end.extend(lines),
        }
    }
    for (pos, lines) in groups {
        let pad = indents.get(&pos).cloned().unwrap_or_default();
        let mut s = String::new();
        for l in lines {
            s.push_str(&pad);
            s.push_str(&l);
            s.push_str(eol);
        }
        edits.push(TextEdit {
            range: pos..pos,
            new_text: s,
        });
    }
    if !at_end.is_empty() {
        let pad = b
            .stmts
            .iter()
            .rev()
            .find(|s| matches!(s.body, Body::Cmd(_)))
            .map_or_else(|| "    ".to_owned(), |s| indent_of(text, s.span.start).to_owned());
        let mut s = String::new();
        if !text.is_empty() && !text.ends_with('\n') {
            s.push_str(eol);
        }
        let joined: Vec<String> = at_end.iter().map(|l| format!("{pad}{l}")).collect();
        s.push_str(&joined.join(eol));
        if text.ends_with('\n') || text.is_empty() {
            s.push_str(eol);
        }
        edits.push(TextEdit {
            range: text.len()..text.len(),
            new_text: s,
        });
    }
    edits.sort_by_key(|e| (e.range.start, e.range.end));
    Some(edits)
}

/// Token-level edits that turn the statement `old` into `new` (same position in the text).
fn stmt_edits(text: &str, old: &Stmt, new: &Stmt) -> Option<Vec<TextEdit>> {
    let (Body::Cmd(oc), Body::Cmd(nc)) = (&old.body, &new.body) else {
        return Some(vec![TextEdit {
            range: old.span.clone(),
            new_text: stmt_lines(new).first()?.clone(),
        }]);
    };
    if oc.kw != nc.kw {
        return Some(vec![TextEdit {
            range: old.span.clone(),
            new_text: cmd_text(nc),
        }]);
    }
    Some(cmd_edits(text, oc, nc, old.span.end))
}

fn cmd_edits(text: &str, oc: &Cmd, nc: &Cmd, stmt_end: usize) -> Vec<TextEdit> {
    let mut edits = Vec::new();
    if let (Some(on), Some(nn)) = (&oc.name, &nc.name) {
        if on.text != nn.text {
            edits.push(TextEdit {
                range: on.span.clone(),
                new_text: name_text(&nn.text),
            });
        }
    }
    for oa in &oc.attrs {
        match nc.attrs.iter().find(|n| n.span == oa.span) {
            Some(na) if na.value != oa.value || na.quote != oa.quote => edits.push(TextEdit {
                range: oa.val_span.clone(),
                new_text: match na.quote {
                    Some(q) => quoted(&na.value, q),
                    None => na.value.clone(),
                },
            }),
            Some(_) => {}
            None => {
                let ws = text[..oa.span.start]
                    .bytes()
                    .rev()
                    .take_while(|b| matches!(b, b' ' | b'\t'))
                    .count();
                edits.push(TextEdit {
                    range: oa.span.start - ws..oa.span.end,
                    new_text: String::new(),
                });
            }
        }
    }
    let added: Vec<String> = nc
        .attrs
        .iter()
        .filter(|n| n.span.is_empty())
        .map(|n| format!(" {}", super::syntax::attr_text(n)))
        .collect();
    if !added.is_empty() {
        edits.push(TextEdit {
            range: stmt_end..stmt_end,
            new_text: added.concat(),
        });
    }
    edits
}
