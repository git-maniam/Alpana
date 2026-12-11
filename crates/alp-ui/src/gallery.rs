//! The New Diagram gallery (spec §7.2, minimal): every diagram type as a card, grouped by
//! category, with search, a text preview of the starter source and a template picker.
//!
//! The gallery knows no concrete diagram type. It is built from the kinds the caller passes in
//! (the application passes the registry), reads only the [`DiagramKind`] metadata and never
//! matches on a type id. Choosing a card yields a [`GalleryEvent::Create`] with the text of the
//! new document; the caller opens it.
//!
//! Strings are English literals in [`strings`]: there is no Fluent scaffolding yet. Colours come
//! from [`Theme`] accessors only.

use alp_core::{DiagramKind, DiagramTypeId, GalleryCategory, SyntaxStatus, Template};
use egui::{
    pos2, vec2, Align2, CornerRadius, FontId, Key, Margin, Modifiers, Pos2, Rect, RichText,
    ScrollArea, Sense, Shape, Stroke, TextEdit, Ui, UiBuilder,
};

use crate::theme::chrome::{
    bar_frame, card_frame, empty_state, focus_ring, pill, section_header, ANIM_TIME,
};
use crate::theme::{Theme, BODY_SIZE, CORNER_RADIUS, S2, S3, S4, S5, S6, S7};
use crate::toolbar::{paint_icon, ToolIcon};

/// UI strings of the gallery. Mermaid keywords and type names are never translated.
pub mod strings {
    /// Window heading.
    pub const TITLE: &str = "New Diagram";
    /// Search field hint.
    pub const SEARCH_HINT: &str = "Search diagrams…";
    /// Sidebar entry that shows every category.
    pub const ALL: &str = "All";
    /// Badge on a beta syntax.
    pub const BETA_BADGE: &str = "β";
    /// Badge on a type without a parser yet.
    pub const CODE_ONLY_BADGE: &str = "Code only";
    /// Label of the template picker.
    pub const TEMPLATE: &str = "Template:";
    /// Template name of a type that has none: just its header.
    pub const BLANK: &str = "Blank";
    /// Empty search result.
    pub const NO_MATCH: &str = "No matching diagram types";
    /// Footer button.
    pub const OPEN_FILE: &str = "Open File…";
    /// Footer button.
    pub const CANCEL: &str = "Cancel";
    /// Footer button.
    pub const CREATE: &str = "Create";
}

const CARD_W: f32 = 200.0;
const CARD_H: f32 = 160.0;
/// Height of the thumbnail well at the top of a card.
const WELL_H: f32 = 108.0;
const SIDEBAR_W: f32 = 184.0;
const ROW_H: f32 = 32.0;
/// How far a hovered card lifts, in points.
const LIFT: f32 = 2.0;
/// Height of the footer buttons.
const BUTTON_H: f32 = 32.0;
/// Height of the creeper band under the header.
const BAND_H: f32 = 6.0;
/// Width of one leaf-and-curl unit of the creeper band.
const UNIT_W: f32 = 24.0;
/// Left margin of the search field, leaving room for the magnifier glyph.
const SEARCH_INSET: f32 = 22.0;
const CREATE_MIN_W: f32 = 88.0;
const PREVIEW_LINES: usize = 4;
const PREVIEW_COLS: usize = 24;

/// What the user did in the gallery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GalleryEvent {
    /// Open a new untitled document with this text.
    Create {
        /// The chosen diagram type.
        kind: DiagramTypeId,
        /// Text of the new document.
        text: String,
    },
    /// The user asked for the file dialog instead.
    OpenFile,
    /// Close the gallery.
    Cancel,
}

/// The sidebar filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    /// Every category.
    All,
    /// One category.
    Category(GalleryCategory),
}

/// One gallery card: a diagram type and what the gallery derived from it.
#[derive(Clone, Copy)]
pub struct Entry {
    kind: &'static dyn DiagramKind,
    code_only: bool,
}

