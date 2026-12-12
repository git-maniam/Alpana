//! Layout, drawing and canvas gestures of the Mindmap.

use super::grammar::{nk, MindItem, Mindmap, Shape};
use crate::linedoc::ui::{filled, text};
use crate::linedoc::{LineItem, LineModel};
use alp_core::layout::{Geometry, LayoutOptions, SceneContext};
use alp_core::model::{ModelCommand, PropValue};
use alp_core::ElementId;
use alp_render::mermaid_theme::theme_for;
use alp_render::{Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, RoundedRect, Shape as _};
use std::collections::HashMap;

const FONT: f64 = 15.0;
const COL_GAP: f64 = 80.0;
const ROW_GAP: f64 = 18.0;

/// One drawn node: index into `doc.entries`, parent node index and branch number.
struct TNode {
    entry: usize,
    parent: Option<usize>,
    branch: usize,
}

/// Nodes (not decorations) as a forest in source order.
fn tree(doc: &LineModel<Mindmap>) -> Vec<TNode> {
    let mut out: Vec<TNode> = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new(); // (depth, index in out)
    for (i, e) in doc.entries.iter().enumerate().skip(1) {
        if e.item.kind() != nk::NODE {
            continue;
        }
        while stack.last().is_some_and(|s| s.0 >= e.depth) {
            stack.pop();
        }
        let parent = stack.last().map(|s| s.1);
        let branch = match parent {
            None => 0,
            Some(p) if out[p].parent.is_none() => out.iter().filter(|n| n.parent == Some(p)).count(),
            Some(p) => out[p].branch,
        };
        out.push(TNode {
            entry: i,
            parent,
            branch,
        });
        stack.push((e.depth, out.len() - 1));
    }
    out
}

fn size_of(doc: &LineModel<Mindmap>, entry: usize, opts: &LayoutOptions<'_>) -> (f64, f64) {
    let MindItem::Node { text, shape, .. } = &doc.entries[entry].item else {
        return (60.0, 30.0);
    };
    let shown = text.trim_matches('"').trim_matches('`');
    let m = opts.measurer.measure(shown, FONT, false);
    let (w, h) = ((m.width + 28.0).max(64.0), (m.height + 18.0).max(34.0));
    match shape {
        Shape::Circle | Shape::Bang | Shape::Cloud => {
            let d = w.max(h) + 6.0;
            (d.max(w), d.min(w.max(h) + 20.0).max(h))
        }
        _ => (w, h),
    }
}

pub(super) fn layout(doc: &LineModel<Mindmap>, opts: &LayoutOptions<'_>) -> Geometry {
    let nodes = tree(doc);
    let sizes: Vec<(f64, f64)> = nodes.iter().map(|n| size_of(doc, n.entry, opts)).collect();
    let depth_of = |i: usize| {
        let mut d = 0;
        let mut p = nodes[i].parent;
        while let Some(q) = p {
            d += 1;
            p = nodes[q].parent;
        }
        d
    };
    let depths: Vec<usize> = (0..nodes.len()).map(depth_of).collect();
    let maxd = depths.iter().copied().max().unwrap_or(0);
    let mut colw = vec![0.0f64; maxd + 1];
    for (i, d) in depths.iter().enumerate() {
        colw[*d] = colw[*d].max(sizes[i].0);
    }
    let mut colx = vec![0.0f64; maxd + 1];
    for d in 1..=maxd {
        colx[d] = colx[d - 1] + colw[d - 1] + COL_GAP;
    }
    // y centre per node: leaves stacked, parents centred over their children.
    let mut cy = vec![0.0f64; nodes.len()];
    let mut cursor = 0.0;
    fn place(
        i: usize,
        nodes: &[TNode],
        sizes: &[(f64, f64)],
        cy: &mut [f64],
        cursor: &mut f64,
    ) {
        let kids: Vec<usize> = (0..nodes.len()).filter(|&k| nodes[k].parent == Some(i)).collect();
        if kids.is_empty() {
            cy[i] = *cursor + sizes[i].1 / 2.0;
            *cursor += sizes[i].1 + ROW_GAP;
        } else {
            for &k in &kids {
                place(k, nodes, sizes, cy, cursor);
            }
            cy[i] = (cy[kids[0]] + cy[*kids.last().unwrap_or(&kids[0])]) / 2.0;
        }
    }
    for i in 0..nodes.len() {
        if nodes[i].parent.is_none() {
            place(i, &nodes, &sizes, &mut cy, &mut cursor);
        }
    }
    let mut g = Geometry::default();
    for (i, n) in nodes.iter().enumerate() {
        let (w, h) = sizes[i];
        let x = colx[depths[i]];
        g.rects.insert(
            doc.entries[n.entry].id,
            Rect::new(x, cy[i] - h / 2.0, x + w, cy[i] + h / 2.0),
        );
    }
    g
}

