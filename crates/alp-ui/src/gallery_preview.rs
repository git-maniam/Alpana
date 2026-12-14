//! Rendered previews for the New Diagram gallery tiles.
//!
//! A preview is the scene the canvas would draw for a kind's starter document: the starter text
//! goes through the same [`DocumentEngine`] (parse, auto-layout) and the kind's own
//! `build_scene`, with the Mermaid theme that matches the appearance. The result is cached by
//! (kind, template, appearance). Building happens on the UI thread, a few entries per frame
//! within a time budget ([`PreviewCache::pump`]), so the gallery opens at once and the previews
//! fill in as the user looks at them.
//!
//! Everything here works on static template text; nothing is ever executed.

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use std::time::{Duration, Instant};

use alp_canvas::{fit_camera, paint_scene_min_text, scene_extent, EguiMeasurer};
use alp_core::{DiagramKind, SceneContext};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::preamble::parse_preamble;
use alp_render::{Lod, Scene};
use alp_sync::document::{EngineSettings, RegistryResolver};
use alp_sync::DocumentEngine;
use egui::{Context, Shape, Vec2};

/// Smallest label height, in points, a tile draws. A preview whose labels would be smaller shows
/// the kind's low-detail scene (labels as grey bars) instead.
pub const MIN_LABEL_PX: f32 = 6.0;

/// Time spent building previews in one frame (at least one preview is built per frame).
const FRAME_BUDGET: Duration = Duration::from_millis(10);

/// Identifies one cached preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PreviewKey {
    kind: &'static str,
    /// 0 for the type's own card, else the 1-based number of its gallery variant (ADR-0016).
    variant: usize,
    template: usize,
    dark: bool,
}

impl PreviewKey {
    /// The key of template `template` of `kind` in the given appearance.
    #[must_use]
    pub fn new(kind: &dyn DiagramKind, template: usize, dark: bool) -> Self {
        Self::with_id(kind.id().as_str(), template, dark)
    }

    /// The key for a kind given by its id.
    #[must_use]
    pub fn with_id(kind: &'static str, template: usize, dark: bool) -> Self {
        Self {
            kind,
            variant: 0,
            template,
            dark,
        }
    }

    /// The same key for gallery variant `variant` (1-based) of the type.
    #[must_use]
    pub fn in_variant(mut self, variant: usize) -> Self {
        self.variant = variant;
        self
    }
}

/// A built preview: the scene, the shapes painted from it for the size of a tile's preview area,
/// and the pixel density they were laid out at.
pub struct Preview {
    scene: Scene,
    extent: kurbo::Rect,
    bars: bool,
    shapes: Vec<Shape>,
    ppp: f32,
    size: Vec2,
}

impl Preview {
    /// The scene.
    #[must_use]
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Whether labels are drawn as bars because they would be too small to read.
    #[must_use]
    pub fn uses_bars(&self) -> bool {
        self.bars
    }

    /// Shapes that paint the preview centred in an area of `size` whose top-left is the origin.
    /// Translate them to the area's position; they are rebuilt only if `size` or the pixel
    /// density changed.
    fn shapes(&mut self, ctx: &Context, size: Vec2) -> &[Shape] {
        let ppp = ctx.pixels_per_point();
        if self.size != size || (self.ppp - ppp).abs() > f32::EPSILON {
            self.shapes = paint(&self.scene, self.extent, ctx, size);
            self.ppp = ppp;
            self.size = size;
        }
        &self.shapes
    }
}

/// What the cache knows about one key.
enum Slot {
    Ready(Box<Preview>),
    /// No preview can be made (no parser, an error, a panic or an empty scene).
    Failed,
}

/// The state of a preview as seen from a tile.
pub enum PreviewState<'a> {
    /// Shapes to paint, relative to the top-left of the preview area.
    Ready(&'a [Shape]),
    /// Not built yet; it was queued.
    Pending,
    /// There is no preview: show the source text.
    Failed,
}

/// Previews by key, plus the queue of those the visible tiles asked for.
#[derive(Default)]
pub struct PreviewCache {
    slots: HashMap<PreviewKey, Slot>,
    queue: Vec<(PreviewKey, String)>,
}

