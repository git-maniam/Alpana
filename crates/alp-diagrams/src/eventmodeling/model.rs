//! The Event Modeling model: time frames, data blocks and the statements kept verbatim, with
//! every source span the planner needs.
//!
//! Span conventions: absolute byte offsets into the text the model was parsed from. The model is
//! only edited through [`super::edits::apply`], which keeps the structure valid but not the
//! spans: the planner always works on a freshly parsed model.
//!
//! Elements: `frame` (a node), `relation` (an explicit `->> nn`, an edge from the frame it names
//! to the frame that carries it) and `data` (a `data` block). The relations Mermaid infers
//! between neighbouring frames are not elements; the scene derives them from the lanes.

use super::syntax::{split_entity, FrameType};
use alp_core::model::{
    DiagramModel, ElementKind, ElementRef, ModelCommand, ModelError, PropValue, SerializeStyle,
    SpanMap,
};
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::cst::NodeKind as CstKind;
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::Diagnostic;
use std::any::Any;
use std::collections::HashMap;

/// CST node kinds of the Event Modeling parser.
pub mod nk {
    use super::CstKind;
    /// `eventmodeling`.
    pub const HEADER: CstKind = CstKind(1);
    /// A time frame or reset frame.
    pub const FRAME: CstKind = CstKind(2);
    /// A `data` block.
    pub const DATA: CstKind = CstKind(3);
    /// `entity`, `note` and `gwt`, kept verbatim.
    pub const OTHER: CstKind = CstKind(4);
    /// A statement that could not be understood, kept verbatim.
    pub const ERROR: CstKind = CstKind::ERROR;
}

/// One `->> nn` of a frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefSite {
    /// Internal id of the relation this makes.
    pub eid: ElementId,
    /// The number of the frame it names, as written.
    pub number: String,
    /// From `->>` to the end of the number.
    pub span: Span,
    /// The number alone.
    pub num_span: Span,
}

/// A `[[name]]` reference to a data block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataRef {
    /// The data name.
    pub name: String,
    /// `[[name]]` with the brackets.
    pub span: Span,
    /// The name alone.
    pub name_span: Span,
}

/// Inline data: `{ … }`, `"…"` or `'…'`, with an optional backtick type before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inline {
    /// The data type of the backtick prefix, without backticks.
    pub ty: Option<String>,
    /// The value with its delimiters, on one line.
    pub value: String,
    /// The prefix and the value.
    pub span: Span,
    /// The prefix with its backticks.
    pub ty_span: Option<Span>,
    /// The value alone.
    pub value_span: Span,
}

/// Spans of a frame.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FrameSpans {
    /// The whole statement.
    pub stmt: Span,
    /// `tf`, `timeframe`, `rf` or `resetframe`.
    pub kw: Span,
    /// The frame number.
    pub number: Span,
    /// The type word.
    pub ty: Span,
    /// The entity identifier (all its parts).
    pub entity: Span,
}

/// A time frame or reset frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// Internal id.
    pub eid: ElementId,
    /// The keyword as written (`tf`, `timeframe`, `rf`, `resetframe`).
    pub kw: String,
    /// The frame number as written (one to three digits).
    pub number: String,
    /// The type.
    pub ty: FrameType,
    /// The type word as written.
    pub ty_word: String,
    /// The entity identifier, `Name` or `Namespace.Name`.
    pub entity: String,
    /// The `->>` sources, in order.
    pub refs: Vec<RefSite>,
    /// The `[[data]]` reference.
    pub data_ref: Option<DataRef>,
    /// The inline data.
    pub inline: Option<Inline>,
    /// Source spans.
    pub spans: FrameSpans,
}

impl Frame {
    /// A new frame with no source. `relaxed` picks the notation.
    pub fn new(
        eid: ElementId,
        number: &str,
        ty: FrameType,
        entity: &str,
        reset: bool,
        relaxed: bool,
    ) -> Frame {
        Frame {
            eid,
            kw: frame_keyword(reset, relaxed).to_owned(),
            number: number.to_owned(),
            ty,
            ty_word: ty.word(relaxed).to_owned(),
            entity: entity.to_owned(),
            refs: Vec::new(),
            data_ref: None,
            inline: None,
            spans: FrameSpans::default(),
        }
    }