fn star(r: Rect) -> BezPath {
    let (c, n) = (r.center(), 12);
    let mut p = BezPath::new();
    for i in 0..(n * 2) {
        let a = std::f64::consts::PI * i as f64 / n as f64;
        let k = if i % 2 == 0 { 1.0 } else { 0.82 };
        let pt = Point::new(c.x + r.width() / 2.0 * k * a.cos(), c.y + r.height() / 2.0 * k * a.sin());
        if i == 0 {
            p.move_to(pt);
        } else {
            p.line_to(pt);
        }
    }
    p.close_path();
    p
}

fn hexagon(r: Rect) -> BezPath {
    let k = (r.height() / 2.0).min(r.width() / 4.0);
    let mut p = BezPath::new();
    p.move_to((r.x0 + k, r.y0));
    p.line_to((r.x1 - k, r.y0));
    p.line_to((r.x1, r.center().y));
    p.line_to((r.x1 - k, r.y1));
    p.line_to((r.x0 + k, r.y1));
    p.line_to((r.x0, r.center().y));
    p.close_path();
    p
}

fn shape_path(shape: Shape, r: Rect) -> BezPath {
    match shape {
        Shape::Plain | Shape::Square => r.to_path(0.1),
        Shape::Rounded => RoundedRect::from_rect(r, 12.0).to_path(0.1),
        Shape::Circle => kurbo::Ellipse::from_rect(r).to_path(0.1),
        Shape::Cloud => RoundedRect::from_rect(r, r.height() / 2.0).to_path(0.1),
        Shape::Bang => star(r),
        Shape::Hexagon => hexagon(r),
    }
}

pub(super) fn build_scene(doc: &LineModel<Mindmap>, geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let th = theme_for(cx.config.theme(), cx.config.look());
    let mut sc = Scene::new();
    let nodes = tree(doc);
    let rect = |i: usize| {
        let id = doc.entries[nodes[i].entry].id;
        cx.preview.get(&id).or_else(|| geo.rects.get(&id)).copied()
    };
    // Links first, so nodes cover their ends.
    for (i, n) in nodes.iter().enumerate() {
        let (Some(p), Some(a), Some(b)) = (n.parent, n.parent.and_then(rect), rect(i)) else {
            continue;
        };
        let _ = p;
        let (s, e) = (Point::new(a.x1, a.center().y), Point::new(b.x0, b.center().y));
        let mid = (s.x + e.x) / 2.0;
        let mut path = BezPath::new();
        path.move_to(s);
        path.curve_to((mid, s.y), (mid, e.y), (e.x, e.y));
        sc.push(Prim::Path {
            path,
            fill: None,
            stroke: Some(Stroke {
                color: th.c_scale[n.branch % 12],
                width: 2.5,
                dash: None,
            }),
        });
    }
    for (i, n) in nodes.iter().enumerate() {
        let Some(r) = rect(i) else { continue };
        let MindItem::Node { text: t, shape, .. } = &doc.entries[n.entry].item else {
            continue;
        };
        let (fill, ink) = if n.parent.is_none() {
            (th.primary, th.primary_text)
        } else {
            (th.c_scale[n.branch % 12], th.c_scale_label[n.branch % 12])
        };
        sc.push(filled(shape_path(*shape, r), fill, th.node_stroke, 1.5));
        let shown = t.trim_matches('"').trim_matches('`');
        let lines: Vec<&str> = shown.lines().collect();
        let lh = FONT * 1.3;
        let top = r.center().y - lh * (lines.len() as f64 - 1.0) / 2.0;
        for (k, l) in lines.iter().enumerate() {
            sc.push(text(Point::new(r.center().x, top + k as f64 * lh), l, FONT, ink, n.parent.is_none()));
        }
    }
    sc
}

