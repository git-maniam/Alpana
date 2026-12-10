//! Demo/test-only content: a grid of dummy shapes and the scene builder for them.
//! Nothing outside this module may depend on shape kinds (spec §4: no special-casing).

use crate::{Doc, ElementId, Shape, ShapeKind};
use alp_render::{Color, Lod, Prim, Scene, Stroke};
use kurbo::{BezPath, Ellipse, Point, Rect, RoundedRect, Shape as _};
use std::collections::HashMap;

pub const FILL: Color = Color(0xEC, 0xEC, 0xFF, 0xFF);
pub const STROKE: Color = Color(0x93, 0x70, 0xDB, 0xFF);
pub const TEXT: Color = Color(0x33, 0x33, 0x33, 0xFF);
pub const BAR: Color = Color(0xB0, 0xB0, 0xB8, 0xFF);

const W: f64 = 160.0;
const H: f64 = 80.0;
const GAP: f64 = 40.0;

/// `n` shapes in a deterministic ~sqrt(n) grid starting at the origin.
pub fn grid(n: usize) -> Doc {
    let mut doc = Doc::new();
    let cols = (n as f64).sqrt().ceil().max(1.0) as usize;
    let kinds = [
        ShapeKind::Rect,
        ShapeKind::RoundRect,
        ShapeKind::Ellipse,
        ShapeKind::Diamond,
    ];
    let shapes: Vec<Shape> = (0..n)
        .map(|i| {
            let (c, r) = ((i % cols) as f64, (i / cols) as f64);
            let x = c * (W + GAP);
            let y = r * (H + GAP);
            Shape {
                id: doc.alloc_id(),
                kind: kinds[i % kinds.len()],
                rect: Rect::new(x, y, x + W, y + H),
                label: format!("N{i}"),
                locked: false,
            }
        })
        .collect();
    crate::Command::Add(shapes)
        .apply(&mut doc)
        .expect("fresh ids cannot collide");
    doc
}

fn outline(kind: ShapeKind, r: Rect) -> BezPath {
    match kind {
        ShapeKind::Rect => r.to_path(0.1),
        ShapeKind::RoundRect => RoundedRect::from_rect(r, 8.0).to_path(0.1),
        ShapeKind::Ellipse => Ellipse::from_rect(r).to_path(0.1),
        ShapeKind::Diamond => {
            let c = r.center();
            let mut p = BezPath::new();
            p.move_to(Point::new(c.x, r.y0));
            p.line_to(Point::new(r.x1, c.y));
            p.line_to(Point::new(c.x, r.y1));
            p.line_to(Point::new(r.x0, c.y));
            p.close_path();
            p
        }
    }
}

/// Scene for `ids` in the given order. `preview` overrides a shape's rect (live drag/resize).
pub fn build_scene(
    doc: &Doc,
    ids: &[ElementId],
    preview: &HashMap<ElementId, Rect>,
    lod: Lod,
) -> Scene {
    let mut scene = Scene::new();
    let stroke = Stroke {
        color: STROKE,
        width: 1.0,
        dash: None,
    };
    for id in ids {
        let Some(s) = doc.get(*id) else { continue };
        let r = preview.get(id).copied().unwrap_or(s.rect);
        if lod == Lod::Plain {
            scene.push(Prim::Path {
                path: r.to_path(0.1),
                fill: Some(FILL),
                stroke: None,
            });
            continue;
        }
        scene.push(Prim::Path {
            path: outline(s.kind, r),
            fill: Some(FILL),
            stroke: Some(stroke),
        });
        if s.label.is_empty() {
            continue;
        }
        match lod {
            Lod::Full => scene.push(Prim::Text {
                center: r.center(),
                text: s.label.clone(),
                size: 14.0,
                color: TEXT,
                bold: false,
            }),
            _ => {
                let w = (r.width() * 0.5).min(s.label.chars().count() as f64 * 8.0);
                let c = r.center();
                let bar = Rect::new(c.x - w / 2.0, c.y - 3.0, c.x + w / 2.0, c.y + 3.0);
                scene.push(Prim::Path {
                    path: bar.to_path(0.1),
                    fill: Some(BAR),
                    stroke: None,
                });
            }
        }
    }
    scene
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_is_deterministic_and_laid_out() {
        let a = grid(10);
        assert_eq!(a, grid(10));
        assert_eq!(a.len(), 10);
        let first = a.shapes().next().unwrap();
        assert_eq!(first.rect, Rect::new(0.0, 0.0, 160.0, 80.0));
        let b = a.bounds().unwrap();
        // 4 columns, 3 rows
        assert_eq!(
            b,
            Rect::new(0.0, 0.0, 3.0 * 200.0 + 160.0, 2.0 * 120.0 + 80.0)
        );
        assert_eq!(grid(0).len(), 0);
    }

    fn sample() -> (Doc, Vec<ElementId>) {
        let doc = grid(4);
        let ids = doc.shapes().map(|s| s.id).collect();
        (doc, ids)
    }

    #[test]
    fn snapshot_full() {
        let (doc, ids) = sample();
        let s = build_scene(&doc, &ids, &HashMap::new(), Lod::Full);
        insta::assert_snapshot!(alp_render::svg::to_svg(&s, doc.bounds().unwrap()));
    }

    #[test]
    fn snapshot_bars() {
        let (doc, ids) = sample();
        let s = build_scene(&doc, &ids, &HashMap::new(), Lod::Bars);
        insta::assert_snapshot!(alp_render::svg::to_svg(&s, doc.bounds().unwrap()));
    }

    #[test]
    fn plain_has_one_prim_per_shape_and_no_text() {
        let (doc, ids) = sample();
        let s = build_scene(&doc, &ids, &HashMap::new(), Lod::Plain);
        assert_eq!(s.len(), 4);
        assert!(s
            .prims
            .iter()
            .all(|p| matches!(p, Prim::Path { stroke: None, .. })));
    }

    #[test]
    fn preview_overrides_rect_and_order_follows_ids() {
        let (doc, ids) = sample();
        let moved = Rect::new(1000.0, 1000.0, 1100.0, 1050.0);
        let mut pv = HashMap::new();
        pv.insert(ids[2], moved);
        let rev: Vec<_> = ids.iter().rev().copied().collect();
        let s = build_scene(&doc, &rev, &pv, Lod::Plain);
        let Prim::Path { path, .. } = &s.prims[1] else {
            panic!()
        };
        assert_eq!(path.bounding_box(), moved);
    }
}
