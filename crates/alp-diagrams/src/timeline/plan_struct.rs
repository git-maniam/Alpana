//! Planning of structure edits: adding, removing and moving sections, periods and events.
//!
//! A section and a period are cut and written again as whole line blocks; an event is cut and
//! written again as text on its line or as a continuation line. Only the cut text and the
//! insertion point change; every other line stays as written.

use super::model::{Loc, Period};
use super::plan::{replace, Cx};
use alp_core::model::ModelCommand;
use alp_core::ElementId;
use alp_mermaid_common::diag::{Span, TextEdit};
use std::collections::HashSet;

/// The edits for an add, remove, reorder or reparent; `None` for anything else.
pub(super) fn structure(cx: &Cx<'_>, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
    match cmd {
        ModelCommand::AddElement { .. } => add(cx),
        ModelCommand::RemoveElements { ids, .. } => remove(cx, ids),
        ModelCommand::Reorder { id, .. } => moved(cx, *id),
        ModelCommand::Reparent { ids, .. } if ids.len() == 1 => moved(cx, ids[0]),
        _ => None,
    }
}

fn new_loc(cx: &Cx<'_>) -> Option<(ElementId, Loc)> {
    let old: HashSet<ElementId> = cx.m.ids().into_iter().collect();
    let eid = cx.after.ids().into_iter().find(|e| !old.contains(e))?;
    Some((eid, cx.after.locate(eid)?))
}

fn add(cx: &Cx<'_>) -> Option<Vec<TextEdit>> {
    let (_, loc) = new_loc(cx)?;
    match loc {
        Loc::Section(si) => {
            let s = cx.after.sections.get(si)?;
            let line = format!("{}section {}", cx.section_indent(), s.name);
            Some(vec![match cx.m.sections.get(si) {
                Some(next) => cx.insert_before(next.spans.line.start, &line),
                None => cx.insert_after(cx.m.last_end, &line),
            }])
        }
        Loc::Period(g, pi) => {
            let p = cx.after.period(g, pi)?;
            let line = format!("{}{}", cx.period_indent(g, None), p.text);
            Some(vec![period_insert(cx, g, pi, None, &line)])
        }
        Loc::Event(g, pi, ei) => {
            let p = cx.after.period(g, pi)?;
            let text = p.events.get(ei)?.text.clone();
            let before = p.events.get(ei + 1).map(|e| e.eid);
            let dest = cx.m.period(g, pi)?;
            Some(vec![event_insert(cx, dest, before, &text)?])
        }
    }
}

/// Where a period goes: before the period `after.periods(g)[pi + 1]` (as located in the old
/// model), else at the end of group `g`, ignoring `skip`.
fn period_insert(
    cx: &Cx<'_>,
    g: Option<usize>,
    pi: usize,
    skip: Option<ElementId>,
    text: &str,
) -> TextEdit {
    let next = cx
        .after
        .periods(g)
        .get(pi + 1)
        .and_then(|p| cx.m.period_loc(p.eid))
        .and_then(|(ng, ni)| cx.m.period(ng, ni));
    if let Some(n) = next {
        return cx.insert_before(n.spans.line.start, text.trim_end_matches(['\r', '\n']));
    }
    let last = cx.m.periods(g).iter().rev().find(|p| Some(p.eid) != skip);
    match (last, g) {
        (Some(p), _) => cx.insert_after(p.spans.block.end, text.trim_end_matches(['\r', '\n'])),
        (None, Some(si)) => match cx.m.sections.get(si) {
            Some(s) => cx.insert_after(s.spans.line.end, text.trim_end_matches(['\r', '\n'])),
            None => cx.insert_after(cx.m.last_end, text.trim_end_matches(['\r', '\n'])),
        },
        (None, None) => match cx.m.sections.first() {
            Some(s) => cx.insert_before(s.spans.line.start, text.trim_end_matches(['\r', '\n'])),
            None => cx.insert_after(cx.m.last_end, text.trim_end_matches(['\r', '\n'])),
        },
    }
}

