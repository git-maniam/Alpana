//! Minimal text edits for Packet commands (`DiagramKind::plan_edits`, spec §10.3).
//!
//! The plan is a diff between the model before and after the command, field by field:
//!
//! - a field whose bits changed gets its bits token replaced (so the `+n` followers of a resized
//!   field stay untouched, and absolute followers are rewritten);
//! - a field whose name changed gets its name token replaced;
//! - an added field is a new line next to a neighbour, with the neighbour's indentation;
//! - a removed field is its line;
//! - a moved field is its old line deleted and the same text (with new bits) inserted.
//!
//! A plan is only returned after [`checked_plan`] has re-parsed the edited text and compared its
//! canonical form with the model after the command; otherwise the planner returns `None` and the
//! engine regenerates the body. Batches and edges have no plan.

use super::model::{Field, Packet};
use super::parser;
use super::serialize::{encode_label, field_line};
use alp_core::kind::ParseOutcome;
use alp_core::model::{DiagramModel, ModelCommand, PropValue, SerializeStyle};
use alp_core::plan_check::checked_plan;
use alp_core::{ElementId, ParseInput};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::diag::TextEdit;
use alp_mermaid_common::preamble::{
    parse_preamble, remove_frontmatter_value, set_frontmatter_value,
};
use std::collections::HashSet;

/// Entry point used by the `DiagramKind` implementation.
pub fn plan(before: &dyn DiagramModel, cst: &Cst, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
    let m = before.as_any().downcast_ref::<Packet>()?;
    let mut after = m.clone();
    after.apply(cmd).ok()?;
    let expected = after.serialize(&SerializeStyle::default());
    let cx = Cx {
        m,
        after: &after,
        text: &cst.text,
        eol: cst.eol(),
    };
    let raw = match cmd {
        ModelCommand::SetDiagramProperty { key, value } => cx.diagram(key, value)?,
        ModelCommand::Reorder { id, .. } => cx.fields(Some(*id))?,
        ModelCommand::AddElement { .. }
        | ModelCommand::RemoveElements { .. }
        | ModelCommand::SetProperty { .. } => cx.fields(None)?,
        _ => return None,
    };
    let edits = normalise(raw)?;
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
        let both_empty = w[0].range.is_empty() && w[1].range.is_empty();
        if w[1].range.start < w[0].range.end || (both_empty && w[0].range == w[1].range) {
            return None;
        }
    }
    Some(edits)
}

fn edit(range: std::ops::Range<usize>, new_text: impl Into<String>) -> TextEdit {
    TextEdit {
        range,
        new_text: new_text.into(),
    }
}

/// Planning context: the model before and after the command, and the source text.
struct Cx<'a> {
    m: &'a Packet,
    after: &'a Packet,
    text: &'a str,
    eol: &'static str,
}

/// The bits of a field, for comparing before and after.
fn bits_of(f: &Field) -> (super::model::Notation, u32, u32) {
    (f.notation, f.start, f.width)
}