impl PreviewCache {
    /// An empty cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The state of the preview for `key`. A missing preview is queued for the next
    /// [`PreviewCache::pump`] (once). `text` is the starter text; `size` the preview area.
    pub fn get(
        &mut self,
        ctx: &Context,
        key: PreviewKey,
        text: &str,
        size: Vec2,
    ) -> PreviewState<'_> {
        if !self.slots.contains_key(&key) {
            if !self.queue.iter().any(|(k, _)| *k == key) {
                self.queue.push((key, text.to_owned()));
            }
            return PreviewState::Pending;
        }
        match self.slots.get_mut(&key) {
            Some(Slot::Ready(p)) => PreviewState::Ready(p.shapes(ctx, size)),
            _ => PreviewState::Failed,
        }
    }

    /// The state of the illustration a code-only kind draws for its tile
    /// ([`DiagramKind::gallery_art`]); built on first use. `Failed` if the kind has none.
    pub fn get_art(
        &mut self,
        ctx: &Context,
        key: PreviewKey,
        art: &dyn Fn(bool) -> Option<Scene>,
        size: Vec2,
    ) -> PreviewState<'_> {
        self.slots.entry(key).or_insert_with(|| {
            let art = catch_unwind(AssertUnwindSafe(|| art(key.dark)))
                .ok()
                .flatten();
            match art.and_then(|scene| {
                let extent = scene_extent(&scene)?;
                let shapes = paint(&scene, extent, ctx, size);
                Some(Preview {
                    scene,
                    extent,
                    bars: false,
                    shapes,
                    ppp: ctx.pixels_per_point(),
                    size,
                })
            }) {
                Some(p) => Slot::Ready(Box::new(p)),
                None => Slot::Failed,
            }
        });
        match self.slots.get_mut(&key) {
            Some(Slot::Ready(p)) => PreviewState::Ready(p.shapes(ctx, size)),
            _ => PreviewState::Failed,
        }
    }

    /// Whether previews are queued and not built yet.
    #[must_use]
    pub fn pending(&self) -> bool {
        !self.queue.is_empty()
    }

    /// The built preview for `key`, if it succeeded.
    #[must_use]
    pub fn preview(&self, key: &PreviewKey) -> Option<&Preview> {
        match self.slots.get(key) {
            Some(Slot::Ready(p)) => Some(p),
            _ => None,
        }
    }

    /// Whether building `key` failed (so its tile shows the source).
    #[must_use]
    pub fn failed(&self, key: &PreviewKey) -> bool {
        matches!(self.slots.get(key), Some(Slot::Failed))
    }

    /// Build queued previews until [`FRAME_BUDGET`] is used up (at least one), and ask for
    /// another frame if some are left. Call once per frame after the tiles were drawn.
    pub fn pump(&mut self, ctx: &Context, size: Vec2) {
        let start = Instant::now();
        while !self.queue.is_empty() {
            let (key, text) = self.queue.remove(0);
            self.build(ctx, key, &text, size);
            if start.elapsed() >= FRAME_BUDGET {
                break;
            }
        }
        if !self.queue.is_empty() {
            ctx.request_repaint();
        }
    }

    /// Build the preview for `key` now, whatever the budget. Used by tests and by callers that
    /// want every tile ready.
    pub fn build(&mut self, ctx: &Context, key: PreviewKey, text: &str, size: Vec2) {
        self.queue.retain(|(k, _)| *k != key);
        let slot = match make(ctx, text, key.dark, size) {
            Some(p) => Slot::Ready(Box::new(p)),
            None => Slot::Failed,
        };
        self.slots.insert(key, slot);
    }
}

/// Paints `scene` fitted into an area of `size` at the origin.
fn paint(scene: &Scene, extent: kurbo::Rect, ctx: &Context, size: Vec2) -> Vec<Shape> {
    let cam = fit_camera(extent, size);
    let mut shapes = Vec::new();
    paint_scene_min_text(
        scene,
        &cam,
        egui::Pos2::ZERO,
        ctx,
        MIN_LABEL_PX,
        &mut shapes,
    );
    shapes
}

