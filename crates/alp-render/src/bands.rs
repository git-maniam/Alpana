//! Bands and axes shared by the time- and lane-based diagram kinds: lanes or columns with a
//! header label and alternating fills, a tick axis with labels and grid lines, and a marker line
//! across a plot.
//!
//! Everything is expressed in canvas coordinates the caller has already computed; nothing here
//! knows what a band or tick means. Every function is total: non-finite input is skipped, a
//! negative size is clamped to zero, and an empty input gives an empty result.

use crate::mermaid_theme::Theme;
use crate::text::TextMeasurer;
use crate::{Color, Prim, Stroke};
use kurbo::{BezPath, Point, Rect};

/// How bands are stacked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandFlow {
    /// Horizontal lanes stacked top to bottom; the header strip is on the left.
    Rows,
    /// Vertical columns side by side; the header strip is on top.
    Columns,
}

/// Fills and text of a band set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandStyle {
    /// Fill of bands 0, 2, 4, ….
    pub fill_even: Color,
    /// Fill of bands 1, 3, 5, ….
    pub fill_odd: Color,
    /// Band outline.
    pub stroke: Color,
    /// Outline width.
    pub stroke_width: f64,
    /// Header strip fill; `None` draws the header on the band fill.
    pub header_fill: Option<Color>,
    /// Header label colour.
    pub text: Color,
    /// Header label size.
    pub text_size: f64,
}

impl BandStyle {
    /// Lane colours of `theme` (the swimlane band fills and outline) with the header on a
    /// slightly stronger fill.
    pub fn from_theme(theme: &Theme) -> Self {
        Self {
            fill_even: theme.lane_fill_even,
            fill_odd: theme.lane_fill_odd,
            stroke: theme.lane_stroke,
            stroke_width: 1.0,
            header_fill: Some(theme.cluster_fill),
            text: theme.text,
            text_size: 14.0,
        }
    }
}

fn finite(v: f64) -> bool {
    v.is_finite()
}

fn rect_ok(r: Rect) -> bool {
    [r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite())
}

fn path_prim(path: BezPath, fill: Option<Color>, stroke: Option<Stroke>) -> Prim {
    Prim::Path { path, fill, stroke }
}

fn line(a: Point, b: Point) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(a);
    p.line_to(b);
    p
}

/// The rectangles of the bands between consecutive `cuts` (positions along the stacking axis),
/// spanning `extent` across it. Non-finite cuts are dropped and each cut is clamped to be at
/// least the one before, so `n` usable cuts give `n - 1` bands (fewer than two give none).
pub fn band_rects(extent: Rect, cuts: &[f64], flow: BandFlow) -> Vec<Rect> {
    if !rect_ok(extent) {
        return Vec::new();
    }
    let e = extent.abs();
    let mut pts: Vec<f64> = Vec::with_capacity(cuts.len());
    for &c in cuts.iter().filter(|c| finite(**c)) {
        pts.push(pts.last().map_or(c, |&p| c.max(p)));
    }
    pts.windows(2)
        .map(|w| match flow {
            BandFlow::Rows => Rect::new(e.x0, w[0], e.x1, w[1]),
            BandFlow::Columns => Rect::new(w[0], e.y0, w[1], e.y1),
        })
        .collect()
}

/// The header strip of `band`: `size` wide at its left for [`BandFlow::Rows`], `size` tall at its
/// top for [`BandFlow::Columns`], clamped to the band.
pub fn header_rect(band: Rect, flow: BandFlow, size: f64) -> Rect {
    if !rect_ok(band) || !finite(size) {
        return Rect::ZERO;
    }
    let b = band.abs();
    let size = size.max(0.0);
    match flow {
        BandFlow::Rows => Rect::new(b.x0, b.y0, (b.x0 + size).min(b.x1), b.y1),
        BandFlow::Columns => Rect::new(b.x0, b.y0, b.x1, (b.y0 + size).min(b.y1)),
    }
}

/// Which band holds `pos` on the stacking axis (half-open: a cut belongs to the band after it).
/// `None` outside every band.
pub fn band_at(cuts: &[f64], pos: f64) -> Option<usize> {
    if !finite(pos) {
        return None;
    }
    let pts: Vec<f64> = cuts.iter().copied().filter(|c| finite(*c)).collect();
    pts.windows(2).position(|w| pos >= w[0] && pos < w[1])
}

