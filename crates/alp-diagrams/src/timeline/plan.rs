//! Minimal text edits for Timeline commands (`DiagramKind::plan_edits`, spec §10.3).
//!
//! Each command becomes byte-range edits on the source the model was parsed from. The result is
//! only returned after [`checked_plan`] has re-parsed the edited text and compared its canonical
//! form with the model after the command, so a wrong plan becomes `None` (the engine regenerates
//! the body). Structure edits (add, remove, move) are in `plan_struct`.

use super::model::{Loc, Timeline};
use super::parser;
use super::plan_struct::structure;
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, ModelCommand, PropValue, SerializeStyle};
use alp_core::plan_check::checked_plan;
use alp_core::{ElementId, ParseInput};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::{Span, TextEdit};
use alp_mermaid_common::preamble::{
    parse_preamble, remove_frontmatter_value, set_frontmatter_value,
};

/// Entry point used by the `DiagramKind` implementation.
pub fn plan(before: &dyn DiagramModel, cst: &Cst, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
    let m = before.as_any().downcast_ref::<Timeline>()?;
    if m.header_inline {
        // The statement on the `timeline` line has no line of its own to edit: regenerate.
        return None;
    }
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

/// Planning context: the model before and after the command, and the source text.
pub(super) struct Cx<'a> {
    pub m: &'a Timeline,
    pub after: &'a Timeline,
    pub text: &'a str,
    pub eol: &'static str,
}

