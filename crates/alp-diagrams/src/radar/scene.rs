//! Layout, drawing and canvas gestures of the Radar chart.

use super::grammar::{axis_count, Radar, RadarItem, Vals};
use crate::linedoc::ui::{text, unquote};
use crate::linedoc::{LineItem, LineModel};
use alp_core::layout::{Geometry, LayoutOptions, SceneContext};
use alp_core::model::{ModelCommand, PropValue};
use alp_core::ElementId;
use alp_render::mermaid_theme::theme_for;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Circle, Point, Rect, Shape};
use std::f64::consts::{FRAC_PI_2, TAU};

const CX: f64 = 340.0;
const CY: f64 = 320.0;
const R: f64 = 230.0;
const FONT: f64 = 13.0;

/// Scale of the chart.
pub(super) struct Scale {
    pub min: f64,
    pub max: f64,
    pub ticks: usize,
    pub polygon: bool,
    pub legend: bool,
    pub n: usize,
}

pub(super) fn scale(doc: &LineModel<Radar>) -> Scale {
    let opt = |k: &str| {
        doc.statements().find_map(|e| match &e.item {
            RadarItem::Option { key, val } if key == k => Some(val.clone()),
            _ => None,
        })
    };
    let min = opt("min").and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let mut hi = f64::MIN;
    for e in doc.statements() {
        if let RadarItem::Curve { vals, .. } = &e.item {
            match vals {
                Vals::List(v) => v.iter().for_each(|x| hi = hi.max(*x)),
                Vals::Keyed(v) => v.iter().for_each(|(_, x)| hi = hi.max(*x)),
            }
        }
    }
    let max = opt("max")
        .and_then(|v| v.parse().ok())
        .unwrap_or(if hi > min { hi } else { min + 1.0 });
    Scale {
        min,
        max: if max > min { max } else { min + 1.0 },
        ticks: opt("ticks").and_then(|v| v.parse::<usize>().ok()).unwrap_or(5).clamp(1, 20),
        polygon: opt("graticule").is_none_or(|v| v != "circle"),
        legend: opt("showLegend").is_none_or(|v| v != "false"),
        n: axis_count(doc).max(1),
    }
}

fn angle(k: usize, n: usize) -> f64 {
    -FRAC_PI_2 + TAU * k as f64 / n as f64
}

impl Scale {
    fn point(&self, k: usize, v: f64) -> Point {
        let r = ((v - self.min) / (self.max - self.min)).clamp(0.0, 1.5) * R;
        let a = angle(k, self.n);
        Point::new(CX + r * a.cos(), CY + r * a.sin())
    }
}

/// Axis ids in order, for keyed curves.
fn axis_ids(doc: &LineModel<Radar>) -> Vec<String> {
    doc.statements()
        .flat_map(|e| match &e.item {
            RadarItem::Axes(a) => a.iter().map(|x| x.id.clone()).collect(),
            _ => Vec::new(),
        })
        .collect()
}

/// Axis index of curve value `k`.
fn axis_of(vals: &Vals, k: usize, ids: &[String]) -> usize {
    match vals {
        Vals::List(_) => k,
        Vals::Keyed(v) => v
            .get(k)
            .and_then(|(name, _)| ids.iter().position(|i| i == name))
            .unwrap_or(k),
    }
}

pub(super) fn layout(doc: &LineModel<Radar>, _opts: &LayoutOptions<'_>) -> Geometry {
    let sc = scale(doc);
    let ids = axis_ids(doc);
    let mut g = Geometry::default();
    let (mut curve_row, mut opt_row, mut axis_k) = (0usize, 0usize, 0usize);
    for e in doc.statements() {
        match &e.item {
            RadarItem::Title(_) => {
                g.rects.insert(e.id, Rect::new(CX - 160.0, 8.0, CX + 160.0, 38.0));
            }
            RadarItem::Axes(a) => {
                for (j, pid) in e.parts.iter().enumerate().take(a.len()) {
                    let p = {
                        let ang = angle(axis_k + j, sc.n);
                        Point::new(CX + (R + 38.0) * ang.cos(), CY + (R + 26.0) * ang.sin())
                    };
                    g.rects.insert(*pid, Rect::new(p.x - 46.0, p.y - 11.0, p.x + 46.0, p.y + 11.0));
                }
                axis_k += a.len();
            }
            RadarItem::Curve { vals, .. } => {
                let vs: Vec<f64> = match vals {
                    Vals::List(v) => v.clone(),
                    Vals::Keyed(v) => v.iter().map(|x| x.1).collect(),
                };
                for (k, (pid, v)) in e.parts.iter().zip(vs).enumerate() {
                    let p = sc.point(axis_of(vals, k, &ids), v);
                    g.rects.insert(*pid, Rect::new(p.x - 9.0, p.y - 9.0, p.x + 9.0, p.y + 9.0));
                }
                let y = 90.0 + curve_row as f64 * 26.0;
                g.rects.insert(e.id, Rect::new(CX + R + 90.0, y, CX + R + 250.0, y + 22.0));
                curve_row += 1;
            }
            RadarItem::Option { .. } => {
                let y = 360.0 + opt_row as f64 * 26.0;
                g.rects.insert(e.id, Rect::new(CX + R + 90.0, y, CX + R + 250.0, y + 22.0));
                opt_row += 1;
            }
            RadarItem::Header(_) => {}
        }
    }
    g
}

fn with_alpha(c: Color, a: u8) -> Color {
    Color(c.0, c.1, c.2, a)
}

