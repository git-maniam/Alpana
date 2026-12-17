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
mod names;
pub mod quickadd;
pub mod resize;
pub mod snap;

mod demo_source;
mod icons;
mod measure;
mod paint;
mod source;
mod view;

pub use demo_source::DemoSource;
pub use icons::paint_icon_rect;
pub use measure::EguiMeasurer;
pub use names::name_widget;
pub use paint::{fit_camera, paint_scene, paint_scene_min_text, render_scene_rgba, scene_extent};
pub use source::{
    ArmedEdge, CanvasAction, CanvasElement, CanvasSource, EdgeEnd, ElementClass, PaletteDragPayload,
};
pub use view::{export_svg, CanvasColors, CanvasView, FrameStats, Tool};

static REDUCE_MOTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Tells the canvas that the user asked the system to reduce motion (macOS "Reduce motion"). The
/// shell sets it at startup and when the setting changes; animations then jump to their end.
pub fn set_reduce_motion(on: bool) {
    REDUCE_MOTION.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// True when animations should be skipped; see [`set_reduce_motion`]. Defaults to false.
pub fn reduce_motion() -> bool {
    REDUCE_MOTION.load(std::sync::atomic::Ordering::Relaxed)
}

/// Name of the font family the app registers for diagram text (Trebuchet MS), kept apart from
/// the system UI font used by the chrome (spec F.7).
pub const DIAGRAM_FONT: &str = "alp-diagram";
/// Font family registered for bold diagram labels.
pub const DIAGRAM_FONT_BOLD: &str = "alp-diagram-bold";

/// Font family registered for the `handDrawn` look (a hand-written system font, when one exists).
pub const DIAGRAM_FONT_HAND: &str = "alp-diagram-hand";

static HAND_LOOK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Tells the canvas whether the diagram on screen uses the `handDrawn` look; its text then uses
/// [`DIAGRAM_FONT_HAND`] (painting and measuring alike) when the app registered it.
pub fn set_hand_look(on: bool) {
    HAND_LOOK.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether diagram text uses the hand-written family: the look asks for it and it is registered.
pub fn use_hand_font(hand_look: bool, registered: bool) -> bool {
    hand_look && registered
}

/// The font for diagram text at `px`: the [`DIAGRAM_FONT_HAND`] family under the `handDrawn`
/// look, else the [`DIAGRAM_FONT`] family when the app has registered it, otherwise the
/// proportional family (tests and any app that loads no fonts).
pub fn diagram_font(ctx: &egui::Context, px: f32) -> egui::FontId {
    let hand = egui::FontFamily::Name(DIAGRAM_FONT_HAND.into());
    let hand_registered = ctx.fonts(|f| f.families().contains(&hand));
    if use_hand_font(
        HAND_LOOK.load(std::sync::atomic::Ordering::Relaxed),
        hand_registered,
    ) {
        return egui::FontId::new(px, hand);
    }
    let family = egui::FontFamily::Name(DIAGRAM_FONT.into());
    let registered = ctx.fonts(|f| f.families().contains(&family));
    if registered {
        egui::FontId::new(px, family)
    } else {
        egui::FontId::proportional(px)
    }
}

/// Select the registered bold diagram face, falling back to the regular face if unavailable.
pub fn diagram_font_weight(ctx: &egui::Context, px: f32, bold: bool) -> egui::FontId {
    let family = egui::FontFamily::Name(DIAGRAM_FONT_BOLD.into());
    if bold && ctx.fonts(|f| f.families().contains(&family)) {
        egui::FontId::new(px, family)
    } else {
        diagram_font(ctx, px)
    }
}

#[cfg(test)]
mod hand_font_tests {
    #[test]
    fn hand_font_needs_the_look_and_a_registered_face() {
        assert!(super::use_hand_font(true, true));
        assert!(!super::use_hand_font(true, false));
        assert!(!super::use_hand_font(false, true));
    }
}

#[cfg(test)]
mod motion_tests {
    #[test]
    fn reduce_motion_round_trips() {
        assert!(!super::reduce_motion());
        super::set_reduce_motion(true);
        assert!(super::reduce_motion());
        super::set_reduce_motion(false);
        assert!(!super::reduce_motion());
    }
}

#[cfg(test)]
mod font_tests {
    use super::*;

    #[test]
    fn falls_back_to_proportional_without_the_family() {
        let ctx = egui::Context::default();
        let f = diagram_font(&ctx, 14.0);
        assert_eq!(f.family, egui::FontFamily::Proportional);
        assert_eq!(f.size, 14.0);
    }

    #[test]
    fn uses_the_registered_family() {
        let ctx = egui::Context::default();
        let mut defs = egui::FontDefinitions::default();
        defs.families.insert(
            egui::FontFamily::Name(DIAGRAM_FONT.into()),
            vec!["Hack".into()],
        );
        ctx.set_fonts(defs);
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        let f = diagram_font(&ctx, 12.0);
        assert_eq!(f.family, egui::FontFamily::Name(DIAGRAM_FONT.into()));
    }

    #[test]
    fn bold_face_is_used_only_when_registered_and_requested() {
        let ctx = egui::Context::default();
        let mut defs = egui::FontDefinitions::default();
        defs.families.insert(
            egui::FontFamily::Name(DIAGRAM_FONT_BOLD.into()),
            vec!["Hack".into()],
        );
        ctx.set_fonts(defs);
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
        assert_eq!(
            diagram_font_weight(&ctx, 14.0, true).family,
            egui::FontFamily::Name(DIAGRAM_FONT_BOLD.into())
        );
        assert_eq!(
            diagram_font_weight(&ctx, 14.0, false).family,
            egui::FontFamily::Proportional
        );
    }
}
