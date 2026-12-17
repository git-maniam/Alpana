//! Toolbar buttons with a small vector icon beside the label.
//!
//! Icons are painted with strokes in the current text colour, so they follow the theme and need
//! no font glyphs or image assets.

use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui};

use crate::theme::chrome::{focus_ring, Surface, ANIM_TIME};
use crate::theme::{Appearance, Role, Theme, CORNER_RADIUS};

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
    Redraw,
    Export,
    SidebarLeft,
    SidebarRight,
    Minimap,
    Grid,
    Problems,
    Sun,
    Moon,
    Auto,
    Search,
    Close,
    ChevronDown,
    ChevronRight,
    Check,
    Minus,
    Undo,
    Redo,
    Rectangle,
    Diamond,
    Arrow,
    Text,
    Plus,
    Folder,
}

const ICON: f32 = 16.0;
const GAP: f32 = 6.0;
/// Stroke width of every toolbar glyph.
const STROKE: f32 = 1.5;
/// Height of toolbar buttons.
const BUTTON_H: f32 = 28.0;
/// Width of an icon-only button.
const BUTTON_W: f32 = 30.0;

/// Points of a circular arc in the 0..1 icon box, angles in degrees (y grows downwards).
fn arc(cx: f32, cy: f32, radius: f32, from_deg: f32, to_deg: f32) -> Vec<(f32, f32)> {
    let steps = 16;
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let a = (from_deg + (to_deg - from_deg) * t).to_radians();
            (cx + radius * a.cos(), cy + radius * a.sin())
        })
        .collect()
}

/// Width and height of an [`icon_only`] button (the 30 x 28 hit area of the design).
pub const ICON_ONLY_SIZE: egui::Vec2 = egui::vec2(BUTTON_W, BUTTON_H);

/// A frameless icon button on a stone panel: [`icon_only_on`] with [`Surface::Panel`].
pub fn icon_only(ui: &mut Ui, icon: ToolIcon, tooltip: &str, selected: bool) -> Response {
    icon_only_on(ui, Surface::Panel, icon, tooltip, selected)
}

/// A frameless 30 x 28 icon button with a 16 px glyph on `surface`. The tooltip is shown on
/// hover and is the widget label.
///
/// Transparent at rest with a muted glyph; the glyph turns full strength and the surface's hover
/// fill fades in under the pointer, its pressed fill while pressed; a focus ring on keyboard
/// focus. `selected` (a toggle that is on) only strengthens the glyph: there is no accent and no
/// bindu on a toggle.
pub fn icon_only_on(
    ui: &mut Ui,
    surface: Surface,
    icon: ToolIcon,
    tooltip: &str,
    selected: bool,
) -> Response {
    icon_only_sized(ui, surface, icon, tooltip, selected, ICON_ONLY_SIZE, ICON)
}

/// Like [`icon_only_on`] with an explicit hit area and glyph size in points (the status bar uses
/// 24 x 20 and 14).
pub fn icon_only_sized(
    ui: &mut Ui,
    surface: Surface,
    icon: ToolIcon,
    tooltip: &str,
    selected: bool,
    hit: egui::Vec2,
    glyph: f32,
) -> Response {
    let theme = Theme::new(Appearance::from_egui(ui.ctx().theme()));
    let enabled = ui.is_enabled();
    let (rect, response) = ui.allocate_exact_size(hit, Sense::click());
    if ui.is_rect_visible(rect) {
        let hover = ui.ctx().animate_bool_with_time(
            response.id.with("hover"),
            response.hovered() && enabled,
            ANIM_TIME,
        );
        let pressed = response.is_pointer_button_down_on();
        paint_button_fill(ui, rect, surface, &theme, pressed, hover);
        let mut color = button_color(&theme, surface, selected, hover > 0.0);
        if selected && enabled && surface == Surface::Panel && !pressed {
            ui.painter().rect_filled(rect, 4.0, theme.accent_soft());
            color = theme.accent();
        }
        if !enabled {
            color = surface.muted(&theme).gamma_multiply(0.5);
        }
        let icon_rect = Rect::from_center_size(rect.center(), vec2(glyph, glyph));
        paint_icon(ui.painter(), icon, icon_rect, Stroke::new(STROKE, color));
        if response.has_focus() {
            focus_ring(ui.painter(), rect, &theme);
        }
    }
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, tooltip));
    response.on_hover_text(tooltip)
}

