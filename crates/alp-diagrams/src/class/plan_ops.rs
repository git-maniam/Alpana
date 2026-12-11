//! The planner's structural edits: add, connect, reconnect and remove.

use super::lex::fmt_id;
use super::model::{ClassDiagram, SrcKind};
use super::plan::{edit, Cx};
use super::serialize::{class_lines, namespace_header, note_text, relation_text};
use alp_core::model::EdgeEnd;
use alp_core::ElementId;
use alp_mermaid_common::diag::TextEdit;
use std::ops::Range;

/// `lines` with Mermaid's four-space indentation per level.
fn lines_of_class(c: &super::model::Class, level: usize) -> Vec<String> {
    let mut out = Vec::new();
    class_lines(c, level, &mut |l, t| out.push(format!("{}{t}", "    ".repeat(l))));
    out
}

/// Insert statements at the end of `namespace`, or of the document.
fn insert_in(cx: &Cx<'_>, namespace: Option<&str>, lines: &[String]) -> Option<Vec<TextEdit>> {
    match namespace {
        Some(id) => {
            let ns = cx.before.namespace(id)?;
            let close = ns.sp.stmt.end.checked_sub(1)?;
            let at = cx.line_start(close);
            let indent = format!("{}    ", cx.indent_at(ns.sp.name.start));
            let eol = cx.eol();
            let body: Vec<String> = lines.iter().map(|l| format!("{indent}{l}{eol}")).collect();
            Some(vec![edit(at..at, body.concat())])
        }
        None => {
            let end = cx.doc_end();
            let indent = cx.top_indent(end);
            Some(vec![cx.insert_after(end.saturating_sub(1), &indent, lines)])
        }
    }
}

pub(super) fn add(cx: &Cx<'_>) -> Option<Vec<TextEdit>> {
    let (b, a) = (cx.before, cx.after);
    let new_ns: Vec<_> = a.namespaces.iter().filter(|n| b.namespace_by_eid(n.eid).is_none()).collect();
    let new_classes: Vec<_> = a.classes.iter().filter(|c| b.class_by_eid(c.eid).is_none()).collect();
    let new_notes: Vec<_> = a.notes.iter().filter(|n| b.note_by_eid(n.eid).is_none()).collect();
    match (new_ns.as_slice(), new_classes.as_slice(), new_notes.as_slice()) {
        ([], [c], []) => insert_in(cx, c.namespace.as_deref(), &lines_of_class(c, 0)),
        ([], [], [n]) => insert_in(cx, n.namespace.as_deref(), &[note_text(n)]),
        ([ns], [c], []) if c.namespace.as_deref() == Some(ns.id.as_str()) => {
            let mut lines = vec![namespace_header(ns)];
            lines.extend(lines_of_class(c, 1));
            lines.push("}".to_owned());
            insert_in(cx, ns.parent.as_deref(), &lines)
        }
        _ => None,
    }
}

pub(super) fn connect(cx: &Cx<'_>) -> Option<Vec<TextEdit>> {
    let (b, a) = (cx.before, cx.after);
    if a.relations.len() == b.relations.len() + 1 {
        let r = a.relations.last()?;
        let text = [relation_text(r)];
        return Some(match b.relations.last() {
            Some(last) => {
                let indent = cx.indent_at(last.sp.stmt.start).to_owned();
                vec![cx.insert_after(last.sp.stmt.end.saturating_sub(1), &indent, &text)]
            }
            None => {
                let end = cx.doc_end();
                let indent = cx.top_indent(end);
                vec![cx.insert_after(end.saturating_sub(1), &indent, &text)]
            }
        });
    }
    // A note tied to a class.
    let (n, m) = b
        .notes
        .iter()
        .find_map(|n| a.note_by_eid(n.eid).filter(|m| m.target != n.target).map(|m| (n, m)))?;
    let target = m.target.as_deref()?;
    Some(vec![match &n.sp.target {
        Some(sp) => edit(sp.clone(), fmt_id(target)),
        None => {
            let at = n.sp.stmt.start + "note".len();
            edit(at..at, format!(" for {}", fmt_id(target)))
        }
    }])
}

pub(super) fn reconnect(cx: &Cx<'_>, edge: ElementId, end: EdgeEnd, to: ElementId) -> Option<Vec<TextEdit>> {
    let r = cx.before.relation_by_eid(edge)?;
    let class = cx.after.class_by_eid(to)?;
    let span = match end {
        EdgeEnd::From => r.sp.from.clone(),
        EdgeEnd::To => r.sp.to.clone(),
    };
    Some(vec![edit(span, fmt_id(&class.id))])
}

/// Merge overlapping or touching ranges.
fn merged(mut v: Vec<Range<usize>>) -> Vec<Range<usize>> {
    v.sort_by_key(|r| (r.start, r.end));
    let mut out: Vec<Range<usize>> = Vec::new();
    for r in v {
        match out.last_mut() {
            Some(l) if r.start <= l.end => l.end = l.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

fn gone_classes<'a>(b: &'a ClassDiagram, a: &ClassDiagram) -> Vec<&'a super::model::Class> {
    b.classes.iter().filter(|c| a.class_by_eid(c.eid).is_none()).collect()
}

pub(super) fn remove(cx: &Cx<'_>, ids: &[ElementId]) -> Option<Vec<TextEdit>> {
    let (b, a) = (cx.before, cx.after);
    let mut del: Vec<Range<usize>> = Vec::new();
    let gone = gone_classes(b, a);
    let gone_ids: Vec<&str> = gone.iter().map(|c| c.id.as_str()).collect();
    for c in &gone {
        if let Some(d) = &c.sp.decl {
            del.push(cx.lines_of(d));
        }
        for s in c.sp.mem.iter().chain(&c.sp.ann) {
            if matches!(s.kind, SrcKind::Colon | SrcKind::Standalone) {
                del.push(cx.lines_of(&s.stmt));
            }
        }
    }
    for n in b.namespaces.iter().filter(|n| a.namespace_by_eid(n.eid).is_none()) {
        del.push(cx.lines_of(&n.sp.stmt));
    }
    for r in b.relations.iter().filter(|r| a.relation_by_eid(r.eid).is_none()) {
        del.push(cx.lines_of(&r.sp.stmt));
    }
    for n in b.notes.iter().filter(|n| a.note_by_eid(n.eid).is_none()) {
        del.push(cx.lines_of(&n.sp.stmt));
    }
    for i in b.interactions.iter().filter(|i| gone_ids.contains(&i.target.as_str())) {
        del.push(cx.lines_of(&i.stmt));
    }
    for s in b.styles.iter().filter(|s| gone_ids.contains(&s.target.as_str())) {
        del.push(cx.lines_of(&s.stmt));
    }
    for cc in &b.css_classes {
        let hit = cc.targets.iter().filter(|t| gone_ids.contains(&t.as_str())).count();
        match hit {
            0 => {}
            n if n == cc.targets.len() => del.push(cx.lines_of(&cc.stmt)),
            _ => return None,
        }
    }
    let _ = ids;
    let edits: Vec<TextEdit> = merged(del).into_iter().map(|r| edit(r, "")).collect();
    (!edits.is_empty()).then_some(edits)
}
