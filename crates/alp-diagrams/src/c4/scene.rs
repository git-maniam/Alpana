//! Layout and drawing of C4 diagrams: shapes flow in rows inside boundaries, in statement order
//! (as Mermaid's own C4 layout does); relationships are straight arrows between shapes.

use super::grammar::{nk, C4Item, C4};
use crate::linedoc::ui::{filled, text, unquote};
use crate::linedoc::{LineItem, LineModel};
use alp_core::layout::{Geometry, LayoutOptions, SceneContext};
use alp_core::ElementId;
use alp_render::mermaid_theme::theme_for;
use alp_render::{Prim, Scene, Stroke};
use kurbo::{BezPath, Circle, Point, Rect, RoundedRect, Shape, Vec2};
use std::collections::HashMap;

const CELL_W: f64 = 220.0;
const CELL_H: f64 = 120.0;
const GAP: f64 = 28.0;
const PER_ROW: usize = 4;
const HEAD: f64 = 30.0;
const PAD: f64 = 14.0;
const FONT: f64 = 13.0;

/// Child entry indices of `parent` (`None`: top level) that are drawn.
fn kids(doc: &LineModel<C4>, parent: Option<usize>) -> Vec<usize> {
    let (start, depth, end) = match parent {
        Some(p) => (p + 1, doc.entries[p].depth + 1, doc.subtree_end(p)),
        None => (1, 0, doc.entries.len()),
    };
    (start..end)
        .filter(|&j| doc.entries[j].depth == depth && matches!(doc.entries[j].item, C4Item::Elem { .. } | C4Item::Open { .. }))
        .collect()
}

/// Lays out one container's children at `(x, y)` and returns the size used.
fn place(doc: &LineModel<C4>, parent: Option<usize>, x: f64, y: f64, g: &mut Geometry) -> (f64, f64) {
    let (mut cy, mut maxw) = (y, 0.0f64);
    let mut row: Vec<usize> = Vec::new();
    let flush = |row: &mut Vec<usize>, cy: &mut f64, maxw: &mut f64, g: &mut Geometry| {
        if row.is_empty() {
            return;
        }
        for (k, &i) in row.iter().enumerate() {
            let rx = x + k as f64 * (CELL_W + GAP);
            g.rects.insert(doc.entries[i].id, Rect::new(rx, *cy, rx + CELL_W, *cy + CELL_H));
        }
        *maxw = maxw.max(row.len() as f64 * (CELL_W + GAP) - GAP);
        *cy += CELL_H + GAP;
        row.clear();
    };
    for i in kids(doc, parent) {
        if matches!(doc.entries[i].item, C4Item::Elem { .. }) {
            row.push(i);
            if row.len() == PER_ROW {
                flush(&mut row, &mut cy, &mut maxw, g);
            }
        } else {
            flush(&mut row, &mut cy, &mut maxw, g);
            let (iw, ih) = place(doc, Some(i), x + PAD, cy + HEAD + 6.0, g);
            let (bw, bh) = ((iw + 2.0 * PAD).max(CELL_W + 2.0 * PAD), ih + HEAD + 6.0 + PAD);
            g.rects.insert(doc.entries[i].id, Rect::new(x, cy, x + bw, cy + bh));
            maxw = maxw.max(bw);
            cy += bh + GAP;
        }
    }
    flush(&mut row, &mut cy, &mut maxw, g);
    (maxw, (cy - y - GAP).max(0.0))
}

pub(super) fn layout(doc: &LineModel<C4>, _opts: &LayoutOptions<'_>) -> Geometry {
    let mut g = Geometry::default();
    let top = if doc.statements().any(|e| matches!(e.item, C4Item::Title(_))) { 50.0 } else { 0.0 };
    let (w, _) = place(doc, None, 0.0, top, &mut g);
    let by_alias: HashMap<String, Rect> = doc
        .statements()
        .filter_map(|e| Some((e.item.alias()?, *g.rects.get(&e.id)?)))
        .collect();
    for e in doc.statements() {
        match &e.item {
            C4Item::Rel { .. } => {
                if let Some((a, b)) = e.item.ends() {
                    if let (Some(ra), Some(rb)) = (by_alias.get(&a), by_alias.get(&b)) {
                        let m = ra.center().midpoint(rb.center());
                        g.rects.insert(e.id, Rect::new(m.x - 50.0, m.y - 11.0, m.x + 50.0, m.y + 11.0));
                    }
                }
            }
            C4Item::Title(_) => {
                g.rects.insert(e.id, Rect::new(0.0, 4.0, w.max(400.0), 40.0));
            }
            _ => {}
        }
    }
    g
}

fn palette_for(func: &str) -> usize {
    if func.starts_with("Person") {
        4
    } else if func.starts_with("System") {
        1
    } else if func.starts_with("Container") {
        2
    } else {
        3
    }
}