impl Cx<'_> {
    fn slice(&self, r: std::ops::Range<usize>) -> Option<&str> {
        self.text.get(r)
    }

    /// The indentation of a field line.
    fn indent_of(&self, f: &Field) -> Option<&str> {
        self.slice(f.spans.line_start..f.spans.spec.start)
    }

    /// The indentation new lines get: the first field's, else four spaces.
    fn default_indent(&self) -> String {
        self.m
            .fields
            .first()
            .and_then(|f| self.indent_of(f))
            .unwrap_or("    ")
            .to_owned()
    }

    /// An edit that adds `line` (no indentation or break) as a new line after the line that
    /// ends at `line_end` / `full_end`.
    fn insert_after_line(&self, line_end: usize, full_end: usize, line: &str) -> TextEdit {
        if full_end > line_end {
            edit(full_end..full_end, format!("{line}{}", self.eol))
        } else {
            edit(line_end..line_end, format!("{}{line}", self.eol))
        }
    }

    // ---- fields -----------------------------------------------------------------------------

    fn fields(&self, moved: Option<ElementId>) -> Option<Vec<TextEdit>> {
        let (b, a) = (&self.m.fields, &self.after.fields);
        let b_ids: HashSet<ElementId> = b.iter().map(|f| f.eid).collect();
        let a_ids: HashSet<ElementId> = a.iter().map(|f| f.eid).collect();
        let survivors = |list: &[Field], other: &HashSet<ElementId>| -> Vec<ElementId> {
            list.iter()
                .map(|f| f.eid)
                .filter(|id| other.contains(id) && Some(*id) != moved)
                .collect()
        };
        if survivors(b, &a_ids) != survivors(a, &b_ids) {
            return None;
        }
        let mut edits = Vec::new();
        let mut inserts = 0;
        for f in b {
            if !a_ids.contains(&f.eid) || Some(f.eid) == moved {
                edits.push(edit(f.spans.line_start..f.spans.full_end, ""));
            }
        }
        for (j, f) in a.iter().enumerate() {
            let old = b.iter().find(|o| o.eid == f.eid);
            let is_moved = Some(f.eid) == moved && old.is_some();
            match old {
                Some(o) if !is_moved => edits.extend(self.change(o, f)?),
                _ => {
                    inserts += 1;
                    edits.push(self.insert(j, f, old, &b_ids, moved)?);
                }
            }
        }
        (inserts <= 1).then_some(edits)
    }

    /// Replace the bits and the name of a field that changed.
    fn change(&self, old: &Field, new: &Field) -> Option<Vec<TextEdit>> {
        let mut out = Vec::new();
        if bits_of(old) != bits_of(new) {
            out.push(edit(old.spans.spec.clone(), new.spec_text()));
        }
        if old.label != new.label {
            out.push(edit(old.spans.label.clone(), encode_label(&new.label)));
        }
        Some(out)
    }

    /// The edit that puts field `f` (at index `j` after the command) into the text. `old` is
    /// its former self when it moved: the line is rebuilt from the old one.
    fn insert(
        &self,
        j: usize,
        f: &Field,
        old: Option<&Field>,
        b_ids: &HashSet<ElementId>,
        moved: Option<ElementId>,
    ) -> Option<TextEdit> {
        let a = &self.after.fields;
        let stable = |x: &Field| b_ids.contains(&x.eid) && Some(x.eid) != moved;
        let next = a.iter().skip(j + 1).find(|x| stable(x));
        let prev = a[..j].iter().rev().find(|x| stable(x));
        let neighbour = |id: ElementId| self.m.field(id);
        let indent = match (next, prev) {
            (Some(n), _) => neighbour(n.eid).and_then(|n| self.indent_of(n)),
            (None, Some(p)) => neighbour(p.eid).and_then(|p| self.indent_of(p)),
            _ => None,
        }
        .map_or_else(|| self.default_indent(), str::to_owned);
        let line = match old {
            Some(o) => self.moved_line(o, f)?,
            None => format!("{indent}{}", field_line(&f.spec_text(), &f.label)),
        };
        if let Some(n) = next {
            let n = neighbour(n.eid)?;
            let at = n.spans.line_start;
            return Some(edit(at..at, format!("{line}{}", self.eol)));
        }
        let (line_end, full_end) = match prev {
            Some(p) => {
                let p = neighbour(p.eid)?;
                (p.spans.line_end, p.spans.full_end)
            }
            None => (self.m.last_line_end, self.m.last_full_end),
        };
        Some(self.insert_after_line(line_end, full_end, &line))
    }

    /// The old line of a moved field with its new bits and name, comment and spacing kept.
    fn moved_line(&self, old: &Field, new: &Field) -> Option<String> {
        let s = &old.spans;
        let spec = if bits_of(old) == bits_of(new) {
            self.slice(s.spec.clone())?.to_owned()
        } else {
            new.spec_text()
        };
        let label = if old.label == new.label {
            self.slice(s.label.clone())?.to_owned()
        } else {
            encode_label(&new.label)
        };
        Some(format!(
            "{}{spec}{}{label}{}",
            self.slice(s.line_start..s.spec.start)?,
            self.slice(s.spec.end..s.label.start)?,
            self.slice(s.label.end..s.line_end)?,
        ))
    }

    // ---- diagram properties ---------------------------------------------------------------------

    fn diagram(&self, key: &str, value: &PropValue) -> Option<Vec<TextEdit>> {
        match key {
            "title" => self.title(),
            "bitsPerRow" | "showBits" | "bitOrder" => {
                let path = ["config", "packet", key];
                match value {
                    PropValue::None => remove_frontmatter_value(self.text, &path),
                    PropValue::Int(n) => set_frontmatter_value(self.text, &path, (*n).into()),
                    PropValue::Bool(b) => set_frontmatter_value(self.text, &path, (*b).into()),
                    PropValue::Str(s) => {
                        set_frontmatter_value(self.text, &path, s.as_str().into())
                    }
                    PropValue::Num(_) => None,
                }
            }
            _ => None,
        }
    }

    fn title(&self) -> Option<Vec<TextEdit>> {
        let (old, new) = (self.m.title.as_ref(), self.after.title.as_ref());
        match (old, new) {
            (Some(o), Some(n)) if o.text == n.text => Some(Vec::new()),
            (Some(o), Some(n)) => Some(vec![if o.text_span.is_empty() {
                edit(o.stmt.end..o.stmt.end, format!(" {}", n.text))
            } else {
                edit(o.text_span.clone(), n.text.clone())
            }]),
            (Some(o), None) if o.inline => {
                Some(vec![edit(self.m.header_span.end..o.stmt.end, "")])
            }
            (Some(o), None) => Some(vec![edit(o.line_start..o.full_end, "")]),
            (None, Some(n)) => {
                let line = format!("{}title {}", self.default_indent(), n.text);
                Some(vec![self.insert_after_line(
                    self.m.header_line_end,
                    self.m.header_full_end,
                    &line,
                )])
            }
            (None, None) => Some(Vec::new()),
        }
    }
}
