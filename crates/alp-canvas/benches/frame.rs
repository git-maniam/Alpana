//! CPU cost of one full canvas frame (build scene, paint, tessellate) without a GPU.
//! Budget (spec §8.12): 5,000 elements at 60 fps, i.e. well under 16 ms.

use alp_canvas::camera::Camera;
use alp_canvas::CanvasView;
use alp_core::{demo, Doc, UndoStack};
use criterion::{criterion_group, criterion_main, Criterion};
use kurbo::Point;

const W: f32 = 1400.0;
const H: f32 = 900.0;

struct Rig {
    ctx: egui::Context,
    view: CanvasView,
    doc: Doc,
    undo: UndoStack,
    time: f64,
}

impl Rig {
    fn new(n: usize) -> Self {
        let mut r = Self {
            ctx: egui::Context::default(),
            view: CanvasView::default(),
            doc: demo::grid(n),
            undo: UndoStack::default(),
            time: 0.0,
        };
        r.view.show_minimap = true;
        r.frame(); // applies the pending fit-all and warms fonts
        r
    }

    fn frame(&mut self) -> usize {
        self.time += 1.0 / 60.0;
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(W, H),
            )),
            time: Some(self.time),
            ..Default::default()
        };
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(2.0);
        let (view, doc, undo) = (&mut self.view, &mut self.doc, &mut self.undo);
        let out = self.ctx.run_ui(input, |ui| view.show(ui, doc, undo));
        let prims = self.ctx.tessellate(out.shapes, out.pixels_per_point);
        prims.len()
    }

    fn set_zoom(&mut self, zoom: f64) {
        let c = self.doc.bounds().unwrap().center();
        let (w, h) = (f64::from(W), f64::from(H));
        self.view.camera = Camera {
            origin: Point::new(c.x - w / 2.0 / zoom, c.y - h / 2.0 / zoom),
            zoom,
        };
        self.frame();
    }
}

fn bench_frames(c: &mut Criterion) {
    let mut g = c.benchmark_group("canvas_frame_5000");
    let mut fit = Rig::new(5000);
    println!(
        "fit-all: zoom {:.3}, visible {}",
        fit.view.camera.zoom, fit.view.stats.visible
    );
    g.bench_function("a_fit_all_plain", |b| b.iter(|| fit.frame()));

    let mut z25 = Rig::new(5000);
    z25.set_zoom(0.25);
    println!("25%: visible {}", z25.view.stats.visible);
    g.bench_function("b_25pct_bars", |b| b.iter(|| z25.frame()));

    let mut z100 = Rig::new(5000);
    z100.set_zoom(1.0);
    println!("100%: visible {}", z100.view.stats.visible);
    g.bench_function("c_100pct_full", |b| b.iter(|| z100.frame()));

    let mut z100s = Rig::new(5000);
    z100s.set_zoom(1.0);
    z100s.view.selection = z100s.doc.shapes().take(200).map(|s| s.id).collect();
    g.bench_function("d_100pct_200_selected", |b| b.iter(|| z100s.frame()));
    g.finish();
}

criterion_group!(benches, bench_frames);
criterion_main!(benches);
