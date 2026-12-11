//! Journey layout: an actor legend on the left, then one column per task in source order, the
//! sections as bands across the top of their columns. Each task column holds a name card and a
//! score lane of five rows (5 at the top, 1 at the bottom) in which the face sits; the actor
//! dots of the task are at the bottom. Everything is computed from the model, so the sidecar
//! stores no positions.
//!
//! A task's rectangle is its whole column (card, lane and dots), so a drag moves it sideways
//! (reorder, or into another section) and up or down (the score, one row per step).

use super::model::{Group, Journey};
use alp_core::layout::Geometry;
use kurbo::Rect;

/// Width of the actor legend.
pub const LEGEND_W: f64 = 150.0;
/// Space between the legend and the first column.
pub const LEGEND_GAP: f64 = 30.0;
/// Height of one actor chip.
pub const CHIP_H: f64 = 28.0;
/// Space between chips.
pub const CHIP_GAP: f64 = 6.0;
/// Width of a task column.
pub const COL_W: f64 = 140.0;
/// Space between columns.
pub const COL_GAP: f64 = 12.0;
/// Height reserved for the title when there is one.
pub const TITLE_H: f64 = 44.0;
/// Height of a section band.
pub const BAND_H: f64 = 34.0;
/// Space between the band and the card.
pub const BAND_GAP: f64 = 6.0;
/// Height of a task name card.
pub const CARD_H: f64 = 60.0;
/// Space between the card and the score lane.
pub const CARD_GAP: f64 = 10.0;
/// Height of one score row.
pub const ROW_H: f64 = 44.0;
/// Number of score rows (scores 5 down to 1).
pub const ROWS: usize = 5;
/// Height of the actor dots row under the lane.
pub const DOTS_H: f64 = 26.0;
/// Longest text laid out, in characters.
pub const MAX_SHOWN: usize = 200;

/// Vertical positions shared by layout, scene and gestures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Top of the title row (0) and its height.
    pub title_h: f64,
    /// Top of the section bands.
    pub band_y: f64,
    /// Top of the task cards.
    pub card_y: f64,
    /// Top of the score lane.
    pub lane_y: f64,
    /// Bottom of the score lane.
    pub lane_bottom: f64,
    /// Bottom of a task column.
    pub col_bottom: f64,
    /// Left edge of the first column.
    pub x0: f64,
}

impl Frame {
    /// The frame of `j`.
    pub fn of(j: &Journey) -> Frame {
        let title_h = if j.title.is_some() { TITLE_H } else { 0.0 };
        let band_y = title_h;
        let card_y = band_y + BAND_H + BAND_GAP;
        let lane_y = card_y + CARD_H + CARD_GAP;
        let lane_bottom = lane_y + ROWS as f64 * ROW_H;
        Frame {
            title_h,
            band_y,
            card_y,
            lane_y,
            lane_bottom,
            col_bottom: lane_bottom + DOTS_H,
            x0: LEGEND_W + LEGEND_GAP,
        }
    }

    /// The vertical centre of the face of a task with `score` (clamped to the lane).
    pub fn face_y(&self, score: f64) -> f64 {
        let s = if score.is_finite() { score } else { 3.0 };
        self.lane_y + (ROWS as f64 - s.clamp(1.0, ROWS as f64)) * ROW_H + ROW_H / 2.0
    }

    /// The left edge of column `c`.
    pub fn col_x(&self, c: usize) -> f64 {
        self.x0 + c as f64 * (COL_W + COL_GAP)
    }
}

/// `s` cut to [`MAX_SHOWN`] characters.
pub fn shown(s: &str) -> String {
    if s.chars().count() <= MAX_SHOWN {
        s.to_owned()
    } else {
        let mut t: String = s.chars().take(MAX_SHOWN).collect();
        t.push('…');
        t
    }
}

/// The column range of every group: the lead group first (when it has tasks), then each
/// section; an empty section holds one column so it can be dropped onto.
pub fn columns(j: &Journey) -> Vec<(Group, std::ops::Range<usize>)> {
    let mut out = Vec::new();
    let mut c = 0;
    if !j.lead.is_empty() {
        out.push((Group::Lead, c..c + j.lead.len()));
        c += j.lead.len();
    }
    for (si, s) in j.sections.iter().enumerate() {
        let n = s.tasks.len().max(1);
        out.push((Group::Section(si), c..c + n));
        c += n;
    }
    out
}

/// Rectangles of every section band, task column and legend chip.
pub fn layout(j: &Journey) -> Geometry {
    let f = Frame::of(j);
    let mut g = Geometry::default();
    for (group, cols) in columns(j) {
        if let Group::Section(si) = group {
            if let Some(s) = j.sections.get(si) {
                let (x0, x1) = (f.col_x(cols.start), f.col_x(cols.end - 1) + COL_W);
                g.rects
                    .insert(s.eid, Rect::new(x0, f.band_y, x1, f.band_y + BAND_H));
            }
        }
        for (k, t) in j.group_tasks(group).iter().enumerate() {
            let x = f.col_x(cols.start + k);
            g.rects
                .insert(t.eid, Rect::new(x, f.card_y, x + COL_W, f.col_bottom));
        }
    }
    for (i, a) in j.actors.iter().enumerate() {
        let y = f.card_y + i as f64 * (CHIP_H + CHIP_GAP);
        g.rects.insert(a.eid, Rect::new(0.0, y, LEGEND_W, y + CHIP_H));
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::tests::parse;

    #[test]
    fn columns_follow_the_source_order() {
        let (j, _) = parse(
            "journey\n  title T\n  A: 3: Me\n  section S\n    B: 5: Me\n    C: 1: Me\n  section E\n",
        );
        let g = layout(&j);
        let f = Frame::of(&j);
        let a = g.rects[&j.lead[0].eid];
        let b = g.rects[&j.sections[0].tasks[0].eid];
        let c = g.rects[&j.sections[0].tasks[1].eid];
        assert!(a.x1 < b.x0 && b.x1 < c.x0);
        let band = g.rects[&j.sections[0].eid];
        assert_eq!((band.x0, band.x1), (b.x0, c.x1));
        let empty = g.rects[&j.sections[1].eid];
        assert_eq!(empty.width(), COL_W);
        assert!(f.face_y(5.0) < f.face_y(1.0));
        assert_eq!(f.face_y(9.0), f.face_y(5.0));
        assert_eq!(g.rects[&j.actors[0].eid].x0, 0.0);
    }
}
