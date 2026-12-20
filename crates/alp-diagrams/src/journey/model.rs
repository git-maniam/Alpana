//! The User Journey model: an optional title, tasks before the first section (the "lead"
//! group), sections with their tasks, and the actors derived from the tasks. Source spans are
//! kept so the edit planner can rewrite one piece of one line.

use super::syntax::{display_score, score_value};
use alp_core::model::SpanMap;
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::cst::NodeKind;
use alp_mermaid_common::diag::Span;
use std::collections::{HashMap, HashSet};

/// CST node kinds.
pub mod nk {
    use super::NodeKind;
    /// The `journey` header word.
    pub const HEADER: NodeKind = NodeKind(1);
    /// A `title` line.
    pub const TITLE: NodeKind = NodeKind(2);
    /// A `section` line.
    pub const SECTION: NodeKind = NodeKind(3);
    /// A task line.
    pub const TASK: NodeKind = NodeKind(4);
    /// An `accTitle` or `accDescr` statement.
    pub const ACC: NodeKind = NodeKind(5);
    /// A line that did not parse.
    pub const ERROR: NodeKind = NodeKind::ERROR;
}

/// Where the pieces of one statement are in the parsed text (all empty for a statement created
/// by a command).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spans {
    /// The leading whitespace of the line.
    pub indent: Span,
    /// The whole line with its terminator (several lines for an `accDescr` block).
    pub full: Span,
    /// The statement: first character after the indent to the end of its last piece. A trailing
    /// comment is outside it.
    pub stmt: Span,
    /// The name of a task or section, the text of a title.
    pub name: Span,
    /// Task: the score text (empty and positioned after the colon when there is none).
    pub score: Option<Span>,
    /// Task: the text after the second colon (empty when the colon has nothing after it).
    pub actors: Option<Span>,
    /// Task: one span per actor in [`Task::actors`].
    pub actor_spans: Vec<Span>,
}

/// One task.
#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    /// Internal element id.
    pub eid: ElementId,
    /// The task name.
    pub name: String,
    /// The score as written (trimmed); see [`Task::score_value`].
    pub score: String,
    /// The actors in order.
    pub actors: Vec<String>,
    /// Source spans.
    pub spans: Spans,
}

impl Task {
    /// A new task with no source.
    pub fn new(eid: ElementId, name: String, score: String, actors: Vec<String>) -> Self {
        Task {
            eid,
            name,
            score,
            actors,
            spans: Spans::default(),
        }
    }

    /// The numeric score as Mermaid reads it, `None` when it is not a number.
    pub fn score_value(&self) -> Option<f64> {
        score_value(&self.score)
    }

    /// The score the canvas draws and drags from.
    pub fn shown_score(&self) -> f64 {
        display_score(&self.score)
    }
}

/// A section and its tasks.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// Internal element id.
    pub eid: ElementId,
    /// The section name.
    pub name: String,
    /// Source spans (`name` is the name text).
    pub spans: Spans,
    /// Tasks in order.
    pub tasks: Vec<Task>,
}

/// The title statement.
#[derive(Debug, Clone, PartialEq)]
pub struct Title {
    /// The text.
    pub text: String,
    /// Source spans (`name` is the text).
    pub spans: Spans,
}

/// An actor of the legend: its name and element id. Derived from the tasks.
#[derive(Debug, Clone, PartialEq)]
pub struct ActorEntry {
    /// The name.
    pub name: String,
    /// Internal element id.
    pub eid: ElementId,
}

/// Where an element is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loc {
    /// Section index.
    Section(usize),
    /// A task before the first section: its index.
    Lead(usize),
    /// Section index, task index.
    Task(usize, usize),
    /// Index in [`Journey::actors`].
    Actor(usize),
}

/// A place tasks live in: the lead group or a section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// Tasks before the first section.
    Lead,
    /// A section by index.
    Section(usize),
}

/// One User Journey diagram.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Journey {
    /// The `journey` word.
    pub header: Span,
    /// The header line with its terminator.
    pub header_full: Span,
    /// A statement shares the header line (`journey title X`). Edits then rewrite the body.
    pub header_inline: bool,
    /// The title (the last one, as in Mermaid).
    pub title: Option<Title>,
    /// Accessibility statements as written, in order (line breaks are `\n`).
    pub acc: Vec<String>,
    /// Tasks before the first section.
    pub lead: Vec<Task>,
    /// Sections in order.
    pub sections: Vec<Section>,
    /// The actors in order of first appearance.
    pub actors: Vec<ActorEntry>,
    /// Element to statement span.
    pub span_map: SpanMap,
}

