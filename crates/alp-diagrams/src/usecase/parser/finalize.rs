//! The semantic pass: merge the statement drafts into a [`Usecase`].
//!
//! Repeated declarations of one id merge, and a conflict (kind, label, outline, boundary,
//! stereotype) is an error, as in Mermaid. An id met only in a relationship becomes an ellipse
//! use case. `Id@{ ... }` statements are folded into their targets.

use super::super::doc::Usecase;
use super::super::model::{
    Acc, Anim, BType, Boundary, EKind, Entity, IdRef, Json, Label, MetaAssign, Note, Occ,
    Relation, Shape,
};
use super::check::{boundary_meta, entity_meta, entity_rules, rel_meta, relation_rules, Seen};
use super::draft::{Drafts, Name};
use alp_mermaid_common::diag::{Severity, Span};
use alp_mermaid_common::Diagnostic;
use std::collections::{HashMap, HashSet};

fn err(diags: &mut Vec<Diagnostic>, span: Span, code: &'static str, msg: impl Into<String>) {
    diags.push(Diagnostic::new(Severity::Error, span, code, msg));
}

enum Ev {
    Decl(usize),
    Src(usize),
    Tgt(usize),
}

pub(super) fn finalize(d: Drafts, header: Span, diags: &mut Vec<Diagnostic>) -> Usecase {
    let mut u = Usecase::new();
    u.header_span = header;
    if let Some((dir, span)) = &d.direction {
        u.direction = Some(*dir);
        u.direction_stmt = Some(span.clone());
    }
    u.acc_title = d.acc_title.as_ref().map(|(t, s)| Acc {
        text: t.clone(),
        block: false,
        stmt: s.clone(),
    });
    u.acc_descr = d.acc_descr.as_ref().map(|(t, b, s)| Acc {
        text: t.clone(),
        block: *b,
        stmt: s.clone(),
    });
    let mut refs: Vec<IdRef> = Vec::new();
    containers(&d, &mut u, diags, &mut refs);
    entities(&d, &mut u, diags, &mut refs);
    relations(&d, &mut u, diags, &mut refs);
    assignments(&d, &mut u, diags, &mut refs);
    for n in &d.notes {
        refs.push(IdRef {
            id: n.target.clone(),
            span: n.target_span.clone(),
        });
        if !u.entities.contains_key(&n.target) {
            err(diags, n.target_span.clone(), "note-target", "A note belongs to an actor or a use case.");
            continue;
        }
        u.notes.push(Note {
            target: n.target.clone(),
            label: n.label.clone(),
            stmt: n.stmt.clone(),
            target_span: n.target_span.clone(),
            label_span: n.label_span.clone(),
            eid: alp_core::ElementId(0),
            ord: n.stmt.start as u64,
        });
    }
    u.class_defs = d.class_defs;
    for a in d.class_assigns {
        check_targets(&u, a.targets.iter(), &a.stmt, diags);
        u.class_assigns.push(a);
    }
    for s in d.styles {
        check_targets(&u, std::iter::once(&s.target), &s.stmt, diags);
        u.styles.push(s);
    }
    entity_rules(&u, diags);
    relation_rules(&u, diags);
    u.refs = refs;
    u.assign_ids();
    u
}

fn check_targets<'a>(
    u: &Usecase,
    targets: impl Iterator<Item = &'a String>,
    stmt: &Span,
    diags: &mut Vec<Diagnostic>,
) {
    for t in targets {
        if !u.id_taken(t) {
            err(diags, stmt.clone(), "unresolved-target", format!("`{t}` is not declared."));
        }
    }
}

