//! Shared chrome helpers: frames, section headers, dividers, segmented controls, pills, empty
//! states and the focus ring. Every colour comes from a [`Theme`]; every size from the scales in
//! [`super`].

use egui::{
    vec2, Align, Color32, CornerRadius, Frame, Layout, Margin, Painter, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetText,
};

use super::{Theme, BODY_SIZE, CORNER_RADIUS, RADIUS_SM, S1, S2, S3, S4, S5, SMALL_SIZE};
use crate::toolbar::{paint_icon, ToolIcon};

/// Width of an icon-only segment in [`segmented`].
const SEGMENT_ICON_W: f32 = 28.0;
/// Height of every segment in [`segmented`].
const SEGMENT_H: f32 = 24.0;
const ICON_PX: f32 = 14.0;
const ICON_GAP: f32 = 5.0;

/// Frame for side panels and docks: `panel_bg`, 12 x 8 pt margin, no stroke.
pub fn panel_frame(theme: &Theme) -> Frame {
    Frame::new()
        .fill(theme.panel_bg())
        .inner_margin(Margin::symmetric(S5 as i8, S4 as i8))
}

/// Frame for the toolbar and status bar: `panel_bg_alt`, 12 x 6 pt margin, no stroke.
pub fn bar_frame(theme: &Theme) -> Frame {
    Frame::new()
        .fill(theme.panel_bg_alt())
        .inner_margin(Margin::symmetric(S5 as i8, S3 as i8))
}

/// Raised card: `card_bg`, 6 pt radius, 8 pt margin. Hovered cards get a strong border; selected
/// cards get a 1.5 pt accent border over an `accent_soft` wash.
pub fn card_frame(theme: &Theme, selected: bool, hovered: bool) -> Frame {
    let (fill, stroke) = if selected {
        (
            theme.card_bg().blend(theme.accent_soft()),
            Stroke::new(1.5, theme.accent()),
        )
    } else if hovered {
        (theme.card_bg(), Stroke::new(1.0, theme.border_strong()))
    } else {
        (theme.card_bg(), Stroke::new(1.0, theme.border()))
    };
    Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(CORNER_RADIUS))
        .inner_margin(Margin::same(S4 as i8))
}

/// Section heading: SMALL, strong, `text_secondary`. With `upper` the text is upper-cased;
/// otherwise the label text is exactly `text`.
pub fn section_header(ui: &mut Ui, theme: &Theme, text: &str, upper: bool) -> Response {
    let shown = if upper {
        text.to_uppercase()
    } else {
        text.to_owned()
    };
    ui.label(
        RichText::new(shown)
            .size(SMALL_SIZE)
            .strong()
            .extra_letter_spacing(if upper { 0.6 } else { 0.0 })
            .color(theme.text_secondary()),
    )
}

/// One pixel horizontal rule across the available width, in `separator`.
pub fn hairline(ui: &mut Ui, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::empty());
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, 0.0, theme.separator());
    }
}

/// One pixel vertical rule of height `h`, in `separator`, for horizontal bars.
pub fn vdivider(ui: &mut Ui, theme: &Theme, h: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, h), Sense::empty());
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, 0.0, theme.separator());
    }
}

