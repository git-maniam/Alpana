//! Minimal text edits for Event Modeling commands (`DiagramKind::plan_edits`, spec §10.3).
//!
//! Each command becomes byte-range edits on the source the model was parsed from. A plan is only
//! returned after [`checked_plan`] has re-parsed the edited text and compared its canonical form
//! with the model after the command; a plan that does not match becomes `None` and the engine
//! regenerates the body. Property edits are here; adding, removing, connecting and moving are in
//! [`super::plan_struct`].

use super::model::{DataBlock, EventModeling, Frame};
use super::parser;
use super::serialize::inline_text;
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, ModelCommand, SerializeStyle};
use alp_core::plan_check::checked_plan;
use alp_core::{ElementId, ParseInput};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::{Span, TextEdit};
use alp_mermaid_common::preamble::parse_preamble;

/// Entry point used by the `DiagramKind` implementation.
pub fn plan(before: &dyn DiagramModel, cst: &Cst, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
    let m = before.as_any().downcast_ref::<EventModeling>()?;
    let mut after = m.clone();
    after.apply(cmd).ok()?;
    let expected = after.serialize(&SerializeStyle::default());
    let cx = Cx {
        m,
        after: &after,
        text: &cst.text,
        eol: cst.eol(),
    };
    let edits = normalise(cx.raw(cmd)?)?;
    if edits.is_empty() {
        return None;
    }
    checked_plan(&cst.text, edits, &expected, canonical_of)
}

/// The canonical body of `text`, or `None` when it has errors or no model.
pub(super) fn canonical_of(text: &str) -> Option<String> {
    let pre = parse_preamble(text);
    let empty = serde_json::json!({});
    let cfg = EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &empty,
            directives: &empty,
            site: &empty,
        },
        &super::KIND.defaults(),
    );
    let input = ParseInput {
        src: text,
        body_start: pre.body_start,
        preamble: &pre,
        config: &cfg,
        base: None,
    };
    match parser::parse(&input) {
        ParseOutcome::Parsed(out) => {
            if out
                .diagnostics
                .iter()
                .any(|d| d.severity == alp_mermaid_common::Severity::Error)
            {
                return None;
            }
            out.model.map(|m| m.serialize(&SerializeStyle::default()))
        }
        ParseOutcome::NotYetImplemented => None,
    }
}

/// Sort, drop exact duplicates, reject overlaps.
fn normalise(mut edits: Vec<TextEdit>) -> Option<Vec<TextEdit>> {
    edits.sort_by_key(|e| (e.range.start, e.range.end));
    edits.dedup_by(|a, b| a.range == b.range && a.new_text == b.new_text);
    for w in edits.windows(2) {
        let touching =
            w[0].range.is_empty() && w[1].range.is_empty() && w[0].range.start == w[1].range.start;
        if w[1].range.start < w[0].range.end || touching {
            return None;
        }
    }
    Some(edits)
}

pub(super) fn replace(range: &Span, text: impl Into<String>) -> TextEdit {
    TextEdit {
        range: range.clone(),
        new_text: text.into(),
    }
}

pub(super) fn insert(at: usize, text: impl Into<String>) -> TextEdit {
    TextEdit {
        range: at..at,
        new_text: text.into(),
    }
}

/// Planning context: the model before and after the command, and the source text.
pub(super) struct Cx<'a> {
    pub(super) m: &'a EventModeling,
    pub(super) after: &'a EventModeling,
    pub(super) text: &'a str,
    pub(super) eol: &'static str,
}

