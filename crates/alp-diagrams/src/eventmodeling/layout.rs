//! Layout of an Event Modeling diagram: Mermaid's own flow (`db.ts` of Mermaid 12.3) on lanes
//! that are namespace × type.
//!
//! Frames are placed in source order, which is timeline order (frame numbers are only ids). A
//! frame goes right after the previous frame of its lane, or, when the previous frame is in
//! another lane, 80 px before the right edge of the previous box: the diagonal staircase of
//! Mermaid's diagrams. Lanes are the three default ones (UI/Automation, Command/Read Model,
//! Events) and one per namespace and group, in the order of first appearance, kept under their
//! group. Mermaid 12.3 gives every namespaced frame a lane of its own (its namespace lookup never
//! matches); the spec's rule is used instead.
//!
//! The relations Mermaid infers join a frame to the nearest earlier frame of another lane, except
//! for reset frames and frames with an explicit `->>`.

use super::model::{DataBlock, EventModeling, Frame};
use super::syntax::Group;
use alp_core::layout::Geometry;
use alp_render::text::TextMeasurer;
use kurbo::{Point, Rect};
use std::collections::HashMap;

/// Width of the lane header strip.
pub const HEADER_W: f64 = 176.0;
/// Left edge of the first frame.
pub const CONTENT_X: f64 = 200.0;
/// Mermaid's `boxPadding`.
const BOX_PAD: f64 = 10.0;
/// Mermaid's `boxOverlap`.
const OVERLAP: f64 = 90.0;
/// Padding between a lane edge and its boxes (`swimlanePadding`).
const LANE_PAD: f64 = 15.0;
/// Height of an empty lane (`swimlaneMinHeight`).
const LANE_MIN: f64 = 70.0;
/// Text size of a frame's name.
pub const NAME_FONT: f64 = 14.0;
/// Text size of data inside a frame or card.
pub const DATA_FONT: f64 = 11.0;
/// Most data lines drawn in a box.
const MAX_LINES: usize = 6;
/// Most characters of a data line drawn.
const MAX_CHARS: usize = 36;
/// Gap between the lanes and the data cards.
const DATA_GAP: f64 = 28.0;

/// One swimlane.
#[derive(Debug, Clone, PartialEq)]
pub struct Lane {
    /// Its family.
    pub group: Group,
    /// Its namespace, for a namespace lane.
    pub ns: Option<String>,
    /// The header label.
    pub label: String,
}

/// Everything the scene and the slot hooks need.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    /// Lanes, top to bottom.
    pub lanes: Vec<Lane>,
    /// `lanes.len() + 1` y positions: the top of each lane and the bottom of the last.
    pub tops: Vec<f64>,
    /// The rectangle of each frame.
    pub frames: Vec<Rect>,
    /// The rectangle of each data card.
    pub data: Vec<Rect>,
    /// Top of the data row, when there are data blocks.
    pub data_top: Option<f64>,
    /// The right edge of the diagram.
    pub right: f64,
    /// The inferred relations as (source frame, target frame) indices.
    pub inferred: Vec<(usize, usize)>,
}

/// The lines of data a frame shows: the data block it references, else its inline data.
pub fn data_lines_of(m: &EventModeling, f: &Frame) -> Vec<String> {
    let raw: Vec<String> = if let Some(d) = f.data_ref.as_ref().and_then(|r| m.data_by_name(&r.name)) {
        d.body.split('\n').map(str::to_owned).collect()
    } else if let Some(i) = &f.inline {
        let v = i.value.as_str();
        let inner = v.get(1..v.len().saturating_sub(1)).unwrap_or("");
        vec![inner.to_owned()]
    } else {
        Vec::new()
    };
    clip_lines(raw)
}

/// The lines a data card shows.
pub fn card_lines(d: &DataBlock) -> Vec<String> {
    let mut v = clip_lines(d.body.split('\n').map(str::to_owned).collect());
    v.retain(|l| !l.is_empty());
    v
}

fn clip_lines(raw: Vec<String>) -> Vec<String> {
    let mut lines: Vec<String> = raw
        .into_iter()
        .map(|l| l.trim().to_owned())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.len() > MAX_LINES {
        lines.truncate(MAX_LINES - 1);
        lines.push("\u{2026}".to_owned());
    }
    for l in &mut lines {
        if l.chars().count() > MAX_CHARS {
            let cut: String = l.chars().take(MAX_CHARS - 1).collect();
            *l = format!("{cut}\u{2026}");
        }
    }
    lines
}