/// Segmented control. `items` are `(icon, label)`; with `icon_only` the label becomes the
/// tooltip and widget name. Returns the index of a segment clicked this frame (also when it was
/// already selected). One button widget per segment, labelled with its label text.
pub fn segmented(
    ui: &mut Ui,
    theme: &Theme,
    id: impl std::hash::Hash + std::fmt::Debug,
    items: &[(Option<ToolIcon>, &str)],
    selected: usize,
    icon_only: bool,
) -> Option<usize> {
    let mut clicked = None;
    ui.push_id(id, |ui| {
        let enabled = ui.is_enabled();
        let galleys: Vec<_> = items
            .iter()
            .map(|(icon, label)| {
                let show_text = !icon_only || icon.is_none();
                show_text.then(|| {
                    WidgetText::from(*label).into_galley(
                        ui,
                        Some(egui::TextWrapMode::Extend),
                        f32::INFINITY,
                        egui::TextStyle::Button,
                    )
                })
            })
            .collect();
        let track_shape = ui.painter().add(egui::Shape::Noop);
        let mut track: Option<Rect> = None;
        let prev_spacing = ui.spacing().item_spacing.x;
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.horizontal(|ui| {
            for (i, ((icon, label), galley)) in items.iter().zip(galleys).enumerate() {
                let text_w = galley.as_ref().map_or(0.0, |g| g.size().x);
                let icon_w = if icon.is_some() { ICON_PX } else { 0.0 };
                let gap = if icon.is_some() && galley.is_some() {
                    ICON_GAP
                } else {
                    0.0
                };
                let w = if galley.is_none() {
                    SEGMENT_ICON_W
                } else {
                    S4 * 2.0 + icon_w + gap + text_w
                };
                let (rect, resp) = ui.allocate_exact_size(vec2(w, SEGMENT_H), Sense::click());
                track = Some(track.map_or(rect, |t| t.union(rect)));
                let is_sel = i == selected;
                if ui.is_rect_visible(rect) {
                    paint_segment(ui, theme, rect, &resp, is_sel, enabled);
                    let color = segment_color(theme, is_sel, enabled);
                    let mut x = rect.center().x - (icon_w + gap + text_w) / 2.0;
                    if let Some(icon) = icon {
                        let ir = Rect::from_min_size(
                            egui::pos2(x, rect.center().y - ICON_PX / 2.0),
                            vec2(ICON_PX, ICON_PX),
                        );
                        paint_icon(ui.painter(), *icon, ir, Stroke::new(1.4, color));
                        x += ICON_PX + gap;
                    }
                    if let Some(g) = galley {
                        let text_color = if enabled { theme.text_primary() } else { color };
                        let pos = egui::pos2(x, rect.center().y - g.size().y / 2.0);
                        ui.painter().galley(pos, g, text_color);
                    }
                    if resp.has_focus() {
                        focus_ring(ui.painter(), rect, theme);
                    }
                }
                resp.widget_info(|| {
                    WidgetInfo::selected(egui::Role::Button, enabled, is_sel, *label)
                });
                let resp = if icon_only {
                    resp.on_hover_text(*label)
                } else {
                    resp
                };
                if resp.clicked() {
                    clicked = Some(i);
                }
            }
        });
        ui.spacing_mut().item_spacing.x = prev_spacing;
        if let Some(t) = track {
            ui.painter().set(
                track_shape,
                egui::epaint::RectShape::new(
                    t.expand(1.5),
                    CornerRadius::same(CORNER_RADIUS),
                    theme.control_bg(),
                    Stroke::new(1.0, theme.border()),
                    StrokeKind::Inside,
                ),
            );
        }
    });
    clicked
}

fn segment_color(theme: &Theme, selected: bool, enabled: bool) -> Color32 {
    if !enabled {
        theme.text_secondary().gamma_multiply(0.5)
    } else if selected {
        theme.accent()
    } else {
        theme.text_primary()
    }
}

fn paint_segment(ui: &Ui, theme: &Theme, rect: Rect, resp: &Response, selected: bool, on: bool) {
    let fill = if resp.is_pointer_button_down_on() {
        Some(theme.control_active())
    } else if resp.hovered() && on {
        Some(theme.control_hover())
    } else if selected {
        Some(theme.accent_soft())
    } else {
        None
    };
    if let Some(fill) = fill {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_SM), fill);
    }
}

/// Small rounded badge. Text is SMALL; `fg` on `bg`. One label widget with exactly `text`.
pub fn pill(ui: &mut Ui, _theme: &Theme, text: &str, fg: Color32, bg: Color32) -> Response {
    let galley = WidgetText::from(RichText::new(text).size(SMALL_SIZE)).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Small,
    );
    let pad = vec2(S3, S1);
    let size = galley.size() + pad * 2.0;
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, CornerRadius::same((size.y / 2.0) as u8), bg);
        ui.painter().galley(rect.min + pad, galley, fg);
    }
    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), text));
    resp
}

/// Centred placeholder: a muted icon, a title label and an optional detail line.
pub fn empty_state(ui: &mut Ui, theme: &Theme, icon: ToolIcon, title: &str, detail: &str) {
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.add_space(S5);
        let (rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::empty());
        if ui.is_rect_visible(rect) {
            let color = theme.text_secondary().gamma_multiply(0.7);
            paint_icon(ui.painter(), icon, rect.shrink(S1), Stroke::new(1.6, color));
        }
        ui.add_space(S2);
        ui.label(
            RichText::new(title)
                .size(BODY_SIZE)
                .strong()
                .color(theme.text_primary()),
        );
        if !detail.is_empty() {
            ui.label(
                RichText::new(detail)
                    .size(SMALL_SIZE)
                    .color(theme.text_secondary()),
            );
        }
        ui.add_space(S5);
    });
}

