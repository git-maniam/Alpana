//! Bit-row layout, and the canvas gestures that follow from it (spec §12.22, ADR-0012).
//!
//! The grid has `bitsPerRow` cells per row, 32 px wide, and rows 32 px high with room above for
//! the bit numbers (Mermaid's numbers). A field is drawn as one segment per row it covers.
//! `Geometry::rects` holds one rectangle per element, so a field's rectangle is its **last**
//! segment: that is where its end bit is, and where the resize handle belongs (east for
//! ascending bit order, west for descending). `Geometry::parts` holds every segment of a wrapped
//! field, so a click on any of them finds the field.

use super::model::{Field, Packet};
use alp_core::layout::{
    DragAxis, ElementBehaviour, Geometry, LayoutOptions, ResizeEdges, TextMeasurerRef,
};
use alp_core::model::{ElementKind, ModelCommand, PropValue};
use alp_core::ElementId;
use kurbo::{Point, Rect};

/// Width of one bit cell.
pub const BIT_W: f64 = 32.0;
/// Height of a field.
pub const ROW_H: f64 = 32.0;
/// Gap below a row.
pub const PAD_Y: f64 = 5.0;
/// Room above a row for the bit numbers.
pub const NUM_BAND: f64 = 10.0;
/// Inset at the left and right of a segment.
const INSET_L: f64 = 1.0;
const INSET_R: f64 = 4.0;

/// The grid of one diagram.
#[derive(Debug, Clone, Copy)]
pub struct Grid {
    /// Cells per row.
    pub bpr: u32,
    /// Bit numbers are drawn.
    pub show_bits: bool,
    /// Bit 0 is at the right of a row.
    pub desc: bool,
}

/// One row's piece of a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seg {
    /// Row index.
    pub row: u32,
    /// Leftmost cell.
    pub col: u32,
    /// Cells covered.
    pub n: u32,
    /// Lowest bit in this piece.
    pub b0: u32,
    /// Highest bit in this piece.
    pub b1: u32,
}

impl Grid {
    /// The grid of `m`.
    pub fn of(m: &Packet) -> Grid {
        Grid {
            bpr: m.row_bits(),
            show_bits: m.show_bits,
            desc: m.descending,
        }
    }

    /// Distance between the tops of two rows.
    pub fn pitch(&self) -> f64 {
        ROW_H + PAD_Y + self.band()
    }

    /// Height of the number band above a row.
    pub fn band(&self) -> f64 {
        if self.show_bits {
            NUM_BAND
        } else {
            0.0
        }
    }

    /// Top of the field in `row`.
    pub fn row_top(&self, row: u32) -> f64 {
        f64::from(row) * self.pitch() + self.band()
    }

    /// The cell a bit sits in.
    pub fn col_of(&self, bit: u32) -> u32 {
        let c = bit % self.bpr;
        if self.desc {
            self.bpr - 1 - c
        } else {
            c
        }
    }

    /// The pieces of the bits `start..start + width`, one per row.
    pub fn segments(&self, start: u32, width: u32) -> Vec<Seg> {
        let end = start.saturating_add(width.max(1)) - 1;
        let mut out = Vec::new();
        for row in start / self.bpr..=end / self.bpr {
            let b0 = start.max(row * self.bpr);
            let b1 = end.min(row * self.bpr + self.bpr - 1);
            let col = self.col_of(if self.desc { b1 } else { b0 });
            out.push(Seg {
                row,
                col,
                n: b1 - b0 + 1,
                b0,
                b1,
            });
        }
        out
    }

    /// The rectangle of a piece.
    pub fn seg_rect(&self, s: &Seg) -> Rect {
        let y = self.row_top(s.row);
        Rect::new(
            f64::from(s.col) * BIT_W + INSET_L,
            y,
            f64::from(s.col + s.n) * BIT_W - INSET_R,
            y + ROW_H,
        )
    }

    /// The rectangle of a field: its last piece.
    pub fn field_rect(&self, f: &Field) -> Rect {
        match self.segments(f.start, f.width).last() {
            Some(s) => self.seg_rect(s),
            None => Rect::ZERO,
        }
    }

    /// The bit under a canvas point (rows and columns clamp to the grid).
    pub fn bit_at(&self, p: Point) -> u32 {
        let row = (p.y / self.pitch()).floor().clamp(0.0, 65_535.0) as u32;
        let col = (p.x / BIT_W).floor().clamp(0.0, f64::from(self.bpr - 1)) as u32;
        let c = if self.desc { self.bpr - 1 - col } else { col };
        row.saturating_mul(self.bpr).saturating_add(c)
    }

    /// The x of the boundary in front of bit `bit` (the left edge of its cell when ascending).
    pub fn boundary_x(&self, bit: u32) -> f64 {
        let c = bit % self.bpr;
        let col = if self.desc { self.bpr - c } else { c };
        f64::from(col) * BIT_W
    }
}

