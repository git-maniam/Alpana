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
use egui::{Align2, FontId, Key, Modifiers, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui};

use crate::theme::Theme;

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

const CARD_W: f32 = 150.0;
const CARD_H: f32 = 112.0;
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

        egui::Panel::top("alp_gallery_header").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading(strings::TITLE);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let resp = ui.add(
                        TextEdit::singleline(&mut self.query)
                            .id(ui.scope_id().with("alp_gallery_search"))
                            .hint_text(strings::SEARCH_HINT)
                            .desired_width(240.0),
                    );
                    if std::mem::take(&mut self.focus_search) {
                        resp.request_focus();
                    }
                });
            });
        });

        egui::Panel::bottom("alp_gallery_footer").show(ui, |ui| {
            if let Some(e) = self.footer(ui, theme) {
                event = Some(e);
            }
        });

        egui::Panel::left("alp_gallery_sidebar")
            .resizable(false)
            .exact_size(150.0)
            .show(ui, |ui| {
                ui.add_space(6.0);
                let all = matches!(self.filter, Filter::All);
                if ui.selectable_label(all, strings::ALL).clicked() {
                    self.filter = Filter::All;
                }
                for c in GalleryCategory::ALL {
                    let on = self.filter == Filter::Category(c);
                    if ui.selectable_label(on, c.label()).clicked() {
                        self.filter = Filter::Category(c);
                    }
                }
            });

        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(e) = self.cards(ui, theme) {
                event = Some(e);
            }
        });
        event
    }

    fn footer(&mut self, ui: &mut Ui, theme: &Theme) -> Option<GalleryEvent> {
        let mut event = None;
        ui.add_space(4.0);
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
        }
        ui.horizontal(|ui| {
            if ui.button(strings::OPEN_FILE).clicked() {
                event = Some(GalleryEvent::OpenFile);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let create =
                    egui::Button::new(RichText::new(strings::CREATE).color(theme.on_accent()))
                        .fill(theme.accent());
                let can_create = self.selected.is_some();
                if ui.add_enabled(can_create, create).clicked() {
                    event = self.create_event();
                }
                if ui.button(strings::CANCEL).clicked() {
                    event = Some(GalleryEvent::Cancel);
                }
            });
        });
        ui.add_space(4.0);
        event
    }

    fn cards(&mut self, ui: &mut Ui, theme: &Theme) -> Option<GalleryEvent> {
        let groups = self.groups();
        let mut event = None;
        if groups.is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new(strings::NO_MATCH).color(theme.text_secondary()));
            return None;
        }
        ScrollArea::vertical()
            .id_salt("alp_gallery_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (category, ids) in groups {
                    ui.add_space(6.0);
                    ui.label(RichText::new(category.label()).strong());
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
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
        let (_, rect) = ui.allocate_space(egui::vec2(CARD_W, CARD_H));
        let resp = ui.interact(
            rect,
            ui.scope_id().with(("alp_gallery_card", index)),
            Sense::click(),
        );
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, selected, entry.name())
        });
        let fill = if selected || resp.hovered() {
            theme.selection_fill()
        } else {
            theme.panel_bg()
        };
        let stroke = if selected {
            Stroke::new(2.0, theme.accent())
        } else {
            Stroke::new(1.0, theme.grid_dot())
        };
        let painter = ui.painter_at(rect);
        painter.rect(rect, 6.0, fill, stroke, egui::StrokeKind::Inside);
        let text = starter_text(entry.kind, 0);
        for (row, line) in text.lines().take(PREVIEW_LINES).enumerate() {
            let shown: String = line.chars().take(PREVIEW_COLS).collect();
            painter.text(
                rect.min + egui::vec2(8.0, 8.0 + row as f32 * 13.0),
                Align2::LEFT_TOP,
                shown,
                FontId::monospace(10.0),
                theme.text_secondary(),
            );
        }
        let name_pos = rect.left_bottom() + egui::vec2(8.0, -8.0);
        let name = painter.text(
            name_pos,
            Align2::LEFT_BOTTOM,
            entry.name(),
            FontId::proportional(13.0),
            ui.visuals().strong_text_color(),
        );
        let mut x = name.right() + 6.0;
        for (badge, color) in [
            (
                entry.is_beta().then_some(strings::BETA_BADGE),
                theme.warning_text(),
            ),
            (
                entry.is_code_only().then_some(strings::CODE_ONLY_BADGE),
                theme.link(),
            ),
        ] {
            if let Some(b) = badge {
                let r = painter.text(
                    egui::pos2(x, name_pos.y),
                    Align2::LEFT_BOTTOM,
                    b,
                    FontId::proportional(10.0),
                    color,
                );
                x = r.right() + 4.0;
            }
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

enum CardClick {
    None,
    Select,
    Create,
}