impl Cx<'_> {
    fn raw(&self, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
        match cmd {
            ModelCommand::SetProperty { ids, key, value } => {
                let mut all = Vec::new();
                for id in ids {
                    all.extend(self.set_prop(*id, key, value)?);
                }
                Some(all)
            }
            ModelCommand::SetDiagramProperty { key, value } => self.diagram(key, value),
            ModelCommand::AddElement { .. }
            | ModelCommand::RemoveElements { .. }
            | ModelCommand::Reorder { .. }
            | ModelCommand::Reparent { .. } => structure(self, cmd),
            _ => None,
        }
    }

    // ---- text helpers ------------------------------------------------------------------

    pub fn ends_with_newline(&self, end: usize) -> bool {
        self.text.get(..end).is_some_and(|t| t.ends_with('\n'))
    }

    /// Delete `span` (whole lines); a last line without a terminator takes the one before it.
    pub fn delete_span(&self, span: &Span) -> TextEdit {
        if !self.ends_with_newline(span.end) && span.start > 0 {
            let cut = if self.text[..span.start].ends_with("\r\n") {
                2
            } else {
                1
            };
            return replace(&(span.start - cut..span.end), "");
        }
        replace(span, "")
    }

    /// Insert `line` as a new line after the one that ends at `end`.
    pub fn insert_after(&self, end: usize, line: &str) -> TextEdit {
        if self.ends_with_newline(end) {
            replace(&(end..end), format!("{line}{}", self.eol))
        } else {
            replace(&(end..end), format!("{}{line}", self.eol))
        }
    }

    /// Insert `line` as a new line before the one that starts at `start`.
    pub fn insert_before(&self, start: usize, line: &str) -> TextEdit {
        replace(&(start..start), format!("{line}{}", self.eol))
    }

    pub fn slice(&self, span: &Span) -> &str {
        self.text.get(span.clone()).unwrap_or("")
    }

    /// One level of indentation: the difference between a section and its first period, else
    /// four spaces.
    pub fn unit(&self) -> String {
        for s in &self.m.sections {
            if let Some(p) = s.periods.first() {
                let si = self.slice(&s.spans.indent);
                if let Some(rest) = self.slice(&p.spans.indent).strip_prefix(si) {
                    if !rest.is_empty() {
                        return rest.to_owned();
                    }
                }
            }
        }
        "    ".to_owned()
    }

    /// The indentation of section lines.
    pub fn section_indent(&self) -> String {
        match self.m.sections.first() {
            Some(s) => self.slice(&s.spans.indent).to_owned(),
            None => match self.m.loose.first() {
                Some(p) => self.slice(&p.spans.indent).to_owned(),
                None => "    ".to_owned(),
            },
        }
    }

    /// The indentation for a period in group `g`, ignoring `skip`.
    pub fn period_indent(&self, g: Option<usize>, skip: Option<ElementId>) -> String {
        if let Some(p) = self.m.periods(g).iter().find(|p| Some(p.eid) != skip) {
            return self.slice(&p.spans.indent).to_owned();
        }
        match g {
            Some(si) => match self.m.sections.get(si) {
                Some(s) => self.slice(&s.spans.indent).to_owned() + &self.unit(),
                None => self.section_indent() + &self.unit(),
            },
            None => self.section_indent(),
        }
    }

    // ---- properties --------------------------------------------------------------------

    fn set_prop(&self, id: ElementId, key: &str, _v: &PropValue) -> Option<Vec<TextEdit>> {
        match (self.m.locate(id)?, self.after.locate(id)?, key) {
            (Loc::Section(i), Loc::Section(j), "label") => {
                let (a, b) = (self.m.sections.get(i)?, self.after.sections.get(j)?);
                Some(self.text_edit(&a.spans.text, &a.name, &b.name))
            }
            (Loc::Period(g, p), Loc::Period(g2, p2), "label") => {
                let (a, b) = (self.m.period(g, p)?, self.after.period(g2, p2)?);
                Some(self.text_edit(&a.spans.text, &a.text, &b.text))
            }
            (Loc::Event(g, p, e), Loc::Event(g2, p2, e2), "label") => {
                let a = self.m.period(g, p)?.events.get(e)?;
                let b = self.after.period(g2, p2)?.events.get(e2)?;
                Some(self.text_edit(&a.spans.text, &a.text, &b.text))
            }
            (Loc::Period(g, p), Loc::Period(g2, p2), "events") => {
                let (a, b) = (self.m.period(g, p)?, self.after.period(g2, p2)?);
                if a.events.len() != b.events.len() {
                    return None;
                }
                let mut out = Vec::new();
                for (x, y) in a.events.iter().zip(&b.events) {
                    out.extend(self.text_edit(&x.spans.text, &x.text, &y.text));
                }
                Some(out)
            }
            _ => None,
        }
    }

    fn text_edit(&self, span: &Span, old: &str, new: &str) -> Vec<TextEdit> {
        if old == new {
            Vec::new()
        } else {
            vec![replace(span, new)]
        }
    }

    // ---- diagram properties ---------------------------------------------------------------

    fn diagram(&self, key: &str, value: &PropValue) -> Option<Vec<TextEdit>> {
        match key {
            "title" => self.title(),
            "direction" => self.direction(),
            "disableMulticolor" => {
                let path = ["config", "timeline", "disableMulticolor"];
                match value {
                    PropValue::None => remove_frontmatter_value(self.text, &path),
                    PropValue::Bool(b) => set_frontmatter_value(self.text, &path, (*b).into()),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn title(&self) -> Option<Vec<TextEdit>> {
        match (self.m.title.as_ref(), self.after.title.as_ref()) {
            (Some(o), Some(n)) if o.text == n.text => Some(Vec::new()),
            (Some(o), Some(n)) => Some(vec![replace(&o.text_span, n.text.clone())]),
            (Some(o), None) => Some(vec![self.delete_span(&o.line)]),
            (None, Some(n)) => {
                let line = format!("{}title {}", self.section_indent(), n.text);
                Some(vec![self.insert_after(self.m.header_full.end, &line)])
            }
            (None, None) => Some(Vec::new()),
        }
    }

    fn direction(&self) -> Option<Vec<TextEdit>> {
        let (old, new) = (self.m.direction, self.after.direction);
        if old == new {
            return Some(Vec::new());
        }
        match (self.m.dir_span.as_ref(), new) {
            (Some(span), Some(d)) => Some(vec![replace(span, d.word())]),
            (Some(span), None) => Some(vec![replace(&(self.m.header.end..span.end), "")]),
            (None, Some(d)) => Some(vec![replace(
                &(self.m.header.end..self.m.header.end),
                format!(" {}", d.word()),
            )]),
            (None, None) => Some(Vec::new()),
        }
    }
}
