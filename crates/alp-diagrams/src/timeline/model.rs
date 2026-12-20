//! The Timeline model: optional loose periods, then sections with their periods, each period
//! with its events, plus the source spans the edit planner needs.

use super::syntax::Dir;
use alp_core::model::SpanMap;
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::cst::NodeKind;
use alp_mermaid_common::diag::Span;
use std::collections::HashMap;

/// CST node kinds.
pub mod nk {
    use super::NodeKind;
    /// The `timeline` header word.
    pub const HEADER: NodeKind = NodeKind(1);
    /// A `section` line.
    pub const SECTION: NodeKind = NodeKind(2);
    /// A period line (with its events on the line).
    pub const PERIOD: NodeKind = NodeKind(3);
    /// A continuation line (`: event`).
    pub const CONT: NodeKind = NodeKind(4);
    /// A `title` line.
    pub const TITLE: NodeKind = NodeKind(5);
    /// An `accTitle` or `accDescr` statement.
    pub const ACC: NodeKind = NodeKind(6);
    /// A line that did not parse.
    pub const ERROR: NodeKind = NodeKind::ERROR;
}

/// Where one event is in the source.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EventSpans {
    /// Offset of the colon that introduces the event.
    pub colon: usize,
    /// The trimmed text.
    pub text: Span,
    /// The line with its terminator.
    pub line: Span,
    /// The end of what precedes the colon on its line: the period text, or the previous event.
    /// For the first event of a continuation line, the start of the line's content.
    pub prev_end: usize,
    /// The colon of the next event on the same line.
    pub next_colon: Option<usize>,
    /// The event is the only thing on a continuation line, so the whole line can go with it.
    pub sole: bool,
}

/// One event: a card under its period.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// Internal element id.
    pub eid: ElementId,
    /// The text (may hold `<br>`).
    pub text: String,
    /// Source spans (empty for an event created by a command).
    pub spans: EventSpans,
}

impl Event {
    /// A new event with no source.
    pub fn new(eid: ElementId, text: String) -> Self {
        Event {
            eid,
            text,
            spans: EventSpans::default(),
        }
    }
}

/// Where one period is in the source.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PeriodSpans {
    /// The leading blanks of the period line.
    pub indent: Span,
    /// The period line with its terminator.
    pub line: Span,
    /// The trimmed period text.
    pub text: Span,
    /// From the start of the period line to the end of its last continuation line.
    pub block: Span,
    /// Continuation lines are not next to the period line (a section line or a statement in
    /// between), so the period cannot be cut or moved as a block.
    pub scattered: bool,
    /// A `#` comment follows the period text.
    pub hash_comment: bool,
}

/// A time period: a column (left to right) or a row (top to bottom).
#[derive(Debug, Clone, PartialEq)]
pub struct Period {
    /// Internal element id.
    pub eid: ElementId,
    /// The text.
    pub text: String,
    /// Events in order.
    pub events: Vec<Event>,
    /// Source spans.
    pub spans: PeriodSpans,
}

impl Period {
    /// A new period with no source and no events.
    pub fn new(eid: ElementId, text: String) -> Self {
        Period {
            eid,
            text,
            events: Vec::new(),
            spans: PeriodSpans::default(),
        }
    }
}

/// Where one section is in the source.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SectionSpans {
    /// The leading blanks of the section line.
    pub indent: Span,
    /// The line with its terminator.
    pub line: Span,
    /// The trimmed name.
    pub text: Span,
    /// From the section line to the end of its last period.
    pub block: Span,
}

/// A section: a group of periods.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    /// Internal element id.
    pub eid: ElementId,
    /// The name.
    pub name: String,
    /// Periods in order.
    pub periods: Vec<Period>,
    /// Source spans.
    pub spans: SectionSpans,
}

impl Section {
    /// A new section with no source and no periods.
    pub fn new(eid: ElementId, name: String) -> Self {
        Section {
            eid,
            name,
            periods: Vec::new(),
            spans: SectionSpans::default(),
        }
    }
}

/// The `title` statement.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Title {
    /// The text.
    pub text: String,
    /// The line with its terminator (empty for a new title).
    pub line: Span,
    /// The trimmed text.
    pub text_span: Span,
}

/// An `accTitle` or `accDescr` statement, kept verbatim.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Acc {
    /// The statement text from its keyword to its end (several lines for the block form), with
    /// `\n` line breaks.
    pub text: String,
}

/// Where an element is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loc {
    /// Section index.
    Section(usize),
    /// Group (`None` for loose periods) and period index.
    Period(Option<usize>, usize),
    /// Group, period index and event index.
    Event(Option<usize>, usize, usize),
}

/// One Timeline diagram.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Timeline {
    /// The `timeline` word.
    pub header: Span,
    /// The header line with its terminator.
    pub header_full: Span,
    /// A statement shares the header line (`timeline title X`). Edits then rewrite the body.
    pub header_inline: bool,
    /// The direction word as written, if any.
    pub direction: Option<Dir>,
    /// The span of the direction word.
    pub dir_span: Option<Span>,
    /// The title.
    pub title: Option<Title>,
    /// Accessibility statements.
    pub acc: Vec<Acc>,
    /// Periods before the first section (Mermaid does not draw them when sections exist).
    pub loose: Vec<Period>,
    /// Sections in order.
    pub sections: Vec<Section>,
    /// `timeline.disableMulticolor` from the config.
    pub disable_multicolor: bool,
    /// The end of the last statement line (with its terminator).
    pub last_end: usize,
    /// Element to span of its text.
    pub span_map: SpanMap,
}