/// Draw the bands between `cuts` across `extent`. Band `i` gets `labels[i]` in its header strip
/// of `header` px (a missing label leaves the strip empty; `header <= 0` draws no strip). The
/// label is centred in the strip and clipped to it.
pub fn band_prims(
    extent: Rect,
    cuts: &[f64],
    labels: &[String],
    flow: BandFlow,
    header: f64,
    style: &BandStyle,
) -> Vec<Prim> {
    let outline = Stroke {
        color: style.stroke,
        width: style.stroke_width,
        dash: None,
    };
    let mut out = Vec::new();
    for (i, band) in band_rects(extent, cuts, flow).into_iter().enumerate() {
        let fill = if i % 2 == 0 {
            style.fill_even
        } else {
            style.fill_odd
        };
        out.push(path_prim(
            kurbo::Shape::to_path(&band, 0.1),
            Some(fill),
            Some(outline),
        ));
        if header > 0.0 && finite(header) {
            let h = header_rect(band, flow, header);
            if let Some(hf) = style.header_fill {
                out.push(path_prim(
                    kurbo::Shape::to_path(&h, 0.1),
                    Some(hf),
                    Some(outline),
                ));
            }
            if let Some(label) = labels.get(i).filter(|l| !l.is_empty()) {
                out.push(Prim::Group {
                    clip: Some(h),
                    children: vec![Prim::Text {
                        center: h.center(),
                        text: label.clone(),
                        size: style.text_size,
                        color: style.text,
                        bold: true,
                    }],
                });
            }
        }
    }
    out
}

/// Which way an axis runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisDir {
    /// The axis line is horizontal; ticks hang below it and grid lines run down.
    Horizontal,
    /// The axis line is vertical; ticks stick out to its left and grid lines run right.
    Vertical,
}

/// One tick of an axis.
#[derive(Debug, Clone, PartialEq)]
pub struct Tick {
    /// Position along the axis.
    pub pos: f64,
    /// Label, if any.
    pub label: Option<String>,
    /// Major ticks are longer and get the grid line; minor ticks draw the tick only.
    pub major: bool,
}

/// Where an axis sits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Axis {
    /// Direction.
    pub dir: AxisDir,
    /// Position of the axis line across its direction (y for horizontal, x for vertical).
    pub cross: f64,
    /// Start of the axis line along its direction.
    pub from: f64,
    /// End of the axis line along its direction.
    pub to: f64,
    /// Where grid lines end across the direction (they start at the axis); `None` for no grid.
    pub grid_to: Option<f64>,
}

/// Colours and sizes of an axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisStyle {
    /// Axis line and ticks.
    pub line: Color,
    /// Tick labels.
    pub text: Color,
    /// Grid lines.
    pub grid: Color,
    /// Label size.
    pub text_size: f64,
    /// Axis and tick width.
    pub line_width: f64,
    /// Grid width.
    pub grid_width: f64,
    /// Dash of the grid lines.
    pub grid_dash: Option<(f64, f64)>,
    /// Length of a major tick; minor ticks are half as long.
    pub tick_len: f64,
}

impl AxisStyle {
    /// Line and text colours of `theme` with a faint grid.
    pub fn from_theme(theme: &Theme) -> Self {
        Self {
            line: theme.line,
            text: theme.text,
            grid: theme.cluster_stroke,
            text_size: 10.0,
            line_width: 1.0,
            grid_width: 1.0,
            grid_dash: Some((2.0, 2.0)),
            tick_len: 6.0,
        }
    }
}