impl Journey {
    /// An empty diagram.
    pub fn new() -> Self {
        Journey::default()
    }

    /// The registry id.
    pub fn type_id() -> DiagramTypeId {
        DiagramTypeId("journey")
    }

    /// The tasks of `g`.
    pub fn group_tasks(&self, g: Group) -> &[Task] {
        match g {
            Group::Lead => &self.lead,
            Group::Section(i) => self.sections.get(i).map_or(&[], |s| &s.tasks),
        }
    }

    /// The tasks of `g`, mutable.
    pub fn group_tasks_mut(&mut self, g: Group) -> Option<&mut Vec<Task>> {
        match g {
            Group::Lead => Some(&mut self.lead),
            Group::Section(i) => self.sections.get_mut(i).map(|s| &mut s.tasks),
        }
    }

    /// Every task in source order with its group and index.
    pub fn tasks(&self) -> impl Iterator<Item = (Group, usize, &Task)> {
        let lead = self
            .lead
            .iter()
            .enumerate()
            .map(|(i, t)| (Group::Lead, i, t));
        let secs = self.sections.iter().enumerate().flat_map(|(si, s)| {
            s.tasks
                .iter()
                .enumerate()
                .map(move |(ti, t)| (Group::Section(si), ti, t))
        });
        lead.chain(secs)
    }

    /// Where `eid` is.
    pub fn locate(&self, eid: ElementId) -> Option<Loc> {
        if let Some(i) = self.lead.iter().position(|t| t.eid == eid) {
            return Some(Loc::Lead(i));
        }
        for (si, s) in self.sections.iter().enumerate() {
            if s.eid == eid {
                return Some(Loc::Section(si));
            }
            if let Some(ti) = s.tasks.iter().position(|t| t.eid == eid) {
                return Some(Loc::Task(si, ti));
            }
        }
        self.actors
            .iter()
            .position(|a| a.eid == eid)
            .map(Loc::Actor)
    }

    /// The task `eid`.
    pub fn task(&self, eid: ElementId) -> Option<&Task> {
        match self.locate(eid)? {
            Loc::Lead(i) => self.lead.get(i),
            Loc::Task(s, t) => self.sections.get(s)?.tasks.get(t),
            Loc::Section(_) | Loc::Actor(_) => None,
        }
    }

    /// The task `eid`, mutable.
    pub fn task_mut(&mut self, eid: ElementId) -> Option<&mut Task> {
        match self.locate(eid)? {
            Loc::Lead(i) => self.lead.get_mut(i),
            Loc::Task(s, t) => self.sections.get_mut(s)?.tasks.get_mut(t),
            Loc::Section(_) | Loc::Actor(_) => None,
        }
    }

    /// The group a task is in.
    pub fn group_of(&self, eid: ElementId) -> Option<Group> {
        match self.locate(eid)? {
            Loc::Lead(_) => Some(Group::Lead),
            Loc::Task(s, _) => Some(Group::Section(s)),
            Loc::Section(s) => Some(Group::Section(s)),
            Loc::Actor(_) => None,
        }
    }

    /// The section index of a section or task.
    pub fn section_index(&self, eid: ElementId) -> Option<usize> {
        match self.group_of(eid)? {
            Group::Section(s) => Some(s),
            Group::Lead => None,
        }
    }

    /// The element id of a group: its section, `None` for the lead.
    pub fn group_eid(&self, g: Group) -> Option<ElementId> {
        match g {
            Group::Lead => None,
            Group::Section(i) => self.sections.get(i).map(|s| s.eid),
        }
    }

    /// The first element id above every existing one.
    pub fn next_eid(&self) -> ElementId {
        let tasks = self.tasks().map(|(_, _, t)| t.eid.0);
        let secs = self.sections.iter().map(|s| s.eid.0);
        let actors = self.actors.iter().map(|a| a.eid.0);
        ElementId(tasks.chain(secs).chain(actors).max().unwrap_or(0) + 1)
    }

