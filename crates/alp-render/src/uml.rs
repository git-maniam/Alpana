//! Boxes made of stacked compartments (UML classes, state composites) and small tables (ER
//! entities, Requirement and Use Case JSON properties): sizing and drawing.
//!
//! Sizes come from a [`TextMeasurer`], so the canvas and SVG export agree. Drawing uses the
//! Mermaid theme colours only; nothing here knows which diagram kind is calling.

use crate::mermaid_theme::Theme;
use crate::text::{ApproxMeasurer, TextMeasurer};
use crate::{Color, Lod, Prim, Stroke};
use kurbo::{BezPath, Point, Rect, Shape, Size};

/// One line of text in a box.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BoxLine {
    /// The text; `\n` separates visual lines.
    pub text: String,
    /// Drawn in bold.
    pub bold: bool,
}

impl BoxLine {
    /// A regular-weight line.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            bold: false,
        }
    }

    /// A bold line.
    pub fn bold(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            bold: true,
        }
    }

    fn measure(&self, m: &dyn TextMeasurer, font: f64) -> Size {
        m.measure(&self.text, font, self.bold)
    }
}

/// Which side of the box a line is anchored to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Align {
    Center,
    Left,
}

fn finite_or(v: f64, default: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        default
    }
}

fn stroke_of(theme: &Theme, color: Color) -> Stroke {
    Stroke {
        color,
        width: theme.stroke_width,
        dash: None,
    }
}

fn hline(x0: f64, x1: f64, y: f64, stroke: Stroke) -> Prim {
    let mut path = BezPath::new();
    path.move_to((x0, y));
    path.line_to((x1, y));
    Prim::Path {
        path,
        fill: None,
        stroke: Some(stroke),
    }
}

fn vline(x: f64, y0: f64, y1: f64, stroke: Stroke) -> Prim {
    let mut path = BezPath::new();
    path.move_to((x, y0));
    path.line_to((x, y1));
    Prim::Path {
        path,
        fill: None,
        stroke: Some(stroke),
    }
}

fn filled_rect(r: Rect, fill: Color, stroke: Option<Stroke>) -> Prim {
    Prim::Path {
        path: r.to_path(0.1),
        fill: Some(fill),
        stroke,
    }
}

/// A grey bar standing in for one line of text at low zoom.
fn label_bar(x0: f64, x1: f64, cy: f64, color: Color) -> Prim {
    Prim::Path {
        path: Rect::new(x0, cy - 2.0, x1.max(x0 + 1.0), cy + 2.0).to_path(0.1),
        fill: Some(Color(color.0, color.1, color.2, 110)),
        stroke: None,
    }
}

/// Draw one [`BoxLine`] into the band `[y, y + h)`, within `[x0, x1]`.
#[allow(clippy::too_many_arguments)]
fn draw_line(
    out: &mut Vec<Prim>,
    line: &BoxLine,
    (x0, x1): (f64, f64),
    (y, h): (f64, f64),
    align: Align,
    (m, font, lod): (&dyn TextMeasurer, f64, Lod),
    color: Color,
) {
    let rows: Vec<&str> = line.text.split('\n').collect();
    let row_h = h / rows.len() as f64;
    for (i, row) in rows.iter().enumerate() {
        if row.is_empty() {
            continue;
        }
        let cy = y + row_h * (i as f64 + 0.5);
        let w = m
            .measure(row, font, line.bold)
            .width
            .min((x1 - x0).max(0.0));
        let (left, cx) = match align {
            Align::Center => ((x0 + x1) / 2.0 - w / 2.0, (x0 + x1) / 2.0),
            Align::Left => (x0, x0 + w / 2.0),
        };
        match lod {
            Lod::Full => out.push(Prim::Text {
                center: Point::new(cx, cy),
                text: (*row).to_string(),
                size: font,
                color,
                bold: line.bold,
            }),
            Lod::Bars => out.push(label_bar(left, left + w, cy, color)),
            Lod::Plain => {}
        }
    }
}