impl Timeline {
    /// An empty diagram.
    pub fn new() -> Self {
        Timeline::default()
    }

    /// The registry id.
    pub fn type_id() -> DiagramTypeId {
        DiagramTypeId("timeline")
    }

    /// The direction Mermaid uses.
    pub fn dir(&self) -> Dir {
        self.direction.unwrap_or(Dir::Lr)
    }

    /// The periods of group `g` (`None` is the loose group; an unknown section is empty).
    pub fn periods(&self, g: Option<usize>) -> &[Period] {
        match g {
            None => &self.loose,
            Some(s) => self.sections.get(s).map_or(&[], |s| &s.periods),
        }
    }

    /// The periods of group `g`, mutable.
    pub fn periods_mut(&mut self, g: Option<usize>) -> Option<&mut Vec<Period>> {
        match g {
            None => Some(&mut self.loose),
            Some(s) => self.sections.get_mut(s).map(|s| &mut s.periods),
        }
    }

    /// Every period with its group and index: loose first, then section by section.
    pub fn all_periods(&self) -> impl Iterator<Item = (Option<usize>, usize, &Period)> {
        let loose = self.loose.iter().enumerate().map(|(i, p)| (None, i, p));
        let secs = self.sections.iter().enumerate().flat_map(|(si, s)| {
            s.periods
                .iter()
                .enumerate()
                .map(move |(pi, p)| (Some(si), pi, p))
        });
        loose.chain(secs)
    }

    /// Every element id in source order (each period followed by its events).
    pub fn ids(&self) -> Vec<ElementId> {
        let mut out = Vec::new();
        let period = |p: &Period, out: &mut Vec<ElementId>| {
            out.push(p.eid);
            out.extend(p.events.iter().map(|e| e.eid));
        };
        for p in &self.loose {
            period(p, &mut out);
        }
        for s in &self.sections {
            out.push(s.eid);
            for p in &s.periods {
                period(p, &mut out);
            }
        }
        out
    }

    /// Where `eid` is.
    pub fn locate(&self, eid: ElementId) -> Option<Loc> {
        for (g, pi, p) in self.all_periods() {
            if p.eid == eid {
                return Some(Loc::Period(g, pi));
            }
            if let Some(ei) = p.events.iter().position(|e| e.eid == eid) {
                return Some(Loc::Event(g, pi, ei));
            }
        }
        self.sections
            .iter()
            .position(|s| s.eid == eid)
            .map(Loc::Section)
    }

    /// The period at group `g`, index `p`.
    pub fn period(&self, g: Option<usize>, p: usize) -> Option<&Period> {
        self.periods(g).get(p)
    }

    /// The first element id above every existing one.
    pub fn next_eid(&self) -> ElementId {
        ElementId(self.ids().iter().map(|e| e.0).max().unwrap_or(0) + 1)
    }

    /// The (group, index) of the period `eid`.
    pub fn period_loc(&self, eid: ElementId) -> Option<(Option<usize>, usize)> {
        match self.locate(eid)? {
            Loc::Period(g, p) => Some((g, p)),
            _ => None,
        }
    }

    /// Number elements 1, 2, … in source order and rebuild the span map.
    pub fn assign_ids(&mut self) {
        let mut n = 0;
        let mut next = || {
            n += 1;
            ElementId(n)
        };
        for p in &mut self.loose {
            p.eid = next();
            for e in &mut p.events {
                e.eid = next();
            }
        }
        for s in &mut self.sections {
            s.eid = next();
            for p in &mut s.periods {
                p.eid = next();
                for e in &mut p.events {
                    e.eid = next();
                }
            }
        }
        self.rebuild_span_map();
    }

    /// Recompute the span map from the text spans.
    pub fn rebuild_span_map(&mut self) {
        let mut spans: HashMap<ElementId, Span> = HashMap::new();
        let period = |p: &Period, spans: &mut HashMap<ElementId, Span>| {
            spans.insert(p.eid, p.spans.text.clone());
            for e in &p.events {
                spans.insert(e.eid, e.spans.text.clone());
            }
        };
        for p in &self.loose {
            period(p, &mut spans);
        }
        for s in &self.sections {
            spans.insert(s.eid, s.spans.text.clone());
            for p in &s.periods {
                period(p, &mut spans);
            }
        }
        self.span_map = SpanMap { spans };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Timeline {
        let mut t = Timeline::new();
        let mut p = Period::new(ElementId(0), "2002".into());
        p.events.push(Event::new(ElementId(0), "A".into()));
        t.loose.push(p);
        let mut s = Section::new(ElementId(0), "S".into());
        s.periods.push(Period::new(ElementId(0), "2003".into()));
        t.sections.push(s);
        t.assign_ids();
        t
    }

    #[test]
    fn ids_follow_source_order_and_locate_finds_them() {
        let t = sample();
        assert_eq!(t.ids(), [ElementId(1), ElementId(2), ElementId(3), ElementId(4)]);
        assert_eq!(t.locate(ElementId(2)), Some(Loc::Event(None, 0, 0)));
        assert_eq!(t.locate(ElementId(3)), Some(Loc::Section(0)));
        assert_eq!(t.locate(ElementId(4)), Some(Loc::Period(Some(0), 0)));
        assert_eq!(t.next_eid(), ElementId(5));
    }
}
