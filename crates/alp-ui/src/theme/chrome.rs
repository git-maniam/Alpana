//! Shared chrome helpers: frames, section headers, dividers, segmented controls, pills, empty
//! states and the focus ring. Every colour comes from a [`Theme`]; every size from the scales in
//! [`super`].

use egui::{
    vec2, Align, Color32, CornerRadius, Frame, Layout, Margin, Painter, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetText,
};

use super::{Role, Theme, BODY_SIZE, CORNER_RADIUS, RADIUS_LG, S1, S2, S3, S4, S5, S6, SMALL_SIZE};
use crate::toolbar::{paint_icon, ToolIcon};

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

/// Frame of the threshold band: `band` fill, 78 pt on the left (the traffic lights) and 12 pt on
/// the right, no vertical margin (the caller sizes the panel to [`BAND_H`]). In the dark
/// appearance also call [`paint_band_edge`].
pub fn band_frame(theme: &Theme) -> Frame {
    Frame::new().fill(theme.band()).inner_margin(Margin {
        left: 78,
        right: 12,
        top: 0,
        bottom: 0,
    })
}

/// Draws the 1 px `band_edge` line along the bottom of the band `rect`, in the dark appearance
/// only (in light the edge is the band colour itself).
pub fn paint_band_edge(painter: &Painter, rect: Rect, theme: &Theme) {
    if theme.appearance.is_dark() {
        painter.line_segment(
            [rect.left_bottom(), rect.right_bottom()],
            Stroke::new(1.0, theme.band_edge()),
        );
    }
}

/// Frame of the flush docks (palette, inspector, problems): `panel_bg`, 12 x 10 pt margin, no
/// stroke and no shadow. Show the panel with `show_separator_line(true)` for its edge line.
pub fn dock_frame(theme: &Theme) -> Frame {
    Frame::new()
        .fill(theme.panel_bg())
        .inner_margin(Margin::symmetric(S5 as i8, 10))
}

/// Transparent frame for a side or bottom panel that hosts a floating card: it only keeps the
/// 8 pt gutter between the card and the window edges.
// Not `#[deprecated]` (nor are `floating_card`, `round_corner_mask` and `vdivider`): the editor
// and the app still use them and clippy runs with `-D warnings`. WP-5 deletes them.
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

/// The surface a control sits on: the dark threshold band or a stone panel. It picks the colour
/// set of tabs, icon buttons and the bindu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Surface {
    /// The earth band at the top of the window.
    Band,
    /// A stone dock, status bar, dialog or menu.
    Panel,
}

impl Surface {
    /// Colour of the selected tab, a hovered control and the glyph of a toggle that is on.
    pub fn text(self, theme: &Theme) -> Color32 {
        match self {
            Surface::Band => theme.band_text(),
            Surface::Panel => theme.text_primary(),
        }
    }

    /// Colour of a resting tab or glyph.
    pub fn muted(self, theme: &Theme) -> Color32 {
        match self {
            Surface::Band => theme.band_text_muted(),
            Surface::Panel => theme.text_secondary(),
        }
    }

    /// Fill under the pointer.
    pub fn hover_fill(self, theme: &Theme) -> Color32 {
        match self {
            Surface::Band => theme.band_hover(),
            Surface::Panel => theme.control_hover(),
        }
    }

    /// Fill while pressed.
    pub fn pressed_fill(self, theme: &Theme) -> Color32 {
        match self {
            Surface::Band => theme.band_pressed(),
            Surface::Panel => theme.control_active(),
        }
    }

    /// Colour of the bindu: [`Theme::band_accent`] on the band, the accent on a panel.
    pub fn bindu(self, theme: &Theme) -> Color32 {
        match self {
            Surface::Band => theme.band_accent(),
            Surface::Panel => theme.accent(),
        }
    }
}

/// Diameter of the bindu, the vermilion dot that marks "this is where you are".
pub const BINDU_SIZE: f32 = 4.0;
/// Height of the threshold band.
pub const BAND_H: f32 = 40.0;
/// Height of a tab.
pub const TAB_H: f32 = 28.0;
/// Horizontal padding of a text tab.
const TAB_PAD: f32 = 10.0;
/// Width of an icon-only tab.
const TAB_ICON_W: f32 = 30.0;
/// Gap between the bindu and the bottom of its tab.
const BINDU_LIFT: f32 = 3.0;

/// Paints the bindu: a filled circle of [`BINDU_SIZE`] centred on `centre`.
pub fn bindu(painter: &Painter, centre: egui::Pos2, colour: Color32) {
    painter.circle_filled(centre, BINDU_SIZE / 2.0, colour);
}

