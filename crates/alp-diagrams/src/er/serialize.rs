//! Canonical serializer (spec §10.2, §12.7): the same model always gives the same text.
//!
//! Per scope (the diagram, then each subgraph body), in this order: `direction`, verbatim
//! passthrough statements (`accTitle`, `accDescr`), nested subgraphs, entities that need a
//! declaration, relationships written in that scope. After the last scope come `classDef`,
//! `class` and `style`. Relationships are symbolic (`||--o{`) unless the source used word
//! forms, which are kept. An entity gets its own statement only when it has attributes, an
//! alias or classes, or no relationship in its scope mentions it.
//!
//! The helpers are `pub(super)` so the planner writes new statements with the same code.

use super::attr::Attribute;
use super::model::{Entity, Er, Relationship, Subgraph};
use super::syntax::{write_label, write_name};
use alp_core::model::SerializeStyle;
use std::fmt::Write as _;

/// Canonical Mermaid for the body (header line first, trailing newline).
pub fn serialize(er: &Er, style: &SerializeStyle) -> String {
    let mut w = Writer {
        er,
        indent: style.indent.max(1),
        out: String::from("erDiagram\n"),
    };
    w.scope(None, 1);
    w.tail();
    w.out
}

/// The name as written, quoted when it must be.
pub(super) fn name_text(s: &str) -> String {
    write_name(s).unwrap_or_else(|| format!("\"{}\"", s.replace('"', "")))
}

/// `NAME[alias]:::classes`, without the attribute block.
pub(super) fn entity_head(e: &Entity) -> String {
    let mut s = name_text(&e.name);
    if let Some(a) = &e.alias {
        let _ = write!(s, "[{}]", name_text(a));
    }
    if !e.classes.is_empty() {
        let _ = write!(s, ":::{}", e.classes.join(","));
    }
    s
}

/// The attribute lines of `attrs` (without indentation).
pub(super) fn attr_lines(attrs: &[Attribute]) -> Vec<String> {
    attrs.iter().map(Attribute::text).collect()
}

/// `from op to : label`.
pub(super) fn rel_text(r: &Relationship) -> String {
    format!(
        "{} {} {} : {}",
        name_text(&r.from.name),
        r.op.text(),
        name_text(&r.to.name),
        write_label(&r.label)
    )
}

/// `subgraph id` or `subgraph id [title]`.
pub(super) fn subgraph_head(s: &Subgraph) -> String {
    let mut h = format!("subgraph {}", name_text(&s.name));
    if let Some(t) = &s.title {
        let _ = write!(h, " [{}]", name_text(t));
    }
    h
}

/// True when the entity needs a statement of its own in its scope.
pub(super) fn needs_decl(er: &Er, e: &Entity) -> bool {
    !e.attrs.is_empty()
        || e.alias.is_some()
        || !e.classes.is_empty()
        || !er.relationships.iter().any(|r| {
            r.scope == e.parent
                && [&r.from, &r.to].iter().any(|end| !end.sub && end.name == e.name)
        })
}

struct Writer<'a> {
    er: &'a Er,
    indent: usize,
    out: String,
}

impl Writer<'_> {
    fn line(&mut self, level: usize, text: &str) {
        self.out.push_str(&" ".repeat(level * self.indent));
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn scope(&mut self, scope: Option<&str>, level: usize) {
        let er = self.er;
        let dir = match scope {
            None => er.direction,
            Some(n) => er.subgraph(n).and_then(|s| s.direction),
        };
        if let Some(d) = dir {
            self.line(level, &format!("direction {}", d.as_str()));
        }
        for p in er.passthrough.iter().filter(|p| p.scope.as_deref() == scope) {
            for (i, l) in p.lines.iter().enumerate() {
                self.line(level + usize::from(i > 0), l);
            }
        }
        for sg in er.subgraphs.iter().filter(|s| s.parent.as_deref() == scope) {
            self.line(level, &subgraph_head(sg));
            self.scope(Some(&sg.name), level + 1);
            self.line(level, "end");
        }
        for e in er.entities.values().filter(|e| e.parent.as_deref() == scope) {
            if needs_decl(er, e) {
                self.entity(e, level);
            }
        }
        for r in er.relationships.iter().filter(|r| r.scope.as_deref() == scope) {
            self.line(level, &rel_text(r));
        }
    }

    fn entity(&mut self, e: &Entity, level: usize) {
        let head = entity_head(e);
        if e.attrs.is_empty() {
            self.line(level, &head);
            return;
        }
        self.line(level, &format!("{head} {{"));
        for l in attr_lines(&e.attrs) {
            self.line(level + 1, &l);
        }
        self.line(level, "}");
    }

    fn tail(&mut self) {
        let er = self.er;
        for c in &er.class_defs {
            let names: Vec<&str> = c.names.iter().map(String::as_str).collect();
            self.line(1, &alp_mermaid_common::styling::write_class_def(&names, &c.css));
        }
        for c in &er.class_assigns {
            let names: Vec<&str> = c.targets.iter().map(|t| t.0.as_str()).collect();
            self.line(1, &alp_mermaid_common::styling::write_class(&names, &c.class));
        }
        for s in &er.styles {
            self.line(1, &alp_mermaid_common::styling::write_style(&s.target.0, &s.css));
        }
    }
}
