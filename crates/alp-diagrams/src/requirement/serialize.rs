//! Canonical serializer (spec §10.2, §12.12): the same model always gives the same text.
//!
//! Order: `direction`, verbatim passthrough statements (`accTitle`, `accDescr`, duplicate
//! blocks), requirements, elements, relations, then `classDef`, `class` and `style`. Fields are
//! written `id`, `text`, `risk`, `verifymethod` (requirement) and `type`, `docref` (element),
//! with the value of the last line of each key and the source's case for risk, verify method,
//! block keywords and relation words. The helpers are `pub(super)` so the planner writes new
//! statements with the same code.

use super::model::{Node, Relation, Requirement};
use super::syntax::{write_value, Key};
use alp_core::model::SerializeStyle;

/// Canonical Mermaid for the body (header line first, trailing newline).
pub fn serialize(m: &Requirement, style: &SerializeStyle) -> String {
    let indent = " ".repeat(style.indent.max(1));
    let mut out = String::from("requirementDiagram\n");
    let mut line = |level: usize, text: &str| {
        for _ in 0..level {
            out.push_str(&indent);
        }
        out.push_str(text);
        out.push('\n');
    };
    if let Some(d) = m.direction {
        line(1, &format!("direction {}", d.as_str()));
    }
    for after in [false, true] {
        if after {
            for n in m.nodes.values() {
                let lines = node_lines(n);
                for (i, l) in lines.iter().enumerate() {
                    let inner = i > 0 && i + 1 < lines.len();
                    line(1 + usize::from(inner), l);
                }
            }
        }
        for p in m.passthrough.iter().filter(|p| p.after_nodes == after) {
            for (i, l) in p.lines.iter().enumerate() {
                line(1 + usize::from(i > 0), l);
            }
        }
    }
    for r in &m.relations {
        line(1, &rel_text(r));
    }
    for c in &m.class_defs {
        let names: Vec<&str> = c.names.iter().map(String::as_str).collect();
        line(1, &alp_mermaid_common::styling::write_class_def(&names, &c.css));
    }
    for c in &m.class_assigns {
        let names: Vec<String> = c.targets.iter().map(|t| write_value(&t.0)).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        line(1, &alp_mermaid_common::styling::write_class(&names, &c.class));
    }
    for s in &m.styles {
        line(1, &alp_mermaid_common::styling::write_style(&write_value(&s.target.0), &s.css));
    }
    out
}

/// The name as written, quoted when it must be.
pub(super) fn name_text(s: &str) -> String {
    write_value(s)
}

/// `kw name:::class {`.
pub(super) fn node_head(n: &Node) -> String {
    let mut s = format!("{} {}", n.kw, name_text(&n.name));
    if let Some(c) = &n.class {
        s.push_str(":::");
        s.push_str(c);
    }
    s.push_str(" {");
    s
}

/// One `key: value` line without indentation.
pub(super) fn field_line(key: Key, value: &str) -> String {
    format!("{}: {}", key.name(), field_value(key, value))
}

/// A field value as written: the fixed words of `risk` and `verifymethod` as they are, others
/// bare or quoted.
pub(super) fn field_value(key: Key, value: &str) -> String {
    if key.is_enum() {
        value.to_owned()
    } else {
        write_value(value)
    }
}

/// The field lines of a node in canonical order (without indentation).
pub(super) fn field_lines(n: &Node) -> Vec<String> {
    n.keys()
        .iter()
        .filter_map(|k| n.value(*k).map(|v| field_line(*k, v)))
        .collect()
}

/// A whole block: head, fields, `}`. The fields are not indented.
pub(super) fn node_lines(n: &Node) -> Vec<String> {
    let mut v = vec![node_head(n)];
    v.extend(field_lines(n));
    v.push("}".to_owned());
    v
}

/// `from - rel -> to` or `to <- rel - from`.
pub(super) fn rel_text(r: &Relation) -> String {
    let (a, b) = (name_text(&r.from), name_text(&r.to));
    if r.backward {
        format!("{b} <- {} - {a}", r.rel)
    } else {
        format!("{a} - {} -> {b}", r.rel)
    }
}
