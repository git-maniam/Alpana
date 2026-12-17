//! Palette tile pictures for the Free Hand canvas: the five free shapes drawn by hand, and each
//! diagram block drawn from its type's own starter diagram. Cloud icons are drawn from the
//! bundled artwork by the caller.

use crate::gallery_preview::{PreviewCache, PreviewKey};
use alp_core::PaletteItem;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, RoundedRect, Shape};
use std::cell::{Cell, RefCell};

/// Blocks built in one frame at most, so a long section does not stall the window.
const BUILDS_PER_FRAME: u32 = 2;

/// Starter diagrams drawn as outlines, built on first use.
#[derive(Default)]
pub struct Thumbs {
    cache: RefCell<PreviewCache>,
    frame: Cell<u64>,
    built: Cell<u32>,
}

impl Thumbs {
    /// The picture for `item`, or `None` (a plain placeholder) when there is none yet.
    pub fn scene(&self, ctx: &egui::Context, item: &PaletteItem, dark: bool) -> Option<Scene> {
        if item.id == "group" {
            return Some(shape_scene(&item.id));
        }
        if let Some(style) = item
            .id
            .strip_prefix(super::composite::CONNECTOR_PREFIX)
            .and_then(alp_dac::LinkStyle::preset)
        {
            return Some(connector_scene(style));
        }
        if let Some(id) = item.id.strip_prefix("shape:") {
            return Some(shape_scene(id));
        }
        let id = item.id.strip_prefix("block:")?;
        let kind = alp_sync::convert::switchable_kinds()
            .iter()
            .find(|k| k.id().as_str() == id)
            .copied()?;
        let text = kind.templates().first()?.source;
        let key = PreviewKey::with_id(kind.id().as_str(), 0, dark);
        let mut cache = self.cache.borrow_mut();
        if cache.failed(&key) {
            return None;
        }
        if cache.preview(&key).is_none() {
            let frame = ctx.cumulative_pass_nr();
            if self.frame.replace(frame) != frame {
                self.built.set(0);
            }
            if self.built.get() >= BUILDS_PER_FRAME {
                ctx.request_repaint();
                return None;
            }
            self.built.set(self.built.get() + 1);
            cache.build(ctx, key, text, egui::vec2(96.0, 60.0));
        }
        cache.preview(&key).map(|p| outline(p.scene()))
    }
}

/// `scene` without text: the tile draws strokes only, and labels this small are noise.
fn outline(scene: &Scene) -> Scene {
    fn strip(prims: &[Prim]) -> Vec<Prim> {
        prims
            .iter()
            .filter_map(|p| match p {
                Prim::Text { .. } | Prim::RotatedText { .. } | Prim::Icon { .. } => None,
                Prim::Group { clip, children } => Some(Prim::Group {
                    clip: *clip,
                    children: strip(children),
                }),
                other => Some(other.clone()),
            })
            .collect()
    }
    Scene {
        prims: strip(&scene.prims),
    }
}

fn path(p: BezPath, dash: Option<(f64, f64)>) -> Prim {
    Prim::Path {
        path: p,
        fill: None,
        stroke: Some(Stroke {
            color: Color(0, 0, 0, 255),
            width: 1.5,
            dash,
        }),
    }
}

/// A connector drawn as it will appear on the canvas, about 56 x 36 units.
fn connector_scene(style: alp_dac::LinkStyle) -> Scene {
    use alp_dac::LineType;
    use alp_render::edge::{curved_route, edge_prims, Marker};
    let (a, b) = (kurbo::Point::new(2.0, 28.0), kurbo::Point::new(54.0, 8.0));
    let route = if style.curved {
        curved_route(a, b, 16)
    } else {
        vec![a, b]
    };
    let stroke = Stroke {
        color: Color(0, 0, 0, 255),
        width: if style.line == LineType::Thick {
            3.5
        } else {
            1.5
        },
        dash: (style.line == LineType::Dotted).then_some((2.0, 3.0)),
    };
    let marker = |on: bool| if on { Marker::Arrow } else { Marker::None };
    let mut s = Scene::new();
    s.prims.extend(edge_prims(
        &route,
        stroke,
        marker(style.start_arrow),
        marker(style.end_arrow),
        0.0,
        Color(255, 255, 255, 255),
    ));
    s
}

/// A free shape of the canvas, about 56 x 36 units.
fn shape_scene(id: &str) -> Scene {
    let mut s = Scene::new();
    let (w, h) = (56.0, 36.0);
    match id {
        "ellipse" => s.push(path(
            kurbo::Ellipse::new((w / 2.0, h / 2.0), (w / 2.0, h / 2.0), 0.0).to_path(0.1),
            None,
        )),
        "note" => {
            // A page with a folded corner.
            let fold = 11.0;
            let mut p = BezPath::new();
            p.move_to((0.0, 0.0));
            p.line_to((w - fold, 0.0));
            p.line_to((w, fold));
            p.line_to((w, h));
            p.line_to((0.0, h));
            p.close_path();
            s.push(path(p, None));
            let mut f = BezPath::new();
            f.move_to((w - fold, 0.0));
            f.line_to((w - fold, fold));
            f.line_to((w, fold));
            s.push(path(f, None));
        }
        "text" => {
            // A capital T.
            let mut p = BezPath::new();
            p.move_to((w / 2.0 - 14.0, 4.0));
            p.line_to((w / 2.0 + 14.0, 4.0));
            p.move_to((w / 2.0, 4.0));
            p.line_to((w / 2.0, h - 4.0));
            s.push(path(p, None));
        }
        "group" => {
            s.push(path(
                RoundedRect::new(0.0, 0.0, w, h, 4.0).to_path(0.1),
                Some((4.0, 3.0)),
            ));
            let mut title = BezPath::new();
            title.move_to((8.0, 9.0));
            title.line_to((28.0, 9.0));
            s.push(path(title, None));
        }
        // "box" and anything else.
        _ => s.push(path(
            RoundedRect::new(0.0, 0.0, w, h, 6.0).to_path(0.1),
            None,
        )),
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str) -> PaletteItem {
        PaletteItem {
            id: id.to_owned(),
            name: id.to_owned(),
            aliases: Vec::new(),
            syntax_hint: String::new(),
            icon_shape: String::new(),
            action: alp_core::PaletteAction::AddElement {
                kind: alp_core::ElementKind::new("item"),
                props: Vec::new(),
            },
        }
    }

    #[test]
    fn every_free_shape_has_its_own_picture() {
        let t = Thumbs::default();
        let ctx = egui::Context::default();
        let scenes: Vec<Scene> = [
            "shape:box",
            "shape:ellipse",
            "shape:note",
            "shape:text",
            "group",
        ]
        .iter()
        .map(|id| t.scene(&ctx, &item(id), false).expect(id))
        .collect();
        for (i, a) in scenes.iter().enumerate() {
            assert!(!a.is_empty());
            for b in &scenes[i + 1..] {
                assert_ne!(a, b, "two shapes share a picture");
            }
        }
    }

    #[test]
    fn a_block_is_drawn_from_its_starter_diagram_without_text() {
        let t = Thumbs::default();
        let ctx = egui::Context::default();
        let scene = t
            .scene(&ctx, &item("block:flowchart"), false)
            .expect("flowchart");
        assert!(!scene.is_empty());
        assert!(!scene.prims.iter().any(|p| matches!(p, Prim::Text { .. })));
        assert!(t.scene(&ctx, &item("icon:aws:ec2"), false).is_none());
    }
}
