//! Squarified layout and drawing of the Treemap.

use super::grammar::{nk, TreemapItem, Treemap};
use crate::linedoc::ui::{filled, num_text, text};
use crate::linedoc::{LineItem, LineModel};
use alp_core::layout::{Geometry, LayoutOptions, SceneContext};
use alp_render::mermaid_theme::theme_for;
use alp_render::Scene;
use kurbo::{Point, Rect, Shape};

const W: f64 = 900.0;
const H: f64 = 560.0;
const PAD: f64 = 5.0;
const HEADER: f64 = 24.0;
const FONT: f64 = 13.0;

/// Child entry indices of entry `i` (`None`: the top level).
fn children(doc: &LineModel<Treemap>, i: Option<usize>) -> Vec<usize> {
    let (start, depth, end) = match i {
        Some(i) => (i + 1, doc.entries[i].depth + 1, doc.subtree_end(i)),
        None => (1, 0, doc.entries.len()),
    };
    (start..end)
        .filter(|&j| doc.entries[j].depth == depth && matches!(doc.entries[j].item.kind(), nk::SECTION | nk::LEAF))
        .collect()
}

/// Sum of the leaf values under entry `i`, each at least `floor` so every tile stays visible.
fn weight(doc: &LineModel<Treemap>, i: usize, floor: f64) -> f64 {
    match &doc.entries[i].item {
        TreemapItem::Leaf { value, .. } => value.max(floor),
        TreemapItem::Section { .. } => {
            let sum: f64 = children(doc, Some(i)).iter().map(|&c| weight(doc, c, floor)).sum();
            if sum > 0.0 { sum } else { floor }
        }
        _ => 0.0,
    }
}

fn total_leaf_value(doc: &LineModel<Treemap>) -> f64 {
    doc.statements()
        .filter_map(|e| match &e.item {
            TreemapItem::Leaf { value, .. } => Some(*value),
            _ => None,
        })
        .sum()
}

fn worst(row: &[f64], side: f64) -> f64 {
    let sum: f64 = row.iter().sum();
    let (mx, mn) = row.iter().fold((0.0f64, f64::MAX), |(a, b), &x| (a.max(x), b.min(x)));
    if sum <= 0.0 || mn <= 0.0 {
        return f64::MAX;
    }
    ((side * side * mx) / (sum * sum)).max((sum * sum) / (side * side * mn))
}

/// Bruls et al. squarified treemap: `weights` in descending order fill `rect`.
fn squarify(weights: &[f64], rect: Rect) -> Vec<Rect> {
    let total: f64 = weights.iter().sum();
    if total <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return vec![rect; weights.len()];
    }
    let scale = rect.area() / total;
    let areas: Vec<f64> = weights.iter().map(|w| w * scale).collect();
    let mut out = Vec::with_capacity(areas.len());
    let mut r = rect;
    let mut i = 0;
    while i < areas.len() {
        let horizontal = r.width() >= r.height();
        let side = if horizontal { r.height() } else { r.width() };
        let mut end = i + 1;
        while end < areas.len() && worst(&areas[i..=end], side) <= worst(&areas[i..end], side) {
            end += 1;
        }
        let sum: f64 = areas[i..end].iter().sum();
        let thick = if side > 0.0 { sum / side } else { 0.0 };
        let mut at = if horizontal { r.y0 } else { r.x0 };
        for a in &areas[i..end] {
            let len = if thick > 0.0 { a / thick } else { 0.0 };
            out.push(if horizontal {
                Rect::new(r.x0, at, r.x0 + thick, at + len)
            } else {
                Rect::new(at, r.y0, at + len, r.y0 + thick)
            });
            at += len;
        }
        r = if horizontal {
            Rect::new(r.x0 + thick, r.y0, r.x1, r.y1)
        } else {
            Rect::new(r.x0, r.y0 + thick, r.x1, r.y1)
        };
        i = end;
    }
    out
}

fn place(doc: &LineModel<Treemap>, parent: Option<usize>, rect: Rect, floor: f64, g: &mut Geometry) {
    let mut kids = children(doc, parent);
    if kids.is_empty() {
        return;
    }
    kids.sort_by(|&a, &b| weight(doc, b, floor).total_cmp(&weight(doc, a, floor)));
    let ws: Vec<f64> = kids.iter().map(|&k| weight(doc, k, floor)).collect();
    for (k, r) in kids.iter().zip(squarify(&ws, rect)) {
        g.rects.insert(doc.entries[*k].id, r);
        if doc.entries[*k].item.kind() == nk::SECTION {
            let inner = Rect::new(r.x0 + PAD, r.y0 + HEADER, r.x1 - PAD, r.y1 - PAD);
            if inner.width() > 4.0 && inner.height() > 4.0 {
                place(doc, Some(*k), inner, floor, g);
            }
        }
    }
}

pub(super) fn layout(doc: &LineModel<Treemap>, _opts: &LayoutOptions<'_>) -> Geometry {
    let mut g = Geometry::default();
    let total = total_leaf_value(doc);
    let floor = if total > 0.0 { total * 0.004 } else { 1.0 };
    place(doc, None, Rect::new(0.0, 0.0, W, H), floor, &mut g);
    g
}

pub(super) fn build_scene(doc: &LineModel<Treemap>, geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let th = theme_for(cx.config.theme(), cx.config.look());
    let mut sc = Scene::new();
    let show_values = cx
        .config
        .get(&["treemap", "showValues"])
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    // Top-level section number decides the hue of everything under it.
    let mut hue = vec![0usize; doc.entries.len()];
    let mut top = 0usize;
    for (i, e) in doc.entries.iter().enumerate().skip(1) {
        if e.depth == 0 && matches!(e.item.kind(), nk::SECTION | nk::LEAF) {
            top += 1;
        }
        hue[i] = top.saturating_sub(1);
    }
    for (i, e) in doc.entries.iter().enumerate().skip(1) {
        let Some(r) = cx.preview.get(&e.id).or_else(|| geo.rects.get(&e.id)).copied() else {
            continue;
        };
        let h = hue[i] % 12;
        let (fill, ink) = match &e.item {
            TreemapItem::Section { .. } => (th.cluster_fill, th.text),
            _ => (th.c_scale[h], th.c_scale_label[h]),
        };
        sc.push(filled(r.to_path(0.1), fill, th.node_stroke, 1.0));
        let name = e.item.label();
        let nw = cx.measurer.measure(&name, FONT, true).width;
        match &e.item {
            TreemapItem::Section { .. } if r.width() > nw + 12.0 => {
                sc.push(text(Point::new(r.x0 + 6.0 + nw / 2.0, r.y0 + HEADER / 2.0), &name, FONT, ink, true));
            }
            TreemapItem::Leaf { value, .. } if r.width() > nw + 8.0 && r.height() > FONT * 2.6 => {
                sc.push(text(r.center() + kurbo::Vec2::new(0.0, if show_values { -FONT * 0.6 } else { 0.0 }), &name, FONT, ink, false));
                if show_values {
                    sc.push(text(r.center() + kurbo::Vec2::new(0.0, FONT * 0.8), &num_text(*value), FONT - 1.0, ink, false));
                }
            }
            TreemapItem::Leaf { .. } if r.width() > nw + 8.0 && r.height() > FONT * 1.4 => {
                sc.push(text(r.center(), &name, FONT, ink, false));
            }
            _ => {}
        }
    }
    sc
}
