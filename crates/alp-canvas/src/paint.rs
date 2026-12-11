//! Paints an [`alp_render::Scene`] with egui, camera-relative.

use crate::camera::Camera;
use alp_render::{Color, Prim, Scene};
use egui::epaint::PathShape;
use egui::{Align2, Pos2, Shape};
use kurbo::{PathEl, Point, Shape as _};

fn color(c: Color) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(c.0, c.1, c.2, c.3)
}

/// Flatten a path into polylines in screen space. Returns `(points, closed)` per subpath.
fn flatten(path: &kurbo::BezPath, cam: &Camera, origin: Pos2) -> Vec<(Vec<Pos2>, bool)> {
    let tol = 0.25 / cam.zoom;
    let mut out: Vec<(Vec<Pos2>, bool)> = Vec::new();
    let to_screen = |p: Point| {
        let (x, y) = cam.world_to_screen(p);
        Pos2::new(origin.x + x, origin.y + y)
    };
    kurbo::flatten(path.iter(), tol, |el| match el {
        PathEl::MoveTo(p) => out.push((vec![to_screen(p)], false)),
        PathEl::LineTo(p) => {
            if let Some(last) = out.last_mut() {
                last.0.push(to_screen(p));
            }
        }
        PathEl::ClosePath => {
            if let Some(last) = out.last_mut() {
                last.1 = true;
            }
        }
        _ => {}
    });
    out
}

/// Paint `scene` into `out`, camera-relative. `origin` is the screen position of the viewport's
/// top-left. The palette uses this to draw item icons: pass a camera whose origin and zoom frame
/// the icon.
pub fn paint_scene(
    scene: &Scene,
    cam: &Camera,
    origin: Pos2,
    ctx: &egui::Context,
    out: &mut Vec<Shape>,
) {
    paint_scene_min_text(scene, cam, origin, ctx, MIN_TEXT_PX, out);
}

/// Smallest text height, in screen points, the canvas paints; smaller labels are skipped.
const MIN_TEXT_PX: f32 = 4.0;

/// [`paint_scene`] with a custom smallest text height: labels that would be shorter than
/// `min_text_px` screen points are skipped. The New Diagram gallery raises it so that a thumbnail
/// shows only labels a person can read.
pub fn paint_scene_min_text(
    scene: &Scene,
    cam: &Camera,
    origin: Pos2,
    ctx: &egui::Context,
    min_text_px: f32,
    out: &mut Vec<Shape>,
) {
    for prim in &scene.prims {
        match prim {
            Prim::Path { path, fill, stroke } => {
                let stroke = stroke.map_or(egui::Stroke::NONE, |s| {
                    egui::Stroke::new((s.width * cam.zoom).max(0.5) as f32, color(s.color))
                });
                for (pts, closed) in flatten(path, cam, origin) {
                    if pts.len() < 2 {
                        continue;
                    }
                    // Like SVG, a filled subpath is implicitly closed.
                    let closed = closed || fill.is_some();
                    let mut fill = fill.map_or(egui::Color32::TRANSPARENT, color);
                    if !closed {
                        fill = egui::Color32::TRANSPARENT;
                    }
                    // egui fills convex polygons only: triangulate concave ones ourselves.
                    if fill != egui::Color32::TRANSPARENT && !is_convex(&pts) {
                        let mut mesh = egui::Mesh::default();
                        for p in &pts {
                            mesh.colored_vertex(*p, fill);
                        }
                        if let Some(tris) = triangulate(&pts) {
                            for [a, b, c] in tris.as_chunks::<3>().0 {
                                mesh.add_triangle(*a, *b, *c);
                            }
                        } else {
                            // Self-intersecting outline: fan from the centroid, which is right
                            // for star-shaped outlines such as the bang and the cloud.
                            let n = pts.len();
                            let sum = pts.iter().fold(egui::Vec2::ZERO, |a, p| a + p.to_vec2());
                            let c = mesh.vertices.len() as u32;
                            mesh.colored_vertex((sum / n as f32).to_pos2(), fill);
                            for i in 0..n as u32 {
                                mesh.add_triangle(c, i, (i + 1) % n as u32);
                            }
                        }
                        out.push(Shape::mesh(mesh));
                        fill = egui::Color32::TRANSPARENT;
                    }
                    push_path(out, pts, closed, fill, stroke);
                }
            }
            Prim::Text {
                center,
                text,
                size,
                color: c,
                ..
            } => {
                let px = (size * cam.zoom) as f32;
                if px < min_text_px {
                    continue;
                }
                let (x, y) = cam.world_to_screen(*center);
                let pos = Pos2::new(origin.x + x, origin.y + y);
                let font = crate::diagram_font(ctx, px.min(400.0));
                let galley = ctx.fonts_mut(|f| f.layout_no_wrap(text.clone(), font, color(*c)));
                let r = Align2::CENTER_CENTER.anchor_size(pos, galley.size());
                out.push(Shape::galley(r.min, galley, color(*c)));
            }
            Prim::Group { children, .. } => {
                let inner = Scene {
                    prims: children.clone(),
                };
                paint_scene_min_text(&inner, cam, origin, ctx, min_text_px, out);
            }
        }
    }
}

