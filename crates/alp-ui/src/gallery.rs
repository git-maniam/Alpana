//! The New Diagram gallery (spec §7.2, minimal): every diagram type as a card, grouped by
//! category, with search, a rendered preview of the starter diagram (the starter source for a
//! type that cannot be drawn) and a template picker.
//!
//! The gallery knows no concrete diagram type. It is built from the kinds the caller passes in
//! (the application passes the registry), reads only the [`DiagramKind`] metadata and never
//! matches on a type id. Choosing a card yields a [`GalleryEvent::Create`] with the text of the
//! new document; the caller opens it.
//!
//! Strings are English literals in [`strings`]: there is no Fluent scaffolding yet. Colours come
//! from [`Theme`] accessors only.

use std::path::{Path, PathBuf};

use alp_core::{
    DiagramKind, DiagramTypeId, GalleryCategory, GalleryVariant, SyntaxStatus, Template,
};
use egui::{
    pos2, vec2, Align2, CornerRadius, Key, Margin, Modifiers, Pos2, Rect, RichText, ScrollArea,
    Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, UiBuilder,
};

use crate::gallery_preview::{PreviewCache, PreviewKey, PreviewState};
use crate::theme::chrome::{
    band_frame, bindu, bindu_tabs_hued, empty_state, focus_ring, paint_band_edge, paint_band_glass,
    paint_glass_highlight, pill, primary_button, secondary_button, Surface, BAND_H,
};
use crate::theme::{font, Hue, Role, Theme, S2, S3, S4, S5, S6, S7};

/// The pigment of each gallery category (colour system v2), in [`GalleryCategory::ALL`] order.
/// "All" uses vermilion, the bindu's colour.
const CATEGORY_HUES: [Hue; 7] = [
    Hue::Marigold,
    Hue::Indigo,
    Hue::Teal,
    Hue::Leaf,
    Hue::Lotus,
    Hue::Jamun,
    Hue::Turmeric,
];

/// The hue index of `category`.
pub fn category_hue(category: GalleryCategory) -> usize {
    GalleryCategory::ALL
        .iter()
        .position(|c| *c == category)
        .map_or(Hue::Turmeric, |i| CATEGORY_HUES[i % CATEGORY_HUES.len()])
        .index()
}

/// Height of the tinted header strip of a tile's well (the diagram's first line).
const WELL_HEADER_H: f32 = 22.0;
use crate::toolbar::{paint_icon, ToolIcon};

/// UI strings of the gallery. Mermaid keywords and type names are never translated.
pub mod strings {
    use alp_i18n::tr;

    /// Window heading.
    pub fn title() -> String {
        tr("gallery-title")
    }

    /// Search field hint.
    pub fn search_hint() -> String {
        tr("gallery-search-hint")
    }

    /// Sidebar entry that shows every category.
    pub fn all() -> String {
        tr("gallery-all")
    }

    /// Badge on a beta syntax.
    pub fn beta_badge() -> String {
        tr("gallery-beta-badge")
    }

    /// Badge on a type without a parser yet.
    pub fn code_only_badge() -> String {
        tr("gallery-code-only-badge")
    }

    /// Shown in the body of a tile that has no diagram to draw and no starter text.
    pub fn code_only_hint() -> String {
        tr("gallery-code-only-hint")
    }

    /// Tooltip of the Mermaid icon on a card that produces Mermaid.
    pub fn mermaid_on() -> String {
        tr("gallery-format-mermaid-on")
    }

    /// Tooltip of the greyed Mermaid icon.
    pub fn mermaid_off() -> String {
        tr("gallery-format-mermaid-off")
    }

    /// Tooltip of the Python icon on a card that produces Python.
    pub fn python_on() -> String {
        tr("gallery-format-python-on")
    }

    /// Tooltip of the greyed Python icon.
    pub fn python_off() -> String {
        tr("gallery-format-python-off")
    }

    /// Label of the template picker.
    pub fn template() -> String {
        tr("gallery-template")
    }

    /// Template name of a type that has none: just its header.
    pub fn blank() -> String {
        tr("gallery-blank")
    }

    /// Template name of the annotated example.
    pub fn tutorial() -> String {
        tr("gallery-tutorial")
    }

    /// Empty search result.
    pub fn no_match() -> String {
        tr("gallery-no-match")
    }

    /// Footer button.
    pub fn open_file() -> String {
        tr("gallery-open-file")
    }

    /// Footer button.
    pub fn paste_clipboard() -> String {
        tr("gallery-paste-clipboard")
    }

    /// Footer button.
    pub fn cancel() -> String {
        tr("gallery-cancel")
    }

    /// Footer button.
    pub fn create() -> String {
        tr("gallery-create")
    }

    /// Sidebar entry that lists the recently opened files.
    pub fn recent() -> String {
        tr("gallery-recent")
    }

    /// Heading of the recent-files list.
    pub fn recent_heading() -> String {
        tr("gallery-recent-heading")
    }

    /// Empty recent-files list.
    pub fn no_recent() -> String {
        tr("gallery-no-recent")
    }

    /// Detail line of the empty recent-files list.
    pub fn no_recent_detail() -> String {
        tr("gallery-no-recent-detail")
    }

