//! Sequence layout: every position follows from the model. Participants sit in a row, each
//! statement that draws something takes a row below, fragments are frames around their rows.
//!
//! The rectangle of a participant is its header, of a message its row (the span between the two
//! lifelines), of a note the note, of a fragment its frame and of a branch its label row. The
//! route of a message is the line itself. Nothing here is stored in the sidecar.

use super::model::{ItemKind, Participant, Place, Sequence};
use super::syntax::strip_wrap;
use alp_core::layout::Geometry;
use alp_mermaid_common::text::display_text;
use alp_render::lifeline::{participant_size, ParticipantShape};
use alp_render::text::TextMeasurer;
use kurbo::{Point, Rect, Size};
use std::collections::HashMap;

/// Text size of messages, notes and labels.
pub const FONT: f64 = 14.0;
/// Left margin of the first header.
const MARGIN: f64 = 40.0;
/// Smallest gap between two headers.
const MIN_GAP: f64 = 40.0;
/// Smallest header.
const MIN_HEADER: Size = Size::new(110.0, 44.0);
/// Room above the headers when boxes are drawn (their label).
pub const BOX_TOP: f64 = 26.0;
/// Height of a fragment's header row and of a branch's label row.
pub const FRAG_ROW: f64 = 30.0;
/// Width of a self-message loop.
pub const SELF_W: f64 = 40.0;
/// Height of a self-message loop.
pub const SELF_H: f64 = 24.0;
/// Gap below a statement row.
const ROW_GAP: f64 = 12.0;

/// The shape a participant header is drawn as.
pub fn shape_of(p: &Participant) -> ParticipantShape {
    match p.ptype.as_deref() {
        Some("boundary") => ParticipantShape::Boundary,
        Some("control") => ParticipantShape::Control,
        Some("entity") => ParticipantShape::Entity,
        Some("database") => ParticipantShape::Database,
        Some("collections") => ParticipantShape::Collections,
        Some("queue") => ParticipantShape::Queue,
        _ if p.actor => ParticipantShape::Actor,
        _ => ParticipantShape::Box,
    }
}

/// The text of a message, note or label as drawn (`<br>` and entities resolved, `wrap:` dropped).
pub fn shown(raw: &str) -> String {
    display_text(strip_wrap(raw))
}

fn width_of(m: &dyn TextMeasurer, text: &str) -> f64 {
    if text.is_empty() {
        0.0
    } else {
        m.measure(text, FONT, false).width
    }
}

fn height_of(m: &dyn TextMeasurer, text: &str) -> f64 {
    m.measure(if text.is_empty() { " " } else { text }, FONT, false).height
}

/// An open fragment while the rows are laid out.
struct Frame {
    y0: f64,
    x_lo: f64,
    x_hi: f64,
    item: usize,
    branches: Vec<(usize, f64)>,
}