/// The lanes of `m` and the lane index of every frame.
pub fn lanes_of(m: &EventModeling) -> (Vec<Lane>, Vec<usize>) {
    let mut lanes: Vec<Lane> = Group::ALL
        .iter()
        .map(|g| Lane {
            group: *g,
            ns: None,
            label: g.label().to_owned(),
        })
        .collect();
    for f in &m.frames {
        let g = f.ty.group();
        if let Some(ns) = f.namespace() {
            if !lanes.iter().any(|l| l.group == g && l.ns.as_deref() == Some(ns)) {
                lanes.push(Lane {
                    group: g,
                    ns: Some(ns.to_owned()),
                    label: format!("{}{ns}", g.prefix()),
                });
            }
        }
    }
    lanes.sort_by_key(|l| l.group);
    let index: HashMap<(Group, Option<&str>), usize> = lanes
        .iter()
        .enumerate()
        .map(|(i, l)| ((l.group, l.ns.as_deref()), i))
        .collect();
    let frame_lane = m
        .frames
        .iter()
        .map(|f| index.get(&(f.ty.group(), f.namespace())).copied().unwrap_or(0))
        .collect();
    (lanes, frame_lane)
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    v.max(lo).min(hi)
}

/// The size of a frame's box.
fn box_size(m: &EventModeling, f: &Frame, me: &dyn TextMeasurer) -> (f64, f64) {
    let name = me.measure(f.name(), NAME_FONT, true);
    let (mut w, mut h) = (name.width, name.height);
    let lines = data_lines_of(m, f);
    if !lines.is_empty() {
        let d = me.measure(&lines.join("\n"), DATA_FONT, false);
        w = w.max(d.width);
        h += 8.0 + d.height;
    }
    (
        clamp(w + 20.0, 80.0, 450.0) + 2.0 * BOX_PAD,
        clamp(h + 20.0, 80.0, 750.0) + 2.0 * BOX_PAD,
    )
}

/// Lay out `m`.
pub fn compute(m: &EventModeling, me: &dyn TextMeasurer) -> Layout {
    let (lanes, frame_lane) = lanes_of(m);
    let sizes: Vec<(f64, f64)> = m.frames.iter().map(|f| box_size(m, f, me)).collect();
    // x: Mermaid's staircase.
    let mut xs: Vec<f64> = Vec::with_capacity(m.frames.len());
    let mut lane_r: Vec<f64> = vec![0.0; lanes.len()];
    let mut last_r = 0.0;
    for (i, &(w, _)) in sizes.iter().enumerate() {
        let lane = frame_lane[i];
        let x = if i == 0 {
            CONTENT_X
        } else if frame_lane[i - 1] == lane && lane_r[lane] > 0.0 {
            lane_r[lane] + BOX_PAD
        } else {
            last_r - OVERLAP + BOX_PAD
        };
        lane_r[lane] = x + w;
        last_r = x + w + BOX_PAD;
        xs.push(x);
    }
    // y: lanes grow with their tallest box.
    let mut heights: Vec<f64> = vec![LANE_MIN + 2.0 * LANE_PAD; lanes.len()];
    for (i, &(_, h)) in sizes.iter().enumerate() {
        let l = frame_lane[i];
        heights[l] = heights[l].max(h.max(LANE_MIN) + 2.0 * LANE_PAD);
    }
    let mut tops = vec![0.0];
    for h in &heights {
        tops.push(tops.last().copied().unwrap_or(0.0) + h);
    }
    let frames: Vec<Rect> = sizes
        .iter()
        .enumerate()
        .map(|(i, &(w, h))| {
            let y = tops[frame_lane[i]] + LANE_PAD;
            Rect::new(xs[i], y, xs[i] + w, y + h)
        })
        .collect();
    // The data cards.
    let bottom = tops.last().copied().unwrap_or(0.0);
    let mut data = Vec::with_capacity(m.data.len());
    let mut x = CONTENT_X;
    let data_top = (!m.data.is_empty()).then_some(bottom + DATA_GAP);
    for d in &m.data {
        let lines = card_lines(d);
        let name = me.measure(&d.name, NAME_FONT, true);
        let body = me.measure(&lines.join("\n"), DATA_FONT, false);
        let w = clamp(name.width.max(body.width) + 28.0, 120.0, 340.0);
        let h = name.height + if lines.is_empty() { 0.0 } else { 6.0 + body.height } + 24.0;
        let top = data_top.unwrap_or(bottom);
        data.push(Rect::new(x, top, x + w, top + h));
        x += w + 12.0;
    }
    let right = frames
        .iter()
        .chain(data.iter())
        .map(|r| r.x1)
        .fold(CONTENT_X + 200.0, f64::max)
        + 40.0;
    Layout {
        inferred: inferred(m, &frame_lane),
        lanes,
        tops,
        frames,
        data,
        data_top,
        right,
    }
}