/// Text tabs with a bindu under the current one. Selected text is [`Surface::text`], the others
/// [`Surface::muted`] (the weight never changes, so widths never shift); the bindu slides to a
/// new selection over [`ANIM_TIME`]. `items` are `(icon, label)`; with `icon_only` the label
/// becomes the tooltip and widget name of icon items. Returns the segment clicked this frame
/// (also when it was already selected). One button widget per tab, labelled with its label text.
pub fn bindu_tabs(
    ui: &mut Ui,
    theme: &Theme,
    surface: Surface,
    id: impl std::hash::Hash + std::fmt::Debug,
    items: &[(Option<ToolIcon>, &str)],
    selected: usize,
    icon_only: bool,
) -> Option<usize> {
    let mut clicked = None;
    ui.push_id(id, |ui| {
        let enabled = ui.is_enabled();
        let font = super::font(ui.ctx(), Role::HeadingLarge);
        let galleys: Vec<_> = items
            .iter()
            .map(|(icon, label)| {
                (!icon_only || icon.is_none()).then(|| {
                    ui.painter().layout_no_wrap(
                        (*label).to_owned(),
                        font.clone(),
                        Color32::PLACEHOLDER,
                    )
                })
            })
            .collect();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let mut sel_rect = None;
            for (i, ((icon, label), galley)) in items.iter().zip(galleys).enumerate() {
                let text_w = galley.as_ref().map_or(0.0, |g| g.size().x);
                let icon_w = if icon.is_some() { ICON_PX } else { 0.0 };
                let gap = if icon.is_some() && galley.is_some() {
                    ICON_GAP
                } else {
                    0.0
                };
                let w = if galley.is_none() {
                    TAB_ICON_W
                } else {
                    TAB_PAD * 2.0 + icon_w + gap + text_w
                };
                let (rect, resp) = ui.allocate_exact_size(vec2(w, TAB_H), Sense::click());
                let is_sel = i == selected;
                if is_sel {
                    sel_rect = Some(rect);
                }
                if ui.is_rect_visible(rect) {
                    let hover = ui.ctx().animate_bool_with_time(
                        resp.id.with("hover"),
                        resp.hovered() && enabled && !is_sel,
                        ANIM_TIME,
                    );
                    let radius = CornerRadius::same(CORNER_RADIUS);
                    if resp.is_pointer_button_down_on() && enabled {
                        ui.painter()
                            .rect_filled(rect, radius, surface.pressed_fill(theme));
                    } else if hover > 0.0 {
                        ui.painter().rect_filled(
                            rect,
                            radius,
                            surface.hover_fill(theme).gamma_multiply(hover),
                        );
                    }
                    let color = tab_color(theme, surface, is_sel, enabled, resp.hovered());
                    let mut x = rect.center().x - (icon_w + gap + text_w) / 2.0;
                    if let Some(icon) = icon {
                        let ir = Rect::from_min_size(
                            egui::pos2(x, rect.center().y - ICON_PX / 2.0),
                            vec2(ICON_PX, ICON_PX),
                        );
                        paint_icon(ui.painter(), *icon, ir, Stroke::new(1.5, color));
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
            if let Some(r) = sel_rect {
                let x = ui.ctx().animate_value_with_time(
                    ui.make_persistent_id("bindu"),
                    r.center().x,
                    ANIM_TIME,
                );
                let mut colour = surface.bindu(theme);
                if !enabled {
                    colour = colour.gamma_multiply(0.5);
                }
                let y = r.bottom() - BINDU_LIFT - BINDU_SIZE / 2.0;
                bindu(ui.painter(), egui::pos2(x, y), colour);
            }
        });
    });
    clicked
}

fn tab_color(
    theme: &Theme,
    surface: Surface,
    selected: bool,
    enabled: bool,
    hovered: bool,
) -> Color32 {
    if !enabled {
        surface.muted(theme).gamma_multiply(0.5)
    } else if selected || hovered {
        surface.text(theme)
    } else {
        surface.muted(theme)
    }
}

/// Segmented control on a panel. Kept for callers written before the "Threshold and floor"
/// redesign; it is [`bindu_tabs`] on [`Surface::Panel`].
pub fn segmented(
    ui: &mut Ui,
    theme: &Theme,
    id: impl std::hash::Hash + std::fmt::Debug,
    items: &[(Option<ToolIcon>, &str)],
    selected: usize,
    icon_only: bool,
) -> Option<usize> {
    bindu_tabs(ui, theme, Surface::Panel, id, items, selected, icon_only)
}

/// Height of [`primary_button`] and [`secondary_button`].
pub const BUTTON_H: f32 = 28.0;
/// Minimum width of [`primary_button`].
pub const PRIMARY_MIN_W: f32 = 88.0;

/// The one primary action of a screen: accent fill, `on_accent` semibold text, 28 pt high, 12 pt
/// padding, at least 88 pt wide. Hover blends in black at 8 %, pressed black at 16 %; disabled
/// is the accent at 40 %. One button widget labelled `text`.
pub fn primary_button(ui: &mut Ui, theme: &Theme, text: &str) -> Response {
    let font = super::font(ui.ctx(), Role::HeadingLarge);
    action_button(
        ui,
        theme,
        text,
        font,
        PRIMARY_MIN_W,
        |enabled, hover, down| {
            let base = if enabled {
                theme.accent()
            } else {
                theme.accent().gamma_multiply(0.4)
            };
            let fill = if !enabled {
                base
            } else if down {
                base.blend(Color32::from_black_alpha(41))
            } else if hover {
                base.blend(Color32::from_black_alpha(20))
            } else {
                base
            };
            (fill, theme.on_accent())
        },
    )
}

/// A secondary action: `control_fill` (hover `control_hover`, pressed `control_active`), body
/// text, 28 pt high, 12 pt padding. One button widget labelled `text`.
pub fn secondary_button(ui: &mut Ui, theme: &Theme, text: &str) -> Response {
    let font = super::font(ui.ctx(), Role::Body);
    action_button(ui, theme, text, font, 0.0, |enabled, hover, down| {
        let fill = if !enabled {
            theme.control_fill()
        } else if down {
            theme.control_active()
        } else if hover {
            theme.control_hover()
        } else {
            theme.control_fill()
        };
        let text = if enabled {
            theme.text_primary()
        } else {
            theme.text_secondary().gamma_multiply(0.6)
        };
        (fill, text)
    })
}

fn action_button(
    ui: &mut Ui,
    theme: &Theme,
    text: &str,
    font: egui::FontId,
    min_w: f32,
    colours: impl FnOnce(bool, bool, bool) -> (Color32, Color32),
) -> Response {
    let enabled = ui.is_enabled();
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    let w = (galley.size().x + S5 * 2.0).max(min_w);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, BUTTON_H), Sense::click());
    if ui.is_rect_visible(rect) {
        let (fill, fg) = colours(enabled, resp.hovered(), resp.is_pointer_button_down_on());
        ui.painter()
            .rect_filled(rect, CornerRadius::same(CORNER_RADIUS), fill);
        let pos = rect.center() - galley.size() / 2.0;
        ui.painter().galley(pos, galley, fg);
        if resp.has_focus() {
            focus_ring(ui.painter(), rect, theme);
        }
    }
    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, enabled, text));
    resp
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
    fn bindu_tabs_follow_the_selection_on_both_surfaces() {
        for surface in [Surface::Band, Surface::Panel] {
            let items = [(None, "Canvas"), (None, "Code")];
            let mut h = harness(0usize, move |ui, sel: &mut usize| {
                if let Some(i) = bindu_tabs(ui, &theme(), surface, "tabs", &items, *sel, false) {
                    *sel = i;
                }
            });
            h.run();
            assert_eq!(h.get_all_by_label("Canvas").count(), 1);
            h.get_by_label("Code").click();
            h.run();
            assert_eq!(*h.state(), 1);
        }
    }

    #[test]
    fn buttons_and_frames_have_the_designed_shape() {
        let t = theme();
        let mut h = harness(0u32, |ui, n: &mut u32| {
            let t = theme();
            if primary_button(ui, &t, "Create").clicked() {
                *n += 1;
            }
            if secondary_button(ui, &t, "Cancel").clicked() {
                *n += 10;
            }
        });
        h.run();
        let r = h.get_by_label("Create").rect();
        assert_eq!(r.height(), BUTTON_H);
        assert!(r.width() >= PRIMARY_MIN_W);
        h.get_by_label("Create").click();
        h.get_by_label("Cancel").click();
        h.run();
        assert_eq!(*h.state(), 11);
        assert_eq!(band_frame(&t).fill, t.band());
        assert_eq!(band_frame(&t).inner_margin.left, 78);
        assert_eq!(band_frame(&t).inner_margin.right, 12);
        assert_eq!(dock_frame(&t).fill, t.panel_bg());
        assert_eq!(dock_frame(&t).inner_margin, Margin::symmetric(12, 10));
        assert!(dock_frame(&t).shadow == egui::Shadow::NONE);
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
        assert_eq!(hover.shadow, rest.shadow, "no lift: one popup shadow");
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