/// Lay the whole diagram out.
pub fn auto_layout(m: &Sequence, tm: &dyn TextMeasurer) -> Geometry {
    let mut g = Geometry::default();
    let n = m.order.len();
    if n == 0 {
        return g;
    }
    let pos: HashMap<usize, usize> = m.order.iter().enumerate().map(|(i, p)| (*p, i)).collect();
    let sizes: Vec<Size> = m
        .order
        .iter()
        .map(|&p| {
            let part = &m.participants[p];
            participant_size(shape_of(part), &shown(part.label()), FONT, MIN_HEADER, tm)
        })
        .collect();
    let centers = columns(m, &pos, &sizes, tm);
    let hh = sizes.iter().map(|s| s.height).fold(0.0, f64::max);
    let top = if m.boxes.is_empty() { 0.0 } else { BOX_TOP };
    let created: Vec<bool> = m.order.iter().map(|&p| m.participants[p].created).collect();
    // Headers of the participants that exist from the start.
    let mut header: Vec<Rect> = (0..n)
        .map(|i| {
            let (c, s) = (centers[i], sizes[i]);
            Rect::new(c - s.width / 2.0, top, c + s.width / 2.0, top + hh)
        })
        .collect();
    let mut y = top + hh + 24.0;
    let mut frames: Vec<Frame> = Vec::new();
    let mut open_x: (f64, f64) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut pending_create: Option<usize> = None;
    for (idx, it) in m.items.iter().enumerate() {
        match &it.kind {
            ItemKind::Create(d) => pending_create = pos.get(&d.p).copied(),
            ItemKind::Message(msg) => {
                let (a, b) = (pos[&msg.from], pos[&msg.to]);
                let text = shown(&msg.text);
                let th = if text.is_empty() { 0.0 } else { height_of(tm, &text) };
                let tw = width_of(tm, &text);
                let new_header = pending_create.take().filter(|c| *c == b && created[*c]);
                let mut line_y = y + th + 10.0;
                let mut row_h = if a == b { th + 10.0 + SELF_H + ROW_GAP } else { th + 26.0 };
                if let Some(c) = new_header {
                    line_y = line_y.max(y + hh / 2.0);
                    header[c] = Rect::new(header[c].x0, line_y - hh / 2.0, header[c].x1, line_y + hh / 2.0);
                    row_h = row_h.max(line_y - y + hh / 2.0 + 8.0);
                }
                let (xa, xb) = (centers[a], centers[b]);
                let mut route = vec![Point::new(xa, line_y), Point::new(xb, line_y)];
                if let Some(c) = new_header {
                    let edge = if xa < xb { header[c].x0 } else { header[c].x1 };
                    route[1].x = edge;
                }
                let (lo, hi, label_x) = if a == b {
                    route = vec![
                        Point::new(xa, line_y),
                        Point::new(xa + SELF_W, line_y),
                        Point::new(xa + SELF_W, line_y + SELF_H),
                        Point::new(xa, line_y + SELF_H),
                    ];
                    (xa, xa + SELF_W + tw + 10.0, xa + 6.0 + tw / 2.0)
                } else {
                    (xa.min(xb), xa.max(xb), (xa + xb) / 2.0)
                };
                g.rects.insert(it.eid, Rect::new(lo, y, hi.max(lo + 1.0), y + row_h));
                g.label_pos.insert(it.eid, Point::new(label_x, line_y - 4.0 - th / 2.0));
                g.routes.insert(it.eid, route);
                widen(&mut frames, &mut open_x, lo - 15.0, hi.max(lo + tw) + 15.0);
                y += row_h;
            }
            ItemKind::Note(note) => {
                let text = shown(&note.text);
                let (tw, th) = (width_of(tm, &text), height_of(tm, &text));
                let a = pos[&note.p1];
                let b = note.p2.map_or(a, |p| pos[&p]);
                let (lo, hi) = (centers[a].min(centers[b]), centers[a].max(centers[b]));
                let w = (tw + 20.0).max(60.0);
                let (x0, x1) = match note.place {
                    Place::Left => (centers[a] - 12.0 - w, centers[a] - 12.0),
                    Place::Right => (centers[a] + 12.0, centers[a] + 12.0 + w),
                    Place::Over => {
                        let span = hi - lo + 24.0;
                        let w = span.max(w);
                        let mid = (lo + hi) / 2.0;
                        (mid - w / 2.0, mid + w / 2.0)
                    }
                };
                let h = th + 16.0;
                g.rects.insert(it.eid, Rect::new(x0, y + 4.0, x1, y + 4.0 + h));
                widen(&mut frames, &mut open_x, x0 - 4.0, x1 + 4.0);
                y += h + 8.0 + ROW_GAP;
            }
            ItemKind::Open(f) => {
                frames.push(Frame {
                    y0: y,
                    x_lo: f64::INFINITY,
                    x_hi: f64::NEG_INFINITY,
                    item: idx,
                    branches: Vec::new(),
                });
                y += if f.kind == "rect" { 10.0 } else { FRAG_ROW };
            }
            ItemKind::Branch(_) => {
                if let Some(f) = frames.last_mut() {
                    f.branches.push((idx, y + 2.0));
                }
                y += FRAG_ROW;
            }
            ItemKind::Close => {
                if let Some(f) = frames.pop() {
                    close_frame(m, &mut g, &f, y + 6.0, &centers, &mut frames, &mut open_x);
                    y += 6.0 + ROW_GAP;
                }
            }
            _ => {}
        }
    }
    for (i, h) in header.iter().enumerate() {
        g.rects.insert(m.participants[m.order[i]].eid, *h);
    }
    let bottom = lifeline_bottom(&g);
    boxes(m, &mut g, &pos, &header, bottom);
    g
}

/// Grow the frame on top of the stack (or the diagram) to hold `[lo, hi]`.
fn widen(frames: &mut [Frame], open_x: &mut (f64, f64), lo: f64, hi: f64) {
    match frames.last_mut() {
        Some(f) => {
            f.x_lo = f.x_lo.min(lo);
            f.x_hi = f.x_hi.max(hi);
        }
        None => {
            open_x.0 = open_x.0.min(lo);
            open_x.1 = open_x.1.max(hi);
        }
    }
}

