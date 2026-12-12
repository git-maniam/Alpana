//! Layout and drawing of the Venn diagram: circles on a ring, overlaps at the centroid.

use super::grammar::{Venn, VennItem};
use crate::linedoc::ui::text;
use crate::linedoc::{LineItem, LineModel};
use alp_core::layout::{Geometry, LayoutOptions, SceneContext};
use alp_core::model::{ModelCommand, PropValue};
use alp_core::ElementId;
use alp_render::mermaid_theme::theme_for;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{Circle, Point, Rect, Shape, Vec2};
use std::f64::consts::{FRAC_PI_2, TAU};

const CX: f64 = 420.0;
const CY: f64 = 300.0;
const BASE_R: f64 = 130.0;
const DEFAULT_SIZE: f64 = 10.0;
const FONT: f64 = 14.0;

/// A placed set.
pub(super) struct Placed {
    pub entry: usize,
    pub id: String,
    pub centre: Point,
    pub r: f64,
    pub out: Vec2,
}

pub(super) fn sets(doc: &LineModel<Venn>) -> Vec<Placed> {
    let list: Vec<(usize, String, f64)> = doc
        .entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| match &e.item {
            VennItem::Set { id, size, .. } => Some((i, id.clone(), size.unwrap_or(DEFAULT_SIZE))),
            _ => None,
        })
        .collect();
    let max = list.iter().map(|s| s.2).fold(DEFAULT_SIZE.min(1.0), f64::max);
    let n = list.len();
    let radii: Vec<f64> = list.iter().map(|s| (BASE_R * (s.2 / max).sqrt()).max(48.0)).collect();
    let avg = radii.iter().sum::<f64>() / n.max(1) as f64;
    let ring = if n < 2 { 0.0 } else if n == 2 { avg * 0.62 } else { avg * 0.58 };
    list.into_iter()
        .enumerate()
        .map(|(k, (entry, id, _))| {
            let a = if n == 2 { if k == 0 { std::f64::consts::PI } else { 0.0 } } else { -FRAC_PI_2 + TAU * k as f64 / n.max(1) as f64 };
            let out = Vec2::new(a.cos(), a.sin());
            Placed {
                entry,
                id,
                centre: Point::new(CX, CY) + out * ring,
                r: radii[k],
                out: if n < 2 { Vec2::new(0.0, -1.0) } else { out },
            }
        })
        .collect()
}

fn find<'a>(s: &'a [Placed], id: &str) -> Option<&'a Placed> {
    s.iter().find(|p| p.id == id)
}

fn union_centre(s: &[Placed], ids: &[String]) -> Point {
    let pts: Vec<Point> = ids.iter().filter_map(|i| find(s, i)).map(|p| p.centre).collect();
    let n = pts.len().max(1) as f64;
    Point::new(pts.iter().map(|p| p.x).sum::<f64>() / n, pts.iter().map(|p| p.y).sum::<f64>() / n)
}

pub(super) fn layout(doc: &LineModel<Venn>, _opts: &LayoutOptions<'_>) -> Geometry {
    let placed = sets(doc);
    let mut g = Geometry::default();
    for p in &placed {
        g.rects.insert(
            doc.entries[p.entry].id,
            Rect::new(p.centre.x - p.r, p.centre.y - p.r, p.centre.x + p.r, p.centre.y + p.r),
        );
    }
    let mut under: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for (i, e) in doc.entries.iter().enumerate().skip(1) {
        match &e.item {
            VennItem::Union { ids, .. } => {
                let c = union_centre(&placed, ids);
                g.rects.insert(e.id, Rect::new(c.x - 40.0, c.y - 14.0, c.x + 40.0, c.y + 14.0));
            }
            VennItem::Text { .. } => {
                if let Some(pi) = doc.parent_of(i) {
                    let k = under.entry(pi).or_insert(0);
                    let base = match &doc.entries[pi].item {
                        VennItem::Set { id, .. } => find(&placed, id).map(|p| p.centre + p.out * p.r * 0.35),
                        VennItem::Union { ids, .. } => Some(union_centre(&placed, ids)),
                        _ => None,
                    };
                    if let Some(b) = base {
                        let y = b.y + 24.0 + *k as f64 * 22.0;
                        g.rects.insert(e.id, Rect::new(b.x - 55.0, y - 10.0, b.x + 55.0, y + 10.0));
                    }
                    *k += 1;
                }
            }
            VennItem::Title(_) => {
                g.rects.insert(e.id, Rect::new(CX - 200.0, 6.0, CX + 200.0, 36.0));
            }
            _ => {}
        }
    }
    g
}

