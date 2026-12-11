//! Shared chrome helpers: frames, section headers, dividers, segmented controls, pills, empty
//! states and the focus ring. Every colour comes from a [`Theme`]; every size from the scales in
//! [`super`].

use egui::{
    vec2, Align, Color32, CornerRadius, Frame, Layout, Margin, Painter, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetText,
};

use super::{Theme, BODY_SIZE, CORNER_RADIUS, RADIUS_LG, S1, S2, S3, S4, S5, S6, SMALL_SIZE};
use crate::toolbar::{paint_icon, ToolIcon};

/// Width of an icon-only segment in [`segmented`].
const SEGMENT_ICON_W: f32 = 32.0;
/// Height of every segment in [`segmented`]; the recessed track adds 2 pt on each side (32 pt).
const SEGMENT_H: f32 = 28.0;
/// Inset of the thumb inside the track.
const TRACK_PAD: f32 = 2.0;
const ICON_PX: f32 = 16.0;
const ICON_GAP: f32 = 6.0;
/// Seconds of the hover and selection transitions.
pub const ANIM_TIME: f32 = 0.12;

/// Frame for docks: `panel_bg`, 16 x 8 pt margin, no stroke.
pub fn panel_frame(theme: &Theme) -> Frame {
    Frame::new()
        .fill(theme.panel_bg())
        .inner_margin(Margin::symmetric(S6 as i8, S4 as i8))
}

/// Frame for the toolbar and status bar: `panel_bg` (the app background), 16 x 8 pt margin, no
/// stroke. Bars are separated from the canvas by tone alone.
pub fn bar_frame(theme: &Theme) -> Frame {
    Frame::new()
        .fill(theme.panel_bg())
        .inner_margin(Margin::symmetric(S6 as i8, S4 as i8))
}

/// Transparent frame for a side or bottom panel that hosts a floating card: it only keeps the
/// 8 pt gutter between the card and the window edges.
pub fn gutter_frame() -> Frame {
    Frame::NONE.inner_margin(Margin::same(S4 as i8))
}

/// The surface of a floating panel: `card_bg`, 12 pt radius, 12 pt padding, soft shadow.
pub fn floating_card_frame(theme: &Theme) -> Frame {
    Frame::new()
        .fill(theme.card_bg())
        .corner_radius(CornerRadius::same(RADIUS_LG))
        .inner_margin(Margin::same(S5 as i8))
        .shadow(theme.shadow(2))
}

/// Shows `add_contents` on a floating card that fills the rest of the panel it sits in. Use it
/// inside a panel whose frame is [`gutter_frame`].
pub fn floating_card<R>(ui: &mut Ui, theme: &Theme, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    floating_card_frame(theme)
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            add_contents(ui)
        })
        .inner
}

/// Raised card: `card_bg`, 12 pt radius, 8 pt margin and a soft shadow that grows when hovered.
/// Selected cards get a 1.5 pt accent border over an `accent_soft` wash. Resting cards have no
/// border.
pub fn card_frame(theme: &Theme, selected: bool, hovered: bool) -> Frame {
    let (fill, stroke) = if selected {
        (
            theme.card_bg().blend(theme.accent_soft()),
            Stroke::new(1.5, theme.accent()),
        )
    } else {
        (theme.card_bg(), Stroke::NONE)
    };
    Frame::new()
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(RADIUS_LG))
        .inner_margin(Margin::same(S4 as i8))
        .shadow(theme.shadow(if hovered { 3 } else { 1 }))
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

/// A quiet vertical rule of height `h` in `separator`, with 6 pt of air on each side, for
/// horizontal bars.
pub fn vdivider(ui: &mut Ui, theme: &Theme, h: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(13.0, h), Sense::empty());
    if ui.is_rect_visible(rect) {
        let x = rect.center().x;
        ui.painter().line_segment(
            [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
            Stroke::new(1.0, theme.separator()),
        );
    }
}