fn node_at(doc: &LineModel<Mindmap>, geo: &Geometry, p: Point) -> Option<ElementId> {
    doc.statements()
        .filter(|e| e.item.kind() == nk::NODE)
        .find(|e| geo.rects.get(&e.id).is_some_and(|r| r.contains(p)))
        .map(|e| e.id)
}

pub(super) fn slot_command(
    doc: &LineModel<Mindmap>,
    geo: &Geometry,
    cmd: &ModelCommand,
    at: Point,
) -> Option<ModelCommand> {
    let ModelCommand::AddElement {
        kind, id_hint, props, ..
    } = cmd
    else {
        return None;
    };
    let parent = node_at(doc, geo, at)?;
    Some(ModelCommand::AddElement {
        kind: kind.clone(),
        id_hint: id_hint.clone(),
        props: props.clone(),
        parent: Some(parent),
    })
}

pub(super) fn placement_command(
    doc: &LineModel<Mindmap>,
    geo: &Geometry,
    moved: &[(ElementId, Rect)],
) -> Option<ModelCommand> {
    let &(id, rect) = moved.first()?;
    let i = doc.index_of(id)?;
    let c = rect.center();
    // Dropped on another node (not its own subtree): make it a child there.
    let own_end = doc.subtree_end(i);
    let onto = doc
        .statements()
        .filter(|e| e.item.kind() == nk::NODE && e.id != id)
        .find(|e| {
            let j = doc.index_of(e.id).unwrap_or(0);
            !(j >= i && j < own_end) && geo.rects.get(&e.id).is_some_and(|r| r.contains(c))
        })
        .map(|e| e.id);
    if let Some(p) = onto {
        let cur_parent = doc.parent_of(i).map(|k| doc.entries[k].id);
        if cur_parent == Some(p) {
            return None;
        }
        return Some(ModelCommand::Reparent {
            ids: vec![id],
            parent: Some(p),
        });
    }
    // Otherwise reorder among the siblings by vertical position.
    let parent = doc.parent_of(i)?;
    let d = doc.entries[i].depth;
    let sibs: Vec<usize> = (parent + 1..doc.subtree_end(parent))
        .filter(|&j| doc.entries[j].depth == d && doc.entries[j].item.kind() == nk::NODE)
        .collect();
    let pos_of: HashMap<usize, f64> = sibs
        .iter()
        .filter_map(|&j| geo.rects.get(&doc.entries[j].id).map(|r| (j, r.center().y)))
        .collect();
    let target = sibs
        .iter()
        .copied()
        .filter(|&j| j != i)
        .find(|j| pos_of.get(j).is_some_and(|y| *y > c.y));
    let before = target.map(|j| doc.entries[j].id);
    // No change when it already sits where it would go.
    let me = sibs.iter().position(|&j| j == i)?;
    let next = sibs.get(me + 1).map(|&j| doc.entries[j].id);
    if before == next {
        return None;
    }
    Some(ModelCommand::Reorder { id, before })
}

/// Used by tests: a text label property.
#[allow(dead_code)]
pub(super) fn label(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}
