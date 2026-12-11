//! Canonical Mermaid for an [`Architecture`] (spec §10.2): the header, `title`/`acc*` lines, then
//! groups, services, junctions, edges and alignments, each in source order. That is the order in
//! which Mermaid registers declarations (all groups, then services, then junctions), so a parent
//! group always precedes what it contains, and every edge end is declared before the edge.
//! Comments are not kept (the edit planner keeps them; this is the fallback).

use super::model::{Architecture, End, Icon};
use super::syntax::{title_token, HEADER};
use alp_core::model::SerializeStyle;
use std::fmt::Write as _;

fn end_lhs(e: &End) -> String {
    format!(
        "{}{}:{}",
        e.id,
        if e.group { "{group}" } else { "" },
        e.port.as_str()
    )
}

fn end_rhs(e: &End) -> String {
    format!(
        "{}:{}{}",
        e.port.as_str(),
        e.id,
        if e.group { "{group}" } else { "" }
    )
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
    let parent = |p: &Option<String>| p.as_ref().map(|p| format!(" in {p}")).unwrap_or_default();
    for g in &m.groups {
        let icon = g.icon.as_ref().map(|i| format!("({i})")).unwrap_or_default();
        let title = g.title.as_deref().map(title_token).unwrap_or_default();
        let _ = writeln!(out, "{ind}group {}{icon}{title}{}", g.id, parent(&g.parent));
    }
    for s in &m.services {
        let icon = match &s.icon {
            Some(Icon::Code(c)) => format!("({c})"),
            Some(Icon::Text(t)) => t.clone(),
            None => String::new(),
        };
        let title = s.title.as_deref().map(title_token).unwrap_or_default();
        let _ = writeln!(out, "{ind}service {}{icon}{title}{}", s.id, parent(&s.parent));
    }
    for j in &m.junctions {
        let _ = writeln!(out, "{ind}junction {}{}", j.id, parent(&j.parent));
    }
    for e in &m.edges {
        let line = match &e.title {
            Some(t) => format!("-{}-", title_token(t)),
            None => "--".to_owned(),
        };
        let _ = writeln!(
            out,
            "{ind}{} {}{line}{} {}",
            end_lhs(&e.lhs),
            if e.lhs.arrow { "<" } else { "" },
            if e.rhs.arrow { ">" } else { "" },
            end_rhs(&e.rhs)
        );
    }
    for a in &m.aligns {
        let _ = writeln!(out, "{ind}align {} {}", a.dir.as_str(), a.members.join(" "));
    }
    out
}
