//! Layout, drawing and canvas gestures of the XY chart.

use super::grammar::{nk, Pt, Xychart, XyItem};
use crate::linedoc::ui::{filled, num_text, text, unquote};
use crate::linedoc::{LineItem, LineModel};
use alp_core::layout::{Geometry, LayoutOptions, SceneContext};
use alp_core::model::{ModelCommand, PropValue};
use alp_core::ElementId;
use alp_render::mermaid_theme::theme_for;
use alp_render::{Prim, Scene, Stroke};
use kurbo::{BezPath, Circle, Point, Rect, Shape};

const X0: f64 = 90.0;
const X1: f64 = 790.0;
const Y0: f64 = 70.0;
const Y1: f64 = 390.0;
const FONT: f64 = 13.0;

/// Scales and counts shared by layout, drawing and gestures.
pub(super) struct Plot {
    pub ymin: f64,
    pub ymax: f64,
    pub n: usize,
    pub cats: Vec<String>,
    pub series: Vec<usize>,
    pub bars: usize,
}

fn nice(v: f64, up: bool) -> f64 {
    if v == 0.0 {
        return 0.0;
    }
    let mag = 10f64.powf(v.abs().log10().floor());
    let f = v / mag;
    let r = if up { f.ceil() } else { f.floor() };
    r * mag
}

pub(super) fn plot(doc: &LineModel<Xychart>) -> Plot {
    let mut series = Vec::new();
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    let mut n = 0usize;
    let mut cats = Vec::new();
    let mut yrange = None;
    let mut bars = 0;
    for (i, e) in doc.entries.iter().enumerate().skip(1) {
        match &e.item {
            XyItem::Series { bar, points, .. } => {
                series.push(i);
                n = n.max(points.len());
                bars += usize::from(*bar);
                for p in points {
                    lo = lo.min(p.v);
                    hi = hi.max(p.v);
                }
            }
            XyItem::XAxis { cats: Some(c), .. } => {
                n = n.max(c.len());
                cats = c.iter().map(|s| unquote(s).to_owned()).collect();
            }
            XyItem::YAxis { range: Some(r), .. } => yrange = Some(*r),
            _ => {}
        }
    }
    let (ymin, ymax) = yrange.unwrap_or_else(|| {
        if lo > hi {
            (0.0, 10.0)
        } else {
            let a = lo.min(0.0);
            let b = (hi.max(a + 1.0)) * 1.08;
            (nice(a, false), nice(b, true))
        }
    });
    let ymax = if ymax > ymin { ymax } else { ymin + 1.0 };
    Plot {
        ymin,
        ymax,
        n: n.max(1),
        cats,
        series,
        bars,
    }
}

impl Plot {
    pub fn y_of(&self, v: f64) -> f64 {
        Y1 - (v - self.ymin) / (self.ymax - self.ymin) * (Y1 - Y0)
    }
    pub fn v_of(&self, y: f64) -> f64 {
        self.ymin + (Y1 - y) / (Y1 - Y0) * (self.ymax - self.ymin)
    }
    fn slot(&self) -> f64 {
        (X1 - X0) / self.n as f64
    }
    fn baseline(&self) -> f64 {
        self.y_of(0f64.clamp(self.ymin, self.ymax))
    }
    /// Rectangle of value `k` of the series drawn `bar_idx`-th among the bars (or as a line dot).
    fn point_rect(&self, k: usize, v: f64, bar_idx: Option<usize>) -> Rect {
        let slot = self.slot();
        let cx = X0 + (k as f64 + 0.5) * slot;
        match bar_idx {
            Some(j) => {
                let group = slot * 0.7;
                let bw = group / self.bars.max(1) as f64;
                let x = X0 + k as f64 * slot + (slot - group) / 2.0 + j as f64 * bw;
                let (a, b) = (self.y_of(v), self.baseline());
                Rect::new(x, a.min(b), x + bw, a.max(b).max(a.min(b) + 2.0))
            }
            None => {
                let y = self.y_of(v);
                Rect::new(cx - 7.0, y - 7.0, cx + 7.0, y + 7.0)
            }
        }
    }
}

pub(super) fn layout(doc: &LineModel<Xychart>, _opts: &LayoutOptions<'_>) -> Geometry {
    let p = plot(doc);
    let mut g = Geometry::default();
    let mut bar_idx = 0usize;
    for (si, &i) in p.series.iter().enumerate() {
        let e = &doc.entries[i];
        let XyItem::Series { bar, points, .. } = &e.item else { continue };
        let b = bar.then(|| {
            bar_idx += 1;
            bar_idx - 1
        });
        for (k, pt) in points.iter().enumerate() {
            if let Some(&pid) = e.parts.get(k) {
                g.rects.insert(pid, p.point_rect(k, pt.v, b));
            }
        }
        let y = Y0 + si as f64 * 24.0;
        g.rects.insert(e.id, Rect::new(X1 + 20.0, y, X1 + 150.0, y + 20.0));
    }
    for e in doc.statements() {
        match e.item.kind() {
            nk::TITLE => {
                g.rects.insert(e.id, Rect::new(X0, 16.0, X1, 46.0));
            }
            nk::X_AXIS => {
                g.rects.insert(e.id, Rect::new(X0, Y1 + 8.0, X1, Y1 + 44.0));
            }
            nk::Y_AXIS => {
                g.rects.insert(e.id, Rect::new(10.0, Y0, X0 - 10.0, Y1));
            }
            _ => {}
        }
    }
    g
}

fn path2(a: (f64, f64), b: (f64, f64)) -> BezPath {
    let mut p = BezPath::new();
    p.move_to(a);
    p.line_to(b);
    p
}