impl Entry {
    /// Entry for `kind`. A type is "code only" when its header-only document yields no model.
    #[must_use]
    pub fn new(kind: &'static dyn DiagramKind) -> Self {
        let blank = starter_text(kind, 0);
        // Forcing the kind covers every ordinary type. Wrapper kinds (Grid Layout) need the base
        // kind that detection passes to their parser, so also accept a document that detection
        // assigns to this very kind.
        let forced = alp_sync::pipeline::analyze_with(&blank, kind)
            .model
            .is_some();
        let detected = {
            let a = alp_sync::pipeline::analyze(&blank);
            a.model.is_some() && a.kind == Some(kind.id())
        };
        let code_only = !(forced || detected);
        Self { kind, code_only }
    }

    /// The diagram type.
    #[must_use]
    pub fn kind(&self) -> &'static dyn DiagramKind {
        self.kind
    }

    /// Name shown on the card.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.kind.display_name()
    }

    /// Beta syntax.
    #[must_use]
    pub fn is_beta(&self) -> bool {
        self.kind.status() == SyntaxStatus::Beta
    }

    /// No parser yet: the type is detected and edited as text only.
    #[must_use]
    pub fn is_code_only(&self) -> bool {
        self.code_only
    }

    /// Starter templates (possibly none).
    #[must_use]
    pub fn templates(&self) -> &'static [Template] {
        self.kind.templates()
    }

    /// Text of the new document for template number `template` (clamped).
    #[must_use]
    pub fn starter(&self, template: usize) -> String {
        starter_text(self.kind, template)
    }

    /// Whether every whitespace-separated word of `query` occurs (case-insensitively) in the
    /// name, id, header keywords, synonyms or category label.
    #[must_use]
    pub fn matches(&self, query: &str) -> bool {
        let k = self.kind;
        let mut hay = vec![
            k.display_name().to_lowercase(),
            k.id().as_str().to_lowercase(),
            k.category().label().to_lowercase(),
        ];
        hay.extend(k.header_keywords().iter().map(|s| s.to_lowercase()));
        hay.extend(k.synonyms().iter().map(|s| s.to_lowercase()));
        query
            .split_whitespace()
            .all(|w| hay.iter().any(|h| h.contains(&w.to_lowercase())))
    }
}

/// The text a new document of `kind` starts with: template `index` (clamped), or the first
/// header keyword and a newline when the type has no template.
#[must_use]
pub fn starter_text(kind: &dyn DiagramKind, index: usize) -> String {
    let templates = kind.templates();
    if let Some(t) = templates.get(index.min(templates.len().saturating_sub(1))) {
        return t.source.to_owned();
    }
    kind.header_keywords()
        .first()
        .map_or_else(String::new, |h| format!("{h}\n"))
}

/// State of the gallery: search text, sidebar filter, selected card and template.
pub struct Gallery {
    entries: Vec<Entry>,
    query: String,
    filter: Filter,
    selected: Option<usize>,
    template: usize,
    focus_search: bool,
}

impl Gallery {
    /// A gallery over `kinds`, in the given order (the registry order).
    #[must_use]
    pub fn new(kinds: &[&'static dyn DiagramKind]) -> Self {
        Self {
            entries: kinds.iter().map(|k| Entry::new(*k)).collect(),
            query: String::new(),
            filter: Filter::All,
            selected: None,
            template: 0,
            focus_search: true,
        }
    }

    /// Every entry, in input order.
    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The search text.
    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Replace the search text.
    pub fn set_query(&mut self, query: impl Into<String>) {
        self.query = query.into();
    }

    /// The sidebar filter.
    #[must_use]
    pub fn filter(&self) -> Filter {
        self.filter
    }

    /// Choose the sidebar filter.
    pub fn set_filter(&mut self, filter: Filter) {
        self.filter = filter;
    }

    /// Index of the selected entry.
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Select an entry and reset the template to the first one.
    pub fn select(&mut self, index: Option<usize>) {
        if self.selected != index {
            self.template = 0;
        }
        self.selected = index.filter(|i| *i < self.entries.len());
    }

    /// Number of the chosen template of the selected entry.
    #[must_use]
    pub fn template(&self) -> usize {
        self.template
    }

    /// Choose a template of the selected entry.
    pub fn set_template(&mut self, template: usize) {
        self.template = template;
    }

    /// The visible entries by category in gallery order; empty groups are left out.
    #[must_use]
    pub fn groups(&self) -> Vec<(GalleryCategory, Vec<usize>)> {
        let query = self.query.trim();
        GalleryCategory::ALL
            .iter()
            .filter(|c| matches!(self.filter, Filter::All) || self.filter == Filter::Category(**c))
            .filter_map(|c| {
                let ids: Vec<usize> = self
                    .entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| e.kind.category() == *c && e.matches(query))
                    .map(|(i, _)| i)
                    .collect();
                (!ids.is_empty()).then_some((*c, ids))
            })
            .collect()
    }