    /// True for `rf` and `resetframe`.
    pub fn reset(&self) -> bool {
        self.kw.starts_with('r')
    }

    /// The namespace of the entity (Mermaid reads one only from a name of exactly two parts).
    pub fn namespace(&self) -> Option<&str> {
        split_entity(&self.entity).0
    }

    /// The entity name without its namespace.
    pub fn name(&self) -> &str {
        split_entity(&self.entity).1
    }

    /// Where a new `->>` goes: after the last one, or after the entity.
    pub fn arrows_end(&self) -> usize {
        self.refs
            .last()
            .map_or(self.spans.entity.end, |r| r.span.end)
    }
}

/// The frame keyword in a notation.
pub fn frame_keyword(reset: bool, relaxed: bool) -> &'static str {
    match (reset, relaxed) {
        (false, false) => "tf",
        (true, false) => "rf",
        (false, true) => "timeframe",
        (true, true) => "resetframe",
    }
}

/// Spans of a data block.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DataSpans {
    /// From `data` to the closing `}`.
    pub stmt: Span,
    /// The name.
    pub name: Span,
    /// The backtick type with its backticks.
    pub ty: Option<Span>,
    /// The body lines, without the line break before the `}`; empty at the `}` for no body.
    pub body: Span,
}

/// A `data` block.
#[derive(Debug, Clone, PartialEq)]
pub struct DataBlock {
    /// Internal id.
    pub eid: ElementId,
    /// The name.
    pub name: String,
    /// The type of the backtick prefix.
    pub ty: Option<String>,
    /// The lines between the braces, joined by `\n`, as written.
    pub body: String,
    /// Source spans.
    pub spans: DataSpans,
}

/// A statement the model keeps verbatim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Other {
    /// `entity Name`.
    Entity,
    /// `note nn { … }`.
    Note,
    /// `gwt nn given … then …`.
    Gwt,
    /// A statement that did not parse (the diagram is read-only until fixed).
    Error,
}

/// `entity`, `note`, `gwt` or an error, with the frame number it mentions.
#[derive(Debug, Clone, PartialEq)]
pub struct Passthrough {
    /// Which statement.
    pub kind: Other,
    /// The lines as written, the first one trimmed.
    pub lines: Vec<String>,
    /// The statement.
    pub span: Span,
    /// The frame number of a `note` or `gwt`, with its span.
    pub frame_ref: Option<(String, Span)>,
}

/// An Event Modeling diagram.
#[derive(Debug, Clone, PartialEq)]
pub struct EventModeling {
    /// The `eventmodeling` token.
    pub header_span: Span,
    /// Frames in source order, which is timeline order.
    pub frames: Vec<Frame>,
    /// Data blocks in source order.
    pub data: Vec<DataBlock>,
    /// `entity`, `note`, `gwt` and error statements in source order.
    pub other: Vec<Passthrough>,
    /// Whether the file writes `timeframe` and long type words (new frames follow it).
    pub relaxed: bool,
    /// Element to statement spans.
    pub span_map: SpanMap,
    /// Next internal id.
    pub next_eid: u64,
}

impl Default for EventModeling {
    fn default() -> Self {
        EventModeling::new()
    }
}

impl EventModeling {
    /// An empty diagram.
    pub fn new() -> EventModeling {
        EventModeling {
            header_span: 0..0,
            frames: Vec::new(),
            data: Vec::new(),
            other: Vec::new(),
            relaxed: false,
            span_map: SpanMap::default(),
            next_eid: 1,
        }
    }

    /// Hand out the next internal id.
    pub fn fresh_eid(&mut self) -> ElementId {
        let id = ElementId(self.next_eid);
        self.next_eid += 1;
        id
    }

    /// The index of the frame with internal id `id`.
    pub fn frame_index(&self, id: ElementId) -> Option<usize> {
        self.frames.iter().position(|f| f.eid == id)
    }

    /// The first frame numbered `number`.
    pub fn frame_by_number(&self, number: &str) -> Option<&Frame> {
        self.frames.iter().find(|f| f.number == number)
    }