fn stack_height(lines: &[BoxLine], m: &dyn TextMeasurer, font: f64) -> f64 {
    lines.iter().map(|l| l.measure(m, font).height).sum()
}

fn stack_width(lines: &[BoxLine], m: &dyn TextMeasurer, font: f64) -> f64 {
    lines
        .iter()
        .map(|l| l.measure(m, font).width)
        .fold(0.0, f64::max)
}

/// A box with a header and any number of compartments below it, separated by lines.
///
/// An empty section still takes room (a class with no attributes keeps its empty compartment).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Compartments {
    /// Title lines (stereotype, name), centred.
    pub header: Vec<BoxLine>,
    /// Compartments below the header; lines are left-aligned.
    pub sections: Vec<Vec<BoxLine>>,
}

impl Compartments {
    /// Size the box needs: the widest line plus `pad` on each side, and the stacked line heights
    /// plus `pad` of vertical room per compartment. Grows with its text.
    pub fn size(&self, m: &dyn TextMeasurer, font: f64, pad: f64) -> Size {
        let pad = finite_or(pad, 0.0).max(0.0);
        let mut w = stack_width(&self.header, m, font);
        let mut h = stack_height(&self.header, m, font) + pad;
        for s in &self.sections {
            w = w.max(stack_width(s, m, font));
            h += stack_height(s, m, font) + pad;
        }
        Size::new(w + 2.0 * pad, h)
    }

    /// Draw the box into `rect` with an estimated text width for left alignment. Use
    /// [`Compartments::prims_with`] when real font metrics are available.
    pub fn prims(&self, rect: Rect, theme: &Theme, font: f64, pad: f64, lod: Lod) -> Vec<Prim> {
        self.prims_with(rect, theme, &ApproxMeasurer, font, pad, lod)
    }

    /// The rectangle of every line of every compartment when the box is drawn into `rect` (the
    /// same placement as [`Compartments::prims_with`]), one list per compartment. Used to hit-test
    /// and drag members.
    pub fn section_rows(
        &self,
        rect: Rect,
        m: &dyn TextMeasurer,
        font: f64,
        pad: f64,
    ) -> Vec<Vec<Rect>> {
        let pad = finite_or(pad, 0.0).max(0.0);
        let natural = self.size(m, font, pad).height;
        let extra = (rect.height() - natural).max(0.0);
        let mut y = rect.y0 + pad / 2.0 + stack_height(&self.header, m, font) + pad / 2.0;
        let last = self.sections.len().saturating_sub(1);
        let mut out = Vec::new();
        for (i, s) in self.sections.iter().enumerate() {
            let grow = if i == last { extra } else { 0.0 };
            let mut ly = y + pad / 2.0;
            let mut rows = Vec::new();
            for l in s {
                let h = l.measure(m, font).height;
                rows.push(Rect::new(rect.x0, ly, rect.x1, ly + h));
                ly += h;
            }
            out.push(rows);
            y += stack_height(s, m, font) + pad + grow;
        }
        out
    }