    /// Empty search result inside the recent-files list.
    pub fn no_recent_match() -> String {
        tr("gallery-no-recent-match")
    }
}

/// Width of a tile (its preview well).
const TILE_W: f32 = 176.0;
/// Height of the preview well of a tile.
const WELL_H: f32 = 112.0;
/// Height of the caption row under the well.
const CAPTION_H: f32 = 22.0;
/// Gap between the well and its caption row.
const CAPTION_GAP: f32 = 4.0;
/// Height of the row of format labels (Mermaid, Python) under a card's name.
const FORMAT_H: f32 = 20.0;
/// Horizontal gap between tiles.
const TILE_GAP_X: f32 = 16.0;
/// Vertical gap between tile rows.
const TILE_GAP_Y: f32 = 20.0;
const SIDEBAR_W: f32 = 184.0;
const ROW_H: f32 = 28.0;
/// Height of the footer.
const FOOTER_H: f32 = 52.0;
/// Size of the lotus mark in the band.
const LOTUS_SIZE: f32 = 22.0;
/// Size of the search field in the band.
const SEARCH_SIZE: egui::Vec2 = egui::vec2(240.0, 26.0);
/// Distance between the pulli dots of the floor.
const PULLI_STEP: f32 = 20.0;
/// Space between the well's border or header and its rendered preview.
const PREVIEW_PAD: f32 = 8.0;
/// Size of the area a preview is fitted into.
const PREVIEW_SIZE: egui::Vec2 = vec2(
    TILE_W - 2.0 * PREVIEW_PAD,
    WELL_H - WELL_HEADER_H - 2.0 * PREVIEW_PAD,
);
const PREVIEW_LINES: usize = 7;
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
    /// Open a new empty Free Hand Canvas (`.alpdiag`).
    CreateCanvas,
    /// The user asked for the file dialog instead.
    OpenFile,
    /// Open the text on the clipboard as a new document (the caller reads the clipboard).
    PasteClipboard,
    /// Open this recently used file.
    OpenRecent(PathBuf),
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
    /// The recently opened files instead of diagram types.
    Recent,
}

/// The formats an entry can produce: the two icons under a gallery card (spec §7.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Compat {
    /// Mermaid text.
    pub mermaid: bool,
    /// Generated Python (spec §9.8).
    pub python: bool,
}

/// One gallery card: a diagram type and what the gallery derived from it.
#[derive(Clone, Copy)]
pub struct Entry {
    /// The diagram type; `None` for the Free Hand Canvas card (ADR-0024).
    kind: Option<&'static dyn DiagramKind>,
    code_only: bool,
    /// A gallery variant of `kind` (ADR-0016) with its 1-based number; `None` for the type's own card.
    variant: Option<(usize, &'static GalleryVariant)>,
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
        Self {
            kind: Some(kind),
            code_only,
            variant: None,
        }
    }

    /// The Free Hand Canvas card: a mixed canvas, not a diagram type (ADR-0024).
    #[must_use]
    pub fn canvas() -> Self {
        Self {
            kind: None,
            code_only: false,
            variant: None,
        }
    }

    /// Whether this is the Free Hand Canvas card.
    #[must_use]
    pub fn is_canvas(&self) -> bool {
        self.kind.is_none()
    }

    /// Which formats the entry can produce, for the icons under the card (spec §7.2).
    #[must_use]
    pub fn compat(&self) -> Compat {
        match self.kind {
            Some(k) => Compat {
                mermaid: true,
                python: k.python_target().is_available(),
            },
            None => Compat {
                mermaid: false,
                python: true,
            },
        }
    }

    /// The card for gallery variant `number` (1-based) of `base`'s type: the same type, its own
    /// name, category and starters.
    fn variant_of(base: Entry, number: usize, variant: &'static GalleryVariant) -> Self {
        Self {
            variant: Some((number, variant)),
            ..base
        }
    }

    /// Category the card is listed under.
    #[must_use]
    pub fn category(&self) -> GalleryCategory {
        match (self.kind, self.variant) {
            (_, Some((_, v))) => v.category,
            (Some(k), None) => k.category(),
            (None, None) => GalleryCategory::FreeHand,
        }
    }

    /// The preview-cache key of template `template` in the given appearance.
    #[must_use]
    pub fn preview_key(&self, template: usize, dark: bool) -> PreviewKey {
        let key = match self.kind {
            Some(k) => PreviewKey::new(k, template, dark),
            None => PreviewKey::with_id("free-hand", template, dark),
        };
        self.variant.map_or(key, |(n, _)| key.in_variant(n))
    }

