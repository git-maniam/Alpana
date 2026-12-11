//! The planner's `members` edit: rewrite the `{ }` body of a class, or create one.
//!
//! Colon-form members (`A : +x`) are rewritten into the block (their lines are deleted).
//! Annotations written inside the block stay there; the ones on the class line or in their own
//! statement are not touched.

use super::lex::fmt_id;
use super::model::{Class, SrcKind};
use super::plan::{edit, Cx};
use alp_mermaid_common::diag::TextEdit;

/// `{`, the lines one level deeper than `indent`, and `}`.
fn block_text(cx: &Cx<'_>, indent: &str, lines: &[String]) -> String {
    let eol = cx.eol();
    let mut s = String::from("{");
    for l in lines {
        s.push_str(&format!("{eol}{indent}    {l}"));
    }
    s.push_str(&format!("{eol}{indent}}}"));
    s
}

pub(super) fn members(cx: &Cx<'_>, c: &Class, a: &Class) -> Option<Vec<TextEdit>> {
    let in_block: Vec<String> = c
        .sp
        .ann
        .iter()
        .zip(&c.annotations)
        .filter(|(s, _)| s.kind == SrcKind::Block)
        .map(|(_, a)| format!("<<{a}>>"))
        .chain(a.members.iter().cloned())
        .collect();
    let colon: Vec<_> = c
        .sp
        .mem
        .iter()
        .filter(|s| s.kind == SrcKind::Colon)
        .map(|s| cx.lines_of(&s.stmt))
        .collect();
    let mut out = Vec::new();
    match (&c.sp.block, &c.sp.decl) {
        (Some(b), Some(d)) => {
            let indent = cx.indent_at(d.start).to_owned();
            if in_block.is_empty() {
                let start = cx.text[..b.start].trim_end().len();
                out.push(edit(start..b.end, ""));
            } else {
                out.push(edit(b.clone(), block_text(cx, &indent, &in_block)));
            }
        }
        (None, Some(d)) => {
            if !a.members.is_empty() {
                let indent = cx.indent_at(d.start).to_owned();
                out.push(edit(d.end..d.end, format!(" {}", block_text(cx, &indent, &in_block))));
            }
        }
        (None, None) => {
            // Only colon lines declare the class: the first becomes the whole declaration.
            let first = c.sp.mem.first()?;
            if c.sp.mem.iter().any(|s| s.kind != SrcKind::Colon) {
                return None;
            }
            if !a.members.is_empty() {
                let indent = cx.indent_at(first.stmt.start).to_owned();
                let text = format!("class {} {}", fmt_id(&c.id), block_text(cx, &indent, &in_block));
                let first_lines = cx.lines_of(&first.stmt);
                let eol = cx.eol();
                out.push(edit(first_lines.start + indent.len()..first_lines.end, format!("{text}{eol}")));
                for r in colon.iter().skip(1) {
                    out.push(edit(r.clone(), ""));
                }
                return Some(out);
            }
        }
        _ => return None,
    }
    for r in colon {
        out.push(edit(r, ""));
    }
    (!out.is_empty()).then_some(out)
}