/// Boundaries and JSON tables (they share the id space with entities).
fn containers(d: &Drafts, u: &mut Usecase, diags: &mut Vec<Diagnostic>, refs: &mut Vec<IdRef>) {
    for b in &d.boundaries {
        if u.boundaries.iter().any(|o| o.id == b.id) {
            err(diags, b.id_span.clone(), "duplicate-id", format!("The boundary `{}` is already declared.", b.id));
            continue;
        }
        let mut nb = Boundary {
            id: b.id.clone(),
            label: b.label.clone(),
            generated: b.generated,
            btype: BType::Rect,
            marks: b.marks.clone(),
            header: b.header.clone(),
            name: b.name.clone(),
            id_span: b.id_span.clone(),
            block: b.block.clone(),
            eid: alp_core::ElementId(0),
            ord: b.header.start as u64,
        };
        if let Some(m) = &b.meta {
            boundary_meta(&mut nb, m, diags);
        }
        refs.push(IdRef {
            id: b.id.clone(),
            span: b.id_span.clone(),
        });
        u.boundaries.push(nb);
    }
    for j in &d.jsons {
        if u.id_taken(&j.id) {
            err(diags, j.id_span.clone(), "duplicate-id", format!("`{}` is already used.", j.id));
            continue;
        }
        refs.push(IdRef {
            id: j.id.clone(),
            span: j.id_span.clone(),
        });
        u.jsons.push(Json {
            id: j.id.clone(),
            raw: j.raw.clone(),
            marks: j.marks.clone(),
            stmt: j.stmt.clone(),
            id_span: j.id_span.clone(),
            raw_span: j.raw_span.clone(),
            eid: alp_core::ElementId(0),
            ord: j.stmt.start as u64,
        });
    }
}

fn entities(d: &Drafts, u: &mut Usecase, diags: &mut Vec<Diagnostic>, refs: &mut Vec<IdRef>) {
    let mut evs: Vec<(usize, u8, Ev)> = Vec::new();
    for (i, x) in d.decls.iter().enumerate() {
        evs.push((x.name.whole.start, 0, Ev::Decl(i)));
    }
    for (i, r) in d.rels.iter().enumerate() {
        if !r.src_decl {
            evs.push((r.src.whole.start, 1, Ev::Src(i)));
        }
        if !r.tail.target.explicit() {
            evs.push((r.tail.target.whole.start, 1, Ev::Tgt(i)));
        }
    }
    evs.sort_by_key(|(at, rank, _)| (*at, *rank));
    let mut seen: HashMap<String, Seen> = HashMap::new();
    for (_, _, ev) in evs {
        match ev {
            Ev::Decl(i) => declare(d, i, u, &mut seen, diags, refs),
            Ev::Src(i) => reference(&d.rels[i].src, d.rels[i].stmt.clone(), u, diags, refs),
            Ev::Tgt(i) => reference(&d.rels[i].tail.target, d.rels[i].stmt.clone(), u, diags, refs),
        }
    }
}

fn declare(
    d: &Drafts,
    i: usize,
    u: &mut Usecase,
    seen: &mut HashMap<String, Seen>,
    diags: &mut Vec<Diagnostic>,
    refs: &mut Vec<IdRef>,
) {
    let dd = &d.decls[i];
    let n = &dd.name;
    if u.boundaries.iter().any(|b| b.id == n.id) || u.jsons.iter().any(|j| j.id == n.id) {
        err(diags, n.id_span.clone(), "duplicate-id", format!("`{}` is already used by a boundary or a JSON table.", n.id));
        return;
    }
    let e = u.entities.entry(n.id.clone()).or_insert_with(|| {
        let mut e = Entity::new(&n.id, dd.kind);
        e.ord = n.whole.start as u64;
        e
    });
    let sn = seen.entry(n.id.clone()).or_default();
    let had_decl = e.occs.iter().any(|o| o.declares);
    if e.occs.is_empty() && n.string_form {
        e.generated = true;
    }
    if had_decl && (e.generated || n.string_form) {
        err(diags, n.id_span.clone(), "generated-id", format!("`{}` comes from a quoted name and cannot be declared again.", n.id));
        return;
    }
    if had_decl && e.kind != dd.kind {
        err(diags, n.id_span.clone(), "kind-conflict", format!("`{}` is declared as both an actor and a use case.", n.id));
        return;
    }
    e.kind = dd.kind;
    if had_decl && e.label != n.label {
        err(diags, n.id_span.clone(), "label-conflict", format!("`{}` is declared with two different labels.", n.id));
    } else {
        e.label = n.label.clone();
    }
    if n.has_group && dd.kind == EKind::UseCase {
        let shape = if n.rect { Shape::Rect } else { Shape::Ellipse };
        if sn.shape && e.shape != shape {
            err(diags, n.id_span.clone(), "shape-conflict", format!("`{}` is declared with two different shapes.", n.id));
        } else {
            e.shape = shape;
            sn.shape = true;
        }
    }
    if let Some(s) = &n.stereo {
        match &e.stereotype {
            Some(old) if old != s => err(diags, n.id_span.clone(), "stereotype-conflict", format!("`{}` has two different stereotypes.", n.id)),
            _ => e.stereotype = Some(s.clone()),
        }
    }
    for m in &n.marks {
        if !e.marks.contains(m) {
            e.marks.push(m.clone());
        }
    }
    if let Some(p) = &dd.parent {
        match &e.parent {
            Some(q) if q != p => err(diags, n.id_span.clone(), "parent-conflict", format!("`{}` is declared in two system boundaries.", n.id)),
            _ => e.parent = Some(p.clone()),
        }
    }
    if let Some(m) = &n.meta {
        entity_meta(e, m, sn, false, diags);
    }
    e.occs.push(Occ {
        id_span: n.id_span.clone(),
        whole: n.whole.clone(),
        stmt: dd.stmt.clone(),
        declares: true,
        solo: dd.solo,
        string_form: n.string_form,
    });
    refs.push(IdRef {
        id: n.id.clone(),
        span: n.id_span.clone(),
    });
}