/// Draw `axis` with `ticks`: grid lines first (under everything), then the axis line, the ticks
/// and their labels. Ticks outside `from..to` or with a non-finite position are skipped.
/// `measure` places labels beside a vertical axis.
pub fn axis_prims(
    axis: &Axis,
    ticks: &[Tick],
    style: &AxisStyle,
    measure: &dyn TextMeasurer,
) -> Vec<Prim> {
    if ![axis.cross, axis.from, axis.to].iter().all(|v| finite(*v)) {
        return Vec::new();
    }
    let (lo, hi) = (axis.from.min(axis.to), axis.from.max(axis.to));
    let pt = |along: f64, across: f64| match axis.dir {
        AxisDir::Horizontal => Point::new(along, across),
        AxisDir::Vertical => Point::new(across, along),
    };
    // Away from the plot: down for a horizontal axis, left for a vertical one.
    let out_sign = match axis.dir {
        AxisDir::Horizontal => 1.0,
        AxisDir::Vertical => -1.0,
    };
    let stroke = |color, width, dash| Stroke { color, width, dash };
    let shown: Vec<&Tick> = ticks
        .iter()
        .filter(|t| finite(t.pos) && t.pos >= lo && t.pos <= hi)
        .collect();
    let mut out = Vec::new();
    if let Some(end) = axis.grid_to.filter(|g| finite(*g)) {
        for t in shown.iter().filter(|t| t.major) {
            out.push(path_prim(
                line(pt(t.pos, axis.cross), pt(t.pos, end)),
                None,
                Some(stroke(style.grid, style.grid_width, style.grid_dash)),
            ));
        }
    }
    out.push(path_prim(
        line(pt(lo, axis.cross), pt(hi, axis.cross)),
        None,
        Some(stroke(style.line, style.line_width, None)),
    ));
    for t in shown {
        let len = if t.major {
            style.tick_len
        } else {
            style.tick_len / 2.0
        };
        out.push(path_prim(
            line(
                pt(t.pos, axis.cross),
                pt(t.pos, axis.cross + out_sign * len),
            ),
            None,
            Some(stroke(style.line, style.line_width, None)),
        ));
        if let Some(label) = t.label.as_ref().filter(|l| !l.is_empty()) {
            let size = measure.measure(label, style.text_size, false);
            let gap = style.tick_len + 2.0;
            let center = match axis.dir {
                AxisDir::Horizontal => pt(t.pos, axis.cross + gap + size.height / 2.0),
                AxisDir::Vertical => pt(t.pos, axis.cross - gap - size.width / 2.0),
            };
            out.push(Prim::Text {
                center,
                text: label.clone(),
                size: style.text_size,
                color: style.text,
                bold: false,
            });
        }
    }
    out
}

