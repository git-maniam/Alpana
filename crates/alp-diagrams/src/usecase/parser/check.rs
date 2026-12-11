//! Semantic checks of the Use Case parser: metadata keys and values, the rules for combining
//! entity properties, and which relationships may join which elements.

use super::super::model::{
    ActorType, Anim, Arrow, BType, Boundary, EKind, Entity, RelKind, Relation, Shape,
};
use super::super::doc::Usecase;
use super::draft::{Meta, MetaProp, MetaVal};
use alp_mermaid_common::diag::{Severity, Span};
use alp_mermaid_common::Diagnostic;

fn err(diags: &mut Vec<Diagnostic>, span: Span, code: &'static str, msg: impl Into<String>) {
    diags.push(Diagnostic::new(Severity::Error, span, code, msg));
}

fn text<'a>(p: &'a MetaProp, diags: &mut Vec<Diagnostic>) -> Option<&'a str> {
    match &p.val {
        MetaVal::Str(s) => Some(s),
        MetaVal::Bool(_) => {
            err(diags, p.span.clone(), "bad-metadata-value", format!("`{}` takes a word or a string.", p.key));
            None
        }
    }
}

fn flag(p: &MetaProp, diags: &mut Vec<Diagnostic>) -> Option<bool> {
    match &p.val {
        MetaVal::Bool(b) => Some(*b),
        MetaVal::Str(_) => {
            err(diags, p.span.clone(), "bad-metadata-value", format!("`{}` takes `true` or `false`.", p.key));
            None
        }
    }
}

fn unknown(p: &MetaProp, what: &str, diags: &mut Vec<Diagnostic>) {
    err(
        diags,
        p.span.clone(),
        "unknown-metadata",
        format!("`{}` is not a property of {what}.", p.key),
    );
}

/// What the declarations of one entity have fixed so far (conflicts are errors).
#[derive(Default)]
pub(super) struct Seen {
    pub shape: bool,
    pub typ: bool,
    pub business: Option<bool>,
}

fn conflict(diags: &mut Vec<Diagnostic>, p: &MetaProp, id: &str, what: &str) {
    err(diags, p.span.clone(), "metadata-conflict", format!("`{id}` is declared with two different {what}."));
}

/// `@{ type, icon, business }` of an actor, `@{ business }` of a use case. `replace` is true for
/// a standalone `Id@{ ... }` statement, which overrides earlier values instead of conflicting.
pub(super) fn entity_meta(e: &mut Entity, meta: &Meta, seen: &mut Seen, replace: bool, diags: &mut Vec<Diagnostic>) {
    for p in &meta.props {
        match (e.kind, p.key.as_str()) {
            (EKind::Actor, "type") => {
                if let Some(v) = text(p, diags) {
                    match ActorType::parse(v) {
                        Some(t) => {
                            if !replace && seen.typ && e.actor_type != t {
                                conflict(diags, p, &e.id, "types");
                            }
                            e.actor_type = t;
                            seen.typ = true;
                        }
                        None => err(diags, p.span.clone(), "bad-metadata-value", "An actor `type` is normal, hollow or awesome."),
                    }
                }
            }
            (EKind::Actor, "icon") => {
                if let Some(v) = text(p, diags) {
                    if !replace && e.icon.as_deref().is_some_and(|i| i != v) {
                        conflict(diags, p, &e.id, "icons");
                    }
                    e.icon = (!v.is_empty()).then(|| v.to_string());
                }
            }
            (_, "business") => {
                if let Some(b) = flag(p, diags) {
                    if !replace && seen.business.is_some_and(|o| o != b) {
                        conflict(diags, p, &e.id, "business settings");
                    }
                    e.business = b;
                    seen.business = Some(b);
                }
            }
            (EKind::Actor, _) => unknown(p, "an actor", diags),
            (EKind::UseCase, _) => unknown(p, "a use case", diags),
        }
    }
}