/// The relations Mermaid infers: each frame without `->>` that is not a reset frame receives
/// from the nearest earlier frame of another lane.
fn inferred(m: &EventModeling, lane: &[usize]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut last_other: Vec<Option<usize>> = vec![None; m.frames.len()];
    for i in 1..m.frames.len() {
        last_other[i] = if lane[i - 1] != lane[i] {
            Some(i - 1)
        } else {
            last_other[i - 1]
        };
        let f = &m.frames[i];
        if f.refs.is_empty() && !f.reset() {
            if let Some(s) = last_other[i] {
                out.push((s, i));
            }
        }
    }
    out
}

/// The line of a relation from the box of its source to the box of its target: Mermaid's own
/// (from the lower two thirds of the source to the upper third of the target, through the lane
/// gap), and a horizontal one between boxes of the same lane.
pub fn relation_route(src: Rect, dst: Rect) -> Vec<Point> {
    if (src.y0 - dst.y0).abs() < 1.0 {
        let mid = src.center().y;
        return if src.x1 <= dst.x0 {
            vec![Point::new(src.x1, mid), Point::new(dst.x0, mid)]
        } else if dst.x1 <= src.x0 {
            vec![Point::new(src.x0, mid), Point::new(dst.x1, mid)]
        } else {
            vec![Point::new(src.center().x, src.y1), Point::new(dst.center().x, dst.y1 + 12.0)]
        };
    }
    let sx = src.x0 + src.width() * 2.0 / 3.0;
    let tx = dst.x0 + dst.width() / 3.0;
    if src.y0 > dst.y0 {
        vec![Point::new(sx, src.y0), Point::new(tx, dst.y1)]
    } else {
        vec![Point::new(sx, src.y1), Point::new(tx, dst.y0)]
    }
}

/// The geometry of `m`: a rectangle per frame and data block, a route per resolved relation.
pub fn auto_layout(m: &EventModeling, me: &dyn TextMeasurer) -> Geometry {
    let l = compute(m, me);
    let mut g = Geometry::default();
    for (f, r) in m.frames.iter().zip(&l.frames) {
        g.rects.insert(f.eid, *r);
    }
    for (d, r) in m.data.iter().zip(&l.data) {
        g.rects.insert(d.eid, *r);
    }
    // The lane bands and their headers belong to no element: keep them in fit and export.
    if let (Some(&top), Some(&bottom)) = (l.tops.first(), l.tops.last()) {
        g.extent = Some(Rect::new(0.0, top, l.right, bottom));
    }
    reroute(m, &mut g);
    g
}

/// Recompute the route of every relation from the rectangles in `g`.
pub fn reroute(m: &EventModeling, g: &mut Geometry) {
    let mut first: HashMap<&str, usize> = HashMap::new();
    for (i, f) in m.frames.iter().enumerate().rev() {
        first.insert(f.number.as_str(), i);
    }
    g.routes.clear();
    for f in &m.frames {
        let Some(dst) = g.rects.get(&f.eid).copied() else {
            continue;
        };
        for r in &f.refs {
            let src = first
                .get(r.number.as_str())
                .and_then(|i| g.rects.get(&m.frames[*i].eid))
                .copied();
            if let Some(src) = src {
                g.routes.insert(r.eid, relation_route(src, dst));
            }
        }
    }
}