/// An endpoint that only refers to an id: unknown ids become ellipse use cases.
fn reference(n: &Name, stmt: Span, u: &mut Usecase, diags: &mut Vec<Diagnostic>, refs: &mut Vec<IdRef>) {
    refs.push(IdRef {
        id: n.id.clone(),
        span: n.id_span.clone(),
    });
    if !n.marks.is_empty() {
        err(diags, n.id_span.clone(), "class-on-reference", "`:::` cannot be added where an element is only referred to; declare it first.");
    }
    if u.boundaries.iter().any(|b| b.id == n.id) || u.jsons.iter().any(|j| j.id == n.id) {
        return;
    }
    let e = u.entities.entry(n.id.clone()).or_insert_with(|| {
        let mut e = Entity::new(&n.id, EKind::UseCase);
        e.ord = n.whole.start as u64;
        if n.string_form {
            e.label = n.label.clone();
            e.generated = true;
        }
        e
    });
    e.occs.push(Occ {
        id_span: n.id_span.clone(),
        whole: n.whole.clone(),
        stmt,
        declares: false,
        solo: false,
        string_form: n.string_form,
    });
}

fn relations(d: &Drafts, u: &mut Usecase, diags: &mut Vec<Diagnostic>, refs: &mut Vec<IdRef>) {
    let mut ids: HashSet<String> = HashSet::new();
    for r in &d.rels {
        let t = &r.tail;
        let mut id = None;
        let mut id_span = None;
        if let Some((e, span)) = &t.edge_id {
            if u.id_taken(e) || !ids.insert(e.clone()) {
                err(diags, span.clone(), "duplicate-id", format!("`{e}` is already used."));
            } else {
                id = Some(e.clone());
                id_span = Some(span.clone());
                refs.push(IdRef {
                    id: e.clone(),
                    span: span.clone(),
                });
            }
        }
        u.rels.push(Relation {
            id,
            from: r.src.id.clone(),
            to: t.target.id.clone(),
            kind: t.kind,
            arrow: t.arrow,
            label: t.label.clone().map(|l: Label| l),
            minlen: t.minlen,
            anim: Anim::None,
            stmt: r.stmt.clone(),
            op: t.op.clone(),
            from_span: r.src.whole.clone(),
            to_span: t.target.whole.clone(),
            from_decl: r.src_decl,
            to_decl: t.target.explicit(),
            id_span,
            eid: alp_core::ElementId(0),
            ord: r.stmt.end as u64,
        });
    }
}

fn assignments(d: &Drafts, u: &mut Usecase, diags: &mut Vec<Diagnostic>, refs: &mut Vec<IdRef>) {
    for a in &d.assigns {
        let id = &a.target;
        if let Some(e) = u.entities.get_mut(id) {
            entity_meta(e, &a.meta, &mut Seen::default(), true, diags);
        } else if let Some(b) = u.boundaries.iter_mut().find(|b| &b.id == id) {
            boundary_meta(b, &a.meta, diags);
        } else if let Some(r) = u.rels.iter_mut().find(|r| r.id.as_deref() == Some(id)) {
            rel_meta(r, &a.meta, diags);
        } else {
            err(diags, a.target_span.clone(), "unresolved-target", format!("`{id}` is not declared."));
            continue;
        }
        refs.push(IdRef {
            id: id.clone(),
            span: a.target_span.clone(),
        });
        u.meta_assigns.push(MetaAssign {
            target: id.clone(),
            stmt: a.stmt.clone(),
        });
    }
}