    /// Draw the box into `rect`, measuring left-aligned text with `m`. Extra room in `rect` goes
    /// to the last compartment (or the header when there are none). At [`Lod::Bars`] text becomes
    /// bars, at [`Lod::Plain`] only the outline is drawn.
    pub fn prims_with(
        &self,
        rect: Rect,
        theme: &Theme,
        m: &dyn TextMeasurer,
        font: f64,
        pad: f64,
        lod: Lod,
    ) -> Vec<Prim> {
        let pad = finite_or(pad, 0.0).max(0.0);
        let stroke = stroke_of(theme, theme.node_stroke);
        let mut out = vec![filled_rect(rect, theme.node_fill, Some(stroke))];
        if lod == Lod::Plain {
            return out;
        }
        let natural = self.size(m, font, pad).height;
        let extra = (rect.height() - natural).max(0.0);
        let ctx = (m, font, lod);
        let (x0, x1) = (rect.x0, rect.x1);
        let mut y = rect.y0 + pad / 2.0;
        for l in &self.header {
            let h = l.measure(m, font).height;
            draw_line(
                &mut out,
                l,
                (x0 + pad, x1 - pad),
                (y, h),
                Align::Center,
                ctx,
                theme.text,
            );
            y += h;
        }
        y += pad / 2.0;
        if self.sections.is_empty() {
            return out;
        }
        let last = self.sections.len() - 1;
        for (i, s) in self.sections.iter().enumerate() {
            let grow = if i == last { extra } else { 0.0 };
            out.push(hline(x0, x1, y, stroke));
            let mut ly = y + pad / 2.0;
            for l in s {
                let h = l.measure(m, font).height;
                draw_line(
                    &mut out,
                    l,
                    (x0 + pad, x1 - pad),
                    (ly, h),
                    Align::Left,
                    ctx,
                    theme.text,
                );
                ly += h;
            }
            y += stack_height(s, m, font) + pad + grow;
        }
        out
    }
}

/// A title above a grid of text cells, with alternating row fills (an ER entity's attributes).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Table {
    /// Title lines, centred.
    pub title: Vec<BoxLine>,
    /// Rows of cells; short rows are padded with empty cells.
    pub rows: Vec<Vec<String>>,
}

impl Table {
    fn columns(&self) -> usize {
        self.rows.iter().map(Vec::len).max().unwrap_or(0)
    }

    fn cell(&self, row: usize, col: usize) -> &str {
        self.rows[row].get(col).map_or("", String::as_str)
    }

    /// Width of each column: the widest cell plus `pad` on each side.
    fn column_widths(&self, m: &dyn TextMeasurer, font: f64, pad: f64) -> Vec<f64> {
        (0..self.columns())
            .map(|c| {
                let w = (0..self.rows.len())
                    .map(|r| m.measure(self.cell(r, c), font, false).width)
                    .fold(0.0, f64::max);
                w + 2.0 * pad
            })
            .collect()
    }

    fn row_height(&self, row: usize, m: &dyn TextMeasurer, font: f64, pad: f64) -> f64 {
        let h = (0..self.columns())
            .map(|c| m.measure(self.cell(row, c), font, false).height)
            .fold(0.0, f64::max);
        h + pad
    }

    /// Size the table needs: columns as wide as their widest cell, rows as tall as their tallest
    /// cell, and a title that may widen the whole. Grows with its text.
    pub fn size(&self, m: &dyn TextMeasurer, font: f64, pad: f64) -> Size {
        let pad = finite_or(pad, 0.0).max(0.0);
        let cols: f64 = self.column_widths(m, font, pad).iter().sum();
        let w = cols.max(stack_width(&self.title, m, font) + 2.0 * pad);
        let rows: f64 = (0..self.rows.len())
            .map(|r| self.row_height(r, m, font, pad))
            .sum();
        Size::new(w, stack_height(&self.title, m, font) + pad + rows)
    }

    /// Draw the table into `rect` with an estimated text width for left alignment. Use
    /// [`Table::prims_with`] when real font metrics are available.
    pub fn prims(&self, rect: Rect, theme: &Theme, font: f64, pad: f64, lod: Lod) -> Vec<Prim> {
        self.prims_with(rect, theme, &ApproxMeasurer, font, pad, lod)
    }