pub(super) fn build_scene(doc: &LineModel<Radar>, geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let th = theme_for(cx.config.theme(), cx.config.look());
    let mut sc = Scene::new();
    let s = scale(doc);
    let ids = axis_ids(doc);
    let grid = Stroke { color: th.cluster_stroke, width: 1.0, dash: None };
    for t in 1..=s.ticks {
        let r = R * t as f64 / s.ticks as f64;
        let path = if s.polygon {
            let mut p = BezPath::new();
            for k in 0..s.n {
                let a = angle(k, s.n);
                let pt = (CX + r * a.cos(), CY + r * a.sin());
                if k == 0 { p.move_to(pt) } else { p.line_to(pt) }
            }
            p.close_path();
            p
        } else {
            Circle::new((CX, CY), r).to_path(0.1)
        };
        sc.push(Prim::Path { path, fill: None, stroke: Some(grid) });
    }
    for k in 0..s.n {
        let a = angle(k, s.n);
        let mut p = BezPath::new();
        p.move_to((CX, CY));
        p.line_to((CX + R * a.cos(), CY + R * a.sin()));
        sc.push(Prim::Path { path: p, fill: None, stroke: Some(grid) });
    }
    let rect_of = |id: ElementId| cx.preview.get(&id).or_else(|| geo.rects.get(&id)).copied();
    let mut curve_no = 0usize;
    for e in doc.statements() {
        match &e.item {
            RadarItem::Title(t) => sc.push(text(Point::new(CX, 22.0), unquote(t), 20.0, th.title, true)),
            RadarItem::Axes(_) => {
                for (j, pid) in e.parts.iter().enumerate() {
                    if let (Some(r), Some(l)) = (rect_of(*pid), e.item.parts().get(j)) {
                        sc.push(text(r.center(), &l.label, FONT, th.text, false));
                    }
                }
            }
            RadarItem::Curve { vals, .. } => {
                let colour = th.c_scale[(curve_no * 3) % 12];
                let vs: Vec<f64> = match vals {
                    Vals::List(v) => v.clone(),
                    Vals::Keyed(v) => v.iter().map(|x| x.1).collect(),
                };
                let pts: Vec<Point> = e
                    .parts
                    .iter()
                    .zip(&vs)
                    .enumerate()
                    .map(|(k, (pid, v))| rect_of(*pid).map_or_else(|| s.point(axis_of(vals, k, &ids), *v), |r| r.center()))
                    .collect();
                let mut path = BezPath::new();
                for (k, p) in pts.iter().enumerate() {
                    if k == 0 { path.move_to(*p) } else { path.line_to(*p) }
                }
                path.close_path();
                sc.push(Prim::Path {
                    path,
                    fill: Some(with_alpha(colour, 70)),
                    stroke: Some(Stroke { color: colour, width: 2.5, dash: None }),
                });
                for p in &pts {
                    sc.push(Prim::Path {
                        path: Circle::new(*p, 4.0).to_path(0.1),
                        fill: Some(colour),
                        stroke: None,
                    });
                }
                if s.legend {
                    if let Some(r) = rect_of(e.id) {
                        sc.push(Prim::Path {
                            path: Rect::new(r.x0, r.y0 + 4.0, r.x0 + 14.0, r.y0 + 18.0).to_path(0.1),
                            fill: Some(with_alpha(colour, 120)),
                            stroke: Some(Stroke { color: colour, width: 1.5, dash: None }),
                        });
                        let w = cx.measurer.measure(&e.item.label(), FONT, false).width;
                        sc.push(text(Point::new(r.x0 + 22.0 + w / 2.0, r.center().y), &e.item.label(), FONT, th.text, false));
                    }
                }
                curve_no += 1;
            }
            RadarItem::Option { key, val } => {
                if let Some(r) = rect_of(e.id) {
                    let t = format!("{key}: {val}");
                    let w = cx.measurer.measure(&t, FONT - 1.0, false).width;
                    sc.push(text(Point::new(r.x0 + w / 2.0, r.center().y), &t, FONT - 1.0, th.line, false));
                }
            }
            RadarItem::Header(_) => {}
        }
    }
    sc
}

pub(super) fn placement_command(
    doc: &LineModel<Radar>,
    _geometry: &Geometry,
    moved: &[(ElementId, Rect)],
) -> Option<ModelCommand> {
    let &(id, rect) = moved.first()?;
    let (i, Some(k)) = doc.locate(id)? else { return None };
    let RadarItem::Curve { vals, .. } = &doc.entries[i].item else { return None };
    let s = scale(doc);
    let ids = axis_ids(doc);
    let cur = match vals {
        Vals::List(v) => *v.get(k)?,
        Vals::Keyed(v) => v.get(k)?.1,
    };
    // Project the drop point onto the axis the value belongs to.
    let a = angle(axis_of(vals, k, &ids), s.n);
    let c = rect.center();
    let along = (c.x - CX) * a.cos() + (c.y - CY) * a.sin();
    let v = (s.min + (along / R) * (s.max - s.min)).clamp(s.min, s.max * 1.5);
    let step = 10f64.powf((s.max - s.min).log10().floor() - 2.0).max(0.01);
    let v = ((v / step).round() * step * 100.0).round() / 100.0;
    if (v - cur).abs() < (s.max - s.min) * 0.002 {
        return None;
    }
    Some(ModelCommand::SetProperty {
        ids: vec![id],
        key: "value".to_owned(),
        value: PropValue::Num(v),
    })
}