/// The world-space extent of everything `scene` draws: path bounds plus an estimate of each text's
/// box. `None` for an empty scene.
pub fn scene_extent(scene: &Scene) -> Option<kurbo::Rect> {
    fn walk(prims: &[Prim], acc: &mut Option<kurbo::Rect>, depth: usize) {
        if depth > 64 {
            return;
        }
        for p in prims {
            let b = match p {
                Prim::Path { path, .. } => path.bounding_box(),
                Prim::Text {
                    center, text, size, ..
                } => {
                    let (w, h) = (text.chars().count() as f64 * size * 0.55, size * 1.2);
                    kurbo::Rect::from_center_size(*center, (w, h))
                }
                Prim::Group { children, .. } => {
                    walk(children, acc, depth + 1);
                    continue;
                }
            };
            if [b.x0, b.y0, b.x1, b.y1].iter().all(|v| v.is_finite()) {
                *acc = Some(acc.map_or(b, |a| a.union(b)));
            }
        }
    }
    let mut acc = None;
    walk(&scene.prims, &mut acc, 0);
    acc
}

/// The camera that fits `world` into a viewport of `size` points, centred, keeping the aspect
/// ratio. The viewport's top-left is the `origin` to pass to [`paint_scene_min_text`].
pub fn fit_camera(world: kurbo::Rect, size: egui::Vec2) -> Camera {
    let (w, h) = (world.width().max(1e-6), world.height().max(1e-6));
    let zoom = (f64::from(size.x) / w).min(f64::from(size.y) / h);
    let zoom = if zoom.is_finite() && zoom > 0.0 {
        zoom
    } else {
        1.0
    };
    let c = world.center();
    Camera {
        origin: Point::new(
            c.x - f64::from(size.x) / 2.0 / zoom,
            c.y - f64::from(size.y) / 2.0 / zoom,
        ),
        zoom,
    }
}

/// Indices of vertices where the path turns back on itself by more than about 120 degrees.
/// egui's stroker shoots a miter spike from such a cusp.
fn sharp_vertices(pts: &[Pos2], closed: bool) -> Vec<usize> {
    let n = pts.len();
    (0..n)
        .filter(|&i| {
            if !closed && (i == 0 || i == n - 1) {
                return false;
            }
            let (p, q, r) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            let (a, b) = (q - p, r - q);
            let len = a.length() * b.length();
            len > 1e-6 && a.dot(b) / len < -0.5
        })
        .collect()
}

/// Push a path. Strokes with sharp cusps are cut at the cusps and capped with a round dot,
/// so they cannot spike.
fn push_path(
    out: &mut Vec<Shape>,
    pts: Vec<Pos2>,
    closed: bool,
    fill: egui::Color32,
    stroke: egui::Stroke,
) {
    let sharp = if stroke.is_empty() {
        Vec::new()
    } else {
        sharp_vertices(&pts, closed)
    };
    if sharp.is_empty() {
        out.push(Shape::Path(PathShape {
            points: pts,
            closed,
            fill,
            stroke: stroke.into(),
        }));
        return;
    }
    let n = pts.len();
    if fill != egui::Color32::TRANSPARENT {
        out.push(Shape::Path(PathShape {
            points: pts.clone(),
            closed,
            fill,
            stroke: egui::Stroke::NONE.into(),
        }));
    }
    // Walk from one cusp to the next (wrapping when closed), one open polyline per leg.
    let legs: Vec<(usize, usize)> = if closed {
        (0..sharp.len())
            .map(|k| (sharp[k], sharp[(k + 1) % sharp.len()]))
            .collect()
    } else {
        let mut cuts = vec![0];
        cuts.extend(&sharp);
        cuts.push(n - 1);
        cuts.windows(2).map(|w| (w[0], w[1])).collect()
    };
    for (from, to) in legs {
        let mut leg = vec![pts[from]];
        let mut i = from;
        while i != to || leg.len() == 1 {
            i = (i + 1) % n;
            leg.push(pts[i]);
            if leg.len() > n + 1 {
                break;
            }
        }
        out.push(Shape::line(leg, stroke));
    }
    for i in sharp {
        out.push(Shape::circle_filled(
            pts[i],
            stroke.width / 2.0,
            stroke.color,
        ));
    }
}

fn cross(o: Pos2, a: Pos2, b: Pos2) -> f32 {
    (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x)
}

/// True when every turn of the closed polygon goes the same way (collinear points allowed).
fn is_convex(pts: &[Pos2]) -> bool {
    let n = pts.len();
    let (mut pos, mut neg) = (false, false);
    for i in 0..n {
        let c = cross(pts[i], pts[(i + 1) % n], pts[(i + 2) % n]);
        pos |= c > 1e-4;
        neg |= c < -1e-4;
    }
    !(pos && neg)
}