    /// The diagram type (`None` for the Free Hand Canvas card).
    #[must_use]
    pub fn kind(&self) -> Option<&'static dyn DiagramKind> {
        self.kind
    }

    /// Name shown on the card.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match (self.kind, self.variant) {
            (_, Some((_, v))) => v.name,
            (Some(k), None) => k.display_name(),
            (None, None) => "Free Hand Canvas",
        }
    }

    /// Beta syntax.
    #[must_use]
    pub fn is_beta(&self) -> bool {
        self.kind.is_some_and(|k| k.status() == SyntaxStatus::Beta)
    }

    /// No parser yet: the type is detected and edited as text only.
    #[must_use]
    pub fn is_code_only(&self) -> bool {
        self.code_only
    }

    /// Starter templates (possibly none).
    #[must_use]
    pub fn templates(&self) -> &'static [Template] {
        match (self.kind, self.variant) {
            (_, Some((_, v))) => v.templates,
            (Some(k), None) => k.templates(),
            (None, None) => &[],
        }
    }

    /// Whether the template picker ends with a **Blank** choice (just the header). A type with
    /// no template is blank already, and a variant (cloud starter) always starts from its own
    /// templates.
    #[must_use]
    pub fn has_blank_choice(&self) -> bool {
        let Some(header) = self.kind.and_then(|k| k.header_keywords().first().copied()) else {
            return false;
        };
        // A type that already ships a header-only template (Pie, Quadrant) needs no second one.
        self.variant.is_none()
            && !self.templates().is_empty()
            && !self.templates().iter().any(|t| t.source.trim() == header)
    }

    /// Whether the template picker has a **Tutorial** choice after Blank: the first example with
    /// `%%` comments that explain the syntax (spec §7.6). Not for variants or types without an
    /// example.
    #[must_use]
    pub fn has_tutorial_choice(&self) -> bool {
        self.kind.is_some() && self.variant.is_none() && !self.templates().is_empty()
    }

    /// Number of choices in the template picker.
    #[must_use]
    pub fn template_choices(&self) -> usize {
        self.templates().len()
            + usize::from(self.has_blank_choice())
            + usize::from(self.has_tutorial_choice())
    }

    /// Text of the new document for template number `template` (clamped). The number after the
    /// last template is the Blank choice.
    #[must_use]
    pub fn starter(&self, template: usize) -> String {
        let templates = self.templates();
        let pick = template.min(self.template_choices().saturating_sub(1));
        let tutorial_at = templates.len() + usize::from(self.has_blank_choice());
        if let (true, Some(k)) = (self.has_tutorial_choice() && pick == tutorial_at, self.kind) {
            return tutorial_text(k, &templates[0]);
        }
        if self.has_blank_choice() && pick == templates.len() {
            if let Some(k) = self.kind {
                return k
                    .header_keywords()
                    .first()
                    .map_or_else(String::new, |h| format!("{h}\n"));
            }
        }
        match templates.get(template.min(templates.len().saturating_sub(1))) {
            Some(t) => t.source.to_owned(),
            None => self.kind.map_or_else(String::new, |k| starter_text(k, 0)),
        }
    }

    /// Whether every whitespace-separated word of `query` occurs (case-insensitively) in the
    /// name, id, header keywords, synonyms or category label.
    #[must_use]
    pub fn matches(&self, query: &str) -> bool {
        let mut hay = vec![
            self.name().to_lowercase(),
            self.category().label().to_lowercase(),
        ];
        let Some(k) = self.kind else {
            hay.extend(
                [
                    "mixed",
                    "canvas",
                    "freehand",
                    "free hand",
                    "alpdiag",
                    "shapes",
                ]
                .map(str::to_owned),
            );
            return query
                .split_whitespace()
                .all(|w| hay.iter().any(|h| h.contains(&w.to_lowercase())));
        };
        hay.push(k.display_name().to_lowercase());
        hay.push(k.id().as_str().to_lowercase());
        if let Some((_, v)) = self.variant {
            hay.push(v.name.to_lowercase());
            hay.extend(v.synonyms.iter().map(|s| s.to_lowercase()));
        }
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

/// The Tutorial template (spec §7.6): `example` with `%%` comment lines under its header line that
/// say what the lines are, how comments work and where the full syntax is documented.
#[must_use]
pub fn tutorial_text(kind: &dyn DiagramKind, example: &Template) -> String {
    let src = example.source;
    let mut lines: Vec<&str> = src.lines().collect();
    // The header line: the first line after a frontmatter block that is not blank or a comment.
    let mut i = 0;
    if lines.first().is_some_and(|l| l.trim() == "---") {
        i = lines
            .iter()
            .skip(1)
            .position(|l| l.trim() == "---")
            .map_or(0, |p| p + 2);
    }
    while lines
        .get(i)
        .is_some_and(|l| l.trim().is_empty() || l.trim_start().starts_with("%%"))
    {
        i += 1;
    }
    let keyword = kind.header_keywords().first().copied().unwrap_or("");
    let notes = [
        format!("%% Tutorial: {} ({})", kind.display_name(), example.name),
        format!("%% The line above is the header: `{keyword}` names the diagram type."),
        "%% Each line below is one statement. Lines that start with %% are comments:".to_owned(),
        "%% Mermaid ignores them and Alpana keeps them where they are.".to_owned(),
        "%% Edit a line here and the canvas follows; change the canvas and only the lines it touches change.".to_owned(),
        format!("%% Full syntax: {}", kind.docs_url()),
    ];
    let at = (i + 1).min(lines.len());
    for (k, n) in notes.iter().enumerate() {
        lines.insert(at + k, n);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// State of the gallery: search text, sidebar filter, selected card and template.
pub struct Gallery {
    entries: Vec<Entry>,
    query: String,
    filter: Filter,
    selected: Option<usize>,
    template: usize,
    focus_search: bool,
    previews: PreviewCache,
    recent: Vec<PathBuf>,
}

impl Gallery {
    /// A gallery over `kinds`, in the given order (the registry order).
    #[must_use]
    pub fn new(kinds: &[&'static dyn DiagramKind]) -> Self {
        Self {
            entries: kinds
                .iter()
                .flat_map(|k| {
                    let base = Entry::new(*k);
                    let variants = k.gallery_variants().iter().enumerate();
                    std::iter::once(base)
                        .chain(variants.map(move |(i, v)| Entry::variant_of(base, i + 1, v)))
                })
                .chain(std::iter::once(Entry::canvas()))
                .collect(),
            query: String::new(),
            filter: Filter::All,
            selected: None,
            template: 0,
            focus_search: true,
            previews: PreviewCache::new(),
            recent: Vec::new(),
        }
    }

    /// The recently opened files, most recent first (the application passes its preferences).
    pub fn set_recent(&mut self, files: Vec<PathBuf>) {
        self.recent = files;
    }

    /// The recent files whose name or folder contains the search text, most recent first.
    #[must_use]
    pub fn recent_files(&self) -> Vec<&Path> {
        let query = self.query.trim().to_lowercase();
        self.recent
            .iter()
            .map(PathBuf::as_path)
            .filter(|p| query.is_empty() || p.to_string_lossy().to_lowercase().contains(&query))
            .collect()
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
        self.reconcile_selection();
    }

    /// The sidebar filter.
    #[must_use]
    pub fn filter(&self) -> Filter {
        self.filter
    }

    /// Choose the sidebar filter.
    pub fn set_filter(&mut self, filter: Filter) {
        self.filter = filter;
        self.reconcile_selection();
    }

    fn reconcile_selection(&mut self) {
        if let Some(index) = self.selected {
            if !self
                .groups()
                .iter()
                .any(|(_, indices)| indices.contains(&index))
            {
                self.select(None);
            }
        }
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
                    .filter(|(_, e)| e.category() == *c && e.matches(query))
                    .map(|(i, _)| i)
                    .collect();
                (!ids.is_empty()).then_some((*c, ids))
            })
            .collect()
    }

    /// Whether previews are still being built (the visible tiles asked for more than one frame
    /// could build). The screenshot hook waits for this to be false.
    #[must_use]
    pub fn previews_pending(&self) -> bool {
        self.previews.pending()
    }

    /// Build the preview of every entry's first template now, in the given appearance. Tests and
    /// tools use it; the window builds previews as tiles become visible.
    pub fn preload_previews(&mut self, ctx: &egui::Context, dark: bool) {
        for e in &self.entries {
            if !e.is_code_only() && !e.is_canvas() {
                let key = e.preview_key(0, dark);
                self.previews.build(ctx, key, &e.starter(0), PREVIEW_SIZE);
            }
        }
    }

    /// The preview cache, for inspection.
    #[must_use]
    pub fn previews(&self) -> &PreviewCache {
        &self.previews
    }

    /// The event that creating the selected entry stands for.
    #[must_use]
    pub fn create_event(&self) -> Option<GalleryEvent> {
        let e = self.entries.get(self.selected?)?;
        let Some(kind) = e.kind else {
            return Some(GalleryEvent::CreateCanvas);
        };
        Some(GalleryEvent::Create {
            kind: kind.id(),
            text: e.starter(self.template),
        })
    }
}

impl Gallery {
    /// Draw the gallery into `ui` (the whole window or a modal sheet) and return what the user
    /// chose, if anything. The gallery paints its own threshold band, creeper band, sidebar,
    /// floor and footer.
    pub fn show(&mut self, ui: &mut Ui, theme: &Theme) -> Option<GalleryEvent> {
        let mut event = None;
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            event = Some(GalleryEvent::Cancel);
        }

        egui::Panel::top("alp_gallery_header")
            .frame(band_frame(theme))
            .exact_size(BAND_H)
            .show_separator_line(false)
            .show(ui, |ui| self.header(ui, theme));

        egui::Panel::bottom("alp_gallery_footer")
            .frame(
                egui::Frame::new()
                    .fill(theme.panel_bg())
                    .inner_margin(Margin::symmetric(S7 as i8, 0)),
            )
            .exact_size(FOOTER_H)
            .show_separator_line(true)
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
                    .inner_margin(Margin::symmetric(S4 as i8, S5 as i8)),
            )
            .show_separator_line(true)
            .show(ui, |ui| {
                self.sidebar(ui, theme);
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    crate::badge::make_in_india(ui, theme.appearance.is_dark());
                });
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme.canvas_bg())
                    .inner_margin(Margin::symmetric(S7 as i8, 0)),
            )
            .show(ui, |ui| {
                paint_pulli_floor(ui, theme);
                if let Some(e) = self.tiles(ui, theme) {
                    event = Some(e);
                }
            });
        event
    }

    /// The threshold band: lotus mark, title and the search field on `band_field`.
    fn header(&mut self, ui: &mut Ui, theme: &Theme) {
        let band = ui.max_rect();
        let band_full = Rect::from_min_max(
            pos2(ui.clip_rect().left(), band.top()),
            pos2(ui.clip_rect().right(), band.bottom()),
        );
        // Dragging the empty band moves the window; a double click toggles maximised.
        let drag = ui.interact(
            band_full,
            ui.scope_id().with("band_drag"),
            Sense::click_and_drag(),
        );
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
        paint_band_glass(ui.painter(), band_full, theme);
        paint_band_edge(ui.painter(), band_full, theme);

        ui.allocate_ui_with_layout(
            band.size(),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = S4;
                let (mark, _) =
                    ui.allocate_exact_size(vec2(LOTUS_SIZE, LOTUS_SIZE), Sense::empty());
                paint_lotus_mark(ui.painter(), mark.center(), LOTUS_SIZE, theme);
                ui.add_space(S2);
                ui.label(
                    RichText::new(strings::title())
                        .font(font(ui.ctx(), Role::Title))
                        .color(theme.band_text()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    self.search_field(ui, theme);
                });
            },
        );
    }

    /// The band search field: `band_field` fill, no border, band text. The visuals are scoped to
    /// this widget so nothing else on the window changes.
    fn search_field(&mut self, ui: &mut Ui, theme: &Theme) {
        ui.scope(|ui| {
            let v = ui.visuals_mut();
            v.weak_text_color = Some(theme.band_text_muted());
            v.extreme_bg_color = theme.band_field();
            v.text_edit_bg_color = Some(theme.band_field());
            v.widgets.inactive.bg_stroke =
                Stroke::new(1.0, theme.band_text_muted().gamma_multiply(0.28));
            v.widgets.hovered.bg_stroke =
                Stroke::new(1.0, theme.band_text_muted().gamma_multiply(0.5));
            v.widgets.active.bg_stroke = Stroke::new(1.0, theme.band_accent());
            v.selection.stroke = Stroke::new(1.5, theme.band_accent());
            v.text_cursor.stroke = Stroke::new(2.0, theme.band_accent());
            let out = TextEdit::singleline(&mut self.query)
                .id(ui.scope_id().with("alp_gallery_search"))
                .hint_text(strings::search_hint())
                .text_color(theme.band_text())
                .background_color(theme.band_field())
                .margin(Margin {
                    left: 30,
                    right: 8,
                    top: 5,
                    bottom: 5,
                })
                .min_size(SEARCH_SIZE)
                .desired_width(SEARCH_SIZE.x)
                .show(ui);
            alp_canvas::name_widget(ui.ctx(), out.response.id, &strings::search_hint());
            if out.response.changed() {
                self.reconcile_selection();
            }
            let r = out.response.rect;
            let glyph =
                Rect::from_center_size(pos2(r.left() + 16.0, r.center().y), vec2(12.0, 12.0));
            paint_icon(
                ui.painter(),
                ToolIcon::Search,
                glyph,
                Stroke::new(1.3, theme.band_text_muted()),
            );
            if std::mem::take(&mut self.focus_search) {
                out.response.request_focus();
            }
        });
    }

    fn sidebar(&mut self, ui: &mut Ui, theme: &Theme) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let all = matches!(self.filter, Filter::All);
        if sidebar_row(ui, theme, &strings::all(), all, Hue::Indigo.index()) {
            self.set_filter(Filter::All);
        }
        if sidebar_row(
            ui,
            theme,
            &strings::recent(),
            self.filter == Filter::Recent,
            Hue::Indigo.index(),
        ) {
            self.set_filter(Filter::Recent);
        }
        for c in GalleryCategory::ALL {
            let on = self.filter == Filter::Category(c);
            if sidebar_row(ui, theme, c.label(), on, category_hue(c)) {
                self.set_filter(Filter::Category(c));
            }
        }
    }

    fn footer(&mut self, ui: &mut Ui, theme: &Theme) -> Option<GalleryEvent> {
        let mut event = None;
        let entry = self.selected.and_then(|i| self.entries.get(i)).copied();
        let template = &mut self.template;
        let can_create = self.selected.is_some();
        let mut create = false;
        ui.allocate_ui_with_layout(
            ui.max_rect().size(),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = S6;
                if secondary_button(ui, theme, &strings::open_file()).clicked() {
                    event = Some(GalleryEvent::OpenFile);
                }
                if secondary_button(ui, theme, &strings::paste_clipboard()).clicked() {
                    event = Some(GalleryEvent::PasteClipboard);
                }
                ui.add_space(S5);
                if let Some(entry) = entry {
                    ui.label(RichText::new(strings::template()).color(theme.text_secondary()));
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let templates = entry.templates();
                    if templates.is_empty() {
                        ui.label(strings::blank());
                    } else {
                        let blank = strings::blank();
                        let mut items: Vec<(Option<ToolIcon>, &str)> =
                            templates.iter().map(|t| (None, t.name)).collect();
                        if entry.has_blank_choice() {
                            items.push((None, blank.as_str()));
                        }
                        let tutorial = strings::tutorial();
                        if entry.has_tutorial_choice() {
                            items.push((None, tutorial.as_str()));
                        }
                        let sel = (*template).min(items.len() - 1);
                        let hue = theme.hue(category_hue(entry.category()));
                        let hues = vec![hue; items.len()];
                        if let Some(i) = bindu_tabs_hued(
                            ui,
                            theme,
                            Surface::Panel,
                            "alp_gallery_templates",
                            &items,
                            sel,
                            false,
                            &hues,
                        ) {
                            *template = i;
                        }
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = S4;
                    ui.add_enabled_ui(can_create, |ui| {
                        create = primary_button(ui, theme, &strings::create()).clicked();
                    });
                    if secondary_button(ui, theme, &strings::cancel()).clicked() {
                        event = Some(GalleryEvent::Cancel);
                    }
                });
            },
        );
        if create {
            event = self.create_event();
        }
        event
    }

    /// The recent-files list: one row per file, the file name over its folder.
    fn recent_list(&mut self, ui: &mut Ui, theme: &Theme) -> Option<GalleryEvent> {
        let files = self.recent_files();
        if files.is_empty() {
            let (title, detail) = if self.recent.is_empty() {
                (strings::no_recent(), strings::no_recent_detail())
            } else {
                (strings::no_recent_match(), String::new())
            };
            empty_state(ui, theme, ToolIcon::Search, &title, &detail);
            return None;
        }
        let hue = Hue::Indigo.index();
        let mut event = None;
        ScrollArea::vertical()
            .id_salt("alp_gallery_recent_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add_space(S7);
                ui.label(
                    RichText::new(strings::recent_heading())
                        .font(font(ui.ctx(), Role::HeadingLarge))
                        .color(theme.hue_ink(hue)),
                );
                ui.add_space(10.0);
                for path in files {
                    if recent_row(ui, theme, path, hue) {
                        event = Some(GalleryEvent::OpenRecent(path.to_path_buf()));
                    }
                }
                ui.add_space(S7);
            });
        event
    }

    fn tiles(&mut self, ui: &mut Ui, theme: &Theme) -> Option<GalleryEvent> {
        if self.filter == Filter::Recent {
            return self.recent_list(ui, theme);
        }
        let groups = self.groups();
        let mut event = None;
        if groups.is_empty() {
            empty_state(ui, theme, ToolIcon::Search, &strings::no_match(), "");
            return None;
        }
        ScrollArea::vertical()
            .id_salt("alp_gallery_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (category, ids) in groups {
                    let hue = category_hue(category);
                    ui.add_space(S7);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = S3;
                        let (dot, _) = ui.allocate_exact_size(vec2(10.0, 16.0), Sense::empty());
                        ui.painter()
                            .circle_filled(dot.center(), 4.0, theme.hue(hue));
                        ui.label(
                            RichText::new(category.label())
                                .font(font(ui.ctx(), Role::HeadingLarge))
                                .color(theme.hue_ink(hue)),
                        );
                    });
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(TILE_GAP_X, TILE_GAP_Y);
                        for i in ids {
                            match self.tile(ui, i, theme, hue) {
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
                ui.add_space(S7);
            });
        // Build what the visible tiles asked for, a few per frame.
        self.previews.pump(ui.ctx(), PREVIEW_SIZE);
        event
    }

    /// One tile: a bordered well with the rendered starter diagram (or its source when it cannot
    /// be drawn) under a header strip with the type keyword, and a caption row with the name and
    /// the badges. No card box, no shadow, no lift.
    fn tile(&mut self, ui: &mut Ui, index: usize, theme: &Theme, hue: usize) -> CardClick {
        let entry = self.entries[index];
        let selected = self.selected == Some(index);
        let (_, slot) =
            ui.allocate_space(vec2(TILE_W, WELL_H + CAPTION_GAP + CAPTION_H + FORMAT_H));
        let hovered = ui.rect_contains_pointer(slot);
        let well = Rect::from_min_size(slot.min, vec2(TILE_W, WELL_H));
        let caption = Rect::from_min_size(
            pos2(slot.left(), well.bottom() + CAPTION_GAP),
            vec2(TILE_W, CAPTION_H),
        );
        let formats = Rect::from_min_max(pos2(slot.left(), caption.bottom()), slot.max);
        let radius_u8 = 11u8;
        let radius = CornerRadius::same(radius_u8);
        let dark = theme.appearance.is_dark();
        let painter = ui.painter_at(slot.expand(12.0));

        if selected {
            painter.rect_stroke(
                slot.expand(3.0),
                CornerRadius::same(14),
                Stroke::new(2.0, theme.hue(hue)),
                StrokeKind::Outside,
            );
        }
        // Frosted Glass well: subtle ambient shadow, card fill, tinted top glass header, specular rim.
        painter.add(theme.popup_shadow().as_shape(well, radius));
        painter.rect_filled(well, radius, theme.card_bg());
        let header = Rect::from_min_size(well.min, vec2(TILE_W, WELL_HEADER_H));
        painter.rect_filled(
            header,
            CornerRadius {
                nw: radius_u8,
                ne: radius_u8,
                sw: 0,
                se: 0,
            },
            theme.hue_soft(hue),
        );
        paint_glass_highlight(&painter, well, radius_u8, dark);
        let border = if hovered {
            theme.hue(hue)
        } else {
            theme.border()
        };
        painter.rect_stroke(well, radius, Stroke::new(1.0, border), StrokeKind::Inside);

        // The body of the well: the rendered diagram, or the source text when there is none.
        let body = Rect::from_min_max(pos2(well.left(), well.top() + WELL_HEADER_H), well.max);
        let area = body.shrink(PREVIEW_PAD);
        let template = if selected { self.template } else { 0 };
        let state = if entry.is_canvas() {
            let key = entry.preview_key(0, theme.appearance.is_dark());
            self.previews.get_art(
                ui.ctx(),
                key,
                &|dark| Some(crate::gallery_preview::free_hand_art(dark)),
                area.size(),
            )
        } else if entry.is_code_only() {
            let key = entry.preview_key(0, theme.appearance.is_dark());
            let kind = entry.kind;
            self.previews.get_art(
                ui.ctx(),
                key,
                &|dark| kind.and_then(|k| k.gallery_art(dark)),
                area.size(),
            )
        } else {
            let key = entry.preview_key(template, theme.appearance.is_dark());
            self.previews
                .get(ui.ctx(), key, &entry.starter(template), area.size())
        };
        let show_source = matches!(state, PreviewState::Failed);
        if let PreviewState::Ready(shapes) = state {
            let mut shapes = shapes.to_vec();
            for s in &mut shapes {
                s.translate(area.min.to_vec2());
            }
            ui.painter_at(body.shrink(1.0)).extend(shapes);
        }

        let preview_font = egui::FontId::monospace(10.0);
        let text = if entry.is_canvas() {
            ".alpdiag".to_owned()
        } else {
            entry.starter(0)
        };
        // Skip front matter so the header strip always shows the type keyword.
        let mut lines: Vec<&str> = text.lines().collect();
        if lines.first().is_some_and(|l| l.trim() == "---") {
            if let Some(end) = lines.iter().skip(1).position(|l| l.trim() == "---") {
                lines.drain(..end + 2);
            }
        }
        if show_source && lines.len() <= 1 {
            // Nothing but the header to show: say how the type is edited.
            let painter = ui.painter_at(body);
            let keyword = lines.first().map_or("", |l| l.trim());
            painter.text(
                body.center() - vec2(0.0, 8.0),
                Align2::CENTER_CENTER,
                keyword,
                egui::FontId::monospace(17.0),
                theme.hue_ink(hue),
            );
            painter.text(
                body.center() + vec2(0.0, 14.0),
                Align2::CENTER_CENTER,
                strings::code_only_hint(),
                egui::FontId::proportional(11.0),
                theme.text_secondary(),
            );
        }
        let rows = if show_source { PREVIEW_LINES - 1 } else { 1 };
        for (row, line) in lines.iter().take(rows).enumerate() {
            let shown: String = line.chars().take(PREVIEW_COLS).collect();
            let (y, colour) = if row == 0 {
                (
                    well.top() + (WELL_HEADER_H - 12.0) / 2.0,
                    theme.hue_ink(hue),
                )
            } else {
                (
                    well.top() + WELL_HEADER_H + S3 + (row - 1) as f32 * 13.0,
                    theme.text_secondary(),
                )
            };
            painter.text(
                pos2(well.left() + S5, y),
                Align2::LEFT_TOP,
                shown,
                preview_font.clone(),
                colour,
            );
        }

        // Badges, right-aligned in the caption row; the name takes what they leave.
        let mut badges = ui.new_child(
            UiBuilder::new()
                .max_rect(caption)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        badges.spacing_mut().item_spacing.x = S2;
        if entry.is_code_only() {
            pill(
                &mut badges,
                theme,
                &strings::code_only_badge(),
                theme.link(),
                theme.control_fill(),
            );
        }
        if entry.is_beta() {
            pill(
                &mut badges,
                theme,
                &strings::beta_badge(),
                theme.warning_text(),
                theme.control_fill(),
            );
        }
        let name_right = if badges.min_rect().is_positive() {
            badges.min_rect().left() - S3
        } else {
            caption.right()
        };
        let name_clip = Rect::from_min_max(caption.min, pos2(name_right, caption.bottom()));
        ui.painter_at(name_clip).text(
            pos2(caption.left() + S2, caption.center().y),
            Align2::LEFT_CENTER,
            entry.name(),
            font(ui.ctx(), Role::HeadingLarge),
            theme.text_primary(),
        );

        // The format icons under the name: Mermaid and Python, greyed out when not available.
        let compat = entry.compat();
        let mut x = formats.left() + S2;
        for (n, (name, colour, on, tip_on, tip_off)) in [
            (
                "Mermaid",
                theme.format_mermaid(),
                compat.mermaid,
                strings::mermaid_on(),
                strings::mermaid_off(),
            ),
            (
                "Python",
                theme.format_python(),
                compat.python,
                strings::python_on(),
                strings::python_off(),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let colour = if on {
                colour
            } else {
                theme.text_secondary().gamma_multiply(0.45)
            };
            let galley =
                ui.painter()
                    .layout_no_wrap(name.to_owned(), font(ui.ctx(), Role::Label), colour);
            let r = Rect::from_min_size(
                pos2(x, formats.center().y - galley.size().y / 2.0),
                galley.size(),
            );
            x = r.right() + S4;
            ui.painter().galley(r.min, galley, colour);
            let tip = if on { tip_on } else { tip_off };
            ui.interact(
                r.expand(2.0),
                ui.scope_id().with(("alp_gallery_format", index, n)),
                Sense::hover(),
            )
            .on_hover_text(tip);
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
            focus_ring(ui.painter(), slot.expand(3.0), theme);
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

/// One recent-file row: the file name (primary) and its folder (secondary) on a hover-tinted
/// strip. Returns true when clicked.
fn recent_row(ui: &mut Ui, theme: &Theme, path: &Path, hue: usize) -> bool {
    let name = path
        .file_name()
        .map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy())
        .into_owned();
    let folder = path
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
    if ui.is_rect_visible(rect) {
        if resp.hovered() || resp.has_focus() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(8), theme.hue_soft(hue));
        }
        let painter = ui.painter_at(rect);
        let x = rect.left() + S5;
        painter.text(
            pos2(x, rect.top() + 6.0),
            Align2::LEFT_TOP,
            &name,
            font(ui.ctx(), Role::Body),
            theme.text_primary(),
        );
        painter.text(
            pos2(x, rect.top() + 24.0),
            Align2::LEFT_TOP,
            &folder,
            font(ui.ctx(), Role::Label),
            theme.text_secondary(),
        );
        if resp.has_focus() {
            focus_ring(ui.painter(), rect, theme);
        }
    }
    resp.clicked()
}

/// One 28 pt sidebar row. The selected row has a bindu at its left and a semibold label; the
/// others are muted, turning primary under the pointer. No fills.
fn sidebar_row(ui: &mut Ui, theme: &Theme, label: &str, selected: bool, hue: usize) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    if ui.is_rect_visible(rect) {
        let (role, color) = if selected {
            (Role::HeadingLarge, theme.hue_ink(hue))
        } else if resp.hovered() {
            (Role::Body, theme.text_primary())
        } else {
            (Role::Body, theme.text_secondary())
        };
        // Every category wears its pigment as a dot; the selected one is a tinted row with a
        // full bindu.
        let dot = pos2(rect.left() + 10.0, rect.center().y);
        if selected {
            let pill_r = rect.shrink2(vec2(0.0, 2.0));
            ui.painter()
                .rect_filled(pill_r, CornerRadius::same(10), theme.hue_soft(hue));
            paint_glass_highlight(ui.painter(), pill_r, 10, theme.appearance.is_dark());
            bindu(ui.painter(), dot, theme.hue(hue));
            ui.painter()
                .circle_stroke(dot, 4.5, Stroke::new(1.0, theme.hue(hue)));
        } else {
            ui.painter().circle_filled(dot, 2.5, theme.hue(hue));
        }
        let x = rect.left() + 22.0;
        let room = rect.right() - x - 6.0;
        let mut f = font(ui.ctx(), role);
        let mut galley = ui
            .painter()
            .layout_no_wrap(label.to_owned(), f.clone(), color);
        // A long label shrinks to fit instead of clipping.
        if galley.size().x > room {
            f.size = (f.size * room / galley.size().x).max(9.0);
            galley = ui.painter().layout_no_wrap(label.to_owned(), f, color);
        }
        ui.painter_at(rect).galley(
            pos2(x, rect.center().y - galley.size().y / 2.0),
            galley,
            color,
        );
        if resp.has_focus() {
            focus_ring(ui.painter(), rect, theme);
        }
    }
    resp.clicked()
}