impl Cx<'_> {
    fn raw(&self, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
        match cmd {
            ModelCommand::SetProperty { ids, key, .. } => {
                let mut all = Vec::new();
                for id in ids {
                    all.extend(self.set_property(*id, key)?);
                }
                Some(all)
            }
            ModelCommand::SetDiagramProperty { key, .. } if key == "notation" => self.notation(),
            ModelCommand::AddElement { .. } => self.add(),
            ModelCommand::Connect { .. } => self.connect(),
            ModelCommand::Reconnect { edge, end, to } => self.reconnect(*edge, *end, *to),
            ModelCommand::RemoveElements { .. } => self.remove(),
            ModelCommand::Reorder { id, .. } => self.reorder(*id),
            _ => None,
        }
    }

    // ---- text helpers --------------------------------------------------------------------

    pub(super) fn line_start(&self, pos: usize) -> usize {
        self.text[..pos.min(self.text.len())]
            .rfind('\n')
            .map_or(0, |i| i + 1)
    }

    pub(super) fn line_end(&self, pos: usize) -> usize {
        parser::line_end(self.text, pos)
    }

    pub(super) fn indent_at(&self, pos: usize) -> String {
        let s = self.line_start(pos);
        self.text[s..]
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect()
    }

    /// True when only blanks precede `pos` on its line.
    pub(super) fn starts_line(&self, pos: usize) -> bool {
        self.text[self.line_start(pos)..pos].trim().is_empty()
    }

    /// The whole lines (with their line break) of a statement, when nothing but blanks or a
    /// trailing comment shares them.
    pub(super) fn whole_lines(&self, span: &Span) -> Option<Span> {
        if !self.starts_line(span.start) {
            return None;
        }
        let le = self.line_end(span.end);
        let tail = self.text[span.end..le].trim();
        if !(tail.is_empty() || tail.starts_with("%%") || tail.starts_with("//")) {
            return None;
        }
        let next = if le < self.text.len() {
            le + if self.text[le..].starts_with("\r\n") { 2 } else { 1 }
        } else {
            le
        };
        if next == le {
            // The last line has no break: take the one before it instead.
            let ls = self.line_start(span.start);
            if ls == 0 {
                return Some(0..le);
            }
            let cut = if self.text[..ls].ends_with("\r\n") { 2 } else { 1 };
            return Some(ls - cut..le);
        }
        Some(self.line_start(span.start)..next)
    }

    /// An insertion of `lines` as new lines after the line that contains `anchor_end`.
    pub(super) fn insert_lines_after(
        &self,
        anchor_end: usize,
        indent: &str,
        lines: &[String],
    ) -> TextEdit {
        let at = self.line_end(anchor_end);
        let mut s = String::new();
        for (i, l) in lines.iter().enumerate() {
            s.push_str(self.eol);
            // Only the first line is indented; the rest of a block is verbatim.
            if i == 0 {
                s.push_str(indent);
            }
            s.push_str(l);
        }
        insert(at, s)
    }

    /// The edit that removes `span` and the blanks before it on its line.
    pub(super) fn delete_token(&self, span: &Span) -> TextEdit {
        let b = self.text.as_bytes();
        let mut s = span.start;
        while s > 0 && matches!(b[s - 1], b' ' | b'\t') {
            s -= 1;
        }
        replace(&(s..span.end), "")
    }

    /// One level of indentation as used in the file (four spaces when it has none).
    pub(super) fn indent_unit(&self) -> String {
        self.m
            .frames
            .first()
            .map(|f| self.indent_at(f.spans.stmt.start))
            .filter(|i| !i.is_empty())
            .or_else(|| {
                self.m
                    .data
                    .first()
                    .map(|d| self.indent_at(d.spans.stmt.start))
                    .filter(|i| !i.is_empty())
            })
            .unwrap_or_else(|| "    ".to_owned())
    }

    /// The end of the last statement of the body.
    pub(super) fn last_statement_end(&self) -> usize {
        let m = self.m;
        let ends = m
            .frames
            .iter()
            .map(|f| f.spans.stmt.end)
            .chain(m.data.iter().map(|d| d.spans.stmt.end))
            .chain(m.other.iter().map(|p| p.span.end));
        ends.max().unwrap_or(m.header_span.end)
    }

    pub(super) fn after_frame(&self, id: ElementId) -> Option<&Frame> {
        self.after.frames.iter().find(|f| f.eid == id)
    }

    // ---- properties ----------------------------------------------------------------------

    fn set_property(&self, id: ElementId, key: &str) -> Option<Vec<TextEdit>> {
        if let Some(i) = self.m.frame_index(id) {
            let a = self.after_frame(id)?;
            return self.set_frame(&self.m.frames[i], a, key);
        }
        let i = self.m.data_index(id)?;
        let a = self.after.data.iter().find(|d| d.eid == id)?;
        self.set_data(&self.m.data[i], a, key)
    }

    fn set_frame(&self, f: &Frame, a: &Frame, key: &str) -> Option<Vec<TextEdit>> {
        match key {
            "number" => {
                if f.number == a.number {
                    return None;
                }
                let mut out = vec![replace(&f.spans.number, a.number.clone())];
                for g in &self.m.frames {
                    for r in g.refs.iter().filter(|r| r.number == f.number) {
                        out.push(replace(&r.num_span, a.number.clone()));
                    }
                }
                for p in &self.m.other {
                    if let Some((n, span)) = &p.frame_ref {
                        if *n == f.number {
                            out.push(replace(span, a.number.clone()));
                        }
                    }
                }
                Some(out)
            }
            "type" => (f.ty_word != a.ty_word).then(|| vec![replace(&f.spans.ty, a.ty_word.clone())]),
            "reset" => (f.kw != a.kw).then(|| vec![replace(&f.spans.kw, a.kw.clone())]),
            "label" | "entity" | "namespace" => {
                (f.entity != a.entity).then(|| vec![replace(&f.spans.entity, a.entity.clone())])
            }
            "data" => self.set_inline(f, a),
            "data_type" => self.set_inline_type(f, a),
            "data_ref" => self.set_data_ref(f, a),
            _ => None,
        }
    }

    fn set_inline(&self, f: &Frame, a: &Frame) -> Option<Vec<TextEdit>> {
        match (&f.inline, &a.inline) {
            (Some(o), Some(n)) => (o.value != n.value).then(|| vec![replace(&o.value_span, n.value.clone())]),
            (Some(o), None) => Some(vec![self.delete_token(&o.span)]),
            (None, Some(n)) => Some(vec![insert(
                f.spans.stmt.end,
                format!(" {}", inline_text(n.ty.as_deref(), &n.value)),
            )]),
            (None, None) => None,
        }
    }

    fn set_inline_type(&self, f: &Frame, a: &Frame) -> Option<Vec<TextEdit>> {
        let (o, n) = (f.inline.as_ref()?, a.inline.as_ref()?);
        match (&o.ty_span, &n.ty) {
            (Some(s), Some(t)) => (o.ty.as_ref() != Some(t)).then(|| vec![replace(s, format!("`{t}`"))]),
            (Some(s), None) => Some(vec![replace(&(s.start..o.value_span.start), "")]),
            (None, Some(t)) => Some(vec![insert(o.value_span.start, format!("`{t}`"))]),
            (None, None) => None,
        }
    }

    fn set_data_ref(&self, f: &Frame, a: &Frame) -> Option<Vec<TextEdit>> {
        match (&f.data_ref, &a.data_ref) {
            (Some(o), Some(n)) => (o.name != n.name).then(|| vec![replace(&o.name_span, n.name.clone())]),
            (Some(o), None) => Some(vec![self.delete_token(&o.span)]),
            (None, Some(n)) => Some(vec![insert(f.arrows_end(), format!(" [[{}]]", n.name))]),
            (None, None) => None,
        }
    }

    fn set_data(&self, d: &DataBlock, a: &DataBlock, key: &str) -> Option<Vec<TextEdit>> {
        match key {
            "name" | "label" => {
                if d.name == a.name {
                    return None;
                }
                let mut out = vec![replace(&d.spans.name, a.name.clone())];
                let first = self.m.data.iter().position(|x| x.name == d.name) == self.m.data_index(d.eid);
                if first {
                    for f in &self.m.frames {
                        if let Some(r) = f.data_ref.as_ref().filter(|r| r.name == d.name) {
                            out.push(replace(&r.name_span, a.name.clone()));
                        }
                    }
                }
                Some(out)
            }
            "data_type" => match (&d.spans.ty, &a.ty) {
                (Some(s), Some(t)) => (d.ty.as_ref() != Some(t)).then(|| vec![replace(s, format!("`{t}`"))]),
                (Some(s), None) => Some(vec![self.delete_token(s)]),
                (None, Some(t)) => Some(vec![insert(d.spans.name.end, format!(" `{t}`"))]),
                (None, None) => None,
            },
            "body" => {
                if d.body == a.body {
                    return None;
                }
                let sp = &d.spans.body;
                let new = a.body.replace('\n', self.eol);
                let closes_next = self.text[sp.end..].starts_with('}');
                Some(vec![match (d.body.is_empty(), a.body.is_empty()) {
                    (true, _) if closes_next => insert(sp.start, format!("{new}{}", self.eol)),
                    (true, _) => insert(sp.start, new),
                    (false, true) => replace(&(sp.start..d.spans.stmt.end - 1), ""),
                    (false, false) => replace(sp, new),
                }])
            }
            _ => None,
        }
    }

    fn notation(&self) -> Option<Vec<TextEdit>> {
        let mut out = Vec::new();
        for f in &self.m.frames {
            let a = self.after_frame(f.eid)?;
            if f.kw != a.kw {
                out.push(replace(&f.spans.kw, a.kw.clone()));
            }
            if f.ty_word != a.ty_word {
                out.push(replace(&f.spans.ty, a.ty_word.clone()));
            }
        }
        Some(out)
    }
}
