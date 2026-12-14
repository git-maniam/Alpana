//! Minimal text edits for graph-like commands (`DiagramKind::plan_edits`, spec §10.3).
//!
//! Each command is turned into byte-range edits on the source the CST was built from. A plan is
//! only returned after `alp_core::plan_check::checked_plan` has verified it: the edited text is
//! parsed again and its canonical serialisation must equal that of the model with the command
//! applied. When there is no safe minimal edit the answer is `None` and the engine regenerates
//! the body canonically.

mod blocks;
mod meta;
#[cfg(test)]
pub(crate) mod tests;

use super::edits;
use super::model::{
    Edge, EdgeSpans, GraphModel, Label, LabelForm, LabelSite, MentionRole, Node, ShapeSite,
    Subgraph,
};
use super::parser;
use super::serialize::{self, edge_line, edge_op, fmt_label, node_decl};
use super::shapes;
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, ModelCommand, PropValue, SerializeStyle};
use alp_core::plan_check::checked_plan;
use alp_core::ParseInput;
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::{Span, TextEdit};
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::KindDefaults;
use std::collections::HashSet;

/// Entry point used by the `DiagramKind` implementation.
pub fn plan(before: &dyn DiagramModel, cst: &Cst, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
    let f = before.as_any().downcast_ref::<GraphModel>()?;
    let cx = Cx {
        f,
        text: &cst.text,
        eol: cst.eol(),
    };
    let edits = normalise(cx.raw(cmd)?)?;
    if edits.is_empty() {
        return None;
    }
    verify(f, &cst.text, edits, cmd)
}

/// Parse the edited text and compare it with the model after `cmd`.
fn verify(
    f: &GraphModel,
    text: &str,
    edits: Vec<TextEdit>,
    cmd: &ModelCommand,
) -> Option<Vec<TextEdit>> {
    let mut expected = f.clone();
    expected.apply(cmd).ok()?;
    let style = SerializeStyle::default();
    let want = expected.serialize(&style);
    let dialect = f.dialect;
    checked_plan(text, edits, &want, |new_text| {
        let pre = parse_preamble(new_text);
        let empty = serde_json::json!({});
        let defaults = KindDefaults {
            config_key: dialect.id.as_str(),
            theme: "default",
            look: "classic",
            layout: "dagre",
        };
        let cfg = EffectiveConfig::resolve(
            ConfigSources {
                frontmatter: &empty,
                directives: &empty,
                site: &empty,
            },
            &defaults,
        );
        let input = ParseInput {
            src: new_text,
            body_start: pre.body_start,
            preamble: &pre,
            config: &cfg,
            base: None,
        };
        match parser::parse(dialect, &input) {
            ParseOutcome::Parsed(out) => {
                if out
                    .diagnostics
                    .iter()
                    .any(|d| d.severity == alp_mermaid_common::Severity::Error)
                {
                    return None;
                }
                out.model.map(|m| m.serialize(&style))
            }
            ParseOutcome::NotYetImplemented => None,
        }
    })
}

/// Sort, drop exact duplicates, reject overlaps.
fn normalise(mut edits: Vec<TextEdit>) -> Option<Vec<TextEdit>> {
    edits.sort_by_key(|e| (e.range.start, e.range.end));
    edits.dedup_by(|a, b| a.range == b.range && a.new_text == b.new_text);
    for w in edits.windows(2) {
        if w[1].range.start < w[0].range.end
            || (w[1].range.start == w[0].range.start
                && w[0].range.end == w[0].range.start
                && w[1].range.end == w[1].range.start
                && w[0].new_text != w[1].new_text)
        {
            return None;
        }
    }
    Some(edits)
}

fn replace(range: &Span, text: impl Into<String>) -> TextEdit {
    TextEdit {
        range: range.clone(),
        new_text: text.into(),
    }
}

struct Cx<'a> {
    f: &'a GraphModel,
    text: &'a str,
    eol: &'static str,
}

