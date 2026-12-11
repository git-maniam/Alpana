//! ZenUML layout: every position follows from the model. Participants sit in a row (the implicit
//! caller first, without a header), each message takes a row below, fragments are frames around
//! their rows.
//!
//! The rectangle of a participant is its header, of a message its row (the span between the two
//! lifelines), of a fragment its frame and of a branch its label row. The route of a message is
//! the line itself. Nothing here is stored in the sidecar.

use super::model::{Item, ItemKind, Participant, Zenuml};
use super::syntax::unquote;
use alp_core::layout::Geometry;
use alp_render::lifeline::{participant_size, ParticipantShape};
use alp_render::text::TextMeasurer;
use kurbo::{Point, Rect, Size};

/// Text size of messages and labels.
pub const FONT: f64 = 14.0;
/// Left margin of the first header.
const MARGIN: f64 = 40.0;
/// Smallest gap between two headers.
const MIN_GAP: f64 = 40.0;
/// Smallest header.
const MIN_HEADER: Size = Size::new(110.0, 44.0);
/// Width of the implicit caller's column header.
const STARTER_W: f64 = 30.0;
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
    match p.annot.as_deref().map(str::to_ascii_lowercase).as_deref() {
        Some("actor") => ParticipantShape::Actor,
        Some("boundary") => ParticipantShape::Boundary,
        Some("control") => ParticipantShape::Control,
        Some("entity") => ParticipantShape::Entity,
        Some("database") => ParticipantShape::Database,
        Some("collections") => ParticipantShape::Collections,
        Some("queue") => ParticipantShape::Queue,
        _ => ParticipantShape::Box,
    }
}

/// The text a message draws on its arrow.
pub fn message_text(it: &Item) -> String {
    match &it.kind {
        ItemKind::Sync(s) => {
            let var = s.assign.as_ref().map_or_else(String::new, |a| format!("{} = ", a.var));
            let args = s.args.as_ref().map_or_else(String::new, |a| format!("({a})"));
            format!("{var}{}{args}", unquote(&s.method))
        }
        ItemKind::Async(a) => a.text.clone(),
        ItemKind::Create(c) => {
            let var = c.assign.as_ref().map_or_else(String::new, |a| format!("{} = ", a.var));
            let args = c.args.as_ref().map_or_else(String::new, |a| format!("({a})"));
            format!("{var}new{args}")
        }
        ItemKind::Return(r) => r.expr.clone(),
        _ => String::new(),
    }
}

/// The condition text of a fragment or branch as drawn (`[cond]`), empty when there is none.
pub fn cond_text(cond: Option<&str>) -> String {
    match cond {
        Some(c) if !c.is_empty() => format!("[{c}]"),
        _ => String::new(),
    }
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
pub fn auto_layout(m: &Zenuml, tm: &dyn TextMeasurer) -> Geometry {
    let mut g = Geometry::default();
    let n = m.participants.len();
    if n == 0 {
        return g;
    }
    let mut sizes: Vec<Size> = m
        .participants
        .iter()
        .map(|p| {
            if p.is_starter() {
                Size::new(STARTER_W, 0.0)
            } else {
                participant_size(shape_of(p), p.label(), FONT, MIN_HEADER, tm)
            }
        })
        .collect();
    let hh = sizes
        .iter()
        .map(|s| s.height)
        .fold(0.0, f64::max)
        .max(MIN_HEADER.height);
    for s in &mut sizes {
        s.height = hh;
    }
    let centers = columns(m, &sizes, tm);
    let header: Vec<Rect> = (0..n)
        .map(|i| {
            let (c, s) = (centers[i], sizes[i]);
            Rect::new(c - s.width / 2.0, 0.0, c + s.width / 2.0, hh)
        })
        .collect();
    let mut y = hh + 24.0;
    let mut frames: Vec<Frame> = Vec::new();
    let mut blocks: Vec<bool> = Vec::new();
    let mut open_x: (f64, f64) = (f64::INFINITY, f64::NEG_INFINITY);
    for (idx, it) in m.items.iter().enumerate() {
        match &it.kind {
            ItemKind::Sync(_) | ItemKind::Async(_) | ItemKind::Create(_) | ItemKind::Return(_) => {
                let Some((a, b)) = m.ends.get(idx).copied().flatten() else {
                    continue;
                };
                let text = message_text(it);
                let th = if text.is_empty() { 0.0 } else { height_of(tm, &text) };
                let tw = width_of(tm, &text);
                let line_y = y + th + 10.0;
                let row_h = if a == b { th + 10.0 + SELF_H + ROW_GAP } else { th + 26.0 };
                let (xa, xb) = (centers[a], centers[b]);
                let mut route = vec![Point::new(xa, line_y), Point::new(xb, line_y)];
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
                if it.opens() {
                    blocks.push(false);
                }
            }
            ItemKind::Open(_) => {
                frames.push(Frame {
                    y0: y,
                    x_lo: f64::INFINITY,
                    x_hi: f64::NEG_INFINITY,
                    item: idx,
                    branches: Vec::new(),
                });
                blocks.push(true);
                y += FRAG_ROW;
            }
            ItemKind::Branch(_) => {
                if let Some(f) = frames.last_mut() {
                    f.branches.push((idx, y + 2.0));
                }
                y += FRAG_ROW;
            }
            ItemKind::Close => match blocks.pop() {
                Some(true) => {
                    if let Some(f) = frames.pop() {
                        close_frame(m, &mut g, &f, y + 6.0, &centers, &mut frames, &mut open_x);
                        y += 6.0 + ROW_GAP;
                    }
                }
                _ => y += 6.0,
            },
            _ => {}
        }
    }
    for (i, h) in header.iter().enumerate() {
        g.rects.insert(m.participants[i].eid, *h);
    }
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
    m: &Zenuml,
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
    g.rects.insert(m.items[f.item].eid, Rect::new(x0, f.y0, x1, y1));
    for (bi, by) in &f.branches {
        g.rects.insert(m.items[*bi].eid, Rect::new(x0, *by, x1, *by + FRAG_ROW - 4.0));
    }
    widen(parents, open_x, x0 - 4.0, x1 + 4.0);
}

/// The lifeline x of every participant, in layout order.
fn columns(m: &Zenuml, sizes: &[Size], tm: &dyn TextMeasurer) -> Vec<f64> {
    let n = sizes.len();
    let mut gaps: Vec<f64> = (0..n.saturating_sub(1))
        .map(|i| sizes[i].width / 2.0 + sizes[i + 1].width / 2.0 + MIN_GAP)
        .collect();
    // (first column, last column, distance the two lifelines need)
    let mut need: Vec<(usize, usize, f64)> = Vec::new();
    for (idx, it) in m.items.iter().enumerate() {
        let Some((a, b)) = m.ends.get(idx).copied().flatten() else {
            continue;
        };
        let tw = width_of(tm, &message_text(it));
        if a == b {
            if a + 1 < n {
                need.push((a, a + 1, tw + SELF_W + 30.0));
            }
        } else {
            need.push((a.min(b), a.max(b), tw + 30.0));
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
    let mut x = MARGIN + sizes[0].width / 2.0;
    for i in 0..n {
        centers.push(x);
        x += gaps.get(i).copied().unwrap_or(0.0);
    }
    centers
}

/// Where the lifelines end: below the lowest rectangle.
pub fn lifeline_bottom(g: &Geometry) -> f64 {
    g.rects.values().map(|r| r.y1).fold(0.0, f64::max) + 24.0
}
