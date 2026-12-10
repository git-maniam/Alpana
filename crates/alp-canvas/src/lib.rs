//! The infinite canvas: pure geometry (camera, hit testing, snapping, resize, minimap, edge and
//! handle geometry) and the egui widget built on it.
//!
//! The widget ([`CanvasView`]) draws any diagram that implements [`CanvasSource`] and answers
//! every gesture with [`CanvasAction`]s; it never changes the document itself.

pub mod camera;
pub mod edge;
pub mod handles;
pub mod hit;
pub mod minimap;
pub mod quickadd;
pub mod resize;
pub mod snap;

mod demo_source;
mod measure;
mod paint;
mod source;
mod view;

pub use demo_source::DemoSource;
pub use measure::EguiMeasurer;
pub use paint::paint_scene;
pub use source::{
    CanvasAction, CanvasElement, CanvasSource, EdgeEnd, ElementClass, PaletteDragPayload,
};
pub use view::{export_svg, CanvasColors, CanvasView, FrameStats, Tool};
