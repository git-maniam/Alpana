//! Timeline layout, derived entirely from the model.
//!
//! Left to right (`LR`, the default), the way Mermaid draws it: a row of section headers on top,
//! under it one column per period (boxes 190 wide, 200 apart), and under each period its events
//! stacked. A section is as wide as its periods. Top to bottom (`TD`) is the same picture turned:
//! the sections are a column on the left, the periods a column next to them and the events run
//! to the right of their period. The sidecar stores no positions.

use super::model::Timeline;
use super::syntax::{split_br, Dir};
use alp_core::layout::Geometry;
use alp_render::text::TextMeasurer;
use kurbo::Rect;

/// Width of a box (Mermaid: a 150 wide text plus 20 padding on both sides).
pub const BOX_W: f64 = 190.0;
/// Distance between the starts of two neighbouring boxes.
pub const PITCH: f64 = 200.0;
/// The gap between neighbouring boxes.
pub const GAP: f64 = PITCH - BOX_W;
/// Text size.
pub const FONT: f64 = 14.0;
/// Line height as a multiple of the text size.
pub const LINE: f64 = 1.3;
/// Smallest box height.
pub const MIN_H: f64 = 50.0;
/// Space between the section strip and the period boxes.
pub const STRIP_GAP: f64 = 30.0;
/// Space between the period boxes and the first event.
pub const EVENT_GAP: f64 = 50.0;
/// Space between events.
pub const STACK_GAP: f64 = 10.0;
/// Width available to text in a box.
pub const TEXT_W: f64 = 150.0;
/// Longest text laid out, in characters.
const MAX_SHOWN: usize = 400;

/// `text` cut to [`MAX_SHOWN`] characters.
pub fn shown(s: &str) -> String {
    if s.chars().count() <= MAX_SHOWN {
        s.to_owned()
    } else {
        let mut t: String = s.chars().take(MAX_SHOWN).collect();
        t.push('…');
        t
    }
}

/// `text` as drawn: split at `<br>`, each part wrapped to `max_w`. A word wider than a line is
/// broken by character. Always at least one line.
pub fn label_lines(text: &str, max_w: f64, bold: bool, m: &dyn TextMeasurer) -> Vec<String> {
    let width = |s: &str| m.measure(s, FONT, bold).width;
    let mut lines: Vec<String> = Vec::new();
    for part in split_br(&shown(text)) {
        let mut cur = String::new();
        for word in part.split_whitespace() {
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
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// The height of a box holding `text`.
pub fn box_height(text: &str, bold: bool, m: &dyn TextMeasurer) -> f64 {
    let n = label_lines(text, TEXT_W, bold, m).len() as f64;
    (n * FONT * LINE + 20.0).max(MIN_H)
}

/// Rectangles of every section, period and event.
pub fn layout(t: &Timeline, m: &dyn TextMeasurer) -> Geometry {
    match t.dir() {
        Dir::Lr => layout_lr(t, m),
        Dir::Td => layout_td(t, m),
    }
}

fn layout_lr(t: &Timeline, m: &dyn TextMeasurer) -> Geometry {
    let mut g = Geometry::default();
    let sec_h = t
        .sections
        .iter()
        .map(|s| box_height(&s.name, true, m))
        .fold(0.0, f64::max);
    let per_h = t
        .all_periods()
        .map(|(_, _, p)| box_height(&p.text, true, m))
        .fold(MIN_H, f64::max);
    let top = if t.sections.is_empty() {
        0.0
    } else {
        sec_h + STRIP_GAP
    };
    let mut col = 0usize;
    let period = |p: &super::model::Period, col: usize, g: &mut Geometry| {
        let x = col as f64 * PITCH;
        g.rects
            .insert(p.eid, Rect::new(x, top, x + BOX_W, top + per_h));
        let mut y = top + per_h + EVENT_GAP;
        for e in &p.events {
            let h = box_height(&e.text, false, m);
            g.rects.insert(e.eid, Rect::new(x, y, x + BOX_W, y + h));
            y += h + STACK_GAP;
        }
    };
    for p in &t.loose {
        period(p, col, &mut g);
        col += 1;
    }
    for s in &t.sections {
        let n = s.periods.len().max(1);
        let x = col as f64 * PITCH;
        g.rects
            .insert(s.eid, Rect::new(x, 0.0, x + n as f64 * PITCH - GAP, sec_h));
        for p in &s.periods {
            period(p, col, &mut g);
            col += 1;
        }
        if s.periods.is_empty() {
            col += 1;
        }
    }
    g
}

fn layout_td(t: &Timeline, m: &dyn TextMeasurer) -> Geometry {
    let mut g = Geometry::default();
    let per_x = if t.sections.is_empty() {
        0.0
    } else {
        BOX_W + STRIP_GAP
    };
    let ev_x = per_x + BOX_W + EVENT_GAP;
    let mut y = 0.0;
    let row = |p: &super::model::Period, y: &mut f64, g: &mut Geometry| {
        let hp = box_height(&p.text, true, m);
        let mut row_h = hp;
        g.rects
            .insert(p.eid, Rect::new(per_x, *y, per_x + BOX_W, *y + hp));
        for (k, e) in p.events.iter().enumerate() {
            let h = box_height(&e.text, false, m);
            let x = ev_x + k as f64 * PITCH;
            g.rects.insert(e.eid, Rect::new(x, *y, x + BOX_W, *y + h));
            row_h = row_h.max(h);
        }
        *y += row_h + STACK_GAP;
    };
    for p in &t.loose {
        row(p, &mut y, &mut g);
    }
    for s in &t.sections {
        let top = y;
        for p in &s.periods {
            row(p, &mut y, &mut g);
        }
        if s.periods.is_empty() {
            y += MIN_H + STACK_GAP;
        }
        g.rects
            .insert(s.eid, Rect::new(0.0, top, BOX_W, (y - STACK_GAP).max(top + 1.0)));
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;
    use alp_render::text::ApproxMeasurer;

    #[test]
    fn wraps_words_breaks_and_splits_at_br() {
        let m = ApproxMeasurer;
        assert_eq!(label_lines("a<br>b", 150.0, false, &m), ["a", "b"]);
        let l = label_lines("one two three four five six seven eight nine ten", 80.0, false, &m);
        assert!(l.len() > 1);
        let l = label_lines(&"x".repeat(100), 80.0, false, &m);
        assert!(l.len() > 1);
        assert_eq!(label_lines("", 80.0, false, &m), [String::new()]);
    }
}