/// Ear-clipping triangulation of a simple polygon: indices into `pts`, three per triangle.
/// `None` when the polygon is degenerate or cannot be triangulated.
fn triangulate(pts: &[Pos2]) -> Option<Vec<u32>> {
    let n = pts.len();
    if n < 3 {
        return None;
    }
    let area: f32 = (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    if area.abs() < 1e-6 {
        return None;
    }
    let sign = area.signum();
    let mut idx: Vec<usize> = (0..n).collect();
    let mut out = Vec::with_capacity((n - 2) * 3);
    while idx.len() > 3 {
        let m = idx.len();
        let ear = (0..m).find(|&i| {
            let (a, b, c) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
            if cross(pts[a], pts[b], pts[c]) * sign <= 0.0 {
                return false;
            }
            idx.iter()
                .filter(|&&k| ![a, b, c].iter().any(|&v| v == k || pts[v] == pts[k]))
                .all(|&k| {
                    let p = pts[k];
                    cross(pts[a], pts[b], p) * sign < 0.0
                        || cross(pts[b], pts[c], p) * sign < 0.0
                        || cross(pts[c], pts[a], p) * sign < 0.0
                })
        });
        // No clean ear (numerical noise): drop a collinear vertex, else clip any convex one.
        let turn = |i: usize| {
            cross(
                pts[idx[(i + m - 1) % m]],
                pts[idx[i]],
                pts[idx[(i + 1) % m]],
            )
        };
        let i = ear
            .or_else(|| (0..m).find(|&i| turn(i).abs() < 1e-4))
            .or_else(|| (0..m).find(|&i| turn(i) * sign > 0.0))?;
        let (a, b, c) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
        if cross(pts[a], pts[b], pts[c]).abs() >= 1e-4 {
            out.extend([a as u32, b as u32, c as u32]);
        }
        idx.remove(i);
    }
    out.extend(idx.iter().map(|&k| k as u32));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concave_polygon_is_triangulated_exactly() {
        // An L shape of area 3.
        let l = [
            Pos2::new(0.0, 0.0),
            Pos2::new(2.0, 0.0),
            Pos2::new(2.0, 1.0),
            Pos2::new(1.0, 1.0),
            Pos2::new(1.0, 2.0),
            Pos2::new(0.0, 2.0),
        ];
        assert!(!is_convex(&l));
        let t = triangulate(&l).unwrap();
        assert_eq!(t.len(), 12);
        let area: f32 = t
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| cross(l[c[0] as usize], l[c[1] as usize], l[c[2] as usize]).abs() / 2.0)
            .sum();
        assert!((area - 3.0).abs() < 1e-5, "{area}");
    }

    #[test]
    fn cusps_are_found_and_stroked_without_spikes() {
        let dart = [
            Pos2::new(0.0, 0.0),
            Pos2::new(10.0, 0.5),
            Pos2::new(0.0, 1.0),
            Pos2::new(-5.0, 3.0),
        ];
        assert!(sharp_vertices(&dart, true).contains(&1));
        assert!(!sharp_vertices(&dart, true).contains(&0));
        assert!(sharp_vertices(&dart, false).contains(&1));
        let mut out = Vec::new();
        push_path(
            &mut out,
            dart.to_vec(),
            true,
            egui::Color32::WHITE,
            egui::Stroke::new(2.0, egui::Color32::BLACK),
        );
        // No closed stroked path is left for egui to miter.
        assert!(out
            .iter()
            .all(|s| !matches!(s, Shape::Path(p) if p.closed && !p.stroke.is_empty())));
    }

    #[test]
    fn fit_camera_centres_and_keeps_the_aspect_ratio() {
        let world = kurbo::Rect::new(100.0, 100.0, 300.0, 200.0);
        let cam = fit_camera(world, egui::vec2(100.0, 100.0));
        assert!((cam.zoom - 0.5).abs() < 1e-9);
        let (x, y) = cam.world_to_screen(world.center());
        assert!((x - 50.0).abs() < 1e-3 && (y - 50.0).abs() < 1e-3);
    }

    #[test]
    fn scene_extent_covers_paths_and_text() {
        let mut scene = Scene::new();
        assert!(scene_extent(&scene).is_none());
        scene.push(Prim::Path {
            path: kurbo::Rect::new(0.0, 0.0, 10.0, 10.0).to_path(0.1),
            fill: None,
            stroke: None,
        });
        scene.push(Prim::Text {
            center: Point::new(50.0, 5.0),
            text: "label".into(),
            size: 10.0,
            color: Color(0, 0, 0, 255),
            bold: false,
        });
        let e = scene_extent(&scene).unwrap();
        assert!(e.x0 <= 0.0 && e.x1 > 50.0 && e.y1 >= 10.0);
    }

    #[test]
    fn square_is_convex() {
        let s = [
            Pos2::new(0.0, 0.0),
            Pos2::new(1.0, 0.0),
            Pos2::new(1.0, 1.0),
            Pos2::new(0.0, 1.0),
        ];
        assert!(is_convex(&s));
    }
}