    /// Recompute [`Journey::actors`]: every actor name of the tasks in order of first
    /// appearance. A name that already had an element id keeps it; a new one gets a fresh id.
    pub fn refresh_actors(&mut self) {
        let mut names: Vec<String> = Vec::new();
        let mut seen: HashSet<&str> = HashSet::new();
        for (_, _, t) in self.tasks() {
            for a in &t.actors {
                if seen.insert(a.as_str()) {
                    names.push(a.clone());
                }
            }
        }
        let old: HashMap<String, ElementId> = self
            .actors
            .iter()
            .map(|a| (a.name.clone(), a.eid))
            .collect();
        let mut next = self.next_eid().0;
        let list = names
            .into_iter()
            .map(|name| {
                let eid = old.get(&name).copied().unwrap_or_else(|| {
                    let e = ElementId(next);
                    next += 1;
                    e
                });
                ActorEntry { name, eid }
            })
            .collect();
        self.actors = list;
    }

    /// The colour index of actor `name`.
    pub fn actor_index(&self, name: &str) -> Option<usize> {
        self.actors.iter().position(|a| a.name == name)
    }

    /// The source span of section `si` with all its tasks, and the comments and blank lines
    /// between them.
    pub fn block_span(&self, si: usize) -> Option<Span> {
        let s = self.sections.get(si)?;
        let end = s
            .tasks
            .last()
            .map_or(s.spans.full.end, |t| t.spans.full.end);
        Some(s.spans.full.start..end)
    }

    /// Number sections and tasks 1, 2, … in source order, then derive the actors and rebuild
    /// the span map.
    pub fn assign_ids(&mut self) {
        let mut n = 0;
        for t in &mut self.lead {
            n += 1;
            t.eid = ElementId(n);
        }
        for s in &mut self.sections {
            n += 1;
            s.eid = ElementId(n);
            for t in &mut s.tasks {
                n += 1;
                t.eid = ElementId(n);
            }
        }
        self.actors.clear();
        self.refresh_actors();
        self.rebuild_span_map();
    }

    /// Recompute the span map from the statement spans.
    pub fn rebuild_span_map(&mut self) {
        let mut spans: HashMap<ElementId, Span> = HashMap::new();
        for (_, _, t) in self.tasks() {
            spans.insert(t.eid, t.spans.stmt.clone());
        }
        for s in &self.sections {
            spans.insert(s.eid, s.spans.stmt.clone());
        }
        self.span_map = SpanMap { spans };
    }

    /// Layout keys (ADR-0003): `journey:section#k`, `journey:task#k` (k counts tasks over the
    /// whole diagram) and `journey:actor:<name>`.
    pub fn layout_keys(&self) -> HashMap<ElementId, String> {
        let mut out = HashMap::new();
        for (k, (_, _, t)) in self.tasks().enumerate() {
            out.insert(t.eid, format!("journey:task#{k}"));
        }
        for (k, s) in self.sections.iter().enumerate() {
            out.insert(s.eid, format!("journey:section#{k}"));
        }
        for a in &self.actors {
            out.insert(a.eid, format!("journey:actor:{}", a.name));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(name: &str, actors: &[&str]) -> Task {
        Task::new(
            ElementId(0),
            name.into(),
            "3".into(),
            actors.iter().map(|a| (*a).to_owned()).collect(),
        )
    }

    fn sample() -> Journey {
        let mut j = Journey::new();
        j.lead.push(task("a", &["Me"]));
        j.sections.push(Section {
            eid: ElementId(0),
            name: "S".into(),
            spans: Spans::default(),
            tasks: vec![task("b", &["Cat", "Me"]), task("c", &[])],
        });
        j.assign_ids();
        j
    }

    #[test]
    fn actors_are_derived_in_order_and_keep_their_ids() {
        let mut j = sample();
        let names: Vec<_> = j.actors.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Me", "Cat"]);
        let cat = j.actors[1].eid;
        j.lead.clear();
        j.refresh_actors();
        assert_eq!(j.actors[0].name, "Cat");
        assert_eq!(j.actors[0].eid, cat);
        assert_eq!(j.actors[1].name, "Me");
        assert_ne!(j.actors[1].eid, cat);
    }

    #[test]
    fn locate_and_keys_are_unique() {
        let j = sample();
        assert_eq!(j.locate(ElementId(1)), Some(Loc::Lead(0)));
        assert_eq!(j.locate(ElementId(2)), Some(Loc::Section(0)));
        assert_eq!(j.locate(ElementId(4)), Some(Loc::Task(0, 1)));
        let keys = j.layout_keys();
        let mut all: Vec<&String> = keys.values().collect();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 6);
        assert_eq!(j.next_eid(), ElementId(7));
    }
}