pub(super) fn build_scene(doc: &LineModel<Xychart>, geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let th = theme_for(cx.config.theme(), cx.config.look());
    let mut sc = Scene::new();
    let p = plot(doc);
    let axis = Stroke { color: th.line, width: 1.5, dash: None };
    let grid = Stroke { color: th.cluster_stroke, width: 0.7, dash: Some((3.0, 3.0)) };
    // Grid and y labels.
    for t in 0..=5 {
        let v = p.ymin + (p.ymax - p.ymin) * f64::from(t) / 5.0;
        let y = p.y_of(v);
        sc.push(Prim::Path { path: path2((X0, y), (X1, y)), fill: None, stroke: Some(if t == 0 { axis } else { grid }) });
        let label = num_text((v * 100.0).round() / 100.0);
        let w = cx.measurer.measure(&label, FONT, false).width;
        sc.push(text(Point::new(X0 - 8.0 - w / 2.0, y), &label, FONT, th.text, false));
    }
    sc.push(Prim::Path { path: path2((X0, Y0), (X0, Y1)), fill: None, stroke: Some(axis) });
    // Category labels.
    for k in 0..p.n {
        let label = p.cats.get(k).cloned().unwrap_or_else(|| (k + 1).to_string());
        sc.push(text(Point::new(X0 + (k as f64 + 0.5) * (X1 - X0) / p.n as f64, Y1 + 16.0), &label, FONT, th.text, false));
    }
    let rect_of = |id: ElementId, fb: Rect| cx.preview.get(&id).or_else(|| geo.rects.get(&id)).copied().unwrap_or(fb);
    let mut bar_idx = 0usize;
    for (si, &i) in p.series.iter().enumerate() {
        let e = &doc.entries[i];
        let XyItem::Series { bar, name, points } = &e.item else { continue };
        let colour = th.c_scale[(si * 3) % 12];
        let b = bar.then(|| {
            bar_idx += 1;
            bar_idx - 1
        });
        let rects: Vec<Rect> = points
            .iter()
            .enumerate()
            .map(|(k, pt)| {
                let fb = p.point_rect(k, pt.v, b);
                e.parts.get(k).map_or(fb, |&pid| rect_of(pid, fb))
            })
            .collect();
        if *bar {
            for r in &rects {
                sc.push(filled(r.to_path(0.1), colour, th.node_stroke, 1.0));
            }
        } else {
            let mut path = BezPath::new();
            for (k, r) in rects.iter().enumerate() {
                if k == 0 { path.move_to(r.center()) } else { path.line_to(r.center()) }
            }
            sc.push(Prim::Path { path, fill: None, stroke: Some(Stroke { color: colour, width: 2.5, dash: None }) });
            for r in &rects {
                sc.push(filled(Circle::new(r.center(), 4.0).to_path(0.1), colour, th.node_stroke, 1.0));
            }
        }
        for (r, Pt { label, .. }) in rects.iter().zip(points) {
            if let Some(l) = label {
                sc.push(text(Point::new(r.center().x, r.y0 - 10.0), l, FONT - 1.0, th.text, false));
            }
        }
        if p.series.len() > 1 || name.is_some() {
            let y = Y0 + si as f64 * 24.0;
            sc.push(filled(Rect::new(X1 + 20.0, y + 4.0, X1 + 34.0, y + 16.0).to_path(0.1), colour, th.node_stroke, 1.0));
            sc.push(text(Point::new(X1 + 42.0 + 40.0, y + 10.0), &e.item.label(), FONT, th.text, false));
        }
    }
    for e in doc.statements() {
        match &e.item {
            XyItem::Title(t) => sc.push(text(Point::new((X0 + X1) / 2.0, 30.0), unquote(t), 20.0, th.title, true)),
            XyItem::XAxis { title: Some(t), .. } => sc.push(text(Point::new((X0 + X1) / 2.0, Y1 + 38.0), unquote(t), FONT + 1.0, th.text, true)),
            XyItem::YAxis { title: Some(t), .. } => sc.push(Prim::RotatedText {
                center: Point::new(24.0, (Y0 + Y1) / 2.0),
                text: unquote(t).to_owned(),
                size: FONT + 1.0,
                color: th.text,
                bold: true,
                angle: -std::f64::consts::FRAC_PI_2,
            }),
            _ => {}
        }
    }
    sc
}

pub(super) fn placement_command(
    doc: &LineModel<Xychart>,
    _geometry: &Geometry,
    moved: &[(ElementId, Rect)],
) -> Option<ModelCommand> {
    let &(id, rect) = moved.first()?;
    let (i, Some(k)) = doc.locate(id)? else { return None };
    let XyItem::Series { bar, points, .. } = &doc.entries[i].item else { return None };
    let p = plot(doc);
    let cur = points.get(k)?.v;
    let y = if *bar {
        if cur >= 0.0 { rect.y0 } else { rect.y1 }
    } else {
        rect.center().y
    };
    let span = p.ymax - p.ymin;
    // Round to about three significant digits of the axis span, so a drag gives 8594 rather
    // than 8593.75 on a 4000..11000 axis.
    let step = 10f64.powf(span.log10().floor() - 3.0).max(0.01);
    let v = ((p.v_of(y).clamp(p.ymin - span, p.ymax + span)) / step).round() * step;
    let v = (v * 100.0).round() / 100.0;
    if (v - cur).abs() < span * 0.002 {
        return None;
    }
    Some(ModelCommand::SetProperty {
        ids: vec![id],
        key: "value".to_owned(),
        value: PropValue::Num(v),
    })
}