/// Static pulli dots over the whole floor: `grid_dot` at 60 %, 20 pt apart, 2 pt across.
fn paint_pulli_floor(ui: &mut Ui, theme: &Theme) {
    let rect = ui.max_rect();
    let clip = ui.clip_rect().intersect(rect);
    let painter = ui.painter_at(clip);
    let colour = theme.grid_dot().gamma_multiply(0.6);
    let first_x = (clip.left() / PULLI_STEP).ceil() * PULLI_STEP;
    let first_y = (clip.top() / PULLI_STEP).ceil() * PULLI_STEP;
    let mut y = first_y;
    while y < clip.bottom() {
        let mut x = first_x;
        while x < clip.right() {
            painter.circle_filled(pos2(x, y), 1.0, colour);
            x += PULLI_STEP;
        }
        y += PULLI_STEP;
    }
}

/// The lotus mark of the band: eight petals in `band_text` (1.2 pt strokes) around a 3 pt
/// `band_accent` bindu. Brand decoration of the gallery only; never exported.
fn paint_lotus_mark(painter: &egui::Painter, centre: Pos2, size: f32, theme: &Theme) {
    let r = size / 2.0;
    for k in 0..8 {
        let stroke = Stroke::new(1.3, theme.band_hue(k));
        let angle = k as f32 * std::f32::consts::TAU / 8.0;
        let (axis, normal) = (
            vec2(angle.cos(), angle.sin()),
            vec2(-angle.sin(), angle.cos()),
        );
        let steps = 10;
        let side = |sign: f32| -> Vec<Pos2> {
            (0..=steps)
                .map(|i| {
                    let u = i as f32 / steps as f32;
                    let half = (u * std::f32::consts::PI).sin() * 0.19 * r * 2.0 * sign;
                    centre + axis * (u * r) + normal * half
                })
                .collect()
        };
        let mut outline = side(1.0);
        outline.extend(side(-1.0).into_iter().rev());
        painter.add(Shape::closed_line(outline, stroke));
    }
    painter.circle_filled(centre, 1.5, theme.band_accent());
}

enum CardClick {
    None,
    Select,
    Create,
}
