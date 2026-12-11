//! Minimal text edits for Gantt commands (`DiagramKind::plan_edits`, spec §10.3).
//!
//! Property commands are planned by comparing the model before and after the command: only the
//! fields that changed are replaced (a field keeps its place and spacing; when a task gains or
//! loses a tag, id or start its data is rewritten). Structural commands insert, delete or move
//! whole lines. Every plan is verified by [`checked_plan`]: the edited text must parse to the
//! model the command produces. Anything the planner does not cover returns `None` (the engine
//! regenerates the body): two statements on one line (`; B : ...`), batches that add or move,
//! and a moved block that ends the file without a line break.

use super::model::{Gantt, Item, SettingKind};
use super::parser;
use super::serialize::{section_line, setting_line, task_line};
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
    let m = before.as_any().downcast_ref::<Gantt>()?;
    let mut after = m.clone();
    after.apply(cmd).ok()?;
    let expected = after.serialize(&SerializeStyle::default());
    let cx = Cx { m, after: &after, text: &cst.text, eol: cst.eol() };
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
    let cfg = EffectiveConfig::resolve(ConfigSources { frontmatter: &empty, directives: &empty, site: &empty }, &super::KIND.defaults());
    let input = ParseInput { src: text, body_start: pre.body_start, preamble: &pre, config: &cfg, base: None };
    match parser::parse(&input) {
        ParseOutcome::Parsed(out) => {
            if out.diagnostics.iter().any(|d| d.severity == alp_mermaid_common::Severity::Error) {
                return None;
            }
            out.model.map(|m| m.serialize(&SerializeStyle::default()))
        }
        ParseOutcome::NotYetImplemented => None,
    }
}

fn normalise(mut edits: Vec<TextEdit>) -> Option<Vec<TextEdit>> {
    edits.sort_by_key(|e| (e.range.start, e.range.end));
    edits.dedup_by(|a, b| a.range == b.range && a.new_text == b.new_text);
    for w in edits.windows(2) {
        let touching = w[0].range.is_empty() && w[1].range.is_empty() && w[0].range.start == w[1].range.start;
        if w[1].range.start < w[0].range.end || touching {
            return None;
        }
    }
    Some(edits)
}

fn replace(range: &Span, text: impl Into<String>) -> TextEdit {
    TextEdit { range: range.clone(), new_text: text.into() }
}

/// The statement span of an item (not for non-statements).
fn stmt_of(item: &Item) -> Span {
    match item {
        Item::Section(s) => s.stmt.clone(),
        Item::Task(t) => t.stmt.clone(),
        Item::Setting(s) => s.stmt.clone(),
        Item::Verbatim(v) => v.span.clone(),
    }
}

struct Cx<'a> {
    m: &'a Gantt,
    after: &'a Gantt,
    text: &'a str,
    eol: &'static str,
}