/// An event written into period `dest` (as in the old model) before the event `before`, or last.
fn event_insert(
    cx: &Cx<'_>,
    dest: &Period,
    before: Option<ElementId>,
    text: &str,
) -> Option<TextEdit> {
    let target = before.and_then(|b| dest.events.iter().find(|e| e.eid == b));
    if let Some(f) = target {
        let line_start = f.spans.line.start;
        return Some(if f.spans.sole {
            let indent = cx.text.get(line_start..)?;
            let ws = indent.len() - indent.trim_start_matches([' ', '\t']).len();
            let ind = cx.text.get(line_start..line_start + ws)?;
            cx.insert_before(line_start, &format!("{ind}: {text}"))
        } else {
            replace(&(f.spans.colon..f.spans.colon), format!(": {text} "))
        });
    }
    if dest.events.is_empty() && !dest.spans.hash_comment {
        let at = dest.spans.text.end;
        return Some(replace(&(at..at), format!(" : {text}")));
    }
    let ind = continuation_indent(cx, dest);
    Some(cx.insert_after(dest.spans.block.end, &format!("{ind}: {text}")))
}

/// The indentation of a new continuation line under `p`.
fn continuation_indent(cx: &Cx<'_>, p: &Period) -> String {
    for e in p.events.iter().rev() {
        if e.spans.line != p.spans.line {
            let l = cx.slice(&e.spans.line);
            let ws = l.len() - l.trim_start_matches([' ', '\t']).len();
            return l[..ws].to_owned();
        }
    }
    cx.slice(&p.spans.indent).to_owned() + &cx.unit()
}

fn remove(cx: &Cx<'_>, ids: &[ElementId]) -> Option<Vec<TextEdit>> {
    let gone: HashSet<ElementId> = ids.iter().copied().collect();
    let mut spans: Vec<Span> = Vec::new();
    let mut edits: Vec<TextEdit> = Vec::new();
    for id in ids {
        match cx.m.locate(*id)? {
            Loc::Section(si) => spans.push(cx.m.sections.get(si)?.spans.block.clone()),
            Loc::Period(g, pi) => {
                if section_gone(cx, g, &gone) {
                    continue;
                }
                let p = cx.m.period(g, pi)?;
                if p.spans.scattered {
                    return None;
                }
                spans.push(p.spans.block.clone());
            }
            Loc::Event(g, pi, ei) => {
                let p = cx.m.period(g, pi)?;
                if gone.contains(&p.eid) || section_gone(cx, g, &gone) {
                    continue;
                }
                edits.push(event_removal(cx, p, ei)?);
            }
        }
    }
    spans.sort_by_key(|s| (s.start, std::cmp::Reverse(s.end)));
    let mut merged: Vec<Span> = Vec::new();
    for s in spans {
        match merged.last_mut() {
            Some(last) if s.start <= last.end => last.end = last.end.max(s.end),
            _ => merged.push(s),
        }
    }
    edits.extend(merged.iter().map(|s| cx.delete_span(s)));
    Some(edits)
}

fn section_gone(cx: &Cx<'_>, g: Option<usize>, gone: &HashSet<ElementId>) -> bool {
    g.and_then(|si| cx.m.sections.get(si))
        .is_some_and(|s| gone.contains(&s.eid))
}

/// The edit that deletes event `ei` of `p`.
fn event_removal(cx: &Cx<'_>, p: &Period, ei: usize) -> Option<TextEdit> {
    let e = p.events.get(ei)?;
    let s = &e.spans;
    if s.sole {
        return Some(cx.delete_span(&s.line));
    }
    Some(match s.next_colon {
        Some(next) => replace(&(s.colon..next), ""),
        None => replace(&(s.prev_end..s.text.end), ""),
    })
}

/// A move: the element is cut where it was and written again at its new place.
fn moved(cx: &Cx<'_>, id: ElementId) -> Option<Vec<TextEdit>> {
    match (cx.m.locate(id)?, cx.after.locate(id)?) {
        (Loc::Section(a), Loc::Section(b)) => move_section(cx, a, b),
        (Loc::Period(g, pi), Loc::Period(g2, pi2)) => move_period(cx, id, (g, pi), (g2, pi2)),
        (Loc::Event(g, pi, ei), Loc::Event(g2, pi2, ei2)) => {
            move_event(cx, (g, pi, ei), (g2, pi2, ei2))
        }
        _ => None,
    }
}