/// The effective config of `body` with the Mermaid theme of the appearance as the site default,
/// so a document's own `theme` still wins.
fn config(body: &str, kind: &dyn DiagramKind, dark: bool) -> EffectiveConfig {
    let pre = parse_preamble(body);
    let fm = pre
        .frontmatter
        .as_ref()
        .map_or(serde_json::Value::Null, |f| f.config.clone());
    let site = if dark {
        serde_json::json!({ "theme": "dark" })
    } else {
        serde_json::Value::Null
    };
    EffectiveConfig::resolve(
        ConfigSources {
            frontmatter: &fm,
            directives: &pre.directive_config,
            site: &site,
        },
        &kind.defaults(),
    )
}

/// Smallest text height in the scene, in world units.
fn smallest_text(prims: &[alp_render::Prim]) -> Option<f64> {
    prims
        .iter()
        .filter_map(|p| match p {
            alp_render::Prim::Text { size, .. } | alp_render::Prim::RotatedText { size, .. } => {
                Some(*size)
            }
            alp_render::Prim::Group { children, .. } => smallest_text(children),
            alp_render::Prim::Path { .. } | alp_render::Prim::Icon { .. } => None,
        })
        .reduce(f64::min)
}

/// Builds the preview of the starter `text`, or `None` if the kind cannot draw it.
fn make(ctx: &Context, text: &str, dark: bool, size: Vec2) -> Option<Preview> {
    let built = catch_unwind(AssertUnwindSafe(|| {
        let measurer = Arc::new(EguiMeasurer::new(ctx));
        let engine = DocumentEngine::with_measurer(
            Arc::new(RegistryResolver),
            text,
            EngineSettings::default(),
            measurer.clone(),
        );
        if engine.has_errors() {
            return None;
        }
        let (model, found) = (engine.model()?, engine.kind()?);
        let config = config(engine.body(), found, dark);
        let preview = std::collections::HashMap::new();
        let scene_at = |lod: Lod| {
            let cx = SceneContext {
                styles: alp_core::no_styles(),
                lod,
                visible: None,
                preview: &preview,
                measurer: &*measurer,
                config: &config,
            };
            let mut scene = found.build_scene(&**model, engine.geometry(), &cx);
            cx.apply_look(&mut scene);
            scene
        };
        let mut scene = scene_at(Lod::Full);
        let mut extent = scene_extent(&scene)?;
        let mut bars = false;
        // Labels too small to read become bars, as on the canvas when zoomed far out.
        let zoom = fit_camera(extent, size).zoom;
        if smallest_text(&scene.prims).is_some_and(|s| (s * zoom) as f32 <= MIN_LABEL_PX) {
            let low = scene_at(Lod::Bars);
            if let Some(e) = scene_extent(&low) {
                scene = low;
                extent = e;
                bars = true;
            }
        }
        (!scene.is_empty()).then_some((scene, extent, bars))
    }))
    .ok()
    .flatten()?;
    let (scene, extent, bars) = built;
    let shapes = paint(&scene, extent, ctx, size);
    Some(Preview {
        scene,
        extent,
        bars,
        shapes,
        ppp: ctx.pixels_per_point(),
        size,
    })
}