    /// The event that creating the selected entry stands for.
    #[must_use]
    pub fn create_event(&self) -> Option<GalleryEvent> {
        let e = self.entries.get(self.selected?)?;
        Some(GalleryEvent::Create {
            kind: e.kind.id(),
            text: e.starter(self.template),
        })
    }
}

impl Gallery {
    /// Draw the gallery into `ui` (the whole window or a modal sheet) and return what the user
    /// chose, if anything.
    pub fn show(&mut self, ui: &mut Ui, theme: &Theme) -> Option<GalleryEvent> {
        let mut event = None;
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            event = Some(GalleryEvent::Cancel);
        }

        egui::Panel::top("alp_gallery_header")
            .frame(
                egui::Frame::new()
                    .fill(theme.panel_bg())
                    .inner_margin(Margin::symmetric(S7 as i8, S6 as i8)),
            )
            .show_separator_line(false)
            .show(ui, |ui| self.header(ui, theme));

        egui::Panel::top("alp_gallery_band")
            .frame(egui::Frame::NONE.fill(theme.panel_bg()))
            .exact_size(BAND_H)
            .show(ui, |ui| paint_creeper_band(ui, theme));

        egui::Panel::bottom("alp_gallery_footer")
            .frame(bar_frame(theme).inner_margin(Margin::symmetric(S7 as i8, S5 as i8)))
            .show_separator_line(false)
            .show(ui, |ui| {
                if let Some(e) = self.footer(ui, theme) {
                    event = Some(e);
                }
            });

