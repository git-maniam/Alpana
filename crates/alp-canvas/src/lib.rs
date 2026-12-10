//! The infinite canvas: pure geometry (camera, hit testing, snapping, resize, minimap) and the
//! egui widget built on it.

pub mod camera;
pub mod hit;
pub mod minimap;
pub mod resize;
pub mod snap;

mod paint;
mod view;

pub use view::{export_svg, CanvasColors, CanvasView, FrameStats, Tool};
