//! Minimal text edits for User Journey commands (`DiagramKind::plan_edits`, spec §10.3).
//!
//! Each command becomes byte-range edits on the source the model was parsed from. The result is
//! only returned after [`checked_plan`] has re-parsed the edited text and compared its canonical
//! form with the model after the command, so a wrong plan becomes `None` (the engine regenerates
//! the body). A `Batch` of one move and any number of other commands (the drag that changes the
//! order and the score) is planned as one edit set; other batches return `None`.

use super::model::{Group, Journey, Loc, Task};
use super::parser;
use super::plan_move::moves;
use super::serialize::task_text;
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
    let m = before.as_any().downcast_ref::<Journey>()?;
    if m.header_inline {
        // The statement on the `journey` line has no line of its own to edit: regenerate.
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
    pub m: &'a Journey,
    pub after: &'a Journey,
    pub text: &'a str,
    pub eol: &'static str,
}

impl Cx<'_> {
    fn raw(&self, cmd: &ModelCommand) -> Option<Vec<TextEdit>> {
        match cmd {
            ModelCommand::SetProperty { ids, key, value: _ } => {
                let mut all = Vec::new();
                for id in ids {
                    all.extend(self.set_prop(*id, key)?);
                }
                Some(all)
            }
            ModelCommand::SetDiagramProperty { key, .. } if key == "title" => self.title(),
            ModelCommand::AddElement { .. } => self.add(),
            ModelCommand::RemoveElements { ids, .. } => self.remove(ids),
            ModelCommand::Reorder { .. } | ModelCommand::Reparent { .. } => {
                moves(self, cmd, &[]).map(|(edits, _)| edits)
            }
            ModelCommand::Batch(cmds) => self.batch(cmds),
            _ => None,
        }
    }

    /// One move plus any other commands: the other edits that fall inside the moved line are
    /// folded into the text that is moved.
    fn batch(&self, cmds: &[ModelCommand]) -> Option<Vec<TextEdit>> {
        let is_move = |c: &&ModelCommand| {
            matches!(
                c,
                ModelCommand::Reorder { .. } | ModelCommand::Reparent { .. }
            )
        };
        let moved: Vec<&ModelCommand> = cmds.iter().filter(is_move).collect();
        if moved.len() > 1 {
            return None;
        }
        let mut other = Vec::new();
        for c in cmds.iter().filter(|c| !is_move(c)) {
            other.extend(self.raw(c)?);
        }
        if let Some(mv) = moved.first() {
            let (edits, consumed) = moves(self, mv, &other)?;
            if let Some(c) = consumed {
                other.retain(|e| !(e.range.start >= c.start && e.range.end <= c.end));
            }
            other.extend(edits);
        }
        Some(other)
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
        if self.ends_with_newline(end) || end == 0 {
            replace(&(end..end), format!("{line}{}", self.eol))
        } else {
            replace(&(end..end), format!("{}{line}", self.eol))
        }
    }

    /// Insert `line` as a new line before the one that starts at `start`.
    pub fn insert_before(&self, start: usize, line: &str) -> TextEdit {
        replace(&(start..start), format!("{line}{}", self.eol))
    }

    fn indent_of(&self, spans: &super::model::Spans) -> &str {
        self.text.get(spans.indent.clone()).unwrap_or("")
    }

    /// The indentation of section lines (four spaces when there is none).
    pub fn section_indent(&self) -> String {
        if let Some(s) = self.m.sections.first() {
            return self.indent_of(&s.spans).to_owned();
        }
        match self.m.lead.first() {
            Some(t) => self.indent_of(&t.spans).to_owned(),
            None => "    ".to_owned(),
        }
    }

    /// One level of task indentation under a section.
    fn unit(&self) -> String {
        for s in &self.m.sections {
            let si = self.indent_of(&s.spans);
            if let Some(t) = s.tasks.first() {
                if let Some(rest) = self.indent_of(&t.spans).strip_prefix(si) {
                    if !rest.is_empty() {
                        return rest.to_owned();
                    }
                }
            }
        }
        "    ".to_owned()
    }

    /// The indentation for a task in `g`, ignoring `skip`.
    pub fn task_indent(&self, g: Group, skip: Option<ElementId>) -> String {
        let sibling = self
            .m
            .group_tasks(g)
            .iter()
            .find(|t| Some(t.eid) != skip);
        match (sibling, g) {
            (Some(t), _) => self.indent_of(&t.spans).to_owned(),
            (None, Group::Section(si)) => match self.m.sections.get(si) {
                Some(s) => self.indent_of(&s.spans).to_owned() + &self.unit(),
                None => self.section_indent() + &self.unit(),
            },
            (None, Group::Lead) => self.section_indent(),
        }
    }

    /// Where a new line goes to end group `g`, ignoring `skip`: `(position, after_a_line)`.
    /// `after_a_line` is false when the position is the start of a line to insert before.
    pub fn group_end(&self, g: Group, skip: Option<ElementId>) -> (usize, bool) {
        let last = self
            .m
            .group_tasks(g)
            .iter()
            .rev()
            .find(|t| Some(t.eid) != skip);
        if let Some(t) = last {
            return (t.spans.full.end, true);
        }
        match g {
            Group::Section(si) => match self.m.sections.get(si) {
                Some(s) => (s.spans.full.end, true),
                None => (self.text.len(), true),
            },
            Group::Lead => match self.m.sections.first() {
                Some(s) => (s.spans.full.start, false),
                None => (self.text.len(), true),
            },
        }
    }

    /// The edit that writes `line` at the end of group `g`.
    pub fn insert_at_group_end(&self, g: Group, skip: Option<ElementId>, line: &str) -> TextEdit {
        match self.group_end(g, skip) {
            (at, true) => self.insert_after(at, line),
            (at, false) => self.insert_before(at, line),
        }
    }

    // ---- properties --------------------------------------------------------------------

    fn set_prop(&self, id: ElementId, key: &str) -> Option<Vec<TextEdit>> {
        match self.m.locate(id)? {
            Loc::Section(si) => {
                if key != "label" {
                    return None;
                }
                let (old, new) = (self.m.sections.get(si)?, self.after.sections.get(si)?);
                if old.name == new.name {
                    return Some(Vec::new());
                }
                Some(vec![replace(&old.spans.name, new.name.clone())])
            }
            Loc::Lead(_) | Loc::Task(..) => self.task_edits(id),
            Loc::Actor(_) => {
                let mut all = Vec::new();
                for (_, _, t) in self.m.tasks() {
                    all.extend(self.task_edits(t.eid)?);
                }
                Some(all)
            }
        }
    }

    /// The edits that turn task `id` into its state in the model after the command: name,
    /// score and actors, each only when it changed. A task that no longer exists has none.
    fn task_edits(&self, id: ElementId) -> Option<Vec<TextEdit>> {
        let old = self.m.task(id)?;
        let Some(new) = self.after.task(id) else {
            return Some(Vec::new());
        };
        let sp = &old.spans;
        let mut out = Vec::new();
        if old.name != new.name {
            out.push(replace(&sp.name, new.name.clone()));
        }
        if old.score != new.score {
            let score = sp.score.as_ref()?;
            let text = if score.is_empty() {
                format!(" {}", new.score)
            } else {
                new.score.clone()
            };
            out.push(replace(score, text));
        }
        out.extend(actors_edit(old, new)?);
        Some(out)
    }

    fn title(&self) -> Option<Vec<TextEdit>> {
        match (&self.m.title, &self.after.title) {
            (Some(o), Some(n)) if o.text == n.text => Some(Vec::new()),
            (Some(o), Some(n)) => Some(vec![replace(&o.spans.name, n.text.clone())]),
            (Some(o), None) => Some(vec![self.delete_span(&o.spans.full)]),
            (None, Some(n)) => {
                let line = format!("{}title {}", self.section_indent(), n.text);
                Some(vec![self.insert_after(self.m.header_full.end, &line)])
            }
            (None, None) => Some(Vec::new()),
        }
    }

    // ---- add and remove -----------------------------------------------------------------

    fn add(&self) -> Option<Vec<TextEdit>> {
        let (m, a) = (self.m, self.after);
        if let Some((si, s)) = a
            .sections
            .iter()
            .enumerate()
            .find(|(_, s)| m.locate(s.eid).is_none())
        {
            let line = format!("{}section {}", self.section_indent(), s.name);
            return Some(vec![match m.sections.get(si) {
                Some(next) => self.insert_before(next.spans.full.start, &line),
                None => match m.sections.len().checked_sub(1).and_then(|l| m.block_span(l)) {
                    Some(block) => self.insert_after(block.end, &line),
                    None => match m.lead.last() {
                        Some(t) => self.insert_after(t.spans.full.end, &line),
                        None => self.insert_after(self.text.len(), &line),
                    },
                },
            }]);
        }
        if let Some((g, idx, t)) = a.tasks().find(|(_, _, t)| m.locate(t.eid).is_none()) {
            let line = format!("{}{}", self.task_indent(g, None), task_text(t));
            return Some(vec![match m.group_tasks(g).get(idx) {
                Some(next) => self.insert_before(next.spans.full.start, &line),
                None => self.insert_at_group_end(g, None, &line),
            }]);
        }
        // An actor added to a task: the task's actors changed.
        let mut all = Vec::new();
        for (_, _, t) in m.tasks() {
            all.extend(self.task_edits(t.eid)?);
        }
        (!all.is_empty()).then_some(all)
    }

    fn remove(&self, ids: &[ElementId]) -> Option<Vec<TextEdit>> {
        let mut spans: Vec<Span> = Vec::new();
        let mut edits: Vec<TextEdit> = Vec::new();
        for id in ids {
            match self.m.locate(*id)? {
                Loc::Section(si) => spans.push(self.m.block_span(si)?),
                Loc::Lead(_) | Loc::Task(..) => spans.push(self.m.task(*id)?.spans.full.clone()),
                Loc::Actor(_) => {
                    for (_, _, t) in self.m.tasks() {
                        edits.extend(self.task_edits(t.eid)?);
                    }
                }
            }
        }
        spans.sort_by_key(|s| (s.start, std::cmp::Reverse(s.end)));
        let mut merged: Vec<Span> = Vec::new();
        for s in spans {
            match merged.last_mut() {
                Some(last) if s.start <= last.end => last.end = last.end.max(s.end),
                _ => merged.push(s),
            }
        }
        edits.extend(merged.iter().map(|s| self.delete_span(s)));
        Some(edits)
    }
}