/// Keyboard focus indicator: a soft halo just outside `rect` and a 1.5 pt accent line inside.
pub fn focus_ring(painter: &Painter, rect: Rect, theme: &Theme) {
    let r = CornerRadius::same(RADIUS_SM);
    painter.rect_stroke(
        rect.expand(1.0),
        r,
        Stroke::new(3.0, theme.focus_halo()),
        StrokeKind::Outside,
    );
    painter.rect_stroke(
        rect,
        r,
        Stroke::new(1.5, theme.accent()),
        StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Appearance;
    use crate::toolbar::icon_only;
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    fn theme() -> Theme {
        Theme::new(Appearance::Light)
    }

    fn harness<S: 'static>(
        state: S,
        mut f: impl FnMut(&mut Ui, &mut S) + 'static,
    ) -> Harness<'static, S> {
        Harness::builder()
            .with_size(vec2(400.0, 300.0))
            .allow_missing_glyphs()
            .build_ui_state(
                move |ui, s: &mut S| {
                    ui.set_style(theme().style());
                    f(ui, s);
                },
                state,
            )
    }

    #[test]
    fn segmented_has_one_labelled_button_per_segment_and_reports_clicks() {
        let items = [
            (Some(ToolIcon::Canvas), "Canvas"),
            (Some(ToolIcon::Code), "Code"),
        ];
        let mut h = harness(0usize, move |ui, sel: &mut usize| {
            if let Some(i) = segmented(ui, &theme(), "tabs", &items, *sel, false) {
                *sel = i;
            }
        });
        h.run();
        assert_eq!(h.get_all_by_label("Canvas").count(), 1);
        h.get_by_label("Code").click();
        h.run();
        assert_eq!(*h.state(), 1);
    }

    #[test]
    fn icon_only_segments_are_named_by_their_tooltip_text() {
        let items = [
            (Some(ToolIcon::Select), "Select (V)"),
            (Some(ToolIcon::Hand), "Hand (H)"),
        ];
        let mut h = harness(0usize, move |ui, sel: &mut usize| {
            if let Some(i) = segmented(ui, &theme(), "tools", &items, *sel, true) {
                *sel = i;
            }
        });
        h.run();
        h.get_by_label("Hand (H)").click();
        h.run();
        assert_eq!(*h.state(), 1);
        assert_eq!(h.get_all_by_label("Select (V)").count(), 1);
    }

    #[test]
    fn section_header_emits_exact_text_and_optional_uppercase() {
        let mut h = harness((), |ui, ()| {
            section_header(ui, &theme(), "Appearance", false);
            section_header(ui, &theme(), "Recent", true);
        });
        h.run();
        assert!(h.query_by_label("Appearance").is_some());
        assert!(h.query_by_label("RECENT").is_some());
    }

    #[test]
    fn pill_and_empty_state_expose_real_labels() {
        let mut h = harness((), |ui, ()| {
            let t = theme();
            pill(ui, &t, "Beta", t.text_primary(), t.accent_soft());
            empty_state(ui, &t, ToolIcon::Check, "No problems", "All clear.");
            hairline(ui, &t);
            vdivider(ui, &t, 16.0);
        });
        h.run();
        assert!(h.query_by_label("Beta").is_some());
        assert!(h.query_by_label("No problems").is_some());
        assert!(h.query_by_label("All clear.").is_some());
    }

    #[test]
    fn icon_only_is_a_button_named_by_its_tooltip() {
        let mut h = harness(0u32, |ui, n: &mut u32| {
            if icon_only(ui, ToolIcon::Fit, "Zoom to Fit", false).clicked() {
                *n += 1;
            }
        });
        h.run();
        h.get_by_label("Zoom to Fit").click();
        h.run();
        assert_eq!(*h.state(), 1);
    }

    #[test]
    fn every_icon_paints_in_both_appearances() {
        use ToolIcon::*;
        let all = [
            Canvas,
            Code,
            Select,
            Hand,
            Fit,
            ActualSize,
            Arrange,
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
            Plus,
            Folder,
        ];
        for appearance in [Appearance::Light, Appearance::Dark] {
            let mut h = harness((), move |ui, ()| {
                let t = Theme::new(appearance);
                ui.horizontal_wrapped(|ui| {
                    for icon in all {
                        let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::empty());
                        paint_icon(ui.painter(), icon, r, Stroke::new(1.4, t.text_primary()));
                    }
                });
            });
            h.run();
        }
    }

    #[test]
    fn card_frame_states_use_theme_strokes() {
        let t = theme();
        let rest = card_frame(&t, false, false);
        let hover = card_frame(&t, false, true);
        let sel = card_frame(&t, true, false);
        assert_eq!(rest.stroke.color, t.border());
        assert_eq!(hover.stroke.color, t.border_strong());
        assert_eq!(sel.stroke.color, t.accent());
        assert_eq!(sel.stroke.width, 1.5);
        assert_eq!(rest.fill, t.card_bg());
    }

    #[test]
    fn bars_and_panels_use_spec_fills_and_margins() {
        let t = theme();
        let bar = bar_frame(&t);
        assert_eq!(bar.fill, t.panel_bg_alt());
        assert_eq!(bar.inner_margin, Margin::symmetric(12, 6));
        assert_eq!(panel_frame(&t).fill, t.panel_bg());
    }
}