fn paint_button_fill(
    ui: &Ui,
    rect: Rect,
    surface: Surface,
    theme: &Theme,
    pressed: bool,
    hover: f32,
) {
    let radius = egui::CornerRadius::same(CORNER_RADIUS);
    if pressed {
        ui.painter()
            .rect_filled(rect, radius, surface.pressed_fill(theme));
    } else if hover > 0.0 {
        ui.painter().rect_filled(
            rect,
            radius,
            surface.hover_fill(theme).gamma_multiply(hover),
        );
    }
}

fn button_color(theme: &Theme, surface: Surface, selected: bool, hovered: bool) -> Color32 {
    if selected || hovered {
        surface.text(theme)
    } else {
        surface.muted(theme)
    }
}

/// A toolbar button with an icon and a label, on a stone panel: [`icon_button_on`] with
/// [`Surface::Panel`].
pub fn icon_button(ui: &mut Ui, icon: ToolIcon, label: &str, selected: bool) -> Response {
    icon_button_on(ui, Surface::Panel, icon, label, selected)
}

/// A 28 pt high button with a 16 px glyph and a body-size label on `surface`. `selected` only
/// strengthens the colour, like [`icon_only_on`].
pub fn icon_button_on(
    ui: &mut Ui,
    surface: Surface,
    icon: ToolIcon,
    label: &str,
    selected: bool,
) -> Response {
    let galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        crate::theme::font(ui.ctx(), Role::Body),
        Color32::PLACEHOLDER,
    );
    let pad = ui.spacing().button_padding;
    let size = vec2(pad.x * 2.0 + ICON + GAP + galley.size().x, BUTTON_H);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let theme = Theme::new(Appearance::from_egui(ui.ctx().theme()));
        let hover = ui.ctx().animate_bool_with_time(
            response.id.with("hover"),
            response.hovered() && ui.is_enabled(),
            ANIM_TIME,
        );
        let pressed = response.is_pointer_button_down_on();
        paint_button_fill(ui, rect, surface, &theme, pressed, hover);
        if response.has_focus() {
            focus_ring(ui.painter(), rect, &theme);
        }
        let color = if !ui.is_enabled() {
            surface.muted(&theme).gamma_multiply(0.5)
        } else {
            button_color(&theme, surface, selected, hover > 0.0)
        };
        let icon_rect = Rect::from_center_size(
            pos2(rect.left() + pad.x + ICON / 2.0, rect.center().y),
            vec2(ICON, ICON),
        );
        paint_icon(ui.painter(), icon, icon_rect, Stroke::new(STROKE, color));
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

