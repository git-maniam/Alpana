//! Column layout: columns side by side from the origin, cards stacked in each, a "+ Add task"
//! slot at the bottom. Everything is computed from the model, so the sidecar stores no
//! positions. All columns share one height so the board reads as a board.

use super::model::{Board, Node};
use super::syntax::{META_ASSIGNED, META_TICKET};
use alp_core::layout::Geometry;
use alp_render::text::TextMeasurer;
use kurbo::Rect;

/// Default column width (Mermaid's `sectionWidth`).
pub const COL_W: f64 = 200.0;
/// Gap between columns.
pub const GAP: f64 = 12.0;
/// Minimum header height.
pub const HEADER_MIN: f64 = 36.0;
/// Space between a column edge and its cards, and between cards.
pub const INSET: f64 = 10.0;
/// Space between cards.
pub const CARD_GAP: f64 = 8.0;
/// Height of the "+ Add task" slot.
pub const ADD_H: f64 = 28.0;
/// Card text size.
pub const FONT: f64 = 14.0;
/// Card metadata (ticket, assignee) text size.
pub const META_FONT: f64 = 12.0;
/// Header text size.
pub const HEAD_FONT: f64 = 14.0;
/// Padding inside a card.
pub const CARD_PAD: f64 = 8.0;
/// Width reserved for the priority stripe.
pub const STRIPE: f64 = 6.0;
/// Longest text laid out, in characters (a longer one is cut with an ellipsis).
const MAX_SHOWN: usize = 400;
/// Line height as a multiple of the text size.
const LINE: f64 = 1.3;
/// Smallest column height.
const MIN_COL_H: f64 = 160.0;

/// The column width of `b`.
pub fn col_width(b: &Board) -> f64 {
    b.section_width.unwrap_or(COL_W)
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

/// `text` broken into lines no wider than `max_w`. A word wider than a line is broken by
/// character. Always at least one line.
pub fn wrap(text: &str, max_w: f64, size: f64, bold: bool, m: &dyn TextMeasurer) -> Vec<String> {
    let width = |s: &str| m.measure(s, size, bold).width;
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in shown(text).split_whitespace() {
        let cand = if cur.is_empty() {
            word.to_owned()
        } else {
            format!("{cur} {word}")
        };
        if width(&cand) <= max_w || cur.is_empty() && word.chars().count() <= 1 {
            cur = cand;
            continue;
        }
        if !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
        }
        // Break an over-wide word.
        let mut piece = String::new();
        for ch in word.chars() {
            piece.push(ch);
            if width(&piece) > max_w && piece.chars().count() > 1 {
                piece.pop();
                lines.push(std::mem::take(&mut piece));
                piece.push(ch);
            }
        }
        cur = piece;
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

/// The width available to card text in a column `col_w` wide.
pub fn text_width(col_w: f64) -> f64 {
    (col_w - 2.0 * INSET - 2.0 * CARD_PAD - STRIPE).max(20.0)
}

/// True when the card shows a metadata row (ticket and/or assignee).
pub fn has_meta_row(n: &Node) -> bool {
    n.meta_get(META_TICKET).is_some() || n.meta_get(META_ASSIGNED).is_some()
}

/// The height of a card.
pub fn card_height(n: &Node, col_w: f64, m: &dyn TextMeasurer) -> f64 {
    let lines = wrap(&n.label(), text_width(col_w), FONT, false, m).len() as f64;
    let mut h = 2.0 * CARD_PAD + lines * FONT * LINE;
    if has_meta_row(n) {
        h += 4.0 + META_FONT * LINE;
    }
    h.max(36.0)
}

/// The header height shared by every column.
pub fn header_height(b: &Board, m: &dyn TextMeasurer) -> f64 {
    let w = col_width(b) - 2.0 * CARD_PAD;
    let lines = b
        .columns
        .iter()
        .map(|c| wrap(&c.node.label(), w, HEAD_FONT, true, m).len())
        .max()
        .unwrap_or(1) as f64;
    (lines * HEAD_FONT * LINE + 2.0 * CARD_PAD).max(HEADER_MIN)
}

/// Rectangles of every column and card.
pub fn layout(b: &Board, m: &dyn TextMeasurer) -> Geometry {
    let mut g = Geometry::default();
    let w = col_width(b);
    let head = header_height(b, m);
    let mut stacks: Vec<(f64, Vec<(alp_core::ElementId, f64)>)> = Vec::new();
    let mut tallest = MIN_COL_H;
    for c in &b.columns {
        let mut y = head + CARD_GAP;
        let mut cards = Vec::new();
        for t in &c.tasks {
            let h = card_height(t, w, m);
            cards.push((t.eid, h));
            y += h + CARD_GAP;
        }
        let total = y + ADD_H + CARD_GAP;
        tallest = tallest.max(total);
        stacks.push((total, cards));
    }
    for (i, c) in b.columns.iter().enumerate() {
        let x = i as f64 * (w + GAP);
        g.rects.insert(c.node.eid, Rect::new(x, 0.0, x + w, tallest));
        let mut y = head + CARD_GAP;
        if let Some((_, cards)) = stacks.get(i) {
            for (eid, h) in cards {
                g.rects
                    .insert(*eid, Rect::new(x + INSET, y, x + w - INSET, y + h));
                y += h + CARD_GAP;
            }
        }
    }
    g
}

/// The "+ Add task" slot of the column whose rectangle is `col`, below its last card.
pub fn add_slot(col: Rect, last_card_bottom: Option<f64>, head: f64) -> Rect {
    let top = last_card_bottom.map_or(head + CARD_GAP, |b| b + CARD_GAP);
    Rect::new(col.x0 + INSET, top, col.x1 - INSET, top + ADD_H)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alp_render::text::ApproxMeasurer;

    #[test]
    fn wraps_words_and_breaks_long_ones() {
        let m = ApproxMeasurer;
        let l = wrap("one two three four five six seven", 80.0, 14.0, false, &m);
        assert!(l.len() > 1);
        assert!(l.iter().all(|s| m.measure(s, 14.0, false).width <= 80.0 + 1.0));
        let l = wrap(&"x".repeat(100), 80.0, 14.0, false, &m);
        assert!(l.len() > 1);
        assert_eq!(wrap("", 80.0, 14.0, false, &m), vec![String::new()]);
    }
}