/// The illustration of the Free Hand Canvas card: a Mermaid block, a free shape and a note
/// joined by links inside a dashed group, about 240 x 130 units.
#[must_use]
pub fn free_hand_art(dark: bool) -> Scene {
    use alp_render::{Color, Prim, Stroke};
    use kurbo::{BezPath, Circle, RoundedRect, Shape};

    let c = |r, g, b| Color(r, g, b, 255);
    let (block, block_line, free, free_line, note, ink, line, group) = if dark {
        (
            c(52, 110, 196),
            c(140, 185, 245),
            c(150, 110, 40),
            c(235, 190, 100),
            c(70, 66, 40),
            c(225, 220, 210),
            c(190, 190, 200),
            c(110, 160, 230),
        )
    } else {
        (
            c(220, 232, 250),
            c(60, 110, 190),
            c(255, 236, 190),
            c(200, 140, 30),
            c(255, 249, 214),
            c(50, 50, 60),
            c(90, 90, 100),
            c(110, 150, 210),
        )
    };
    let mut s = Scene::new();
    let rr = |x0: f64, y0: f64, x1: f64, y1: f64, r: f64| {
        RoundedRect::new(x0, y0, x1, y1, r).to_path(0.1)
    };
    let st = |color: Color, width: f64, dash| Some(Stroke { color, width, dash });
    let mut path = |p: BezPath, fill: Option<Color>, stroke: Option<Stroke>| {
        s.push(Prim::Path {
            path: p,
            fill,
            stroke,
        });
    };
    // Dashed group behind everything.
    path(
        rr(8.0, 6.0, 232.0, 124.0, 8.0),
        None,
        st(group, 1.5, Some((5.0, 3.5))),
    );
    // Links.
    let mut l1 = BezPath::new();
    l1.move_to((92.0, 44.0));
    l1.line_to((132.0, 44.0));
    l1.line_to((132.0, 80.0));
    l1.line_to((150.0, 80.0));
    path(l1, None, st(line, 1.5, None));
    let mut l2 = BezPath::new();
    l2.move_to((60.0, 62.0));
    l2.line_to((60.0, 96.0));
    l2.line_to((100.0, 96.0));
    path(l2, None, st(line, 1.5, None));
    // A Mermaid block, a free ellipse, a note.
    path(
        rr(24.0, 26.0, 92.0, 62.0, 5.0),
        Some(block),
        st(block_line, 1.5, None),
    );
    path(
        Circle::new((172.0, 80.0), 24.0).to_path(0.1),
        Some(free),
        st(free_line, 1.5, None),
    );
    path(
        rr(100.0, 84.0, 140.0, 112.0, 2.0),
        Some(note),
        st(free_line, 1.0, None),
    );
    for (x, y, text) in [
        (58.0, 44.0, "Block"),
        (172.0, 80.0, "Shape"),
        (120.0, 98.0, "Note"),
    ] {
        s.push(Prim::Text {
            center: (x, y).into(),
            text: text.to_owned(),
            size: 11.0,
            color: ink,
            bold: false,
        });
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Vec2 = egui::vec2(160.0, 68.0);

    fn ctx() -> Context {
        let ctx = Context::default();
        // Fonts exist after the first pass.
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        ctx
    }

    #[test]
    fn a_flowchart_gets_a_preview_in_both_appearances() {
        let ctx = ctx();
        let mut cache = PreviewCache::new();
        let text = "flowchart TD\n    A[Start] --> B{Ok?}\n";
        for dark in [false, true] {
            let key = PreviewKey::with_id("flowchart", 0, dark);
            cache.build(&ctx, key, text, SIZE);
            let p = cache.preview(&key).expect("preview");
            assert!(!p.scene().is_empty());
        }
        // The dark theme changes colours, not structure.
        let light = cache.preview(&PreviewKey::with_id("flowchart", 0, false));
        let dark = cache.preview(&PreviewKey::with_id("flowchart", 0, true));
        assert_ne!(light.unwrap().scene(), dark.unwrap().scene());
    }

    #[test]
    fn text_without_a_diagram_has_no_preview() {
        let ctx = ctx();
        let mut cache = PreviewCache::new();
        for (i, text) in ["not a diagram at all\n", ""].into_iter().enumerate() {
            let key = PreviewKey::with_id("x", i, false);
            cache.build(&ctx, key, text, SIZE);
            assert!(cache.failed(&key), "{text:?}");
            assert!(cache.preview(&key).is_none());
        }
    }

    #[test]
    fn a_missing_preview_is_queued_once_and_pump_builds_it() {
        let ctx = ctx();
        let mut cache = PreviewCache::new();
        let key = PreviewKey::with_id("flowchart", 0, false);
        let text = "flowchart LR\n    A --> B\n";
        for _ in 0..3 {
            assert!(matches!(
                cache.get(&ctx, key, text, SIZE),
                PreviewState::Pending
            ));
        }
        assert!(cache.pending());
        cache.pump(&ctx, SIZE);
        assert!(!cache.pending());
        assert!(matches!(
            cache.get(&ctx, key, text, SIZE),
            PreviewState::Ready(s) if !s.is_empty()
        ));
    }

    #[test]
    fn small_labels_become_bars() {
        let ctx = ctx();
        let mut cache = PreviewCache::new();
        let key = PreviewKey::with_id("flowchart", 0, false);
        cache.build(
            &ctx,
            key,
            "flowchart TD\n    A[Start] --> B --> C --> D --> E\n",
            SIZE,
        );
        // A 160 by 68 pt area is far too small for 16 px labels.
        assert!(cache.preview(&key).unwrap().uses_bars());
    }
}
