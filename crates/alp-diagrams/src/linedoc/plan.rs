//! Minimal text edits for the line-oriented kinds: only the affected lines change.

use super::{Entry, Grammar, LineItem, LineModel};
use alp_core::model::{DiagramModel, ModelCommand, SerializeStyle};
use alp_core::plan_check::checked_plan;
use alp_core::ElementId;
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::TextEdit;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Above this many statements the planner gives up (regeneration is used instead).
const MAX_STATEMENTS: usize = 3000;

pub(super) fn plan<G: Grammar>(
    before: &dyn DiagramModel,
    cst: &Cst,
    cmd: &ModelCommand,
    canonical_of: &dyn Fn(&str) -> Option<String>,
) -> Option<Vec<TextEdit>> {
    let b = before.as_any().downcast_ref::<LineModel<G>>()?;
    if b.entries.len() > MAX_STATEMENTS {
        return None;
    }
    let mut after = b.clone();
    after.apply(cmd).ok()?;
    let expected = after.serialize(&SerializeStyle::default());
    let edits = diff::<G>(b, &after, &cst.text)?;
    if edits.is_empty() {
        return None;
    }
    checked_plan(&cst.text, edits, &expected, canonical_of)
}

/// Longest common subsequence of two id lists, as the set of ids kept in place.
fn lcs(a: &[ElementId], b: &[ElementId]) -> HashSet<ElementId> {
    let (n, m) = (a.len(), b.len());
    let mut t = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i][j] = if a[i] == b[j] {
                t[i + 1][j + 1] + 1
            } else {
                t[i + 1][j].max(t[i][j + 1])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut keep = HashSet::new();
    while i < n && j < m {
        if a[i] == b[j] {
            keep.insert(a[i]);
            i += 1;
            j += 1;
        } else if t[i + 1][j] >= t[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    keep
}

/// Start of the line containing `span.start` and end of its text (newline excluded).
fn line_text_range(e: &Entry<impl LineItem>) -> (usize, usize) {
    (e.span.start, e.span.end)
}

/// End of the line including its newline.
fn line_full_end(src: &str, text_end: usize) -> usize {
    match src[text_end..].find('\n') {
        Some(r) => text_end + r + 1,
        None => src.len(),
    }
}

fn indent_text<G: Grammar>(src: &str, e: &Entry<G::Item>) -> String {
    let (s, t) = line_text_range(e);
    src[s..s + G::prefix(&src[s..t]).0].to_owned()
}

fn diff<G: Grammar>(b: &LineModel<G>, a: &LineModel<G>, src: &str) -> Option<Vec<TextEdit>> {
    let bids: Vec<ElementId> = b.entries.iter().map(|e| e.id).collect();
    let aids: Vec<ElementId> = a.entries.iter().map(|e| e.id).collect();
    let keep = lcs(&bids, &aids);
    let b_by_id: HashMap<ElementId, &Entry<G::Item>> =
        b.entries.iter().map(|e| (e.id, e)).collect();

    // Unit of indentation in this file, from the deepest-known statement; default 4.
    let step = b
        .entries
        .iter()
        .skip(1)
        .find(|e| e.depth == 0 && !e.span.is_empty())
        .map(|e| indent_text::<G>(src, e).len())
        .filter(|n| *n > 0)
        .unwrap_or(4);
    let base: String = b
        .entries
        .iter()
        .skip(1)
        .find(|e| e.depth == 0 && !e.span.is_empty())
        .map(|e| indent_text::<G>(src, e))
        .unwrap_or_else(|| " ".repeat(step));
    let indent_for = |depth: usize| -> String {
        let mut s = base.clone();
        for _ in 0..depth {
            s.push_str(&" ".repeat(step));
        }
        s
    };

    let mut replaces: Vec<TextEdit> = Vec::new();
    let mut inserts: BTreeMap<usize, String> = BTreeMap::new();
    let ends_with_newline = src.ends_with('\n');

    // Removed or moved statements: delete their lines.
    for e in &b.entries {
        if keep.contains(&e.id) || e.item.is_header() {
            continue;
        }
        if e.span.is_empty() {
            return None;
        }
        let (s, t) = line_text_range(e);
        replaces.push(TextEdit {
            range: s..line_full_end(src, t),
            new_text: String::new(),
        });
    }

    // Statements kept in place but changed.
    for e in &a.entries {
        if !keep.contains(&e.id) {
            continue;
        }
        let old = b_by_id.get(&e.id)?;
        if old.item == e.item && (old.depth == e.depth || e.item.is_header()) {
            continue;
        }
        if old.span.is_empty() {
            return None;
        }
        let (s, t) = line_text_range(old);
        let text = if e.item.is_header() {
            let ind: String = indent_text::<G>(src, old);
            format!("{ind}{}", e.item.format())
        } else if old.depth == e.depth {
            format!("{}{}", indent_text::<G>(src, old), e.item.format())
        } else {
            format!(
                "{}{}",
                indent_for(e.depth - usize::from(e.item.outdent() && e.depth > 0)),
                e.item.format()
            )
        };
        replaces.push(TextEdit {
            range: s..t,
            new_text: text,
        });
    }

    // New or moved statements: insert after the closest earlier statement that stays.
    let mut anchor: Option<ElementId> = None;
    let mut pending: Vec<String> = Vec::new();
    let flush = |anchor: Option<ElementId>,
                 pending: &mut Vec<String>,
                 inserts: &mut BTreeMap<usize, String>|
     -> Option<()> {
        if pending.is_empty() {
            return Some(());
        }
        let anchor_entry = match anchor {
            Some(id) => b_by_id.get(&id).copied()?,
            None => &b.entries[0],
        };
        if anchor_entry.span.is_empty() {
            return None;
        }
        let (_, t) = line_text_range(anchor_entry);
        let full = line_full_end(src, t);
        let joined = pending.join("\n");
        let (pos, text) = if full == src.len() && !ends_with_newline {
            (src.len(), format!("\n{joined}"))
        } else {
            (full, format!("{joined}\n"))
        };
        inserts.entry(pos).or_default().push_str(&text);
        pending.clear();
        Some(())
    };
    for e in &a.entries {
        if keep.contains(&e.id) {
            flush(anchor, &mut pending, &mut inserts)?;
            anchor = Some(e.id);
            continue;
        }
        pending.push(format!(
            "{}{}",
            indent_for(e.depth - usize::from(e.item.outdent() && e.depth > 0)),
            e.item.format()
        ));
    }
    flush(anchor, &mut pending, &mut inserts)?;

    // Fold each insertion into an edit that starts at the same offset, if any.
    let mut out = Vec::new();
    for (pos, text) in inserts {
        if let Some(r) = replaces.iter_mut().find(|r| r.range.start == pos) {
            r.new_text = format!("{text}{}", r.new_text);
        } else {
            out.push(TextEdit {
                range: pos..pos,
                new_text: text,
            });
        }
    }
    out.extend(replaces);
    Some(out)
}