/// Index (among the fields without `skip`) in front of which a field dropped on `bit` goes: the
/// first field whose middle lies after the bit's middle.
pub fn insertion_index(m: &Packet, bit: u32, skip: Option<usize>) -> usize {
    let mut n = 0;
    for (i, f) in m.fields.iter().enumerate() {
        if Some(i) == skip {
            continue;
        }
        if 2 * u64::from(f.start) + u64::from(f.width) > 2 * u64::from(bit) + 1 {
            return n;
        }
        n += 1;
    }
    n
}

/// Every field's rectangle.
pub fn auto_layout(m: &Packet, _opts: &LayoutOptions<'_>) -> Geometry {
    let g = Grid::of(m);
    let mut geo = Geometry::default();
    for f in &m.fields {
        geo.rects.insert(f.eid, g.field_rect(f));
        let segs = g.segments(f.start, f.width);
        if segs.len() > 1 {
            geo.parts
                .insert(f.eid, segs.iter().map(|s| g.seg_rect(s)).collect());
        }
    }
    geo
}

/// Nothing to reroute: there are no edges.
pub fn reroute(_m: &Packet, _geometry: &mut Geometry, _measurer: TextMeasurerRef<'_>) {}

/// Fields move in both directions (reorder) and resize at the end-bit side.
pub fn behaviour(m: &Packet) -> ElementBehaviour {
    ElementBehaviour {
        drag: DragAxis::Free,
        resize: if m.descending {
            ResizeEdges::W
        } else {
            ResizeEdges::E
        },
    }
}

/// A palette drop at `at` lands in front of the field whose middle follows that bit.
pub fn slot_command(m: &Packet, cmd: &ModelCommand, at: Point) -> Option<ModelCommand> {
    let ModelCommand::AddElement {
        kind,
        id_hint,
        props,
        parent,
    } = cmd
    else {
        return None;
    };
    if kind != &ElementKind::new("field") {
        return None;
    }
    let bit = Grid::of(m).bit_at(at);
    let index = insertion_index(m, bit, None);
    let mut props: Vec<_> = props.iter().filter(|(k, _)| k != "index").cloned().collect();
    props.push(("index".to_owned(), PropValue::Int(index as i64)));
    Some(ModelCommand::AddElement {
        kind: kind.clone(),
        id_hint: id_hint.clone(),
        props,
        parent: *parent,
    })
}

/// A vertical bar at the boundary where a drop at `at` would land.
pub fn slot_indicator(
    m: &Packet,
    moving: Option<ElementId>,
    at: Point,
) -> Option<(Point, Point)> {
    let g = Grid::of(m);
    let skip = moving.and_then(|id| m.index_of(id));
    let bit = g.bit_at(at);
    let idx = insertion_index(m, bit, skip);
    let others: Vec<&Field> = m
        .fields
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i) != skip)
        .map(|(_, f)| f)
        .collect();
    let p = others.get(idx).map_or_else(|| m.total_bits(), |f| f.start);
    let row = p / g.bpr;
    let (y0, x) = (g.row_top(row), g.boundary_x(p));
    Some((Point::new(x, y0 - 2.0), Point::new(x, y0 + ROW_H + 2.0)))
}

/// The model change a finished drag stands for: a new width when the end-bit edge moved, a new
/// place in the order when the field itself moved.
pub fn placement(
    m: &Packet,
    geometry: &Geometry,
    moved: &[(ElementId, Rect)],
) -> Option<ModelCommand> {
    let (id, new) = *moved.first()?;
    let i = m.index_of(id)?;
    let f = &m.fields[i];
    let old = *geometry.rects.get(&id)?;
    let g = Grid::of(m);
    if (new.width() - old.width()).abs() > 0.5 {
        let row = f.end() / g.bpr;
        let end_in_row = if g.desc {
            let col = ((new.x0 - INSET_L) / BIT_W).round().clamp(0.0, f64::from(g.bpr - 1));
            g.bpr - 1 - col as u32
        } else {
            let cells = ((new.x1 + INSET_R) / BIT_W).round().clamp(1.0, f64::from(g.bpr));
            cells as u32 - 1
        };
        let end = row * g.bpr + end_in_row;
        let width = i64::from(end) - i64::from(f.start) + 1;
        let width = width.max(1);
        if width == i64::from(f.width) {
            return None;
        }
        return Some(ModelCommand::SetProperty {
            ids: vec![id],
            key: "bits".to_owned(),
            value: PropValue::Int(width),
        });
    }
    let bit = g.bit_at(new.center());
    let idx = insertion_index(m, bit, Some(i));
    // Where the field is now, among the others.
    if idx == i {
        return None;
    }
    let before = m
        .fields
        .iter()
        .enumerate()
        .filter(|(j, _)| *j != i)
        .map(|(_, f)| f.eid)
        .nth(idx);
    Some(ModelCommand::Reorder { id, before })
}