impl Cx<'_> {
    fn raw(&self, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
        match cmd {
            ModelCommand::SetProperty { ids, key, value } => {
                let mut all = Vec::new();
                for id in ids {
                    all.extend(self.set_property(*id, key, value)?);
                }
                Some(all)
            }
            ModelCommand::Batch(cmds) => self.meta_batch(cmds),
            ModelCommand::Reorder { id, before } => self.reorder(*id, *before),
            ModelCommand::Reparent { ids, parent } => self.reparent(ids, *parent),
            ModelCommand::AddElement { .. } | ModelCommand::Connect { .. } => self.add(cmd),
            ModelCommand::RemoveElements {
                ids,
                keep_children: false,
            } => self.remove(ids),
            ModelCommand::Reconnect { edge, end, to } => self.reconnect(*edge, *end, *to),
            ModelCommand::SetDiagramProperty { key, value } if key == "direction" => {
                self.diagram_direction(value)
            }
            _ => None,
        }
    }

    // ---- text helpers -----------------------------------------------------------------

    fn line_start(&self, pos: usize) -> usize {
        self.text[..pos.min(self.text.len())]
            .rfind('\n')
            .map_or(0, |i| i + 1)
    }

    fn line_end(&self, pos: usize) -> usize {
        let pos = pos.min(self.text.len());
        match self.text[pos..].find('\n') {
            Some(i) => {
                let end = pos + i;
                if end > 0 && self.text.as_bytes()[end - 1] == b'\r' {
                    end - 1
                } else {
                    end
                }
            }
            None => self.text.len(),
        }
    }

    fn indent_at(&self, pos: usize) -> String {
        let s = self.line_start(pos);
        self.text[s..]
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect()
    }

    /// The whole lines (with their line break) a statement occupies, when nothing else is on them.
    fn whole_lines(&self, span: &Span) -> Option<Span> {
        let ls = self.line_start(span.start);
        if !self.text[ls..span.start].trim().is_empty() {
            return None;
        }
        let le = self.line_end(span.end);
        if !self.text[span.end..le]
            .trim()
            .trim_start_matches(';')
            .trim()
            .is_empty()
        {
            return None;
        }
        let next = if le < self.text.len() {
            let rest = &self.text[le..];
            le + if rest.starts_with("\r\n") { 2 } else { 1 }
        } else {
            le
        };
        // The last line has no break of its own: take the one before it.
        if next == le && ls > 0 {
            let before = &self.text[..ls];
            let cut = if before.ends_with("\r\n") { 2 } else { 1 };
            return Some(ls - cut..le);
        }
        Some(ls..next)
    }

    fn insert_line_after(&self, anchor_end: usize, indent: &str, line: &str) -> TextEdit {
        let at = self.line_end(anchor_end.saturating_sub(1));
        let at = at.max(self.line_end(anchor_end));
        TextEdit {
            range: at..at,
            new_text: format!("{}{indent}{line}", self.eol),
        }
    }

    // ---- insertion points -------------------------------------------------------------

    fn top_block_containing(&self, pos: usize) -> Option<&Subgraph> {
        self.f
            .subgraphs
            .iter()
            .filter(|s| s.parent.is_none())
            .find(|s| s.spans.block.start <= pos && pos < s.spans.block.end)
    }

    /// Where a new statement goes: `(anchor end, indent)` or the line before `end`.
    fn insertion(
        &self,
        parent: Option<&str>,
        edge: bool,
        make: &dyn Fn(&str) -> String,
    ) -> Option<TextEdit> {
        let f = self.f;
        match parent {
            None => {
                let mut anchor = f.header_span.end;
                let mut candidates: Vec<usize> = Vec::new();
                if edge {
                    candidates.extend(f.edges.iter().map(|e| e.spans.stmt.end));
                }
                if candidates.is_empty() || !edge {
                    candidates.extend(f.nodes.values().map(|n| n.spans.stmt.end));
                    candidates.extend(f.edges.iter().map(|e| e.spans.stmt.end));
                    candidates.extend(f.subgraphs.iter().map(|s| s.spans.block.end));
                    candidates.extend(f.class_defs.iter().map(|c| c.span.end));
                    candidates.extend(f.class_assigns.iter().map(|c| c.span.end));
                    candidates.extend(f.styles.iter().map(|c| c.span.end));
                    candidates.extend(f.link_styles.iter().map(|c| c.span.end));
                    candidates.extend(f.clicks.iter().map(|c| c.span.end));
                    candidates.extend(f.passthrough.iter().map(|c| c.span.end));
                    candidates.extend(
                        f.acc_title
                            .iter()
                            .chain(f.acc_descr.iter())
                            .map(|a| a.span.end),
                    );
                }
                for end in candidates {
                    // A statement inside a top-level block counts as the block's end.
                    let end = self
                        .top_block_containing(end.saturating_sub(1))
                        .map_or(end, |s| s.spans.block.end);
                    anchor = anchor.max(end);
                }
                let indent = self.indent_at(f.header_span.end);
                let indent = if indent.is_empty() {
                    "    ".to_string()
                } else {
                    indent
                };
                let indent = self.sibling_indent(None).unwrap_or(indent);
                Some(self.insert_line_after(anchor, &indent, &make(&indent)))
            }
            Some(name) => {
                let s = f.subgraph(name)?;
                let end = s.spans.end.clone()?;
                let ls = self.line_start(end.start);
                if !self.text[ls..end.start].trim().is_empty() {
                    return None;
                }
                let base = self.indent_at(end.start);
                let indent = format!("{base}    ");
                Some(TextEdit {
                    range: ls..ls,
                    new_text: format!("{indent}{}{}", make(&indent), self.eol),
                })
            }
        }
    }

    /// Indent of the first statement after the header (the document's own style).
    fn sibling_indent(&self, _parent: Option<&str>) -> Option<String> {
        let f = self.f;
        let first = f
            .nodes
            .values()
            .map(|n| n.spans.stmt.start)
            .chain(f.edges.iter().map(|e| e.spans.stmt.start))
            .chain(
                f.subgraphs
                    .iter()
                    .filter(|s| s.parent.is_none())
                    .map(|s| s.spans.block.start),
            )
            .min()?;
        let ls = self.line_start(first);
        let ind = &self.text[ls..first];
        ind.trim().is_empty().then(|| ind.to_string())
    }

    // ---- add / connect ----------------------------------------------------------------

    fn add(&self, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
        let mut after = self.f.clone();
        after.apply(cmd).ok()?;
        match cmd {
            ModelCommand::Connect { .. } => {
                let e = after.edges.last()?;
                let line = edge_line(e);
                Some(vec![
                    self.insertion(e.scope.as_deref(), true, &|_| line.clone())?
                ])
            }
            ModelCommand::AddElement { kind, .. }
                if self.f.dialect.container_of_kind(&kind.0).is_some() =>
            {
                let s = after.subgraphs.last()?;
                let header = serialize::subgraph_header(s, self.f.dialect);
                let eol = self.eol;
                Some(vec![self.insertion(
                    s.parent.as_deref(),
                    false,
                    &|indent| format!("{header}{eol}{indent}end"),
                )?])
            }
            ModelCommand::AddElement { .. } => {
                let n = after.nodes.values().last()?;
                let line = node_decl(n, &SerializeStyle::default(), self.f.dialect);
                if let Some(r) = n.region.as_deref() {
                    return self.add_to_region(&after, r, &line);
                }
                Some(vec![
                    self.insertion(n.parent.as_deref(), false, &|_| line.clone())?
                ])
            }
            _ => None,
        }
    }

    /// A node added to the region block `region`: one line before its `end`, or a new block
    /// (keyword, the line, `end`) at the end of the top level when the document has none.
    fn add_to_region(&self, after: &GraphModel, region: &str, line: &str) -> Option<Vec<TextEdit>> {
        if let Some(r) = self.f.subgraph(region) {
            // Match the indent of the block's own last node when it has one.
            let last = self
                .f
                .nodes
                .values()
                .rfind(|n| n.region.as_deref() == Some(region));
            let end = r.spans.end.clone()?;
            let at = self.line_start(end.start);
            if let (Some(n), true) = (last, self.text[at..end.start].trim().is_empty()) {
                let indent = self.indent_at(n.spans.stmt.start);
                return Some(vec![TextEdit {
                    range: at..at,
                    new_text: format!("{indent}{line}{}", self.eol),
                }]);
            }
            return Some(vec![
                self.insertion(Some(region), false, &|_| line.to_string())?
            ]);
        }
        let keyword = after.subgraph(region)?.keyword;
        let eol = self.eol;
        Some(vec![self.insertion(None, false, &|indent| {
            format!("{keyword}{eol}{indent}    {line}{eol}{indent}end")
        })?])
    }

    // ---- reconnect --------------------------------------------------------------------

    fn reconnect(
        &self,
        edge: alp_core::ElementId,
        end: alp_core::model::EdgeEnd,
        to: alp_core::ElementId,
    ) -> Option<Vec<TextEdit>> {
        let f = self.f;
        let e = f.edge_by_eid(edge)?;
        let target = f
            .node_by_eid(to)
            .map(|n| n.name.clone())
            .or_else(|| f.subgraph_by_eid(to).map(|s| s.name.clone()))?;
        if f.edges
            .iter()
            .filter(|o| o.spans.stmt == e.spans.stmt)
            .count()
            != 1
        {
            return None;
        }
        let span = match end {
            alp_core::model::EdgeEnd::From => &e.spans.from,
            alp_core::model::EdgeEnd::To => &e.spans.to,
        };
        // The endpoint may carry a shape or `:::class`; only a bare id token is replaced.
        Some(vec![replace(span, target)])
    }

    // ---- diagram direction ------------------------------------------------------------

    fn diagram_direction(&self, value: &PropValue) -> Option<Vec<TextEdit>> {
        let f = self.f;
        match (value, &f.direction_span) {
            (PropValue::Str(s), Some(sp)) => Some(vec![replace(sp, s.clone())]),
            (PropValue::Str(s), None) => {
                let at = f.header_span.end;
                Some(vec![TextEdit {
                    range: at..at,
                    new_text: format!(" {s}"),
                }])
            }
            (PropValue::None, Some(sp)) => Some(vec![replace(&(f.header_span.end..sp.end), "")]),
            _ => None,
        }
    }

    // ---- set property -----------------------------------------------------------------

    fn set_property(
        &self,
        id: alp_core::ElementId,
        key: &str,
        value: &PropValue,
    ) -> Option<Vec<TextEdit>> {
        let f = self.f;
        let own = if let Some(n) = f.node_by_eid(id) {
            self.node_property(n, key, value)
        } else if let Some(e) = f.edge_by_eid(id) {
            self.edge_property(e, key, value)
        } else {
            let s = f.subgraph_by_eid(id)?;
            self.subgraph_property(s, key, value)
        };
        match own {
            Some(edits) => Some(edits),
            // Any other key is metadata in an `@{ }` block.
            None => {
                let change = self.meta_change(id, key, value)?;
                self.meta_edits(id, &[change])
            }
        }
    }

    fn rename(&self, name: &str, to: &str) -> Option<Vec<TextEdit>> {
        let mentions = self.f.mentions.get(name)?;
        let mut seen: HashSet<(usize, usize)> = HashSet::new();
        let mut out = Vec::new();
        for m in mentions {
            if m.role == MentionRole::ClassName {
                continue;
            }
            if seen.insert((m.span.start, m.span.end)) {
                out.push(replace(&m.span, to));
            }
        }
        (!out.is_empty()).then_some(out)
    }

    fn node_property(&self, n: &Node, key: &str, value: &PropValue) -> Option<Vec<TextEdit>> {
        match key {
            "id" => self.rename(&n.name, value.as_str()?),
            "label" => {
                // `None` is an emptied field: an explicit empty label, not the id.
                let text = label_text(value)?;
                let label = Label {
                    raw: String::new(),
                    text: text.to_string(),
                    markdown: !text.is_empty() && n.label.as_ref().is_some_and(|l| l.markdown),
                    quoted: false,
                };
                match &n.spans.label {
                    LabelSite::Classic(sp) => {
                        Some(vec![replace(sp, fmt_label(&label_plain(&label), false))])
                    }
                    LabelSite::Data(sp) => Some(vec![replace(
                        sp,
                        if label.markdown {
                            serialize::quote_if_needed(text, true)
                        } else {
                            serialize::quote_always(text)
                        },
                    )]),
                    LabelSite::None => {
                        if !n.spans.data.is_empty() || !n.meta.is_empty() {
                            return None;
                        }
                        let (open, close) = match &n.spans.shape {
                            ShapeSite::None => ("[", "]"),
                            _ => return None,
                        };
                        let at = n.spans.id.end;
                        Some(vec![TextEdit {
                            range: at..at,
                            new_text: format!(
                                "{open}{}{close}",
                                fmt_label(&label_plain(&label), false)
                            ),
                        }])
                    }
                }
            }
            "shape" => {
                let written = value.as_str()?;
                let resolved = self.f.dialect.resolve_alias(written);
                let key = shapes::canonical_key(resolved)?;
                match &n.spans.shape {
                    ShapeSite::Classic { open, close } => {
                        let (o, c) = shapes::classic_for(key)?;
                        Some(vec![replace(open, o), replace(close, c)])
                    }
                    ShapeSite::Data { value } => Some(vec![replace(value, written)]),
                    ShapeSite::None => {
                        if !n.spans.data.is_empty() || n.label.is_some() {
                            return None;
                        }
                        let (o, c) = shapes::classic_for(key)?;
                        let at = n.spans.id.end;
                        Some(vec![TextEdit {
                            range: at..at,
                            new_text: format!("{o}{}{c}", n.name),
                        }])
                    }
                }
            }
            _ => None,
        }
    }

    fn edge_property(&self, e: &Edge, key: &str, value: &PropValue) -> Option<Vec<TextEdit>> {
        let sp: &EdgeSpans = &e.spans;
        match key {
            "label" => match (&sp.label_form, value) {
                // Clearing removes the label (an edge without one shows nothing).
                (LabelForm::Pipe, PropValue::Str(t)) if t.is_empty() => {
                    Some(vec![replace(sp.label_with_pipes.as_ref()?, "")])
                }
                (LabelForm::Inline, PropValue::Str(t)) if t.is_empty() => Some(vec![replace(
                    &sp.op,
                    edge_op(e.line, e.start, e.end, e.min_len),
                )]),
                (LabelForm::Inline, PropValue::None) => Some(vec![replace(
                    &sp.op,
                    edge_op(e.line, e.start, e.end, e.min_len),
                )]),
                (LabelForm::Pipe, PropValue::Str(t)) => {
                    let l = Label::plain(t.clone());
                    Some(vec![replace(sp.label.as_ref()?, fmt_label(&l, true))])
                }
                (LabelForm::Pipe, PropValue::None) => {
                    Some(vec![replace(sp.label_with_pipes.as_ref()?, "")])
                }
                (LabelForm::None, PropValue::Str(t)) if !t.is_empty() => {
                    let l = Label::plain(t.clone());
                    let at = sp.link.end;
                    Some(vec![TextEdit {
                        range: at..at,
                        new_text: format!("|{}|", fmt_label(&l, true)),
                    }])
                }
                (LabelForm::Inline, PropValue::Str(t)) => {
                    let l = Label::plain(t.clone());
                    Some(vec![replace(sp.label.as_ref()?, fmt_label(&l, false))])
                }
                _ => None,
            },
            "line" | "start_marker" | "end_marker" | "min_len" => {
                let inline = sp.label_form == LabelForm::Inline;
                let mut c = e.clone();
                let mut probe = self.f.clone();
                let i = probe.edges.iter().position(|x| x.eid == e.eid)?;
                probe.edges[i] = c.clone();
                let _ = edits::apply(
                    &mut probe,
                    &ModelCommand::SetProperty {
                        ids: vec![e.eid],
                        key: key.to_string(),
                        value: value.clone(),
                    },
                );
                c = probe.edges[i].clone();
                if inline {
                    // An invisible edge has no inline form: `A ~~~|text| B`.
                    if c.line == super::model::LineStyle::Invisible {
                        let text = fmt_label(c.label.as_ref()?, true);
                        let op = edge_op(c.line, c.start, c.end, c.min_len);
                        return Some(vec![replace(&sp.op, format!("{op}|{text}|"))]);
                    }
                    // `A -- text --> B`: the start link and the end link are separate tokens.
                    let (start, end) = serialize::inline_links(c.line, c.start, c.end, c.min_len)?;
                    return Some(vec![
                        replace(sp.op_start.as_ref()?, start),
                        replace(&sp.link, end),
                    ]);
                }
                Some(vec![replace(
                    &sp.link,
                    edge_op(c.line, c.start, c.end, c.min_len),
                )])
            }
            _ => None,
        }
    }

    fn subgraph_property(
        &self,
        s: &Subgraph,
        key: &str,
        value: &PropValue,
    ) -> Option<Vec<TextEdit>> {
        match key {
            "id" => {
                if !s.explicit_id {
                    return None;
                }
                self.rename(&s.name, value.as_str()?)
            }
            "title" | "label" => {
                let t = label_text(value)?;
                let l = label_plain(&Label {
                    raw: String::new(),
                    text: t.to_string(),
                    markdown: !t.is_empty() && s.title.markdown,
                    quoted: false,
                });
                match (&s.spans.title, &s.spans.id, s.explicit_id) {
                    (Some(sp), _, true) => Some(vec![replace(sp, fmt_label(&l, false))]),
                    // `subgraph "Title"`: the span is the quoted string itself.
                    (Some(sp), _, false) => Some(vec![replace(sp, serialize::quote_forced(&l))]),
                    (None, Some(id), true) => Some(vec![TextEdit {
                        range: id.end..id.end,
                        new_text: format!(" [{}]", fmt_label(&l, false)),
                    }]),
                    _ => None,
                }
            }
            "direction" => match (&s.spans.direction, value) {
                (Some((_, v)), PropValue::Str(d)) => Some(vec![replace(v, d.clone())]),
                _ => None,
            },
            _ => None,
        }
    }

    // ---- remove -----------------------------------------------------------------------

    fn remove(&self, ids: &[alp_core::ElementId]) -> Option<Vec<TextEdit>> {
        let f = self.f;
        if !f.link_styles.is_empty() {
            return None;
        }
        let mut gone_nodes: HashSet<&str> = HashSet::new();
        let mut gone_edges: HashSet<usize> = HashSet::new();
        for id in ids {
            if let Some(n) = f.node_by_eid(*id) {
                gone_nodes.insert(n.name.as_str());
            } else {
                gone_edges.insert(f.edges.iter().position(|e| e.eid == *id)?);
            }
        }
        for (i, e) in f.edges.iter().enumerate() {
            if gone_nodes.contains(e.from.as_str()) || gone_nodes.contains(e.to.as_str()) {
                gone_edges.insert(i);
            }
        }
        let mut stmts: Vec<Span> = Vec::new();
        for n in &gone_nodes {
            for m in f.mentions.get(*n)? {
                match m.role {
                    MentionRole::Vertex | MentionRole::StyleTarget | MentionRole::ClickTarget => {
                        stmts.push(m.stmt.clone())
                    }
                    MentionRole::ClassTarget => {
                        let single = f
                            .class_assigns
                            .iter()
                            .any(|a| a.span == m.stmt && a.targets.len() == 1);
                        if !single {
                            return None;
                        }
                        stmts.push(m.stmt.clone());
                    }
                    _ => return None,
                }
            }
        }
        for i in &gone_edges {
            stmts.push(f.edges[*i].spans.stmt.clone());
        }
        // A region left without nodes goes whole, its statements with it.
        let mut blocks: Vec<Span> = Vec::new();
        for s in f.subgraphs.iter().filter(|s| !s.semantic) {
            let mut members = f
                .nodes
                .values()
                .filter(|n| n.region.as_deref() == Some(s.name.as_str()))
                .peekable();
            if members.peek().is_some() && members.all(|n| gone_nodes.contains(n.name.as_str())) {
                blocks.push(s.spans.block.clone());
            }
        }
        stmts.retain(|st| {
            !blocks
                .iter()
                .any(|b| b.start <= st.start && st.end <= b.end)
        });
        let mut out = Vec::new();
        for b in &blocks {
            out.push(replace(&self.whole_lines(b)?, ""));
        }
        stmts.sort_by_key(|s| (s.start, s.end));
        stmts.dedup();
        for s in stmts {
            // Every edge written in the statement must go with it.
            if f.edges
                .iter()
                .enumerate()
                .any(|(i, e)| e.spans.stmt == s && !gone_edges.contains(&i))
            {
                return None;
            }
            // Surviving nodes that were only mentioned here keep a declaration.
            let mut keep: Vec<&Node> = Vec::new();
            for (name, ms) in &f.mentions {
                let Some(node) = f.nodes.get(name) else {
                    continue;
                };
                if gone_nodes.contains(name.as_str())
                    || !ms
                        .iter()
                        .any(|m| m.stmt == s && m.role == MentionRole::Vertex)
                {
                    continue;
                }
                if ms
                    .iter()
                    .all(|m| m.stmt == s || !matches!(m.role, MentionRole::Vertex))
                {
                    keep.push(node);
                }
            }
            keep.sort_by_key(|n| n.seq);
            let lines = self.whole_lines(&s)?;
            if keep.is_empty() {
                out.push(replace(&lines, ""));
            } else {
                let indent = self.indent_at(s.start);
                let style = SerializeStyle::default();
                let body: Vec<String> = keep
                    .iter()
                    .map(|n| format!("{indent}{}", node_decl(n, &style, f.dialect)))
                    .collect();
                let tail = if lines.end > s.end && self.text[..lines.end].ends_with('\n') {
                    self.eol
                } else {
                    ""
                };
                out.push(replace(&lines, format!("{}{tail}", body.join(self.eol))));
            }
        }
        Some(out)
    }
}

/// The text of a label value; `None` (an emptied field) is the empty text.
fn label_text(v: &PropValue) -> Option<&str> {
    match v {
        PropValue::None => Some(""),
        v => v.as_str(),
    }
}

fn label_plain(l: &Label) -> Label {
    Label {
        raw: String::new(),
        text: l.text.clone(),
        markdown: l.markdown,
        quoted: false,
    }
}
