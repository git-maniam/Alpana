//! The lane layout: branches are bands stacked across the time axis (rows for LR, columns for TB
//! and BT), commits are dots in time order along it. Everything is computed from the replay, so
//! the sidecar stores nothing. The band cuts come from `alp_render::bands`.
//!
//! Time runs left to right (LR), top to bottom (TB) or bottom to top (BT). `parallelCommits`
//! puts a commit one column after its latest parent, so independent branches share columns;
//! otherwise every commit has a column of its own, in `seq` order, as in Mermaid.

use super::model::{Dir, GitGraph};
use super::replay::CommitKind;
use alp_core::layout::Geometry;
use alp_render::bands::{band_at, band_rects, BandFlow};
use kurbo::{Point, Rect};

/// Side of a commit dot.
pub const DOT: f64 = 20.0;
/// Distance between time columns.
pub const STEP: f64 = 52.0;
/// Space before the first column, along the time axis.
pub const PAD: f64 = 20.0;

/// Where lanes and columns are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Direction of time.
    pub dir: Dir,
    /// Size of the label strip at the start of the time axis.
    pub head: f64,
    /// Width of a lane across the time axis.
    pub lane: f64,
    /// Number of lanes.
    pub lanes: usize,
    /// Number of time columns, including the empty one at the end that takes appended dots.
    pub cols: usize,
}

/// The column of every commit, in `seq` order.
pub fn positions(m: &GitGraph) -> Vec<usize> {
    let mut pos: Vec<usize> = Vec::with_capacity(m.rp.commits.len());
    for (i, c) in m.rp.commits.iter().enumerate() {
        pos.push(if m.parallel {
            c.parents.iter().filter_map(|p| pos.get(*p)).map(|p| p + 1).max().unwrap_or(0)
        } else {
            i
        });
    }
    pos
}

impl Frame {
    /// The frame of `m`.
    pub fn new(m: &GitGraph) -> Frame {
        let last = positions(m).into_iter().max().map_or(0, |p| p + 1);
        let (head, lane) = match m.dir() {
            Dir::Lr => (148.0, 76.0),
            Dir::Tb | Dir::Bt => (44.0, 124.0),
        };
        Frame {
            dir: m.dir(),
            head,
            lane,
            lanes: m.rp.lanes.len().max(1),
            cols: last + 1,
        }
    }

    /// Length of the time axis.
    pub fn along_len(&self) -> f64 {
        self.head + 2.0 * PAD + self.cols as f64 * STEP
    }

    /// Length across the lanes.
    pub fn across_len(&self) -> f64 {
        self.lane * self.lanes as f64
    }

    /// The canvas point at `along` the time axis and `across` the lanes.
    pub fn point(&self, along: f64, across: f64) -> Point {
        match self.dir {
            Dir::Lr => Point::new(along, across),
            Dir::Tb => Point::new(across, along),
            Dir::Bt => Point::new(across, self.along_len() - along),
        }
    }

    /// The along and across coordinates of a canvas point.
    pub fn coords(&self, p: Point) -> (f64, f64) {
        match self.dir {
            Dir::Lr => (p.x, p.y),
            Dir::Tb => (p.y, p.x),
            Dir::Bt => (self.along_len() - p.y, p.x),
        }
    }

    /// Along coordinate of the left edge of column `col` (a fraction is a place inside it).
    pub fn along_of_col(&self, col: f64) -> f64 {
        self.head + PAD + col * STEP
    }

    /// The column under `along` as a fraction.
    pub fn col_at(&self, along: f64) -> f64 {
        (along - self.head - PAD) / STEP
    }

    /// The cuts between lanes across the time axis.
    pub fn cuts(&self) -> Vec<f64> {
        (0..=self.lanes).map(|i| i as f64 * self.lane).collect()
    }

    /// The rectangle of the lane at display position `p`.
    pub fn lane_rect(&self, p: usize) -> Rect {
        let cuts = self.cuts();
        let (flow, extent) = match self.dir {
            Dir::Lr => (BandFlow::Rows, Rect::new(0.0, 0.0, self.along_len(), self.across_len())),
            Dir::Tb | Dir::Bt => (BandFlow::Columns, Rect::new(0.0, 0.0, self.across_len(), self.along_len())),
        };
        band_rects(extent, &cuts, flow).get(p).copied().unwrap_or(Rect::ZERO)
    }

    /// The display position of the lane under `p`, clamped to the first and last lane.
    pub fn lane_at(&self, p: Point) -> usize {
        let (_, across) = self.coords(p);
        let cuts = self.cuts();
        band_at(&cuts, across).unwrap_or(if across < 0.0 { 0 } else { self.lanes - 1 })
    }

    /// The canvas point of column `col` (fractional) on the lane at display position `p`.
    pub fn at(&self, col: f64, p: usize) -> Point {
        self.point(
            self.along_of_col(col),
            (p as f64 + 0.5) * self.lane,
        )
    }

    /// The line across lane `p` at the left edge of column `col`.
    pub fn bar(&self, col: f64, p: usize) -> (Point, Point) {
        let a = self.along_of_col(col);
        let (lo, hi) = (p as f64 * self.lane + 6.0, (p as f64 + 1.0) * self.lane - 6.0);
        (self.point(a, lo), self.point(a, hi))
    }

    /// The time slot (index into the replay's commits) a drop at `p` lands in on the lane at
    /// display position `lane`: the commit is inserted before the first commit whose column is
    /// not before the dropped column.
    pub fn slot_at(&self, m: &GitGraph, p: Point) -> (usize, usize) {
        let (along, _) = self.coords(p);
        let col = self.col_at(along).floor().max(0.0);
        let pos = positions(m);
        let slot = pos
            .iter()
            .position(|c| (*c as f64) >= col)
            .unwrap_or(pos.len());
        (slot, col as usize)
    }
}

/// The half size of a dot of kind `k`.
fn half(k: CommitKind) -> f64 {
    match k {
        CommitKind::Highlight => DOT / 2.0 + 2.0,
        _ => DOT / 2.0,
    }
}

/// All rectangles: the lanes (full width) and the commit dots.
pub fn auto_layout(m: &GitGraph) -> Geometry {
    let fr = Frame::new(m);
    let mut g = Geometry::default();
    for (lane, _) in m.rp.lanes.iter().enumerate() {
        g.rects.insert(m.lane_eid(lane), fr.lane_rect(m.rp.lane_pos(lane)));
    }
    let pos = positions(m);
    for (i, c) in m.rp.commits.iter().enumerate() {
        let centre = fr.at(pos[i] as f64 + 0.5, m.rp.lane_pos(c.lane));
        let h = half(c.kind);
        g.rects.insert(
            m.commit_eid(i),
            Rect::new(centre.x - h, centre.y - h, centre.x + h, centre.y + h),
        );
    }
    g
}