        egui::Panel::left("alp_gallery_sidebar")
            .resizable(false)
            .exact_size(SIDEBAR_W)
            .frame(
                egui::Frame::new()
                    .fill(theme.panel_bg())
                    .inner_margin(Margin::symmetric(S5 as i8, S4 as i8)),
            )
            .show_separator_line(false)
            .show(ui, |ui| self.sidebar(ui, theme));

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme.panel_bg())
                    .inner_margin(Margin::symmetric(S7 as i8, S4 as i8)),
            )
            .show(ui, |ui| {
                if let Some(e) = self.cards(ui, theme) {
                    event = Some(e);
                }
            });
        event
    }

    fn header(&mut self, ui: &mut Ui, theme: &Theme) {
        ui.horizontal(|ui| {
            ui.heading(RichText::new(strings::TITLE).color(theme.text_primary()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let out = TextEdit::singleline(&mut self.query)
                    .id(ui.scope_id().with("alp_gallery_search"))
                    .hint_text(strings::SEARCH_HINT)
                    .margin(Margin {
                        left: SEARCH_INSET as i8,
                        right: 8,
                        top: 7,
                        bottom: 7,
                    })
                    .desired_width(260.0)
                    .show(ui);
                let r = out.response.rect;
                let glyph =
                    Rect::from_center_size(pos2(r.left() + 12.0, r.center().y), vec2(12.0, 12.0));
                paint_icon(
                    ui.painter(),
                    ToolIcon::Search,
                    glyph,
                    Stroke::new(1.3, theme.text_secondary()),
                );
                if std::mem::take(&mut self.focus_search) {
                    out.response.request_focus();
                }
            });
        });
    }

    fn sidebar(&mut self, ui: &mut Ui, theme: &Theme) {
        ui.add_space(S2);
        let all = matches!(self.filter, Filter::All);
        if sidebar_row(ui, theme, strings::ALL, all) {
            self.filter = Filter::All;
        }
        for c in GalleryCategory::ALL {
            let on = self.filter == Filter::Category(c);
            if sidebar_row(ui, theme, c.label(), on) {
                self.filter = Filter::Category(c);
            }
        }
    }

    fn footer(&mut self, ui: &mut Ui, theme: &Theme) -> Option<GalleryEvent> {
        let mut event = None;
        if let Some(entry) = self.selected.and_then(|i| self.entries.get(i)).copied() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(strings::TEMPLATE).color(theme.text_secondary()));
                let templates = entry.templates();
                if templates.is_empty() {
                    ui.label(strings::BLANK);
                }
                for (i, t) in templates.iter().enumerate() {
                    ui.radio_value(&mut self.template, i, t.name);
                }
            });
            ui.add_space(S2);
        }
        ui.horizontal(|ui| {
            if ui
                .add(egui::Button::new(strings::OPEN_FILE).min_size(vec2(0.0, BUTTON_H)))
                .clicked()
            {
                event = Some(GalleryEvent::OpenFile);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let create =
                    egui::Button::new(RichText::new(strings::CREATE).color(theme.on_accent()))
                        .fill(theme.accent())
                        .min_size(vec2(CREATE_MIN_W, BUTTON_H));
                let can_create = self.selected.is_some();
                if ui.add_enabled(can_create, create).clicked() {
                    event = self.create_event();
                }
                if ui
                    .add(egui::Button::new(strings::CANCEL).min_size(vec2(0.0, BUTTON_H)))
                    .clicked()
                {
                    event = Some(GalleryEvent::Cancel);
                }
            });
        });
        event
    }

    fn cards(&mut self, ui: &mut Ui, theme: &Theme) -> Option<GalleryEvent> {
        let groups = self.groups();
        let mut event = None;
        if groups.is_empty() {
            empty_state(ui, theme, ToolIcon::Search, strings::NO_MATCH, "");
            return None;
        }
        ScrollArea::vertical()
            .id_salt("alp_gallery_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (category, ids) in groups {
                    ui.add_space(S6);
                    section_header(ui, theme, category.label(), false);
                    ui.add_space(S3);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(S6, S6);
                        for i in ids {
                            match self.card(ui, i, theme) {
                                CardClick::None => {}
                                CardClick::Select => self.select(Some(i)),
                                CardClick::Create => {
                                    self.select(Some(i));
                                    event = self.create_event();
                                }
                            }
                        }
                    });
                }
            });
        event
    }

    fn card(&self, ui: &mut Ui, index: usize, theme: &Theme) -> CardClick {
        let entry = self.entries[index];
        let selected = self.selected == Some(index);
        let (_, slot) = ui.allocate_space(vec2(CARD_W, CARD_H));
        let hovered = ui.rect_contains_pointer(slot);
        // Hover lift: the card rises 2 pt and its shadow grows.
        let lift = ui.ctx().animate_bool_with_time(
            ui.scope_id().with(("alp_gallery_lift", index)),
            hovered,
            ANIM_TIME,
        );
        let rect = slot.translate(vec2(0.0, -LIFT * lift));
        let mut frame = card_frame(theme, selected, hovered);
        let (rest, up) = (theme.shadow(1), theme.shadow(3));
        let mix = |a: f32, b: f32| a + (b - a) * lift;
        frame.shadow = egui::Shadow {
            offset: [
                0,
                mix(f32::from(rest.offset[1]), f32::from(up.offset[1])) as i8,
            ],
            blur: mix(f32::from(rest.blur), f32::from(up.blur)) as u8,
            spread: 0,
            color: egui::Color32::from_black_alpha(mix(
                f32::from(rest.color.a()),
                f32::from(up.color.a()),
            ) as u8),
        };
        let content = rect - frame.total_margin();
        ui.painter().add(frame.paint(content));

        // Thumbnail well: the starter source on the canvas colour.
        let well = Rect::from_min_size(content.min, vec2(content.width(), WELL_H));
        let painter = ui.painter_at(rect.expand(24.0));
        painter.rect_filled(well, CornerRadius::same(CORNER_RADIUS), theme.canvas_bg());
        let text = starter_text(entry.kind, 0);
        for (row, line) in text.lines().take(PREVIEW_LINES).enumerate() {
            let shown: String = line.chars().take(PREVIEW_COLS).collect();
            painter.text(
                well.min + vec2(S3, S3 + row as f32 * 13.0),
                Align2::LEFT_TOP,
                shown,
                FontId::monospace(10.0),
                theme.text_secondary(),
            );
        }
        painter.text(
            pos2(content.left() + S2, content.bottom() - S2),
            Align2::LEFT_BOTTOM,
            entry.name(),
            FontId::proportional(BODY_SIZE),
            theme.text_primary(),
        );
        // Badges sit in the well's bottom-right corner, clear of the preview lines.
        let mut badges = ui.new_child(
            UiBuilder::new()
                .max_rect(well.shrink(S2))
                .layout(egui::Layout::right_to_left(egui::Align::Max)),
        );
        badges.set_clip_rect(well);
        badges.spacing_mut().item_spacing.x = S2;
        if entry.is_code_only() {
            pill(
                &mut badges,
                theme,
                strings::CODE_ONLY_BADGE,
                theme.link(),
                theme.control_fill(),
            );
        }
        if entry.is_beta() {
            pill(
                &mut badges,
                theme,
                strings::BETA_BADGE,
                theme.warning_text(),
                theme.control_fill(),
            );
        }

        // Created last so it is on top of the badges and takes the clicks.
        let resp = ui.interact(
            slot,
            ui.scope_id().with(("alp_gallery_card", index)),
            Sense::click(),
        );
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, selected, entry.name())
        });
        if resp.has_focus() {
            focus_ring(ui.painter(), rect, theme);
        }
        if resp.double_clicked() {
            CardClick::Create
        } else if resp.clicked() {
            CardClick::Select
        } else {
            CardClick::None
        }
    }
}