pub(super) fn build_scene(doc: &LineModel<C4>, geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let th = theme_for(cx.config.theme(), cx.config.look());
    let mut sc = Scene::new();
    let rect_of = |id: ElementId| cx.preview.get(&id).or_else(|| geo.rects.get(&id)).copied();
    // Boundaries first (back), then relationships, then shapes.
    for e in doc.statements() {
        if let (C4Item::Open { func, .. }, Some(r)) = (&e.item, rect_of(e.id)) {
            sc.push(Prim::Path {
                path: RoundedRect::from_rect(r, 10.0).to_path(0.1),
                fill: None,
                stroke: Some(Stroke { color: th.cluster_stroke, width: 1.6, dash: Some((8.0, 5.0)) }),
            });
            let l = e.item.label();
            let w = cx.measurer.measure(&l, FONT + 1.0, true).width;
            sc.push(text(Point::new(r.x0 + 12.0 + w / 2.0, r.y0 + 14.0), &l, FONT + 1.0, th.text, true));
            let kind = format!("[{}]", func.replace('_', " "));
            let kw = cx.measurer.measure(&kind, FONT - 2.0, false).width;
            sc.push(text(Point::new(r.x0 + 12.0 + kw / 2.0, r.y0 + 28.0), &kind, FONT - 2.0, th.line, false));
        }
    }
    let by_alias: HashMap<String, Rect> = doc
        .statements()
        .filter_map(|e| Some((e.item.alias()?, rect_of(e.id)?)))
        .collect();
    for e in doc.statements() {
        let C4Item::Rel { func, args } = &e.item else { continue };
        let Some((a, b)) = e.item.ends() else { continue };
        let (Some(ra), Some(rb)) = (by_alias.get(&a), by_alias.get(&b)) else { continue };
        let (mut from, mut to) = (ra.center(), rb.center());
        if func == "Rel_Back" {
            std::mem::swap(&mut from, &mut to);
        }
        let d = (to - from).normalize();
        let clip = |r: &Rect, dir: Vec2| {
            let t = if dir.x.abs() * r.height() > dir.y.abs() * r.width() { r.width() / 2.0 / dir.x.abs().max(1e-6) } else { r.height() / 2.0 / dir.y.abs().max(1e-6) };
            dir * t
        };
        let (s, t) = (from + clip(ra, d), to - clip(rb, d));
        let stroke = Stroke { color: th.line, width: 1.6, dash: None };
        let mut p = BezPath::new();
        p.move_to(s);
        p.line_to(t);
        sc.push(Prim::Path { path: p, fill: None, stroke: Some(stroke) });
        let n = Vec2::new(-d.y, d.x);
        for (tip, dir) in [(t, d), (s, -d)] {
            if tip == t || func == "BiRel" {
                let mut h = BezPath::new();
                h.move_to(tip);
                h.line_to(tip - dir * 11.0 + n * 5.0);
                h.line_to(tip - dir * 11.0 - n * 5.0);
                h.close_path();
                sc.push(Prim::Path { path: h, fill: Some(th.line), stroke: None });
            }
        }
        if let Some(r) = rect_of(e.id) {
            let label = unquote(args.get(2).map_or("", String::as_str)).to_owned();
            if !label.is_empty() {
                sc.push(text(r.center(), &label, FONT - 1.0, th.text, false));
            }
        }
    }
    for e in doc.statements() {
        let (C4Item::Elem { func, .. }, Some(r)) = (&e.item, rect_of(e.id)) else { continue };
        let ext = func.ends_with("_Ext");
        let base = th.c_scale[palette_for(func) * 2 % 12];
        let fill = if ext { th.cluster_fill } else { base };
        let ink = if ext { th.text } else { th.c_scale_label[palette_for(func) * 2 % 12] };
        sc.push(filled(RoundedRect::from_rect(r, 8.0).to_path(0.1), fill, th.node_stroke, 1.5));
        if func.starts_with("Person") {
            sc.push(filled(Circle::new((r.center().x, r.y0 + 16.0), 9.0).to_path(0.1), ink, th.node_stroke, 1.0));
        }
        let label = e.item.label();
        let mut y = r.y0 + if func.starts_with("Person") { 40.0 } else { 24.0 };
        sc.push(text(Point::new(r.center().x, y), &label, FONT + 1.0, ink, true));
        y += 18.0;
        if let Some(crate::linedoc::PropValueExt(t)) = tech(&e.item) {
            sc.push(text(Point::new(r.center().x, y), &format!("[{t}]"), FONT - 2.0, ink, false));
            y += 16.0;
        }
        let descr = descr(&e.item);
        if !descr.is_empty() {
            let max = ((r.width() - 16.0) / 6.0) as usize;
            let short: String = if descr.chars().count() > max * 2 { format!("{}…", descr.chars().take(max * 2 - 1).collect::<String>()) } else { descr };
            for (k, line) in wrap(&short, max.max(8)).into_iter().take(2).enumerate() {
                sc.push(text(Point::new(r.center().x, y + k as f64 * 14.0), &line, FONT - 3.0, ink, false));
            }
        }
    }
    for e in doc.statements() {
        if let (C4Item::Title(t), Some(r)) = (&e.item, rect_of(e.id)) {
            sc.push(text(Point::new(r.x0 + cx.measurer.measure(unquote(t), 20.0, true).width / 2.0 + 4.0, r.center().y), unquote(t), 20.0, th.title, true));
        }
    }
    let _ = nk::REL;
    sc
}

fn tech(item: &C4Item) -> Option<crate::linedoc::PropValueExt> {
    use crate::linedoc::LineItem;
    match item.get("techn")? {
        alp_core::model::PropValue::Str(s) if !s.is_empty() => Some(crate::linedoc::PropValueExt(s)),
        _ => None,
    }
}

fn descr(item: &C4Item) -> String {
    use crate::linedoc::LineItem;
    match item.get("descr") {
        Some(alp_core::model::PropValue::Str(s)) => s.replace("<br/>", " "),
        _ => String::new(),
    }
}

fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for w in s.split_whitespace() {
        if !cur.is_empty() && cur.chars().count() + 1 + w.chars().count() > width {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(w);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}
