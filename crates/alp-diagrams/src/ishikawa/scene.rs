//! Fishbone layout and drawing: a spine to the effect, categories as ribs above and below.

use super::grammar::{Ishikawa, IshikawaItem};
use crate::linedoc::ui::{filled, text};
use crate::linedoc::{LineItem, LineModel};
use alp_core::layout::{Geometry, LayoutOptions, SceneContext};
use alp_render::mermaid_theme::theme_for;
use alp_render::{Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, Shape};

const FONT: f64 = 14.0;
const ROW: f64 = 26.0;
const SLANT: f64 = 70.0;
const LEFT: f64 = 40.0;

/// A category: its entry and the cause entries below it, in source order.
struct Bone {
    cat: usize,
    causes: Vec<usize>,
}

fn bones(doc: &LineModel<Ishikawa>) -> Vec<Bone> {
    let mut out: Vec<Bone> = Vec::new();
    for (i, e) in doc.entries.iter().enumerate().skip(2) {
        if e.depth == 0 {
            out.push(Bone {
                cat: i,
                causes: Vec::new(),
            });
        } else if let Some(b) = out.last_mut() {
            b.causes.push(i);
        }
    }
    out
}

fn width_of(opts_m: &dyn alp_render::text::TextMeasurer, s: &str) -> f64 {
    opts_m.measure(s, FONT, false).width
}

/// Geometry of one bone placed at spine position `x`, on side `s` (-1 above, +1 below).
struct Placed {
    cat: Rect,
    rows: Vec<(usize, Rect)>,
    rib: (Point, Point),
}

fn place(
    doc: &LineModel<Ishikawa>,
    b: &Bone,
    x: f64,
    s: f64,
    m: &dyn alp_render::text::TextMeasurer,
) -> Placed {
    let n = b.causes.len() as f64;
    let len = (n * ROW + 50.0).max(110.0);
    let far = Point::new(x - SLANT, s * len);
    let near = Point::new(x, 0.0);
    let label = doc.entries[b.cat].item.label();
    let (cw, ch) = (width_of(m, &label) + 28.0, 32.0);
    let cat = Rect::new(far.x - cw / 2.0, far.y - ch / 2.0 - s * ch / 2.0, far.x + cw / 2.0, far.y + ch / 2.0 - s * ch / 2.0);
    let mut rows = Vec::new();
    for (k, &ci) in b.causes.iter().enumerate() {
        let t = (k as f64 + 1.0) / (n + 1.0);
        // From the far end toward the spine.
        let (rx, ry) = (far.x + (near.x - far.x) * t, far.y + (near.y - far.y) * t);
        let depth = doc.entries[ci].depth.saturating_sub(1) as f64;
        let w = width_of(m, &doc.entries[ci].item.label()) + 12.0;
        let right = rx - 6.0 - depth * 12.0;
        rows.push((ci, Rect::new(right - w, ry - ROW / 2.0 + 2.0, right, ry + ROW / 2.0 - 2.0)));
    }
    Placed {
        cat,
        rows,
        rib: (far, near),
    }
}

fn layout_all(
    doc: &LineModel<Ishikawa>,
    m: &dyn alp_render::text::TextMeasurer,
) -> (Vec<Placed>, Vec<usize>, Rect, f64) {
    let bs = bones(doc);
    let mut placed = Vec::new();
    let mut x = LEFT;
    let mut spine_end = LEFT + 200.0;
    let mut i = 0;
    while i < bs.len() {
        // A pair shares one column: even above, odd below.
        let pair: Vec<&Bone> = bs[i..].iter().take(2).collect();
        let mut col_w: f64 = 150.0;
        for b in &pair {
            let mw = b
                .causes
                .iter()
                .map(|&c| width_of(m, &doc.entries[c].item.label()) + 30.0 + 12.0 * doc.entries[c].depth as f64)
                .fold(0.0, f64::max);
            col_w = col_w.max(mw + SLANT + 30.0);
        }
        let cx = x + col_w - 20.0;
        for (k, b) in pair.iter().enumerate() {
            placed.push(place(doc, b, cx, if k == 0 { -1.0 } else { 1.0 }, m));
        }
        x += col_w;
        spine_end = x;
        i += 2;
    }
    let effect_label = doc.entries.get(1).map_or(String::new(), |e| e.item.label());
    let ew = width_of(m, &effect_label) + 40.0;
    let effect = Rect::new(spine_end + 30.0, -26.0, spine_end + 30.0 + ew.max(120.0), 26.0);
    let ids: Vec<usize> = bs.iter().map(|b| b.cat).collect();
    (placed, ids, effect, spine_end)
}

pub(super) fn layout(doc: &LineModel<Ishikawa>, opts: &LayoutOptions<'_>) -> Geometry {
    let mut g = Geometry::default();
    let (placed, cats, effect, _) = layout_all(doc, opts.measurer);
    if let Some(e) = doc.entries.get(1) {
        if e.item.kind() == "node" {
            g.rects.insert(e.id, effect);
        }
    }
    for (p, c) in placed.iter().zip(cats) {
        g.rects.insert(doc.entries[c].id, p.cat);
        for (ci, r) in &p.rows {
            g.rects.insert(doc.entries[*ci].id, *r);
        }
    }
    g
}

pub(super) fn build_scene(doc: &LineModel<Ishikawa>, geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let th = theme_for(cx.config.theme(), cx.config.look());
    let mut sc = Scene::new();
    let (placed, cats, effect, spine_end) = layout_all(doc, cx.measurer);
    let rect_of = |i: usize, fallback: Rect| {
        let id = doc.entries[i].id;
        cx.preview.get(&id).or_else(|| geo.rects.get(&id)).copied().unwrap_or(fallback)
    };
    let line = Stroke {
        color: th.line,
        width: 2.0,
        dash: None,
    };
    let mut spine = BezPath::new();
    spine.move_to((LEFT - 20.0, 0.0));
    spine.line_to((spine_end + 30.0, 0.0));
    sc.push(Prim::Path {
        path: spine,
        fill: None,
        stroke: Some(line),
    });
    for (p, &c) in placed.iter().zip(&cats) {
        let mut rib = BezPath::new();
        rib.move_to(p.rib.0);
        rib.line_to(p.rib.1);
        sc.push(Prim::Path {
            path: rib,
            fill: None,
            stroke: Some(line),
        });
        let k = cats.iter().position(|&x| x == c).unwrap_or(0);
        let cr = rect_of(c, p.cat);
        sc.push(filled(cr.to_path(0.1), th.c_scale[k % 12], th.node_stroke, 1.5));
        sc.push(text(cr.center(), &doc.entries[c].item.label(), FONT, th.c_scale_label[k % 12], true));
        for (ci, fr) in &p.rows {
            let r = rect_of(*ci, *fr);
            let mut tick = BezPath::new();
            tick.move_to((r.x1, r.center().y));
            tick.line_to((r.x1 + 6.0, r.center().y));
            sc.push(Prim::Path {
                path: tick,
                fill: None,
                stroke: Some(Stroke { width: 1.0, ..line }),
            });
            sc.push(text(r.center(), &doc.entries[*ci].item.label(), FONT, th.text, false));
        }
    }
    if let Some(e) = doc.entries.get(1) {
        if let IshikawaItem::Node(t) = &e.item {
            let r = rect_of(1, effect);
            sc.push(filled(r.to_path(0.1), th.primary, th.node_stroke, 2.0));
            sc.push(text(r.center(), t, FONT + 1.0, th.primary_text, true));
        }
    }
    sc
}