/// Paints `icon` with strokes of `stroke` inside `r` (a square works best).
pub fn paint_icon(p: &Painter, icon: ToolIcon, r: Rect, s: Stroke) {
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
    let dot = |c: Pos2| {
        p.circle_filled(c, (s.width * 0.75).max(0.9), s.color);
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
            // A magnifier with a dot at its centre: 100 % zoom.
            p.circle_stroke(at(0.42, 0.42), r.width() * 0.4, s);
            line(at(0.7, 0.7), at(1.0, 1.0));
            dot(at(0.42, 0.42));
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
        ToolIcon::Redraw => {
            // A circular arrow.
            let pts: Vec<_> = arc(0.5, 0.5, 0.45, -60.0, 240.0)
                .into_iter()
                .map(|(x, y)| at(x, y))
                .collect();
            poly(&pts, false);
            poly(&[at(0.78, 0.0), at(0.95, 0.28), at(0.62, 0.28)], false);
        }
        ToolIcon::Export => {
            poly(
                &[at(0.0, 0.55), at(0.0, 1.0), at(1.0, 1.0), at(1.0, 0.55)],
                false,
            );
            line(at(0.5, 0.7), at(0.5, 0.0));
            poly(&[at(0.25, 0.25), at(0.5, 0.0), at(0.75, 0.25)], false);
        }
        ToolIcon::SidebarLeft | ToolIcon::SidebarRight => {
            boxr(0.0, 0.1, 1.0, 0.9);
            let x = if icon == ToolIcon::SidebarLeft {
                0.38
            } else {
                0.62
            };
            line(at(x, 0.1), at(x, 0.9));
        }
        ToolIcon::Minimap => {
            boxr(0.0, 0.1, 1.0, 0.9);
            boxr(0.18, 0.3, 0.6, 0.7);
            dot(at(0.8, 0.3));
        }
        ToolIcon::Grid => {
            for x in [0.15, 0.5, 0.85] {
                for y in [0.15, 0.5, 0.85] {
                    dot(at(x, y));
                }
            }
        }
        ToolIcon::Problems => {
            poly(&[at(0.5, 0.05), at(1.0, 0.92), at(0.0, 0.92)], true);
            line(at(0.5, 0.38), at(0.5, 0.64));
            dot(at(0.5, 0.78));
        }
        ToolIcon::Sun => {
            p.circle_stroke(at(0.5, 0.5), 0.22 * r.width(), s);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let (sn, cs) = a.sin_cos();
                line(
                    at(0.5 + 0.36 * cs, 0.5 + 0.36 * sn),
                    at(0.5 + 0.5 * cs, 0.5 + 0.5 * sn),
                );
            }
        }
        ToolIcon::Moon => {
            // Outer arc around (0.5, 0.5), then the inner arc around (0.72, 0.32) back.
            let mut pts = arc(0.5, 0.5, 0.45, 12.0, 270.0);
            let mut inner = arc(0.72, 0.32, 0.35, 51.0, 231.0);
            inner.reverse();
            pts.extend(inner);
            let pts: Vec<Pos2> = pts.into_iter().map(|(x, y)| at(x, y)).collect();
            poly(&pts, true);
        }
        ToolIcon::Auto => {
            p.circle_stroke(at(0.5, 0.5), 0.45 * r.width(), s);
            let half: Vec<Pos2> = arc(0.5, 0.5, 0.45, 90.0, 270.0)
                .into_iter()
                .map(|(x, y)| at(x, y))
                .collect();
            p.add(Shape::convex_polygon(half, s.color, Stroke::NONE));
        }
        ToolIcon::Search => {
            p.circle_stroke(at(0.42, 0.42), 0.32 * r.width(), s);
            line(at(0.65, 0.65), at(0.95, 0.95));
        }
        ToolIcon::Close => {
            line(at(0.15, 0.15), at(0.85, 0.85));
            line(at(0.85, 0.15), at(0.15, 0.85));
        }
        ToolIcon::ChevronDown => poly(&[at(0.15, 0.35), at(0.5, 0.7), at(0.85, 0.35)], false),
        ToolIcon::ChevronRight => poly(&[at(0.35, 0.15), at(0.7, 0.5), at(0.35, 0.85)], false),
        ToolIcon::Check => poly(&[at(0.1, 0.55), at(0.38, 0.82), at(0.92, 0.2)], false),
        ToolIcon::Minus => {
            line(at(0.1, 0.5), at(0.9, 0.5));
        }
        ToolIcon::Undo | ToolIcon::Redo => {
            let pt = |x: f32, y| at(if icon == ToolIcon::Undo { x } else { 1.0 - x }, y);
            poly(&[pt(0.34, 0.1), pt(0.08, 0.36), pt(0.34, 0.62)], false);
            poly(
                &[
                    pt(0.08, 0.36),
                    pt(0.68, 0.36),
                    pt(0.84, 0.42),
                    pt(0.92, 0.58),
                    pt(0.88, 0.75),
                    pt(0.72, 0.86),
                    pt(0.37, 0.86),
                ],
                false,
            );
        }
        ToolIcon::Rectangle => boxr(0.06, 0.12, 0.94, 0.88),
        ToolIcon::Diamond => poly(
            &[at(0.5, 0.04), at(0.96, 0.5), at(0.5, 0.96), at(0.04, 0.5)],
            true,
        ),
        ToolIcon::Arrow => {
            line(at(0.12, 0.88), at(0.86, 0.14));
            poly(&[at(0.34, 0.14), at(0.86, 0.14), at(0.86, 0.66)], false);
        }
        ToolIcon::Text => {
            poly(
                &[at(0.12, 0.3), at(0.12, 0.1), at(0.88, 0.1), at(0.88, 0.3)],
                false,
            );
            line(at(0.5, 0.1), at(0.5, 0.9));
            line(at(0.3, 0.9), at(0.7, 0.9));
        }
        ToolIcon::Plus => {
            line(at(0.5, 0.1), at(0.5, 0.9));
            line(at(0.1, 0.5), at(0.9, 0.5));
        }
        ToolIcon::Folder => poly(
            &[
                at(0.0, 0.2),
                at(0.38, 0.2),
                at(0.5, 0.32),
                at(1.0, 0.32),
                at(1.0, 0.9),
                at(0.0, 0.9),
            ],
            true,
        ),
    }
}
