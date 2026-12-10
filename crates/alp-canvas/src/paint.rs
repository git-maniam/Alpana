//! Paints an [`alp_render::Scene`] with egui, camera-relative.

use crate::camera::Camera;
use alp_render::{Color, Prim, Scene};
use egui::epaint::PathShape;
use egui::{Align2, FontId, Pos2, Shape};
use kurbo::{PathEl, Point};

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
                    let fill = fill.map_or(egui::Color32::TRANSPARENT, color);
                    // M1 shapes are convex; non-convex fills arrive with the lyon tessellator.
                    out.push(Shape::Path(PathShape {
                        points: pts,
                        closed,
                        fill: if closed {
                            fill
                        } else {
                            egui::Color32::TRANSPARENT
                        },
                        stroke: stroke.into(),
                    }));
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
                if px < 4.0 {
                    continue;
                }
                let (x, y) = cam.world_to_screen(*center);
                let pos = Pos2::new(origin.x + x, origin.y + y);
                let galley = ctx.fonts_mut(|f| {
                    f.layout_no_wrap(text.clone(), FontId::proportional(px.min(400.0)), color(*c))
                });
                let r = Align2::CENTER_CENTER.anchor_size(pos, galley.size());
                out.push(Shape::galley(r.min, galley, color(*c)));
            }
            Prim::Group { children, .. } => {
                let inner = Scene {
                    prims: children.clone(),
                };
                paint_scene(&inner, cam, origin, ctx, out);
            }
        }
    }
}