/// `@{ type: rect | package }`.
pub(super) fn boundary_meta(b: &mut Boundary, meta: &Meta, diags: &mut Vec<Diagnostic>) {
    for p in &meta.props {
        if p.key == "type" {
            if let Some(v) = text(p, diags) {
                match BType::parse(v) {
                    Some(t) => b.btype = t,
                    None => err(diags, p.span.clone(), "bad-metadata-value", "A boundary `type` is rect or package."),
                }
            }
        } else {
            unknown(p, "a system boundary", diags);
        }
    }
}

/// `@{ animate: true }` or `@{ animation: fast | slow }` of a relationship.
pub(super) fn rel_meta(r: &mut Relation, meta: &Meta, diags: &mut Vec<Diagnostic>) {
    for p in &meta.props {
        match p.key.as_str() {
            "animate" => {
                if let Some(b) = flag(p, diags) {
                    r.anim = if b { Anim::On } else { Anim::None };
                }
            }
            "animation" => {
                if let Some(v) = text(p, diags) {
                    match v {
                        "fast" => r.anim = Anim::Fast,
                        "slow" => r.anim = Anim::Slow,
                        _ => err(diags, p.span.clone(), "bad-metadata-value", "An `animation` is fast or slow."),
                    }
                }
            }
            _ => unknown(p, "a relationship", diags),
        }
    }
}

/// Property combinations an entity may not have.
pub(super) fn entity_rules(u: &Usecase, diags: &mut Vec<Diagnostic>) {
    for e in u.entities.values() {
        let at = e.occs.first().map_or(0..0, |o| o.id_span.clone());
        if e.icon.is_some() && e.actor_type != ActorType::Normal {
            err(diags, at.clone(), "icon-with-type", format!("`{}` has an icon, so its type must be normal.", e.id));
        }
        if e.business {
            let bad = match e.kind {
                EKind::Actor => e.icon.is_some() || e.actor_type == ActorType::Awesome,
                EKind::UseCase => e.shape == Shape::Rect,
            };
            if bad {
                err(diags, at, "bad-business", format!("`{}` cannot be a business element with these properties.", e.id));
            }
        }
    }
}

fn kind_of(u: &Usecase, id: &str) -> Option<&'static str> {
    if let Some(e) = u.entities.get(id) {
        return Some(if e.kind == EKind::Actor { "actor" } else { "usecase" });
    }
    if u.jsons.iter().any(|j| j.id == id) {
        return Some("json");
    }
    u.boundaries.iter().any(|b| b.id == id).then_some("boundary")
}

/// Which elements a relationship may join.
pub(super) fn relation_rules(u: &Usecase, diags: &mut Vec<Diagnostic>) {
    for r in &u.rels {
        let (a, b) = (kind_of(u, &r.from), kind_of(u, &r.to));
        let at = r.op.clone();
        let (Some(a), Some(b)) = (a, b) else {
            err(diags, at, "unknown-endpoint", "This relationship names something that does not exist.");
            continue;
        };
        if a == "boundary" || b == "boundary" {
            err(diags, at, "boundary-endpoint", "A system boundary cannot be the end of a relationship.");
            continue;
        }
        let (ja, jb) = (a == "json", b == "json");
        if (ja || jb) && !(r.kind == RelKind::Association && matches!(r.arrow, Arrow::Forward | Arrow::Back | Arrow::Line)) {
            err(diags, at, "json-endpoint", "A JSON table takes only `-->`, `<--` and `--` relationships.");
            continue;
        }
        match r.kind {
            RelKind::Include | RelKind::Extend if a != "usecase" || b != "usecase" => err(
                diags,
                at,
                "relation-kind",
                "`include` and `extend` join two use cases.",
            ),
            RelKind::Generalization if a != b || ja => err(
                diags,
                at,
                "relation-kind",
                "A generalization joins two actors or two use cases.",
            ),
            _ => {}
        }
    }
}
