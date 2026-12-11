//! The Packet model: an ordered list of fields (each a run of bits with a name), an optional
//! title, verbatim accessibility statements and the three config values the layout needs.
//!
//! A field has no Mermaid id. Its position is its place in the list: the start bit of a field is
//! the sum of the widths before it, so a model that came from error-free source is contiguous
//! by construction. [`Notation`] records how the field was written (`5`, `0-7`, `+8`) so a
//! planned edit keeps the author's style.
//!
//! Span conventions: absolute byte offsets into the text the model was parsed from. The model is
//! only edited through [`super::edits::apply`], which keeps the structure valid but not the spans;
//! the planner always works on a freshly parsed model.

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

/// CST node kinds of the Packet parser.
pub mod nk {
    use super::CstKind;
    /// `packet` or `packet-beta`.
    pub const HEADER: CstKind = CstKind(1);
    /// A field line.
    pub const FIELD: CstKind = CstKind(2);
    /// A `title` statement.
    pub const TITLE: CstKind = CstKind(3);
    /// `accTitle` or `accDescr`, kept verbatim.
    pub const ACC: CstKind = CstKind(4);
    /// A statement that could not be understood, kept verbatim.
    pub const ERROR: CstKind = CstKind::ERROR;
}

/// Most bits one diagram may hold, and the largest start bit plus one. Bounds the layout.
pub const MAX_BITS: u32 = 65_536;
/// `bitsPerRow` when the config sets none.
pub const DEFAULT_BITS_PER_ROW: u32 = 32;
/// Largest `bitsPerRow` the layout honours.
pub const MAX_BITS_PER_ROW: u32 = 1024;

/// How a field's bits were written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notation {
    /// `5: "Name"`, one bit.
    Single,
    /// `0-7: "Name"` (also `3-3`).
    Range,
    /// `+8: "Name"`, relative to the end of the previous field.
    Plus,
}

/// Source positions of a field line.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FieldSpans {
    /// Start of the line (before the indentation).
    pub line_start: usize,
    /// End of the line's text, before `\n` or `\r\n`.
    pub line_end: usize,
    /// End of the line including its line break (the end of the text on the last line).
    pub full_end: usize,
    /// From the bits to the closing quote.
    pub stmt: Span,
    /// The bits: `0-7`, `5` or `+8`.
    pub spec: Span,
    /// The quoted name, quotes included.
    pub label: Span,
}

/// One field.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// Internal id.
    pub eid: ElementId,
    /// The name, with escapes resolved.
    pub label: String,
    /// How the bits are written.
    pub notation: Notation,
    /// First bit.
    pub start: u32,
    /// Number of bits, at least 1.
    pub width: u32,
    /// Source positions (empty for a field the planner has not seen).
    pub spans: FieldSpans,
}

impl Field {
    /// A new field with no source.
    pub fn new(label: &str, width: u32, notation: Notation) -> Field {
        Field {
            eid: ElementId(0),
            label: label.to_owned(),
            notation,
            start: 0,
            width: width.max(1),
            spans: FieldSpans::default(),
        }
    }

    /// The last bit.
    pub fn end(&self) -> u32 {
        self.start + self.width - 1
    }

    /// The bits as written: `5`, `0-7` or `+8`.
    pub fn spec_text(&self) -> String {
        match self.notation {
            Notation::Single => self.start.to_string(),
            Notation::Range => format!("{}-{}", self.start, self.end()),
            Notation::Plus => format!("+{}", self.width),
        }
    }
}

/// A `title` statement.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Title {
    /// The text, trimmed, without the trailing comment.
    pub text: String,
    /// From `title` to the end of the text.
    pub stmt: Span,
    /// The text (empty, at the end of `title`, when there is none).
    pub text_span: Span,
    /// Written on the header line (`packet title X`).
    pub inline: bool,
    /// Start of the line.
    pub line_start: usize,
    /// End of the line including its line break.
    pub full_end: usize,
}

/// A Packet diagram.
#[derive(Debug, Clone, PartialEq)]
pub struct Packet {
    /// `packet` or `packet-beta`, as written.
    pub header: String,
    /// The header word.
    pub header_span: Span,
    /// End of the header line's text.
    pub header_line_end: usize,
    /// End of the header line including its line break.
    pub header_full_end: usize,
    /// End of the text of the last statement line, and including its line break.
    pub last_line_end: usize,
    /// See `last_line_end`.
    pub last_full_end: usize,
    /// The title that counts (the last one written).
    pub title: Option<Title>,
    /// `accTitle` and `accDescr` statements, verbatim.
    pub acc: Vec<String>,
    /// The fields in source order.
    pub fields: Vec<Field>,
    /// `config.packet.bitsPerRow`.
    pub bits_per_row: u32,
    /// `config.packet.showBits`.
    pub show_bits: bool,
    /// `config.packet.bitOrder` is `descending`.
    pub descending: bool,
    /// Element to statement spans.
    pub span_map: SpanMap,
    /// Next element id.
    pub next_eid: u64,
}