    /// The data block with internal id `id`.
    pub fn data_index(&self, id: ElementId) -> Option<usize> {
        self.data.iter().position(|d| d.eid == id)
    }

    /// The first data block called `name` (Mermaid uses the first).
    pub fn data_by_name(&self, name: &str) -> Option<&DataBlock> {
        self.data.iter().find(|d| d.name == name)
    }

    /// The frame index and ref index of the relation with internal id `id`.
    pub fn ref_index(&self, id: ElementId) -> Option<(usize, usize)> {
        self.frames.iter().enumerate().find_map(|(i, f)| {
            f.refs
                .iter()
                .position(|r| r.eid == id)
                .map(|j| (i, j))
        })
    }

    /// The numeric value of every frame number.
    pub fn numbers(&self) -> Vec<u32> {
        self.frames
            .iter()
            .filter_map(|f| f.number.parse().ok())
            .collect()
    }

    /// Digits a new number is padded to: that of the widest existing one, at least two.
    pub fn number_width(&self) -> usize {
        self.frames
            .iter()
            .map(|f| f.number.len())
            .max()
            .unwrap_or(2)
            .max(2)
    }

    /// The next free frame number: one more than the largest, else the smallest free one;
    /// `None` when all 999 are taken.
    pub fn next_number(&self) -> Option<String> {
        let taken = self.numbers();
        let width = self.number_width();
        let max = taken.iter().copied().max().unwrap_or(0);
        let n = if max < 999 {
            max + 1
        } else {
            (1..=999).find(|n| !taken.contains(n))?
        };
        Some(super::syntax::pad_number(n, width))
    }

    /// Layout key of the relation `frame.refs[k]`: `from→to#k` with `k` its index among earlier
    /// ones with the same ends (ADR-0003).
    pub fn rel_key(&self, frame: usize, k: usize) -> String {
        let f = &self.frames[frame];
        let r = &f.refs[k];
        let same = |g: &Frame, q: &RefSite| q.number == r.number && g.number == f.number;
        let mut n = 0;
        for (i, g) in self.frames.iter().enumerate() {
            if i > frame {
                break;
            }
            for (j, q) in g.refs.iter().enumerate() {
                if i == frame && j >= k {
                    break;
                }
                if same(g, q) {
                    n += 1;
                }
            }
        }
        format!("{}\u{2192}{}#{}", r.number, f.number, n)
    }

    /// Reassign element ids sequentially from 1 in element order and rebuild the span map.
    pub fn assign_ids(&mut self) {
        let mut n = 1u64;
        let mut next = || {
            let id = ElementId(n);
            n += 1;
            id
        };
        for f in &mut self.frames {
            f.eid = next();
        }
        for f in &mut self.frames {
            for r in &mut f.refs {
                r.eid = next();
            }
        }
        for d in &mut self.data {
            d.eid = next();
        }
        self.next_eid = n;
        self.rebuild_span_map();
    }

    /// Recompute the span map from the element spans.
    pub fn rebuild_span_map(&mut self) {
        let mut m = HashMap::new();
        for f in &self.frames {
            m.insert(f.eid, f.spans.stmt.clone());
            for r in &f.refs {
                m.insert(r.eid, r.span.clone());
            }
        }
        for d in &self.data {
            m.insert(d.eid, d.spans.stmt.clone());
        }
        self.span_map = SpanMap { spans: m };
    }
}

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

impl DiagramModel for EventModeling {
    fn kind_id(&self) -> DiagramTypeId {
        DiagramTypeId("eventmodeling")
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        super::serialize::serialize(self, style)
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        super::edits::apply(self, cmd)
    }