fn cut_text(cx: &Cx<'_>, span: &Span) -> String {
    let mut s = cx.slice(span).to_owned();
    if !s.ends_with('\n') {
        s.push_str(cx.eol);
    }
    s
}

/// `text` inserted at `at` as whole lines (a missing final line break is added first).
fn paste(cx: &Cx<'_>, at: usize, text: String) -> TextEdit {
    if at == 0 || cx.ends_with_newline(at) {
        replace(&(at..at), text)
    } else {
        replace(
            &(at..at),
            format!("{}{}", cx.eol, text.trim_end_matches(['\r', '\n'])),
        )
    }
}

fn move_section(cx: &Cx<'_>, from: usize, to: usize) -> Option<Vec<TextEdit>> {
    if from == to {
        return Some(Vec::new());
    }
    let block = cx.m.sections.get(from)?.spans.block.clone();
    let moved = cut_text(cx, &block);
    let next = cx.after.sections.get(to + 1).map(|s| s.eid);
    let at = match next.and_then(|e| cx.m.locate(e)) {
        Some(Loc::Section(i)) => cx.m.sections.get(i)?.spans.line.start,
        _ => {
            let eid = cx.m.sections.get(from)?.eid;
            cx.m.sections
                .iter()
                .rev()
                .find(|s| s.eid != eid)?
                .spans
                .block
                .end
        }
    };
    Some(vec![cx.delete_span(&block), paste(cx, at, moved)])
}

fn move_period(
    cx: &Cx<'_>,
    id: ElementId,
    from: (Option<usize>, usize),
    to: (Option<usize>, usize),
) -> Option<Vec<TextEdit>> {
    if from == to {
        return Some(Vec::new());
    }
    let p = cx.m.period(from.0, from.1)?;
    if p.spans.scattered {
        return None;
    }
    let old_indent = cx.slice(&p.spans.indent).to_owned();
    let new_indent = cx.period_indent(to.0, Some(id));
    let cut = cut_text(cx, &p.spans.block);
    let mut moved = String::new();
    for line in cut.split_inclusive('\n') {
        match line.strip_prefix(old_indent.as_str()) {
            Some(rest) => {
                moved.push_str(&new_indent);
                moved.push_str(rest);
            }
            None => moved.push_str(line),
        }
    }
    let next = cx
        .after
        .periods(to.0)
        .get(to.1 + 1)
        .and_then(|n| cx.m.period_loc(n.eid))
        .and_then(|(g, i)| cx.m.period(g, i));
    let at = match next {
        Some(n) => n.spans.line.start,
        None => match cx.m.periods(to.0).iter().rev().find(|q| q.eid != id) {
            Some(last) => last.spans.block.end,
            None => match to.0 {
                Some(si) => cx.m.sections.get(si)?.spans.line.end,
                None => match cx.m.sections.first() {
                    Some(s) => s.spans.line.start,
                    None => cx.m.last_end,
                },
            },
        },
    };
    Some(vec![cx.delete_span(&p.spans.block), paste(cx, at, moved)])
}

fn move_event(
    cx: &Cx<'_>,
    from: (Option<usize>, usize, usize),
    to: (Option<usize>, usize, usize),
) -> Option<Vec<TextEdit>> {
    if from == to {
        return Some(Vec::new());
    }
    let src = cx.m.period(from.0, from.1)?;
    let text = src.events.get(from.2)?.text.clone();
    let dest_after = cx.after.period(to.0, to.1)?;
    let before = dest_after.events.get(to.2 + 1).map(|e| e.eid);
    let dest = cx.m.period_loc(dest_after.eid).and_then(|(g, i)| cx.m.period(g, i))?;
    let insert = event_insert(cx, dest, before, &text)?;
    Some(vec![event_removal(cx, src, from.2)?, insert])
}
