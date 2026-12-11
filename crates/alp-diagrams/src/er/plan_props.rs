//! Planning of property edits, direction edits and removals (see [`super::plan`]).

use super::attr::parse_lines;
use super::model::{Entity, Relationship, Subgraph};
use super::plan::{replace, Cx};
use super::serialize::{entity_head, name_text};
use super::syntax::{write_label, Card, Dir};
use alp_core::model::PropValue;
use alp_core::ElementId;
use alp_mermaid_common::diag::{Span, TextEdit};
use std::collections::HashSet;

fn text(v: &PropValue) -> Option<&str> {
    match v {
        PropValue::Str(s) => Some(s.as_str()),
        PropValue::None => Some(""),
        _ => None,
    }
}

impl Cx<'_> {
    pub(super) fn set_property(&self, id: ElementId, key: &str, v: &PropValue) -> Option<Vec<TextEdit>> {
        if let Some(e) = self.er.entity_by_eid(id) {
            return self.set_entity(e, key, v);
        }
        if let Some((_, r)) = self.er.rel_by_eid(id) {
            return Self::set_rel(r, key, v);
        }
        self.er.subgraph_by_eid(id).and_then(|s| self.set_sub(s, key, v))
    }

    /// The text of an indented block: each line one level deeper than `indent`.
    fn block_body(&self, indent: &str, lines: &[String]) -> String {
        let unit = self.indent_unit();
        let mut s = String::new();
        for l in lines {
            s.push_str(self.eol);
            s.push_str(indent);
            s.push_str(&unit);
            s.push_str(l);
        }
        s.push_str(self.eol);
        s.push_str(indent);
        s
    }

    fn set_entity(&self, e: &Entity, key: &str, v: &PropValue) -> Option<Vec<TextEdit>> {
        match key {
            "id" | "name" => {
                let to = text(v)?.trim();
                if to == e.name {
                    return None;
                }
                let new = name_text(to);
                let mut out: Vec<TextEdit> = e.mentions.iter().map(|m| replace(&m.span, new.clone())).collect();
                for c in &self.er.class_assigns {
                    out.extend(c.targets.iter().filter(|t| t.0 == e.name).map(|t| replace(&t.1, to)));
                }
                out.extend(self.er.styles.iter().filter(|s| s.target.0 == e.name).map(|s| replace(&s.target.1, to)));
                Some(out)
            }
            "alias" | "label" => self.set_alias(e, text(v)?.trim()),
            "attributes" => self.set_attributes(e, text(v)?),
            _ => None,
        }
    }

    fn set_alias(&self, e: &Entity, alias: &str) -> Option<Vec<TextEdit>> {
        if let Some(first) = e.alias_sites.first() {
            if alias.is_empty() {
                // Remove every `[alias]` together with the blanks before it.
                return Some(
                    e.alias_sites
                        .iter()
                        .map(|s| {
                            let before = &self.text[..s.bracket.start];
                            let start = before.trim_end_matches([' ', '\t']).len();
                            replace(&(start..s.bracket.end), "")
                        })
                        .collect(),
                );
            }
            return Some(vec![replace(&first.inner, name_text(alias))]);
        }
        if alias.is_empty() {
            return None;
        }
        if let Some(d) = e.decls.first() {
            let m = e.mentions.iter().find(|m| m.stmt == *d)?;
            let at = m.span.end;
            return Some(vec![replace(&(at..at), format!("[{}]", name_text(alias)))]);
        }
        // No statement of its own: declare it after its first mention.
        let first = e.mentions.iter().min_by_key(|m| m.stmt.start)?;
        let after = self.after.entities.get(&e.name)?;
        let indent = self.indent_at(first.stmt.start);
        Some(vec![self.insert_lines_after(first.stmt.end, &indent, &[entity_head(after)])])
    }

    fn set_attributes(&self, e: &Entity, value: &str) -> Option<Vec<TextEdit>> {
        let attrs = parse_lines(value).ok()?;
        let lines: Vec<String> = attrs.iter().map(super::attr::Attribute::text).collect();
        match e.blocks.len() {
            1 => {
                let b = &e.blocks[0];
                let indent = self.indent_at(b.stmt.start);
                let body = if lines.is_empty() {
                    format!("{}{indent}", self.eol)
                } else {
                    self.block_body(&indent, &lines)
                };
                Some(vec![replace(&(b.open.end..b.close.start), body)])
            }
            0 if !lines.is_empty() => {
                if let Some(d) = e.decls.first() {
                    let indent = self.indent_at(d.start);
                    let body = self.block_body(&indent, &lines);
                    return Some(vec![replace(&(d.end..d.end), format!(" {{{body}}}"))]);
                }
                let first = e.mentions.iter().min_by_key(|m| m.stmt.start)?;
                let after = self.after.entities.get(&e.name)?;
                let indent = self.indent_at(first.stmt.start);
                let unit = self.indent_unit();
                let mut block = vec![format!("{} {{", entity_head(after))];
                block.extend(lines.iter().map(|l| format!("{unit}{l}")));
                block.push("}".to_owned());
                Some(vec![self.insert_lines_after(first.stmt.end, &indent, &block)])
            }
            _ => None,
        }
    }

    fn set_rel(r: &Relationship, key: &str, v: &PropValue) -> Option<Vec<TextEdit>> {
        match key {
            "label" => Some(vec![replace(&r.spans.label, write_label(text(v)?))]),
            "left_card" | "right_card" | "identifying" => {
                let mut op = r.op.clone();
                match (key, v) {
                    ("left_card", PropValue::Str(s)) => op.left = Card::from_key(s)?,
                    ("right_card", PropValue::Str(s)) => op.right = Card::from_key(s)?,
                    ("identifying", PropValue::Bool(b)) => op.identifying = *b,
                    _ => return None,
                }
                if op == r.op {
                    return None;
                }
                op.words = None;
                Some(vec![replace(&r.spans.op, op.text())])
            }
            _ => None,
        }
    }

    fn set_sub(&self, s: &Subgraph, key: &str, v: &PropValue) -> Option<Vec<TextEdit>> {
        match key {
            "id" => {
                let to = text(v)?.trim();
                if to == s.name {
                    return None;
                }
                let new = name_text(to);
                let mut out = vec![replace(&s.spans.id, new.clone())];
                for r in &self.er.relationships {
                    if r.from.sub && r.from.name == s.name {
                        out.push(replace(&r.spans.from, new.clone()));
                    }
                    if r.to.sub && r.to.name == s.name {
                        out.push(replace(&r.spans.to, new.clone()));
                    }
                }
                for c in &self.er.class_assigns {
                    out.extend(c.targets.iter().filter(|t| t.0 == s.name).map(|t| replace(&t.1, to)));
                }
                out.extend(self.er.styles.iter().filter(|x| x.target.0 == s.name).map(|x| replace(&x.target.1, to)));
                Some(out)
            }
            "title" | "label" => {
                let t = text(v)?.trim();
                match (&s.spans.bracket, &s.spans.title_inner, t.is_empty()) {
                    (Some(b), _, true) => {
                        let start = self.text[..b.start].trim_end_matches([' ', '\t']).len();
                        Some(vec![replace(&(start..b.end), "")])
                    }
                    (Some(_), Some(inner), false) => Some(vec![replace(inner, name_text(t))]),
                    (None, _, false) => {
                        let at = s.spans.id.end;
                        Some(vec![replace(&(at..at), format!(" [{}]", name_text(t)))])
                    }
                    _ => None,
                }
            }
            "direction" => self.scope_direction(Some(&s.name), text(v)?, Some(s)),
            _ => None,
        }
    }

    /// `direction` of a subgraph (`scope` = its id) or of the diagram (`None`).
    fn scope_direction(&self, scope: Option<&str>, value: &str, sg: Option<&Subgraph>) -> Option<Vec<TextEdit>> {
        let d = if value.is_empty() { None } else { Some(Dir::parse(value)?) };
        let stmts: Vec<_> = self.er.dirs.iter().filter(|x| x.scope.as_deref() == scope).collect();
        match (stmts.last(), d) {
            (Some(last), Some(d)) => Some(vec![replace(&last.value, d.as_str())]),
            (Some(_), None) => stmts
                .iter()
                .map(|x| self.whole_lines(&x.stmt).map(|l| replace(&l, "")))
                .collect(),
            (None, Some(d)) => {
                let (anchor, indent) = match sg {
                    Some(s) => (s.spans.header.end, format!("{}{}", self.indent_at(s.spans.header.start), self.indent_unit())),
                    None => (self.er.header_span.end, self.top_indent()),
                };
                Some(vec![self.insert_lines_after(anchor, &indent, &[format!("direction {}", d.as_str())])])
            }
            (None, None) => None,
        }
    }

    pub(super) fn diagram_direction(&self, value: &PropValue) -> Option<Vec<TextEdit>> {
        self.scope_direction(None, text(value)?.trim(), None)
    }

    pub(super) fn remove(&self) -> Option<Vec<TextEdit>> {
        let (er, after) = (self.er, self.after);
        let kept_rels: HashSet<ElementId> = after.relationships.iter().map(|r| r.eid).collect();
        let gone_rels: Vec<&Relationship> = er.relationships.iter().filter(|r| !kept_rels.contains(&r.eid)).collect();
        let gone_entities: Vec<&Entity> = er.entities.values().filter(|e| !after.entities.contains_key(&e.name)).collect();
        let gone_subs: Vec<&Subgraph> = er.subgraphs.iter().filter(|s| after.subgraph(&s.name).is_none()).collect();
        let names: HashSet<&str> = gone_entities
            .iter()
            .map(|e| e.name.as_str())
            .chain(gone_subs.iter().map(|s| s.name.as_str()))
            .collect();
        if er.class_assigns.iter().any(|c| c.targets.iter().any(|t| names.contains(t.0.as_str())))
            || er.styles.iter().any(|s| names.contains(s.target.0.as_str()))
        {
            return None;
        }
        let within = |inner: &Span, outer: &Span| inner.start >= outer.start && inner.end <= outer.end;
        let blocks: Vec<Span> = gone_subs.iter().map(|s| s.spans.block.clone()).collect();
        let top_blocks: Vec<&Span> = blocks
            .iter()
            .filter(|b| !blocks.iter().any(|o| o != *b && within(b, o)))
            .collect();
        let in_block = |sp: &Span| top_blocks.iter().any(|b| within(sp, b));
        let mut edits = Vec::new();
        for b in &top_blocks {
            edits.push(replace(&self.whole_lines(b)?, ""));
        }
        let gone_stmts: Vec<&Span> = gone_rels.iter().map(|r| &r.spans.stmt).collect();
        let mut declared: HashSet<&str> = HashSet::new();
        for r in &gone_rels {
            if in_block(&r.spans.stmt) {
                continue;
            }
            // A kept entity whose only mentions were removed relationships keeps a statement.
            let mut orphans = Vec::new();
            for end in [&r.from, &r.to] {
                if end.sub || declared.contains(end.name.as_str()) {
                    continue;
                }
                let (Some(old), Some(new)) = (er.entities.get(&end.name), after.entities.get(&end.name)) else {
                    continue;
                };
                if old.decls.is_empty() && old.mentions.iter().all(|m| gone_stmts.contains(&&m.stmt)) {
                    declared.insert(end.name.as_str());
                    orphans.push(entity_head(new));
                }
            }
            if orphans.is_empty() {
                edits.push(replace(&self.whole_lines(&r.spans.stmt)?, ""));
            } else {
                let sep = format!("{}{}", self.eol, self.indent_at(r.spans.stmt.start));
                edits.push(replace(&r.spans.stmt, orphans.join(&sep)));
            }
        }
        for e in gone_entities {
            for d in &e.decls {
                if !in_block(d) {
                    edits.push(replace(&self.whole_lines(d)?, ""));
                }
            }
        }
        Some(edits)
    }
}