    fn elements(&self) -> Vec<ElementRef> {
        let mut out = Vec::with_capacity(self.frames.len() * 2 + self.data.len());
        let mut first: HashMap<&str, ElementId> = HashMap::new();
        for f in self.frames.iter().rev() {
            first.insert(f.number.as_str(), f.eid);
        }
        for (i, f) in self.frames.iter().enumerate() {
            out.push(ElementRef {
                id: f.eid,
                kind: ElementKind::new("frame"),
                mermaid_id: Some(f.number.clone()),
                label: f.entity.clone(),
                parent: None,
                ends: None,
                layout_key: f.number.clone(),
                ordinal: i as u32,
                is_container: false,
            });
        }
        let mut ord = 0u32;
        for (i, f) in self.frames.iter().enumerate() {
            for (k, r) in f.refs.iter().enumerate() {
                let Some(&src) = first.get(r.number.as_str()) else {
                    continue;
                };
                out.push(ElementRef {
                    id: r.eid,
                    kind: ElementKind::new("relation"),
                    mermaid_id: None,
                    label: String::new(),
                    parent: None,
                    ends: Some((src, f.eid)),
                    layout_key: self.rel_key(i, k),
                    ordinal: ord,
                    is_container: false,
                });
                ord += 1;
            }
        }
        let mut seen: HashMap<&str, u32> = HashMap::new();
        for (i, d) in self.data.iter().enumerate() {
            let n = seen.entry(d.name.as_str()).or_insert(0);
            *n += 1;
            let key = if *n == 1 {
                format!("data:{}", d.name)
            } else {
                format!("data:{}#{}", d.name, *n)
            };
            out.push(ElementRef {
                id: d.eid,
                kind: ElementKind::new("data"),
                mermaid_id: Some(d.name.clone()),
                label: d.name.clone(),
                parent: None,
                ends: None,
                layout_key: key,
                ordinal: i as u32,
                is_container: false,
            });
        }
        out
    }

    /// Frame keys: `number`, `type` (`ui`, `pcr`, `cmd`, `rmo`, `evt`), `namespace`, `entity`
    /// (the name without its namespace), `reset`, `data` (the inline value with its delimiters),
    /// `data_type` and `data_ref`. Data block keys: `name`, `data_type`, `body`. There is no
    /// `label`: a frame's label is its entity, and an in-place edit turns spaces into camel case
    /// instead of refusing, which `SetProperty` accepts as an alias of the full identifier.
    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        if let Some(i) = self.frame_index(id) {
            let f = &self.frames[i];
            return match key {
                "number" => Some(s(&f.number)),
                "type" => Some(s(f.ty.compact())),
                "namespace" => f.namespace().map(s),
                "entity" => Some(s(f.name())),
                "reset" => Some(PropValue::Bool(f.reset())),
                "data" => f.inline.as_ref().map(|d| s(&d.value)),
                "data_type" => f.inline.as_ref().and_then(|d| d.ty.as_deref()).map(s),
                "data_ref" => f.data_ref.as_ref().map(|d| s(&d.name)),
                _ => None,
            };
        }
        if let Some(i) = self.data_index(id) {
            let d = &self.data[i];
            return match key {
                "name" => Some(s(&d.name)),
                "data_type" => d.ty.as_deref().map(s),
                "body" => Some(s(&d.body)),
                _ => None,
            };
        }
        None
    }

    fn diagram_property(&self, key: &str) -> Option<PropValue> {
        match key {
            "notation" => Some(s(if self.relaxed { "relaxed" } else { "compact" })),
            _ => None,
        }
    }

    fn validate(&self) -> Vec<Diagnostic> {
        Vec::new()
    }

    fn source_spans(&self) -> &SpanMap {
        &self.span_map
    }

    fn remap_ids(&mut self, choose: &mut dyn FnMut(&ElementRef) -> ElementId) {
        let mut map: HashMap<ElementId, ElementId> = HashMap::new();
        for r in self.elements() {
            map.insert(r.id, choose(&r));
        }
        let get = |id: ElementId| map.get(&id).copied().unwrap_or(id);
        for f in &mut self.frames {
            f.eid = get(f.eid);
            for r in &mut f.refs {
                r.eid = get(r.eid);
            }
        }
        for d in &mut self.data {
            d.eid = get(d.eid);
        }
        let max = self
            .frames
            .iter()
            .flat_map(|f| std::iter::once(f.eid.0).chain(f.refs.iter().map(|r| r.eid.0)))
            .chain(self.data.iter().map(|d| d.eid.0))
            .max()
            .unwrap_or(0);
        self.next_eid = self.next_eid.max(max + 1);
        self.rebuild_span_map();
    }

    fn clone_box(&self) -> Box<dyn DiagramModel> {
        Box::new(self.clone())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