    /// Draw the table into `rect`, measuring text with `m`. Extra width is shared by the columns.
    pub fn prims_with(
        &self,
        rect: Rect,
        theme: &Theme,
        m: &dyn TextMeasurer,
        font: f64,
        pad: f64,
        lod: Lod,
    ) -> Vec<Prim> {
        let pad = finite_or(pad, 0.0).max(0.0);
        let stroke = stroke_of(theme, theme.node_stroke);
        let mut out = vec![filled_rect(rect, theme.node_fill, Some(stroke))];
        if lod == Lod::Plain {
            return out;
        }
        let ctx = (m, font, lod);
        let title_h = stack_height(&self.title, m, font) + pad;
        let mut y = rect.y0 + pad / 2.0;
        for l in &self.title {
            let h = l.measure(m, font).height;
            draw_line(
                &mut out,
                l,
                (rect.x0 + pad, rect.x1 - pad),
                (y, h),
                Align::Center,
                ctx,
                theme.text,
            );
            y += h;
        }
        let mut widths = self.column_widths(m, font, pad);
        if !widths.is_empty() {
            let extra = (rect.width() - widths.iter().sum::<f64>()).max(0.0) / widths.len() as f64;
            widths.iter_mut().for_each(|w| *w += extra);
        }
        let mut top = rect.y0 + title_h;
        out.push(hline(rect.x0, rect.x1, top, stroke));
        for r in 0..self.rows.len() {
            let h = self.row_height(r, m, font, pad);
            let fill = if r % 2 == 0 {
                theme.row_odd
            } else {
                theme.row_even
            };
            out.push(filled_rect(
                Rect::new(rect.x0, top, rect.x1, top + h),
                fill,
                None,
            ));
            let mut x = rect.x0;
            for (c, w) in widths.iter().enumerate() {
                let cell = BoxLine::new(self.cell(r, c));
                let ch = m.measure(&cell.text, font, false).height;
                let at = (top + (h - ch) / 2.0, ch);
                draw_line(
                    &mut out,
                    &cell,
                    (x + pad, x + w - pad),
                    at,
                    Align::Left,
                    ctx,
                    theme.text,
                );
                x += w;
                if c + 1 < widths.len() && lod == Lod::Full {
                    out.push(vline(x, top, top + h, stroke));
                }
            }
            top += h;
        }
        // Row fills cover the box edge: draw the outline again on top.
        out.push(Prim::Path {
            path: rect.to_path(0.1),
            fill: None,
            stroke: Some(stroke),
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mermaid_theme::theme_for;

    fn theme() -> Theme {
        theme_for("default", "classic")
    }

    fn class(name: &str, attrs: &[&str]) -> Compartments {
        Compartments {
            header: vec![BoxLine::bold(name)],
            sections: vec![attrs.iter().map(|a| BoxLine::new(*a)).collect(), vec![]],
        }
    }

    fn texts(prims: &[Prim]) -> Vec<&str> {
        prims
            .iter()
            .filter_map(|p| match p {
                Prim::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn compartment_size_grows_with_text() {
        let m = ApproxMeasurer;
        let a = class("A", &["+x"]).size(&m, 14.0, 8.0);
        let wider = class("A", &["+a_much_longer_attribute"]).size(&m, 14.0, 8.0);
        let taller = class("A", &["+x", "+y", "+z"]).size(&m, 14.0, 8.0);
        assert!(wider.width > a.width && (wider.height - a.height).abs() < 1e-9);
        assert!(taller.height > a.height && (taller.width - a.width).abs() < 1e-9);
        // An empty compartment still takes room.
        let none = Compartments {
            header: vec![BoxLine::bold("A")],
            sections: vec![vec![], vec![]],
        };
        assert!(
            none.size(&m, 14.0, 8.0).height > Compartments::default().size(&m, 14.0, 8.0).height
        );
        assert_eq!(Compartments::default().size(&m, 14.0, 8.0).width, 16.0);
    }

    #[test]
    fn compartments_draw_by_lod() {
        let m = ApproxMeasurer;
        let c = class("Animal", &["+int age", "+String name"]);
        let size = c.size(&m, 14.0, 8.0);
        let rect = Rect::from_origin_size((10.0, 20.0), size);
        let full = c.prims(rect, &theme(), 14.0, 8.0, Lod::Full);
        assert_eq!(texts(&full), ["Animal", "+int age", "+String name"]);
        // Outline, two dividers (one per compartment) and three texts.
        assert_eq!(full.len(), 1 + 2 + 3);
        let bars = c.prims(rect, &theme(), 14.0, 8.0, Lod::Bars);
        assert!(texts(&bars).is_empty() && bars.len() > 1);
        assert_eq!(c.prims(rect, &theme(), 14.0, 8.0, Lod::Plain).len(), 1);
        // Left-aligned members start at the padding.
        let Prim::Text { center, text, .. } = &full[3] else {
            panic!("member text")
        };
        let w = m.measure(text, 14.0, false).width;
        assert!((center.x - w / 2.0 - (rect.x0 + 8.0)).abs() < 1e-9);
    }

    #[test]
    fn degenerate_inputs_stay_finite() {
        let m = ApproxMeasurer;
        let c = class("A", &["+x"]);
        assert!(c.size(&m, 14.0, f64::NAN).width.is_finite());
        let prims = c.prims(
            Rect::new(0.0, 0.0, 1.0, 1.0),
            &theme(),
            14.0,
            8.0,
            Lod::Full,
        );
        assert!(!prims.is_empty());
        let t = Table::default();
        assert_eq!(t.size(&m, 14.0, 4.0), Size::new(8.0, 4.0));
        assert!(!t
            .prims(
                Rect::new(0.0, 0.0, 50.0, 20.0),
                &theme(),
                14.0,
                4.0,
                Lod::Full
            )
            .is_empty());
    }

    fn entity() -> Table {
        Table {
            title: vec![BoxLine::bold("CUSTOMER")],
            rows: vec![
                vec!["string".into(), "name".into(), "PK".into()],
                vec!["int".into(), "age".into()],
            ],
        }
    }

    #[test]
    fn table_columns_follow_the_widest_cell() {
        let m = ApproxMeasurer;
        let t = entity();
        assert_eq!(
            t.column_widths(&m, 10.0, 4.0),
            [6.0 * 5.5 + 8.0, 4.0 * 5.5 + 8.0, 2.0 * 5.5 + 8.0]
        );
        let mut wide = entity();
        wide.rows[1][0] = "unsigned_integer".into();
        assert!(wide.size(&m, 10.0, 4.0).width > t.size(&m, 10.0, 4.0).width);
        let mut tall = entity();
        tall.rows.push(vec!["x".into()]);
        assert!(tall.size(&m, 10.0, 4.0).height > t.size(&m, 10.0, 4.0).height);
        // A long title widens the table.
        let mut titled = entity();
        titled.title = vec![BoxLine::bold("A_VERY_LONG_ENTITY_NAME_INDEED")];
        assert!(titled.size(&m, 10.0, 4.0).width > t.size(&m, 10.0, 4.0).width);
    }

    #[test]
    fn table_draws_rows_with_alternating_fills() {
        let m = ApproxMeasurer;
        let t = entity();
        let rect = Rect::from_origin_size((0.0, 0.0), t.size(&m, 10.0, 4.0));
        let prims = t.prims(rect, &theme(), 10.0, 4.0, Lod::Full);
        assert_eq!(
            texts(&prims),
            ["CUSTOMER", "string", "name", "PK", "int", "age"]
        );
        let fills: Vec<Color> = prims
            .iter()
            .filter_map(|p| match p {
                Prim::Path {
                    fill: Some(f),
                    stroke: None,
                    ..
                } => Some(*f),
                _ => None,
            })
            .collect();
        assert_eq!(fills, [theme().row_odd, theme().row_even]);
        assert_eq!(t.prims(rect, &theme(), 10.0, 4.0, Lod::Plain).len(), 1);
        assert!(texts(&t.prims(rect, &theme(), 10.0, 4.0, Lod::Bars)).is_empty());
    }
}