/// A line across a plot at `pos` (today marker, vertical task marker), from `from` to `to` on the
/// other axis, with an optional `(text, size, colour)` label just before `from` (above a vertical
/// line, left of a horizontal one). `dir` is the direction of the axis `pos` is measured on:
/// [`AxisDir::Horizontal`] gives a vertical line.
pub fn marker_line_prims(
    dir: AxisDir,
    pos: f64,
    from: f64,
    to: f64,
    stroke: Stroke,
    label: Option<(&str, f64, Color)>,
) -> Vec<Prim> {
    if ![pos, from, to].iter().all(|v| finite(*v)) {
        return Vec::new();
    }
    let pt = |along: f64, across: f64| match dir {
        AxisDir::Horizontal => Point::new(along, across),
        AxisDir::Vertical => Point::new(across, along),
    };
    let mut out = vec![path_prim(
        line(pt(pos, from), pt(pos, to)),
        None,
        Some(stroke),
    )];
    if let Some((text, size, color)) = label.filter(|(t, s, _)| !t.is_empty() && finite(*s)) {
        let off = size.max(0.0);
        out.push(Prim::Text {
            center: pt(pos, from.min(to) - off),
            text: text.to_string(),
            size,
            color,
            bold: false,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mermaid_theme::theme_for;
    use crate::text::ApproxMeasurer;
    use kurbo::Shape;

    fn style() -> BandStyle {
        BandStyle::from_theme(&theme_for("default", "classic"))
    }

    fn texts(prims: &[Prim]) -> Vec<String> {
        let mut out = Vec::new();
        for p in prims {
            match p {
                Prim::Text { text, .. } | Prim::RotatedText { text, .. } => out.push(text.clone()),
                Prim::Group { children, .. } => out.extend(texts(children)),
                Prim::Path { .. } | Prim::Icon { .. } => {}
            }
        }
        out
    }

    fn all_finite(prims: &[Prim]) -> bool {
        prims.iter().all(|p| match p {
            Prim::Path { path, .. } => {
                let b = path.bounding_box();
                [b.x0, b.y0, b.x1, b.y1].iter().all(|v| v.is_finite())
            }
            Prim::Text { center, .. } => center.x.is_finite() && center.y.is_finite(),
            Prim::RotatedText { center, angle, .. } => {
                center.x.is_finite() && center.y.is_finite() && angle.is_finite()
            }
            Prim::Group { children, .. } => all_finite(children),
            Prim::Icon { rect, .. } => [rect.x0, rect.y0, rect.x1, rect.y1]
                .iter()
                .all(|v| v.is_finite()),
        })
    }

    #[test]
    fn rows_and_columns_split_the_extent() {
        let ext = Rect::new(10.0, 0.0, 110.0, 300.0);
        let rows = band_rects(ext, &[0.0, 100.0, 250.0], BandFlow::Rows);
        assert_eq!(
            rows,
            vec![
                Rect::new(10.0, 0.0, 110.0, 100.0),
                Rect::new(10.0, 100.0, 110.0, 250.0)
            ]
        );
        let cols = band_rects(ext, &[10.0, 60.0, 110.0], BandFlow::Columns);
        assert_eq!(cols[1], Rect::new(60.0, 0.0, 110.0, 300.0));
        // Bad cuts: NaN dropped, a decreasing cut clamps to its predecessor.
        let r = band_rects(ext, &[0.0, f64::NAN, 50.0, 20.0, 80.0], BandFlow::Rows);
        assert_eq!(r.len(), 3);
        assert_eq!(r[1].height(), 0.0);
        assert!(band_rects(ext, &[5.0], BandFlow::Rows).is_empty());
        assert!(band_rects(
            Rect::new(f64::NAN, 0.0, 1.0, 1.0),
            &[0.0, 1.0],
            BandFlow::Rows
        )
        .is_empty());
    }

    #[test]
    fn header_strips_and_hit_testing() {
        let b = Rect::new(0.0, 100.0, 400.0, 160.0);
        assert_eq!(
            header_rect(b, BandFlow::Rows, 30.0),
            Rect::new(0.0, 100.0, 30.0, 160.0)
        );
        assert_eq!(
            header_rect(b, BandFlow::Columns, 500.0),
            Rect::new(0.0, 100.0, 400.0, 160.0)
        );
        assert_eq!(header_rect(b, BandFlow::Rows, f64::NAN), Rect::ZERO);
        let cuts = [0.0, 100.0, 250.0];
        assert_eq!(band_at(&cuts, 0.0), Some(0));
        assert_eq!(band_at(&cuts, 100.0), Some(1));
        assert_eq!(band_at(&cuts, 250.0), None);
        assert_eq!(band_at(&cuts, -1.0), None);
        assert_eq!(band_at(&cuts, f64::NAN), None);
    }

    #[test]
    fn bands_alternate_and_label_their_headers() {
        let s = style();
        let labels = vec!["Design".to_string(), String::new(), "Ship".to_string()];
        let prims = band_prims(
            Rect::new(0.0, 0.0, 200.0, 90.0),
            &[0.0, 30.0, 60.0, 90.0],
            &labels,
            BandFlow::Rows,
            40.0,
            &s,
        );
        assert_eq!(texts(&prims), vec!["Design", "Ship"]);
        let fills: Vec<Option<Color>> = prims
            .iter()
            .filter_map(|p| match p {
                Prim::Path { fill, .. } => Some(*fill),
                _ => None,
            })
            .collect();
        // Per band: body then header strip.
        assert_eq!(fills.len(), 6);
        assert_eq!(fills[0], Some(s.fill_even));
        assert_eq!(fills[2], Some(s.fill_odd));
        assert_eq!(fills[4], Some(s.fill_even));
        assert!(all_finite(&prims));
        // No header: bodies only.
        let plain = band_prims(
            Rect::new(0.0, 0.0, 200.0, 90.0),
            &[0.0, 90.0],
            &labels,
            BandFlow::Columns,
            0.0,
            &s,
        );
        assert_eq!(plain.len(), 1);
    }

    fn axis(dir: AxisDir) -> Axis {
        Axis {
            dir,
            cross: 100.0,
            from: 0.0,
            to: 200.0,
            grid_to: Some(0.0),
        }
    }

    fn ticks() -> Vec<Tick> {
        vec![
            Tick {
                pos: 0.0,
                label: Some("Jan".into()),
                major: true,
            },
            Tick {
                pos: 50.0,
                label: None,
                major: false,
            },
            Tick {
                pos: 100.0,
                label: Some("Feb".into()),
                major: true,
            },
            Tick {
                pos: 999.0,
                label: Some("off".into()),
                major: true,
            },
            Tick {
                pos: f64::NAN,
                label: Some("nan".into()),
                major: true,
            },
        ]
    }

    #[test]
    fn horizontal_axis_has_grid_under_line_then_labels_below() {
        let st = AxisStyle::from_theme(&theme_for("default", "classic"));
        let prims = axis_prims(&axis(AxisDir::Horizontal), &ticks(), &st, &ApproxMeasurer);
        assert_eq!(texts(&prims), vec!["Jan", "Feb"]);
        // Two grid lines first (majors only), then the axis line, then three ticks.
        let paths = prims
            .iter()
            .filter(|p| matches!(p, Prim::Path { .. }))
            .count();
        assert_eq!(paths, 2 + 1 + 3);
        let Prim::Path {
            stroke: Some(g), ..
        } = &prims[0]
        else {
            panic!()
        };
        assert_eq!(g.color, st.grid);
        assert_eq!(g.dash, st.grid_dash);
        for p in &prims {
            if let Prim::Text { center, .. } = p {
                assert!(center.y > 100.0 + st.tick_len);
            }
        }
        assert!(all_finite(&prims));
    }

    #[test]
    fn vertical_axis_puts_labels_left_of_the_line() {
        let st = AxisStyle::from_theme(&theme_for("dark", "classic"));
        let mut a = axis(AxisDir::Vertical);
        a.grid_to = None;
        let prims = axis_prims(&a, &ticks(), &st, &ApproxMeasurer);
        assert_eq!(texts(&prims).len(), 2);
        for p in &prims {
            if let Prim::Text { center, .. } = p {
                assert!(center.x < 100.0 - st.tick_len);
            }
        }
        // No grid: axis line plus three ticks.
        assert_eq!(
            prims
                .iter()
                .filter(|p| matches!(p, Prim::Path { .. }))
                .count(),
            4
        );
        let mut bad = a;
        bad.cross = f64::INFINITY;
        assert!(axis_prims(&bad, &ticks(), &st, &ApproxMeasurer).is_empty());
    }

    #[test]
    fn plot_scene_snapshot() {
        let t = theme_for("default", "classic");
        let mut s = crate::Scene::new();
        let mut add = |prims: Vec<Prim>| prims.into_iter().for_each(|p| s.push(p));
        add(band_prims(
            Rect::new(0.0, 20.0, 300.0, 140.0),
            &[20.0, 60.0, 140.0],
            &["Design".to_string(), "Build".to_string()],
            BandFlow::Rows,
            50.0,
            &BandStyle::from_theme(&t),
        ));
        let axis = Axis {
            dir: AxisDir::Horizontal,
            cross: 20.0,
            from: 50.0,
            to: 300.0,
            grid_to: Some(140.0),
        };
        let ticks: Vec<Tick> = (0..6)
            .map(|i| Tick {
                pos: 50.0 + i as f64 * 50.0,
                label: Some(format!("W{i}")),
                major: i % 2 == 0,
            })
            .collect();
        add(axis_prims(
            &axis,
            &ticks,
            &AxisStyle::from_theme(&t),
            &ApproxMeasurer,
        ));
        let st = Stroke {
            color: t.gantt.today_line,
            width: 2.0,
            dash: None,
        };
        add(marker_line_prims(
            AxisDir::Horizontal,
            175.0,
            20.0,
            140.0,
            st,
            None,
        ));
        insta::assert_snapshot!(crate::svg::to_svg(&s, Rect::new(0.0, 0.0, 300.0, 160.0)));
    }

    #[test]
    fn marker_line_runs_across_the_plot() {
        let st = Stroke {
            color: theme_for("default", "classic").gantt.today_line,
            width: 2.0,
            dash: None,
        };
        let prims = marker_line_prims(
            AxisDir::Horizontal,
            70.0,
            10.0,
            90.0,
            st,
            Some(("today", 10.0, st.color)),
        );
        let Prim::Path { path, .. } = &prims[0] else {
            panic!()
        };
        let b = path.bounding_box();
        assert_eq!((b.x0, b.x1, b.y0, b.y1), (70.0, 70.0, 10.0, 90.0));
        assert!(
            matches!(&prims[1], Prim::Text { center, .. } if center.x == 70.0 && center.y == 0.0)
        );
        let v = marker_line_prims(AxisDir::Vertical, 70.0, 10.0, 90.0, st, None);
        let Prim::Path { path, .. } = &v[0] else {
            panic!()
        };
        let b = path.bounding_box();
        assert_eq!((b.y0, b.y1, b.x0, b.x1), (70.0, 70.0, 10.0, 90.0));
        assert!(marker_line_prims(AxisDir::Vertical, f64::NAN, 0.0, 1.0, st, None).is_empty());
    }
}
