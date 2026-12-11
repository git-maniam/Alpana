//! Canonical Mermaid for an [`Architecture`] (spec §10.2): the header, `title`/`acc*` lines, then
//! groups, services, junctions, edges and alignments, each in model order. That is the order in
//! which Mermaid registers declarations (all groups, then services, then junctions), so a parent
//! group always precedes what it contains, and every edge end is declared before the edge.
//! Comments are not kept (the edit planner keeps them; this is the fallback).
//!
//! The `*_line` functions write one statement without indentation; the edit planner uses them to
//! rewrite single lines.

use super::model::{Align, Architecture, Edge, End, Group, Icon, Junction, Service};
use super::syntax::{title_token, HEADER};
use alp_core::model::SerializeStyle;
use std::fmt::Write as _;

fn end_lhs(e: &End) -> String {
    format!("{}{}:{}", e.id, if e.group { "{group}" } else { "" }, e.port.as_str())
}

fn end_rhs(e: &End) -> String {
    format!("{}:{}{}", e.port.as_str(), e.id, if e.group { "{group}" } else { "" })
}

fn parent(p: &Option<String>) -> String {
    p.as_ref().map(|p| format!(" in {p}")).unwrap_or_default()
}

pub fn group_line(g: &Group) -> String {
    let icon = g.icon.as_ref().map(|i| format!("({i})")).unwrap_or_default();
    let title = g.title.as_deref().map(title_token).unwrap_or_default();
    format!("group {}{icon}{title}{}", g.id, parent(&g.parent))
}

pub fn service_line(s: &Service) -> String {
    let icon = match &s.icon {
        Some(Icon::Code(c)) => format!("({c})"),
        Some(Icon::Text(t)) => format!(" {t}"),
        None => String::new(),
    };
    let title = s.title.as_deref().map(title_token).unwrap_or_default();
    format!("service {}{icon}{title}{}", s.id, parent(&s.parent))
}

pub fn junction_line(j: &Junction) -> String {
    format!("junction {}{}", j.id, parent(&j.parent))
}

pub fn edge_line(e: &Edge) -> String {
    let line = match &e.title {
        Some(t) => format!("-{}-", title_token(t)),
        None => "--".to_owned(),
    };
    format!(
        "{} {}{line}{} {}",
        end_lhs(&e.lhs),
        if e.lhs.arrow { "<" } else { "" },
        if e.rhs.arrow { ">" } else { "" },
        end_rhs(&e.rhs)
    )
}

pub fn align_line(a: &Align) -> String {
    format!("align {} {}", a.dir.as_str(), a.members.join(" "))
}

pub fn serialize(m: &Architecture, style: &SerializeStyle) -> String {
    let ind = " ".repeat(style.indent);
    let mut out = String::new();
    out.push_str(HEADER);
    out.push('\n');
    let mut meta: Vec<_> = m.meta.iter().collect();
    meta.sort_by_key(|x| x.seq);
    for x in meta {
        let _ = writeln!(out, "{ind}{}", x.text);
    }
    let lines = m
        .groups
        .iter()
        .map(group_line)
        .chain(m.services.iter().map(service_line))
        .chain(m.junctions.iter().map(junction_line))
        .chain(m.edges.iter().map(edge_line))
        .chain(m.aligns.iter().map(align_line));
    for l in lines {
        let _ = writeln!(out, "{ind}{l}");
    }
    out
}