fn close_frame(
    m: &Sequence,
    g: &mut Geometry,
    f: &Frame,
    y1: f64,
    centers: &[f64],
    parents: &mut [Frame],
    open_x: &mut (f64, f64),
) {
    let (mut lo, mut hi) = (f.x_lo, f.x_hi);
    if !lo.is_finite() || !hi.is_finite() {
        lo = centers.first().copied().unwrap_or(0.0) - 20.0;
        hi = centers.last().copied().unwrap_or(0.0) + 20.0;
    }
    let (x0, x1) = (lo - 8.0, hi + 8.0);
    let item = &m.items[f.item];
    g.rects.insert(item.eid, Rect::new(x0, f.y0, x1, y1));
    for (bi, by) in &f.branches {
        g.rects.insert(m.items[*bi].eid, Rect::new(x0, *by, x1, *by + FRAG_ROW - 4.0));
    }
    widen(parents, open_x, x0 - 4.0, x1 + 4.0);
}

/// The lifeline x of every participant, in layout order.
fn columns(
    m: &Sequence,
    pos: &HashMap<usize, usize>,
    sizes: &[Size],
    tm: &dyn TextMeasurer,
) -> Vec<f64> {
    let n = sizes.len();
    let mut gaps: Vec<f64> = (0..n.saturating_sub(1))
        .map(|i| sizes[i].width / 2.0 + sizes[i + 1].width / 2.0 + MIN_GAP)
        .collect();
    // (first column, last column, distance the two lifelines need)
    let mut need: Vec<(usize, usize, f64)> = Vec::new();
    let mut left_extra = 0.0f64;
    for it in &m.items {
        match &it.kind {
            ItemKind::Message(msg) => {
                let (a, b) = (pos[&msg.from], pos[&msg.to]);
                let tw = width_of(tm, &shown(&msg.text));
                if a == b {
                    if a + 1 < n {
                        need.push((a, a + 1, tw + SELF_W + 30.0));
                    }
                } else {
                    need.push((a.min(b), a.max(b), tw + 30.0));
                }
            }
            ItemKind::Note(note) => {
                let w = (width_of(tm, &shown(&note.text)) + 20.0).max(60.0);
                let a = pos[&note.p1];
                match note.place {
                    Place::Left => {
                        if a > 0 {
                            need.push((a - 1, a, w + 24.0 + sizes[a - 1].width / 2.0));
                        } else {
                            left_extra = left_extra.max(w + 12.0 - sizes[0].width / 2.0);
                        }
                    }
                    Place::Right => {
                        if a + 1 < n {
                            need.push((a, a + 1, w + 24.0 + sizes[a + 1].width / 2.0));
                        }
                    }
                    Place::Over => {
                        let b = note.p2.map_or(a, |p| pos[&p]);
                        if a != b {
                            need.push((a.min(b), a.max(b), w - 24.0));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    need.sort_by_key(|(lo, hi, _)| hi - lo);
    for (lo, hi, dist) in need {
        let have: f64 = gaps[lo..hi].iter().sum();
        if have < dist {
            let extra = (dist - have) / (hi - lo) as f64;
            for g in &mut gaps[lo..hi] {
                *g += extra;
            }
        }
    }
    let mut centers = Vec::with_capacity(n);
    let mut x = MARGIN + left_extra.max(0.0) + sizes[0].width / 2.0;
    for i in 0..n {
        centers.push(x);
        x += gaps.get(i).copied().unwrap_or(0.0);
    }
    centers
}

/// Rectangles of the boxes: around their members' headers, from the top to the bottom.
fn boxes(m: &Sequence, g: &mut Geometry, pos: &HashMap<usize, usize>, header: &[Rect], bottom: f64) {
    for (b, bd) in m.boxes.iter().enumerate() {
        let members: Vec<Rect> = m
            .participants
            .iter()
            .enumerate()
            .filter(|(_, p)| p.box_idx == Some(b))
            .filter_map(|(i, _)| pos.get(&i).map(|o| header[*o]))
            .collect();
        let Some(u) = members.into_iter().reduce(|a, b| a.union(b)) else {
            continue;
        };
        g.rects.insert(bd.eid, Rect::new(u.x0 - 12.0, 0.0, u.x1 + 12.0, bottom));
    }
}

/// Where the lifelines end: below the lowest rectangle that is not a box.
pub fn lifeline_bottom(g: &Geometry) -> f64 {
    g.rects.values().map(|r| r.y1).fold(0.0, f64::max) + 24.0
}