/// One 32 pt sidebar pill. Selected rows get an `accent_soft` fill.
fn sidebar_row(ui: &mut Ui, theme: &Theme, label: &str, selected: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    if ui.is_rect_visible(rect) {
        // Fully rounded pill rows.
        let radius = CornerRadius::same((rect.height() / 2.0) as u8);
        if selected {
            ui.painter().rect_filled(rect, radius, theme.accent_soft());
        } else if resp.hovered() {
            ui.painter()
                .rect_filled(rect, radius, theme.control_hover());
        }
        let color = if selected {
            theme.text_primary()
        } else {
            theme.text_secondary()
        };
        let mut text = RichText::new(label).size(BODY_SIZE).color(color);
        if selected {
            text = text.strong();
        }
        let galley = egui::WidgetText::from(text).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            rect.width() - S5 - S4,
            egui::TextStyle::Body,
        );
        ui.painter().galley(
            pos2(rect.left() + S5, rect.center().y - galley.size().y / 2.0),
            galley,
            color,
        );
        if resp.has_focus() {
            focus_ring(ui.painter(), rect, theme);
        }
    }
    resp.clicked()
}

/// Points of `f(t)` for `t` in 0..=1 sampled at `steps + 1` positions.
fn sample(steps: usize, f: impl Fn(f32) -> Pos2) -> Vec<Pos2> {
    (0..=steps).map(|i| f(i as f32 / steps as f32)).collect()
}

/// Paints the creeper band across the available width: a stem with a curl and a leaf, repeated
/// every [`UNIT_W`] points, in `brand_band`. Decoration only; never exported.
fn paint_creeper_band(ui: &mut Ui, theme: &Theme) {
    let rect = ui.max_rect();
    let painter = ui.painter_at(rect);
    let stroke = Stroke::new(1.0, theme.brand_band());
    let mid = rect.center().y;
    let tau = std::f32::consts::TAU;
    let mut x = rect.left();
    while x < rect.right() {
        // Stem with a gentle wave.
        let stem = sample(12, |t| pos2(x + t * UNIT_W, mid + (t * tau).sin() * 0.8));
        painter.add(Shape::line(stem, stroke));
        // Curl: a small spiral at the start of the unit.
        let curl = sample(16, |t| {
            let (a, r) = (-0.4 + t * 4.4, 2.4 - t * 1.3);
            pos2(x + 4.0 + r * a.cos(), mid - 1.2 + r * a.sin())
        });
        painter.add(Shape::line(curl, stroke));
        // Leaf: two arcs meeting in points, rising to the right.
        let (lx, ly) = (x + 12.0, mid);
        for bulge in [-2.0, 1.6] {
            let arc = sample(8, |t| {
                pos2(
                    lx + 8.0 * t,
                    ly - 2.2 * t + (t * std::f32::consts::PI).sin() * bulge,
                )
            });
            painter.add(Shape::line(arc, stroke));
        }
        x += UNIT_W;
    }
}

enum CardClick {
    None,
    Select,
    Create,
}