/// The edits that turn the actors of `old` (parsed from the text) into those of `new`.
fn actors_edit(old: &Task, new: &Task) -> Option<Vec<TextEdit>> {
    let (o, n) = (&old.actors, &new.actors);
    if o == n {
        return Some(Vec::new());
    }
    let sp = &old.spans;
    let score = sp.score.as_ref()?;
    let region = sp.actors.as_ref();
    let spans = &sp.actor_spans;
    if spans.len() != o.len() {
        return None;
    }
    // Names added at the end.
    if n.len() > o.len() && n[..o.len()] == o[..] {
        let extra = n[o.len()..].join(", ");
        return Some(vec![match (spans.last(), region) {
            (Some(last), _) => replace(&(last.end..last.end), format!(", {extra}")),
            (None, Some(r)) if r.is_empty() => replace(r, format!(" {extra}")),
            (None, Some(r)) => replace(r, extra),
            (None, None) => replace(&(score.end..score.end), format!(": {extra}")),
        }]);
    }
    // Names removed: the new list is the old one with some entries left out.
    if n.len() < o.len() {
        if let Some(kept) = subsequence(o, n) {
            return remove_actors(old, &kept);
        }
    }
    // Names replaced in place.
    if n.len() == o.len() {
        return Some(
            (0..o.len())
                .filter(|i| o[*i] != n[*i])
                .map(|i| replace(&spans[i], n[i].clone()))
                .collect(),
        );
    }
    let joined = n.join(", ");
    Some(vec![match region {
        Some(r) if r.is_empty() => replace(r, format!(" {joined}")),
        Some(r) => replace(r, joined),
        None => replace(&(score.end..score.end), format!(": {joined}")),
    }])
}

