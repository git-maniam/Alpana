//! Layered layout, ribbons and canvas gestures of the Sankey diagram.

use super::grammar::{nk, Sankey, SankeyItem};
use crate::linedoc::ui::{filled, num_text, text};
use crate::linedoc::LineModel;
use alp_core::layout::{Geometry, LayoutOptions, SceneContext};
use alp_core::model::{ModelCommand, PropValue};
use alp_core::ElementId;
use alp_render::mermaid_theme::theme_for;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, Shape};
use std::collections::HashMap;

const W: f64 = 820.0;
const H: f64 = 480.0;
const NODE_W: f64 = 16.0;
const PAD: f64 = 14.0;
const FONT: f64 = 13.0;
const LEFT: f64 = 120.0;
const TOP: f64 = 20.0;

/// The computed diagram: nodes with positions and ribbons.
pub(super) struct Flow {
    pub names: Vec<String>,
    pub node: Vec<Rect>,
    pub layer: Vec<usize>,
    /// Per link entry index: (source node, target node, value, y0, y1) with y at ribbon centres.
    pub links: Vec<(usize, usize, usize, f64, f64, f64)>,
    pub ky: f64,
    pub layers: usize,
}

pub(super) fn flow(doc: &LineModel<Sankey>) -> Flow {
    let mut names: Vec<String> = Vec::new();
    let mut idx: HashMap<String, usize> = HashMap::new();
    let mut raw: Vec<(usize, usize, usize, f64)> = Vec::new(); // entry, src, tgt, value
    for (i, e) in doc.entries.iter().enumerate().skip(1) {
        if let SankeyItem::Link { source, target, value } = &e.item {
            let mut id = |n: &String| {
                *idx.entry(n.clone()).or_insert_with(|| {
                    names.push(n.clone());
                    names.len() - 1
                })
            };
            let (s, t) = (id(source), id(target));
            raw.push((i, s, t, *value));
        }
    }
    let n = names.len();
    // Longest-path layering (bounded, so a cycle cannot loop).
    let mut layer = vec![0usize; n];
    for _ in 0..n {
        let mut changed = false;
        for &(_, s, t, _) in &raw {
            if layer[t] < layer[s] + 1 && layer[s] < n {
                layer[t] = layer[s] + 1;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let layers = layer.iter().copied().max().map_or(1, |m| m + 1);
    let mut val = vec![0.0f64; n];
    let (mut vin, mut vout) = (vec![0.0f64; n], vec![0.0f64; n]);
    for &(_, s, t, v) in &raw {
        vout[s] += v;
        vin[t] += v;
    }
    for k in 0..n {
        val[k] = vin[k].max(vout[k]);
    }
    let mut ky = f64::MAX;
    for l in 0..layers {
        let members: Vec<usize> = (0..n).filter(|&k| layer[k] == l).collect();
        let sum: f64 = members.iter().map(|&k| val[k]).sum();
        if sum > 0.0 {
            ky = ky.min((H - PAD * (members.len().saturating_sub(1)) as f64) / sum);
        }
    }
    if !ky.is_finite() || ky <= 0.0 {
        ky = 1.0;
    }
    let colw = if layers > 1 { (W - NODE_W) / (layers - 1) as f64 } else { 0.0 };
    let mut node = vec![Rect::ZERO; n];
    for l in 0..layers {
        let mut y = TOP;
        for k in (0..n).filter(|&k| layer[k] == l) {
            let h = (val[k] * ky).max(6.0);
            let x = LEFT + l as f64 * colw;
            node[k] = Rect::new(x, y, x + NODE_W, y + h);
            y += h + PAD;
        }
    }
    // Ribbon offsets: out-links by target position, in-links by source position.
    let mut links = Vec::new();
    let mut out_off = vec![0.0f64; n];
    let mut in_off = vec![0.0f64; n];
    let mut order: Vec<usize> = (0..raw.len()).collect();
    order.sort_by(|&a, &b| {
        let (ra, rb) = (&raw[a], &raw[b]);
        (ra.1, node[ra.2].y0).partial_cmp(&(rb.1, node[rb.2].y0)).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut y_out: HashMap<usize, f64> = HashMap::new();
    for &k in &order {
        let (_, s, _, v) = raw[k];
        let w = v * ky;
        y_out.insert(k, node[s].y0 + out_off[s] + w / 2.0);
        out_off[s] += w;
    }
    let mut order2: Vec<usize> = (0..raw.len()).collect();
    order2.sort_by(|&a, &b| {
        let (ra, rb) = (&raw[a], &raw[b]);
        let ya = y_out[&a];
        let yb = y_out[&b];
        (ra.2, ya).partial_cmp(&(rb.2, yb)).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut y_in: HashMap<usize, f64> = HashMap::new();
    for &k in &order2 {
        let (_, _, t, v) = raw[k];
        let w = v * ky;
        y_in.insert(k, node[t].y0 + in_off[t] + w / 2.0);
        in_off[t] += w;
    }
    for (k, &(entry, s, t, v)) in raw.iter().enumerate() {
        links.push((entry, s, t, y_out[&k], y_in[&k], v));
    }
    Flow { names, node, layer, links, ky, layers }
}

pub(super) fn layout(doc: &LineModel<Sankey>, _opts: &LayoutOptions<'_>) -> Geometry {
    let f = flow(doc);
    let mut g = Geometry::default();
    let mut seen = vec![false; f.names.len()];
    let mut name_idx: HashMap<&str, usize> = HashMap::new();
    for (k, n) in f.names.iter().enumerate() {
        name_idx.insert(n.as_str(), k);
    }
    for &(entry, s, t, y0, y1, v) in &f.links {
        let e = &doc.entries[entry];
        for (part, node) in [(0usize, s), (1usize, t)] {
            if let Some(pid) = e.parts.get(part) {
                if !seen[node] {
                    seen[node] = true;
                    g.rects.insert(*pid, f.node[node]);
                }
            }
        }
        let (xa, xb) = (f.node[s].x1, f.node[t].x0);
        let (mx, my) = ((xa + xb) / 2.0, (y0 + y1) / 2.0);
        let h = (v * f.ky).max(8.0);
        g.rects.insert(e.id, Rect::new(mx - 8.0, my - h / 2.0, mx + 8.0, my + h / 2.0));
    }
    g
}

fn alpha(c: Color, a: u8) -> Color {
    Color(c.0, c.1, c.2, a)
}

pub(super) fn build_scene(doc: &LineModel<Sankey>, _geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let th = theme_for(cx.config.theme(), cx.config.look());
    let mut sc = Scene::new();
    let f = flow(doc);
    let show_values = cx
        .config
        .get(&["sankey", "showValues"])
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    for &(_, s, t, y0, y1, v) in &f.links {
        let w = (v * f.ky).max(1.0);
        let (xa, xb) = (f.node[s].x1, f.node[t].x0);
        let mx = (xa + xb) / 2.0;
        let mut p = BezPath::new();
        p.move_to((xa, y0 - w / 2.0));
        p.curve_to((mx, y0 - w / 2.0), (mx, y1 - w / 2.0), (xb, y1 - w / 2.0));
        p.line_to((xb, y1 + w / 2.0));
        p.curve_to((mx, y1 + w / 2.0), (mx, y0 + w / 2.0), (xa, y0 + w / 2.0));
        p.close_path();
        sc.push(Prim::Path { path: p, fill: Some(alpha(th.c_scale[s % 12], 110)), stroke: None });
    }
    for (k, r) in f.node.iter().enumerate() {
        sc.push(filled(r.to_path(0.1), th.c_scale[k % 12], th.node_stroke, 1.0));
        let total: f64 = f
            .links
            .iter()
            .filter(|l| l.1 == k)
            .map(|l| l.5)
            .sum::<f64>()
            .max(f.links.iter().filter(|l| l.2 == k).map(|l| l.5).sum());
        let label = if show_values { format!("{} {}", f.names[k], num_text((total * 100.0).round() / 100.0)) } else { f.names[k].clone() };
        let w = cx.measurer.measure(&label, FONT, false).width;
        let right = f.layer[k] + 1 < f.layers || f.layers == 1;
        let x = if right { r.x1 + 6.0 + w / 2.0 } else { r.x0 - 6.0 - w / 2.0 };
        sc.push(text(Point::new(x, r.center().y), &label, FONT, th.text, false));
    }
    // A ring so a selected flow handle is visible against the ribbon.
    let _ = Stroke { color: th.line, width: 1.0, dash: None };
    sc
}

pub(super) fn placement_command(
    doc: &LineModel<Sankey>,
    geometry: &Geometry,
    moved: &[(ElementId, Rect)],
) -> Option<ModelCommand> {
    let &(id, rect) = moved.first()?;
    let (i, None) = doc.locate(id)? else { return None };
    let SankeyItem::Link { value, .. } = &doc.entries[i].item else { return None };
    let old = geometry.rects.get(&id)?;
    if old.height() < 1.0 || (rect.height() - old.height()).abs() < 0.5 {
        return None;
    }
    let n = ((value * rect.height() / old.height()) * 100.0).round() / 100.0;
    if n < 0.0 || (n - value).abs() < 0.005 {
        return None;
    }
    Some(ModelCommand::SetProperty {
        ids: vec![id],
        key: "value".to_owned(),
        value: PropValue::Num(n),
    })
}

#[allow(dead_code)]
fn _kinds() -> [&'static str; 2] {
    [nk::LINK, nk::NODE]
}
