//! Toolbar buttons with a small vector icon beside the label.
//!
//! Icons are painted with strokes in the current text colour, so they follow the theme and need
//! no font glyphs or image assets.

use egui::{pos2, vec2, Color32, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, WidgetText};

/// The icons the toolbar uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolIcon {
    Canvas,
    Code,
    Select,
    Hand,
    Fit,
    ActualSize,
    Arrange,
    Export,
}

const ICON: f32 = 14.0;
const GAP: f32 = 5.0;

/// A toolbar button with an icon. `selected` draws it as the active tab or tool.
pub fn icon_button(ui: &mut Ui, icon: ToolIcon, label: &str, selected: bool) -> Response {
    let galley = WidgetText::from(label).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Button,
    );
    let pad = ui.spacing().button_padding;
    let size = vec2(
        pad.x * 2.0 + ICON + GAP + galley.size().x,
        (pad.y * 2.0 + galley.size().y).max(ui.spacing().interact_size.y),
    );
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact_selectable(&response, selected);
        if selected || response.hovered() || response.has_focus() {
            ui.painter().rect(
                rect,
                visuals.corner_radius,
                visuals.weak_bg_fill,
                visuals.bg_stroke,
                egui::StrokeKind::Inside,
            );
        }
        let color = visuals.text_color();
        let icon_rect = Rect::from_center_size(
            pos2(rect.left() + pad.x + ICON / 2.0, rect.center().y),
            vec2(ICON, ICON),
        );
        paint_icon(ui, icon, icon_rect, Stroke::new(1.4, color));
        let text_pos = pos2(
            icon_rect.right() + GAP,
            rect.center().y - galley.size().y / 2.0,
        );
        ui.painter().galley(text_pos, galley, color);
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, label)
    });
    response
}

fn paint_icon(ui: &Ui, icon: ToolIcon, r: Rect, s: Stroke) {
    let p = ui.painter();
    // Points in a 0..1 box mapped onto `r`.
    let at = |x: f32, y: f32| -> Pos2 { pos2(r.left() + x * r.width(), r.top() + y * r.height()) };
    let line = |a: Pos2, b: Pos2| p.line_segment([a, b], s);
    let poly = |pts: &[Pos2], closed: bool| {
        p.add(Shape::Path(egui::epaint::PathShape {
            points: pts.to_vec(),
            closed,
            fill: Color32::TRANSPARENT,
            stroke: s.into(),
        }));
    };
    let boxr = |x0: f32, y0: f32, x1: f32, y1: f32| {
        p.rect_stroke(
            Rect::from_min_max(at(x0, y0), at(x1, y1)),
            1.5,
            s,
            egui::StrokeKind::Inside,
        );
    };
    match icon {
        ToolIcon::Canvas => {
            // Two nodes joined by an edge.
            boxr(0.0, 0.05, 0.45, 0.4);
            boxr(0.55, 0.6, 1.0, 0.95);
            poly(&[at(0.22, 0.4), at(0.22, 0.78), at(0.55, 0.78)], false);
        }
        ToolIcon::Code => {
            poly(&[at(0.3, 0.15), at(0.0, 0.5), at(0.3, 0.85)], false);
            poly(&[at(0.7, 0.15), at(1.0, 0.5), at(0.7, 0.85)], false);
            line(at(0.58, 0.1), at(0.42, 0.9));
        }
        ToolIcon::Select => {
            let pts = [
                at(0.15, 0.05),
                at(0.15, 0.85),
                at(0.37, 0.65),
                at(0.55, 1.0),
                at(0.7, 0.92),
                at(0.52, 0.58),
                at(0.82, 0.55),
            ];
            poly(&pts, true);
        }
        ToolIcon::Hand => {
            // Palm with four fingers.
            poly(
                &[at(0.2, 0.55), at(0.2, 0.95), at(0.8, 0.95), at(0.8, 0.5)],
                false,
            );
            for (i, x) in [0.2, 0.4, 0.6, 0.8].into_iter().enumerate() {
                let top = if i == 0 || i == 3 { 0.3 } else { 0.05 };
                line(at(x, 0.55), at(x, top));
            }
            line(at(0.2, 0.55), at(0.0, 0.4));
        }
        ToolIcon::Fit => {
            for (cx, cy, dx, dy) in [
                (0.0, 0.0, 1.0, 1.0),
                (1.0, 0.0, -1.0, 1.0),
                (0.0, 1.0, 1.0, -1.0),
                (1.0, 1.0, -1.0, -1.0),
            ] {
                poly(
                    &[at(cx + dx * 0.35, cy), at(cx, cy), at(cx, cy + dy * 0.35)],
                    false,
                );
            }
            boxr(0.3, 0.3, 0.7, 0.7);
        }
        ToolIcon::ActualSize => {
            // A "1" with a base: 1:1 scale.
            poly(&[at(0.3, 0.3), at(0.5, 0.1), at(0.5, 0.9)], false);
            line(at(0.3, 0.9), at(0.7, 0.9));
        }
        ToolIcon::Arrange => {
            boxr(0.3, 0.0, 0.7, 0.28);
            boxr(0.0, 0.72, 0.4, 1.0);
            boxr(0.6, 0.72, 1.0, 1.0);
            poly(
                &[at(0.2, 0.72), at(0.2, 0.5), at(0.8, 0.5), at(0.8, 0.72)],
                false,
            );
            line(at(0.5, 0.28), at(0.5, 0.5));
        }
        ToolIcon::Export => {
            poly(
                &[at(0.0, 0.55), at(0.0, 1.0), at(1.0, 1.0), at(1.0, 0.55)],
                false,
            );
            line(at(0.5, 0.7), at(0.5, 0.0));
            poly(&[at(0.25, 0.25), at(0.5, 0.0), at(0.75, 0.25)], false);
        }
    }
}