/// Segmented control in the iOS/macOS style: a recessed rounded track with a raised rounded
/// thumb under the selected segment (it slides when the selection changes). `items` are
/// `(icon, label)`; with `icon_only` the label becomes the tooltip and widget name. Returns the
/// index of a segment clicked this frame (also when it was already selected). One button widget
/// per segment, labelled with its label text.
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
                    WidgetText::from(RichText::new(*label).size(BODY_SIZE)).into_galley(
                        ui,
                        Some(egui::TextWrapMode::Extend),
                        f32::INFINITY,
                        egui::TextStyle::Button,
                    )
                })
            })
            .collect();
        let track_shape = ui.painter().add(egui::Shape::Noop);
        let thumb_shape = ui.painter().add(egui::Shape::Noop);
        let mut track: Option<Rect> = None;
        let mut rects: Vec<Rect> = Vec::with_capacity(items.len());
        let prev_spacing = ui.spacing().item_spacing.x;
        ui.spacing_mut().item_spacing.x = 0.0;
        // The track is 2 pt larger than the segments on every side: keep clear of it.
        ui.add_space(TRACK_PAD);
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
                    S5 * 2.0 + icon_w + gap + text_w
                };
                let (rect, resp) = ui.allocate_exact_size(vec2(w, SEGMENT_H), Sense::click());
                track = Some(track.map_or(rect, |t| t.union(rect)));
                rects.push(rect);
                let is_sel = i == selected;
                if ui.is_rect_visible(rect) {
                    // Hover wash on an unselected segment, faded in over ANIM_TIME.
                    let hover = ui.ctx().animate_bool_with_time(
                        resp.id.with("hover"),
                        resp.hovered() && enabled && !is_sel,
                        ANIM_TIME,
                    );
                    if hover > 0.0 {
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(CORNER_RADIUS),
                            theme.control_hover().gamma_multiply(hover),
                        );
                    }
                    let color = segment_color(theme, is_sel, enabled, resp.hovered());
                    let mut x = rect.center().x - (icon_w + gap + text_w) / 2.0;
                    if let Some(icon) = icon {
                        let ir = Rect::from_min_size(
                            egui::pos2(x, rect.center().y - ICON_PX / 2.0),
                            vec2(ICON_PX, ICON_PX),
                        );
                        paint_icon(ui.painter(), *icon, ir, Stroke::new(1.6, color));
                        x += ICON_PX + gap;
                    }
                    if let Some(g) = galley {
                        let pos = egui::pos2(x, rect.center().y - g.size().y / 2.0);
                        ui.painter().galley(pos, g, color);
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
        ui.add_space(TRACK_PAD);
        ui.spacing_mut().item_spacing.x = prev_spacing;
        if let Some(t) = track {
            ui.painter().set(
                track_shape,
                egui::epaint::RectShape::filled(
                    t.expand(TRACK_PAD),
                    CornerRadius::same(CORNER_RADIUS + 2),
                    theme.panel_bg_alt(),
                ),
            );
            if let Some(sel) = rects.get(selected) {
                let id = ui.make_persistent_id("thumb");
                let x0 = ui
                    .ctx()
                    .animate_value_with_time(id.with(0), sel.min.x, ANIM_TIME);
                let x1 = ui
                    .ctx()
                    .animate_value_with_time(id.with(1), sel.max.x, ANIM_TIME);
                let thumb = Rect::from_min_max(
                    egui::pos2(x0, sel.min.y),
                    egui::pos2(x1.max(x0 + 1.0), sel.max.y),
                );
                let radius = CornerRadius::same(CORNER_RADIUS);
                let fill = if enabled {
                    theme.card_bg()
                } else {
                    theme.card_bg().gamma_multiply(0.6)
                };
                let shadow = theme.shadow(1).as_shape(thumb, radius);
                let body = egui::epaint::RectShape::filled(thumb, radius, fill);
                ui.painter().set(
                    thumb_shape,
                    egui::Shape::Vec(vec![egui::Shape::from(shadow), egui::Shape::from(body)]),
                );
            }
        }
    });
    clicked
}

fn segment_color(theme: &Theme, selected: bool, enabled: bool, hovered: bool) -> Color32 {
    if !enabled {
        theme.text_secondary().gamma_multiply(0.5)
    } else if selected || hovered {
        theme.text_primary()
    } else {
        theme.text_secondary()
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
    let r = CornerRadius::same(CORNER_RADIUS);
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

/// Paints the four slivers between the square corners of `rect` and a rounded rectangle of
/// `radius`, in `color` (the surface behind). Draw it over content that paints square corners
/// itself (the code editor) to round it without touching its internals.
pub fn round_corner_mask(painter: &Painter, rect: Rect, radius: f32, color: Color32) {
    use egui::pos2;
    let corners = [
        (
            rect.left_top(),
            pos2(rect.left() + radius, rect.top() + radius),
            180.0,
        ),
        (
            rect.right_top(),
            pos2(rect.right() - radius, rect.top() + radius),
            270.0,
        ),
        (
            rect.right_bottom(),
            pos2(rect.right() - radius, rect.bottom() - radius),
            0.0,
        ),
        (
            rect.left_bottom(),
            pos2(rect.left() + radius, rect.bottom() - radius),
            90.0,
        ),
    ];
    for (corner, centre, start_deg) in corners {
        let mut pts = vec![corner];
        for i in 0..=8 {
            let a = (start_deg + 90.0 * i as f32 / 8.0).to_radians();
            pts.push(centre + vec2(a.cos(), a.sin()) * radius);
        }
        painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
    }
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
        assert!(rest.stroke.is_empty(), "resting cards have no border");
        assert!(hover.stroke.is_empty());
        assert!(hover.shadow.blur > rest.shadow.blur, "hover lifts the card");
        assert_eq!(sel.stroke.color, t.accent());
        assert_eq!(sel.stroke.width, 1.5);
        assert_eq!(rest.fill, t.card_bg());
    }

    #[test]
    fn bars_and_panels_use_spec_fills_and_margins() {
        let t = theme();
        let bar = bar_frame(&t);
        assert_eq!(bar.fill, t.panel_bg());
        assert_eq!(bar.inner_margin, Margin::symmetric(16, 8));
        assert_eq!(panel_frame(&t).fill, t.panel_bg());
        let card = floating_card_frame(&t);
        assert_eq!(card.fill, t.card_bg());
        assert_eq!(card.corner_radius, CornerRadius::same(12));
        assert_eq!(gutter_frame().inner_margin, Margin::same(8));
    }
}