/// For each entry of `o`, whether it is kept when `n` is `o` with entries left out; `None`
/// when `n` is not such a subsequence.
fn subsequence(o: &[String], n: &[String]) -> Option<Vec<bool>> {
    let mut kept = vec![false; o.len()];
    let mut at = 0;
    for (i, a) in o.iter().enumerate() {
        if at < n.len() && *a == n[at] {
            kept[i] = true;
            at += 1;
        }
    }
    (at == n.len()).then_some(kept)
}

/// Delete the actors of `old` that are not `kept`, with the separators that go with them.
fn remove_actors(old: &Task, kept: &[bool]) -> Option<Vec<TextEdit>> {
    let sp = &old.spans;
    let spans = &sp.actor_spans;
    let score = sp.score.as_ref()?;
    let Some(last_kept) = kept.iter().rposition(|k| *k) else {
        // Nothing stays: drop the colon and the whole list.
        let region = sp.actors.as_ref()?;
        return Some(vec![replace(&(score.end..region.end), "")]);
    };
    let mut out = Vec::new();
    for i in 0..last_kept {
        if !kept[i] {
            out.push(replace(&(spans[i].start..spans[i + 1].start), ""));
        }
    }
    if last_kept + 1 < spans.len() {
        let end = spans.last()?.end;
        out.push(replace(&(spans[last_kept].end..end), ""));
    }
    Some(out)
}