impl Default for Packet {
    fn default() -> Self {
        Packet::new()
    }
}

impl Packet {
    /// An empty diagram.
    pub fn new() -> Packet {
        Packet {
            header: "packet".to_owned(),
            header_span: 0..0,
            header_line_end: 0,
            header_full_end: 0,
            last_line_end: 0,
            last_full_end: 0,
            title: None,
            acc: Vec::new(),
            fields: Vec::new(),
            bits_per_row: DEFAULT_BITS_PER_ROW,
            show_bits: true,
            descending: false,
            span_map: SpanMap::default(),
            next_eid: 1,
        }
    }

    /// Hand out a fresh element id.
    pub fn fresh_eid(&mut self) -> ElementId {
        let id = ElementId(self.next_eid);
        self.next_eid += 1;
        id
    }

    /// Give every field without an id one, keep the rest, and rebuild the span map.
    pub fn assign_ids(&mut self) {
        let mut next = 1;
        for f in &mut self.fields {
            f.eid = ElementId(next);
            next += 1;
        }
        self.next_eid = next;
        self.rebuild_span_map();
    }

    /// Recompute the span map from the field spans.
    pub fn rebuild_span_map(&mut self) {
        let mut m = HashMap::new();
        for f in &self.fields {
            m.insert(f.eid, f.spans.stmt.clone());
        }
        self.span_map = SpanMap { spans: m };
    }

    /// Recompute every start bit from the widths.
    pub fn renumber(&mut self) {
        let mut at = 0u32;
        for f in &mut self.fields {
            f.start = at;
            at = at.saturating_add(f.width);
        }
    }

    /// The number of bits in all fields.
    pub fn total_bits(&self) -> u32 {
        self.fields.iter().fold(0u32, |a, f| a.saturating_add(f.width))
    }

    /// Index of the field with internal id `id`.
    pub fn index_of(&self, id: ElementId) -> Option<usize> {
        self.fields.iter().position(|f| f.eid == id)
    }

    /// The field with internal id `id`.
    pub fn field(&self, id: ElementId) -> Option<&Field> {
        self.fields.iter().find(|f| f.eid == id)
    }

    /// `bitsPerRow` limited to what the layout can draw.
    pub fn row_bits(&self) -> u32 {
        self.bits_per_row.clamp(1, MAX_BITS_PER_ROW)
    }
}

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

fn int(v: u32) -> PropValue {
    PropValue::Int(i64::from(v))
}

impl DiagramModel for Packet {
    fn kind_id(&self) -> DiagramTypeId {
        DiagramTypeId("packet")
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        super::serialize::serialize(self, style)
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        super::edits::apply(self, cmd)
    }

    fn elements(&self) -> Vec<ElementRef> {
        (0u32..)
            .zip(&self.fields)
            .map(|(ord, f)| ElementRef {
                id: f.eid,
                kind: ElementKind::new("field"),
                mermaid_id: None,
                label: f.label.clone(),
                parent: None,
                ends: None,
                layout_key: format!("field#{ord}"),
                ordinal: ord,
                is_container: false,
            })
            .collect()
    }

    /// Field keys: `label` (the name), `start`, `end`, `bits` (the width) and `notation`
    /// (`absolute` or `relative`).
    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        let f = self.field(id)?;
        match key {
            "label" => Some(s(&f.label)),
            "start" => Some(int(f.start)),
            "end" => Some(int(f.end())),
            "bits" => Some(int(f.width)),
            "notation" => Some(s(if f.notation == Notation::Plus {
                "relative"
            } else {
                "absolute"
            })),
            _ => None,
        }
    }

    /// Diagram keys: `title` (the body statement), `bitsPerRow`, `showBits`, `bitOrder`.
    fn diagram_property(&self, key: &str) -> Option<PropValue> {
        match key {
            "title" => self.title.as_ref().map(|t| s(&t.text)),
            "bitsPerRow" => Some(int(self.bits_per_row)),
            "showBits" => Some(PropValue::Bool(self.show_bits)),
            "bitOrder" => Some(s(if self.descending {
                "descending"
            } else {
                "ascending"
            })),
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
        for f in &mut self.fields {
            f.eid = map.get(&f.eid).copied().unwrap_or(f.eid);
        }
        let max = self.fields.iter().map(|f| f.eid.0).max().unwrap_or(0);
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