impl Cx<'_> {
    fn raw(&self, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
        match cmd {
            ModelCommand::SetProperty { .. } | ModelCommand::SetDiagramProperty { .. } | ModelCommand::Connect { .. } => self.props(),
            ModelCommand::Batch(cmds) if cmds.iter().all(|c| matches!(c, ModelCommand::SetProperty { .. } | ModelCommand::SetDiagramProperty { .. } | ModelCommand::Connect { .. })) => self.props(),
            ModelCommand::AddElement { .. } => self.add(),
            ModelCommand::RemoveElements { .. } => self.remove(),
            ModelCommand::Reorder { id, .. } => self.moved(*id),
            ModelCommand::Reparent { ids, .. } if ids.len() == 1 => self.moved(ids[0]),
            _ => None,
        }
    }

    // ---- text helpers ------------------------------------------------------------------

    fn line_start(&self, pos: usize) -> usize {
        self.text[..pos.min(self.text.len())].rfind('\n').map_or(0, |i| i + 1)
    }

    fn line_end(&self, pos: usize) -> usize {
        let pos = pos.min(self.text.len());
        match self.text[pos..].find('\n') {
            Some(i) if pos + i > 0 && self.text.as_bytes()[pos + i - 1] == b'\r' => pos + i - 1,
            Some(i) => pos + i,
            None => self.text.len(),
        }
    }

    /// Start of the line after the one containing `pos`; `None` at the end of text without a
    /// final line break.
    fn next_line(&self, pos: usize) -> Option<usize> {
        self.text[pos.min(self.text.len())..].find('\n').map(|i| pos + i + 1)
    }

    fn indent_at(&self, pos: usize) -> String {
        self.text[self.line_start(pos)..].chars().take_while(|c| *c == ' ' || *c == '\t').collect()
    }

    /// The whole lines (with their break) of `span`, when nothing but blanks shares them.
    fn whole_lines(&self, span: &Span) -> Option<Span> {
        let ls = self.line_start(span.start);
        if !self.text[ls..span.start].trim().is_empty() {
            return None;
        }
        let le = self.line_end(span.end);
        if !self.text[span.end..le].trim().is_empty() {
            return None;
        }
        Some(ls..self.next_line(span.end).unwrap_or(self.text.len()))
    }

    // ---- property commands -------------------------------------------------------------

    fn props(&self) -> Option<Vec<TextEdit>> {
        let (m, a) = (self.m, self.after);
        let mut edits = Vec::new();
        if m.items.len() == a.items.len() {
            for (b, n) in m.items.iter().zip(&a.items) {
                self.item_edits(b, n, &mut edits)?;
            }
        } else {
            self.diagram_edits(&mut edits)?;
        }
        Some(edits)
    }

    fn item_edits(&self, b: &Item, n: &Item, out: &mut Vec<TextEdit>) -> Option<()> {
        match (b, n) {
            (Item::Section(x), Item::Section(y)) if x.eid == y.eid => {
                if x.name != y.name {
                    out.push(replace(&x.name_span, y.name.clone()));
                }
            }
            (Item::Setting(x), Item::Setting(y)) => {
                if x.kind != y.kind {
                    out.push(replace(&x.stmt, setting_line(y)));
                } else if x.value != y.value {
                    if x.value_span.is_empty() {
                        return None;
                    }
                    out.push(replace(&x.value_span, y.value.clone()));
                }
            }
            (Item::Task(x), Item::Task(y)) if x.eid == y.eid => {
                if x.name != y.name {
                    out.push(replace(&x.name_span, y.name.clone()));
                }
                let same_shape = x.tags.len() == y.tags.len() && x.id.is_some() == y.id.is_some() && x.start.is_some() == y.start.is_some();
                if same_shape {
                    let pairs = x.tags.iter().zip(&y.tags).chain(x.id.iter().zip(&y.id)).chain(x.start.iter().zip(&y.start)).chain(std::iter::once((&x.end, &y.end)));
                    for (fb, fa) in pairs {
                        if fb.text != fa.text {
                            out.push(replace(&fb.span, fa.text.clone()));
                        }
                    }
                } else {
                    let first = x.tags.iter().chain(x.id.iter()).chain(x.start.iter()).chain(std::iter::once(&x.end)).map(|f| f.span.start).min()?;
                    let lead = self.text.get(x.colon + 1..first)?;
                    out.push(replace(&(x.colon + 1..x.stmt.end), format!("{lead}{}", y.field_texts().join(", "))));
                }
            }
            (Item::Verbatim(_), Item::Verbatim(_)) => {}
            _ => return None,
        }
        Some(())
    }

    /// A diagram property was added or removed: a whole statement line appears or goes.
    fn diagram_edits(&self, out: &mut Vec<TextEdit>) -> Option<()> {
        let (m, a) = (self.m, self.after);
        let kinds: Vec<SettingKind> = SettingKind::CANONICAL.into_iter().filter(|k| !matches!(k, SettingKind::Excludes | SettingKind::Includes)).collect();
        for kind in kinds {
            let (had, has) = (m.setting(kind).is_some(), a.setting(kind).is_some());
            if had && !has {
                for item in &m.items {
                    if let Item::Setting(s) = item {
                        if s.kind == kind {
                            let r = self.whole_lines(&s.stmt)?;
                            out.push(replace(&r, ""));
                        }
                    }
                }
            } else if !had && has {
                let s = a.setting(kind)?;
                let (at, indent) = self.after_settings()?;
                out.push(TextEdit { range: at..at, new_text: format!("{indent}{}{}", setting_line(s), self.eol) });
            }
        }
        if out.is_empty() {
            None
        } else {
            Some(())
        }
    }

    /// Where a new setting line goes (after the last setting, else after the header) and its
    /// indent.
    fn after_settings(&self) -> Option<(usize, String)> {
        let last = self.m.items.iter().rev().find_map(|i| match i {
            Item::Setting(s) => Some(s.stmt.clone()),
            _ => None,
        });
        let (anchor, indent) = match last {
            Some(s) => (s.end, self.indent_at(s.start)),
            None => (self.m.header.end, self.first_indent()),
        };
        Some((self.next_line(anchor)?, indent))
    }

    fn first_indent(&self) -> String {
        self.m.items.first().map(|i| self.indent_at(stmt_of(i).start)).filter(|i| !i.is_empty()).unwrap_or_else(|| "    ".to_owned())
    }

    // ---- add ---------------------------------------------------------------------------

    fn indent_for(&self, items: &[Item], k: usize) -> String {
        let step = "    ";
        let indent_of = |i: &Item| self.indent_at(stmt_of(i).start);
        match &items[k] {
            Item::Section(_) => items.iter().find_map(|i| matches!(i, Item::Section(_)).then(|| indent_of(i))).unwrap_or_else(|| self.first_indent()),
            Item::Task(_) => {
                let line_item = |j: &usize| matches!(items[*j], Item::Task(_) | Item::Section(_));
                let prev = (0..k).rev().find(line_item);
                let next = (k + 1..items.len()).find(line_item);
                match (prev.map(|j| &items[j]), next.map(|j| &items[j])) {
                    (Some(t @ Item::Task(_)), _) => indent_of(t),
                    (Some(sec @ Item::Section(_)), _) => format!("{}{step}", indent_of(sec)),
                    (None, Some(t @ Item::Task(_))) => indent_of(t),
                    _ => self.first_indent(),
                }
            }
            _ => self.first_indent(),
        }
    }

    /// Where the line of `after.items[k]` goes: after the line of the nearest earlier element
    /// that exists in the old model, else in front of the nearest later one, else after the last
    /// statement of the body. `exclude` lists elements that are being moved. The result may be
    /// the end of a text without a final line break.
    fn insertion_point(&self, k: usize, exclude: &[ElementId]) -> Option<usize> {
        let a = &self.after.items;
        let old_stmt = |i: &Item| -> Option<Span> {
            let e = Gantt::eid_of(i).filter(|e| !exclude.contains(e))?;
            self.m.index_of(e).map(|j| stmt_of(&self.m.items[j]))
        };
        let to_end = |pos: usize| self.next_line(pos).unwrap_or(self.text.len());
        if let Some(span) = a[..k].iter().rev().find_map(old_stmt) {
            self.whole_lines(&span)?;
            return Some(to_end(span.end));
        }
        if let Some(span) = a[k + 1..].iter().find_map(old_stmt) {
            self.whole_lines(&span)?;
            return Some(self.line_start(span.start));
        }
        match self.m.items.iter().rev().find(|i| !exclude.iter().any(|e| Gantt::eid_of(i) == Some(*e))) {
            Some(last) => Some(to_end(stmt_of(last).end)),
            None => Some(to_end(self.m.header.end)),
        }
    }

    fn add(&self) -> Option<Vec<TextEdit>> {
        let new_id = ElementId(self.m.max_eid() + 1);
        let k = self.after.index_of(new_id)?;
        let at = self.insertion_point(k, &[new_id])?;
        let indent = self.indent_for(&self.after.items, k);
        let line = match &self.after.items[k] {
            Item::Task(t) => task_line(t),
            Item::Section(s) => section_line(s),
            Item::Setting(s) => setting_line(s),
            Item::Verbatim(_) => return None,
        };
        if at >= self.text.len() && !self.text.ends_with('\n') {
            return Some(vec![TextEdit { range: at..at, new_text: format!("{}{indent}{line}", self.eol) }]);
        }
        Some(vec![TextEdit { range: at..at, new_text: format!("{indent}{line}{}", self.eol) }])
    }

    // ---- remove and move -----------------------------------------------------------------

    fn remove(&self) -> Option<Vec<TextEdit>> {
        let mut out = Vec::new();
        for item in &self.m.items {
            let Some(e) = Gantt::eid_of(item) else { continue };
            if self.after.index_of(e).is_none() {
                out.push(replace(&self.whole_lines(&stmt_of(item))?, ""));
            }
        }
        Some(out)
    }

    fn moved(&self, id: ElementId) -> Option<Vec<TextEdit>> {
        let i = self.m.index_of(id)?;
        let block = match &self.m.items[i] {
            Item::Task(_) => i..i + 1,
            Item::Section(_) => self.m.section_block(i),
            _ => return None,
        };
        let first = self.whole_lines(&stmt_of(&self.m.items[block.start]))?;
        let last = self.whole_lines(&stmt_of(&self.m.items[block.end - 1]))?;
        let range = first.start..last.end;
        let mut moved = self.text.get(range.clone())?.to_owned();
        if !moved.ends_with('\n') {
            return None;
        }
        let k = self.after.index_of(id)?;
        let exclude: Vec<ElementId> = self.m.items[block.clone()].iter().filter_map(Gantt::eid_of).collect();
        let at = self.insertion_point(k, &exclude)?;
        if block.len() == 1 {
            let want = self.indent_for(&self.after.items, k);
            moved = format!("{want}{}", moved.trim_start_matches([' ', '\t']));
        }
        if (at > range.start && at < range.end) || (at >= self.text.len() && !self.text.ends_with('\n')) {
            return None;
        }
        Some(vec![replace(&range, ""), TextEdit { range: at..at, new_text: moved }])
    }
}