fn alpha(c: Color, a: u8) -> Color {
    Color(c.0, c.1, c.2, a)
}

pub(super) fn build_scene(doc: &LineModel<Venn>, geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
    let th = theme_for(cx.config.theme(), cx.config.look());
    let mut sc = Scene::new();
    let placed = sets(doc);
    let rect_of = |id: ElementId| cx.preview.get(&id).or_else(|| geo.rects.get(&id)).copied();
    for (k, p) in placed.iter().enumerate() {
        let r = rect_of(doc.entries[p.entry].id);
        let (c, rad) = r.map_or((p.centre, p.r), |r| (r.center(), r.width() / 2.0));
        sc.push(Prim::Path {
            path: Circle::new(c, rad).to_path(0.1),
            fill: Some(alpha(th.c_scale[(k * 4) % 12], 110)),
            stroke: Some(Stroke { color: th.c_scale[(k * 4) % 12], width: 2.0, dash: None }),
        });
    }
    for p in &placed {
        let label = doc.entries[p.entry].item.label();
        let at = p.centre + p.out * p.r * if placed.len() < 2 { 0.7 } else { 0.72 };
        sc.push(text(at, &label, FONT + 1.0, th.text, true));
    }
    for e in doc.statements() {
        let Some(r) = rect_of(e.id) else { continue };
        match &e.item {
            VennItem::Union { .. } | VennItem::Text { .. } => {
                sc.push(text(r.center(), &e.item.label(), FONT, th.text, matches!(e.item, VennItem::Union { .. })));
            }
            VennItem::Title(t) => sc.push(text(r.center(), crate::linedoc::ui::unquote(t), 20.0, th.title, true)),
            _ => {}
        }
    }
    sc
}

pub(super) fn placement_command(
    doc: &LineModel<Venn>,
    geometry: &Geometry,
    moved: &[(ElementId, Rect)],
) -> Option<ModelCommand> {
    let &(id, rect) = moved.first()?;
    let e = doc.entry(id)?;
    let old = geometry.rects.get(&id)?;
    match &e.item {
        VennItem::Set { size, .. } | VennItem::Union { size, .. } => {
            if old.width() < 1.0 || (rect.width() - old.width()).abs() < 1.0 {
                return None;
            }
            let ratio = rect.width() / old.width();
            let n = (size.unwrap_or(DEFAULT_SIZE) * ratio * ratio * 10.0).round() / 10.0;
            if n <= 0.0 {
                return None;
            }
            Some(ModelCommand::SetProperty {
                ids: vec![id],
                key: "size".to_owned(),
                value: PropValue::Num(n),
            })
        }
        VennItem::Text { .. } => {
            let i = doc.index_of(id)?;
            let cur = doc.parent_of(i).map(|p| doc.entries[p].id);
            let c = rect.center();
            let target = doc
                .statements()
                .filter(|s| matches!(s.item, VennItem::Set { .. } | VennItem::Union { .. }))
                .filter(|s| geometry.rects.get(&s.id).is_some_and(|r| r.contains(c)))
                .min_by(|a, b| {
                    let ar = |s: &crate::linedoc::Entry<VennItem>| geometry.rects.get(&s.id).map_or(f64::MAX, Rect::area);
                    ar(a).total_cmp(&ar(b))
                })?;
            (Some(target.id) != cur).then(|| ModelCommand::Reparent {
                ids: vec![id],
                parent: Some(target.id),
            })
        }
        _ => None,
    }
}
