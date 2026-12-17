//! The palette panel (spec §7.4): the items of the current diagram type in collapsible
//! sections, with search, a "Recent" section, click-to-arm, double-click-to-place and drag.
//! Below them, the collapsed "Other Shapes" section holds the items of every other diagram type,
//! grouped by gallery category and type ([`OtherPalette`]); their events carry ids made by
//! [`foreign_item_id`], and using one asks to change the diagram type (ADR-0013).
//!
//! The panel knows nothing about diagram types. Its content is an [`alp_core::schema::Palette`];
//! item icons come from the caller as small [`alp_render::Scene`]s. Colours come from [`Theme`]
//! accessors only, in two places: [`PalettePanel::collapsing`] paints every section header and
//! [`PalettePanel::paint_cell`] every item.

use alp_core::schema::{Palette, PaletteAction, PaletteItem};
use alp_render::{Prim, Scene};
use egui::{
    Align2, Color32, CursorIcon, FontId, Id, Key, LayerId, Margin, Modifiers, Order, Painter, Pos2,
    Rect, RichText, ScrollArea, Sense, Shape, Stroke, TextEdit, Ui, WidgetInfo,
};
use kurbo::{PathEl, Shape as _};

use crate::theme::chrome::{empty_state, focus_ring, paint_glass_highlight};
use crate::theme::{font, Role, Theme, CORNER_RADIUS, S2, S4, SMALL_SIZE};
use crate::toolbar::{icon_only, paint_icon, ToolIcon, ICON_ONLY_SIZE};

/// Number of items the "Recent" section remembers.
pub const RECENT_MAX: usize = 6;

/// Width of an item cell in points.
const CELL_W: f32 = 40.0;
/// Height of the icon area inside a cell.
const ICON_H: f32 = 22.0;
/// Left margin of the search field: the 10 pt glyph inset, the 12 pt magnifier and an 8 pt gap.
const SEARCH_GLYPH_INSET: f32 = 30.0;
/// Height of the search field.
const SEARCH_H: f32 = 28.0;
/// Height of a section header.
const SECTION_H: f32 = 28.0;
/// Opacity of an item glyph at rest.
const GLYPH_OPACITY: f32 = 0.85;
/// Indent of the body of a nested section (a category or a diagram type under Other Shapes).
const NESTED_INDENT: f32 = S4;
/// Prefix of an item id from another diagram type: `@other/<key>/<item id>`.
const FOREIGN_PREFIX: &str = "@other/";

/// UI strings of the palette. Mermaid keywords and type names are never translated.
pub mod strings {
    use alp_i18n::tr;

    /// Title of the synthesised section of recently used items.
    pub fn recent() -> String {
        tr("palette-recent")
    }

    /// Title of the section with the shapes of every other diagram type.
    pub fn other_shapes() -> String {
        tr("palette-other-shapes")
    }

    /// Search field hint.
    pub fn search_hint() -> String {
        tr("palette-search-hint")
    }

    /// Tooltip of the button that clears the search.
    pub fn clear_search() -> String {
        tr("palette-clear-search")
    }

    /// Empty search result.
    pub fn no_match() -> String {
        tr("palette-no-match")
    }
}

/// The palette of another diagram type, shown under "Other Shapes".
#[derive(Debug, Clone)]
pub struct OtherPalette {
    /// Stable key of the type (its id); part of the ids made by [`foreign_item_id`].
    pub key: String,
    /// Section title: the type's display name.
    pub title: String,
    /// The group the type is listed under (its gallery category). Groups appear in the order of
    /// their first type.
    pub group: String,
    /// The type's items.
    pub palette: Palette,
}

/// The id a palette event, drag payload or armed tool carries for item `item` of the other
/// diagram type `key`. Own items keep their plain id.
#[must_use]
pub fn foreign_item_id(key: &str, item: &str) -> String {
    format!("{FOREIGN_PREFIX}{key}/{item}")
}

/// `(key, item id)` of an id made by [`foreign_item_id`]; `None` for an own item id.
#[must_use]
pub fn split_foreign_item_id(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix(FOREIGN_PREFIX)?.split_once('/')
}

/// How deep a collapsible section sits; decides its header style and body indent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    /// A section of the current type, "Recent" or "Other Shapes".
    Top,
    /// A gallery category under "Other Shapes".
    Group,
    /// A diagram type inside a category.
    Kind,
}

/// The egui drag-and-drop payload of a palette drag, shared with the canvas so that it accepts
/// the drop.
pub use alp_canvas::PaletteDragPayload;

/// Something the user did in the palette that the application must act on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteEvent {
    /// The item with this id is now the armed tool; the next canvas click places it.
    Arm(String),
    /// Nothing is armed any more (Esc, or a click on the armed item).
    Disarm,
    /// Double-click: place the item in the centre of the viewport (or next to the selection).
    PlaceAtCentre(String),
    /// An edge item was chosen: it is the default style of new connections.
    EdgeStyle(String),
}

/// State of the palette panel: the search text, the armed item and the recent list.
///
/// The caller owns persistence of the recent list through [`PalettePanel::recent`] and
/// [`PalettePanel::set_recent`], and keeps one panel per diagram type.
#[derive(Debug, Clone, Default)]
pub struct PalettePanel {
    search: String,
    armed: Option<String>,
    edge_style: Option<String>,
    recent: Vec<String>,
    /// How many leading palette sections are pinned (CR-009).
    pinned: usize,
}

impl PalettePanel {
    /// An empty panel: nothing armed, no search text, no recent items.
    pub fn new() -> Self {
        Self::default()
    }

    /// Id of the armed item, if any.
    pub fn armed(&self) -> Option<&str> {
        self.armed.as_deref()
    }

    /// Arms an item (or disarms with `None`), for example when the canvas placed the item and
    /// the tool went back to Select.
    pub fn set_armed(&mut self, armed: Option<String>) {
        self.armed = armed;
    }

    /// Id of the edge item that is the current default connection style, if any.
    pub fn edge_style(&self) -> Option<&str> {
        self.edge_style.as_deref()
    }

    /// Marks an edge item as the current default connection style.
    pub fn set_edge_style(&mut self, id: Option<String>) {
        self.edge_style = id;
    }

    /// Pins the first `n` sections of the palette: they are drawn above the scrolling sections,
    /// cannot be collapsed and are never filtered by the search (CR-009).
    pub fn set_pinned(&mut self, n: usize) {
        self.pinned = n;
    }

    /// Number of pinned leading sections.
    pub fn pinned(&self) -> usize {
        self.pinned
    }

    /// Ids of the recently used items, most recent first, at most [`RECENT_MAX`].
    pub fn recent(&self) -> &[String] {
        &self.recent
    }

    /// Restores the recent list (most recent first); duplicates are dropped and the list is cut
    /// to [`RECENT_MAX`].
    pub fn set_recent(&mut self, ids: Vec<String>) {
        self.recent.clear();
        for id in ids {
            if !self.recent.contains(&id) && self.recent.len() < RECENT_MAX {
                self.recent.push(id);
            }
        }
    }

    /// The current search text.
    pub fn search(&self) -> &str {
        &self.search
    }

    /// Replaces the search text.
    pub fn set_search(&mut self, text: impl Into<String>) {
        self.search = text.into();
    }

    fn touch_recent(&mut self, id: &str) {
        self.recent.retain(|r| r != id);
        self.recent.insert(0, id.to_owned());
        self.recent.truncate(RECENT_MAX);
    }

    /// Draws the panel and returns what the user did, in order.
    ///
    /// `icon` returns the scene to draw as the item's icon (the caller renders
    /// [`PaletteItem::icon_shape`] with the diagram type's scene builder), or `None` for a
    /// plain placeholder.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        theme: &Theme,
        icon: &dyn Fn(&PaletteItem) -> Option<Scene>,
    ) -> Vec<PaletteEvent> {
        self.show_with_others(ui, palette, &[], theme, icon, &|_, _| None)
    }

    /// [`PalettePanel::show`] followed by the "Other Shapes" section with `others` (collapsed by
    /// default; a search opens every section with a match). `other_icon` gets the
    /// [`OtherPalette::key`] and the item. Events of those items carry [`foreign_item_id`]s.
    pub fn show_with_others(
        &mut self,
        ui: &mut Ui,
        palette: &Palette,
        others: &[OtherPalette],
        theme: &Theme,
        icon: &dyn Fn(&PaletteItem) -> Option<Scene>,
        other_icon: &dyn Fn(&str, &PaletteItem) -> Option<Scene>,
    ) -> Vec<PaletteEvent> {
        let mut events = Vec::new();

        if self.armed.is_some() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.armed = None;
            events.push(PaletteEvent::Disarm);
        }

        self.search_box(ui, theme);

        let query = self.search.trim().to_owned();
        let searching = !query.is_empty();
        let mut shown_any = false;

        let pinned = self.pinned.min(palette.sections.len());
        for section in &palette.sections[..pinned] {
            let items: Vec<&PaletteItem> = section.items.iter().collect();
            sub_caption(ui, theme, &section.title);
            self.items_grid(ui, &section.title, &items, None, theme, icon, &mut events);
            ui.add_space(4.0);
            ui.separator();
        }

        ScrollArea::vertical()
            .id_salt("alp_palette_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let ev = &mut events;
                if !searching {
                    let recent: Vec<&PaletteItem> = self
                        .recent
                        .iter()
                        .filter_map(|id| find_item(palette, id))
                        .collect();
                    if !recent.is_empty() {
                        shown_any = true;
                        let title = &strings::recent();
                        self.collapsing(
                            ui,
                            theme,
                            title,
                            title,
                            Level::Top,
                            true,
                            false,
                            |p, ui| {
                                p.items_grid(ui, title, &recent, None, theme, icon, ev);
                            },
                        );
                    }
                }
                // Sections titled "Parent › Child" nest under one collapsible parent (Architecture:
                // "AWS › Analytics"). A palette with parents opens nothing; a long flat palette
                // opens only its first sections; a closed section builds no tiles.
                let nested = palette
                    .sections
                    .iter()
                    .any(|s| s.title.contains(PARENT_SEP));
                let many = palette.sections.len() > MANY_SECTIONS;
                let mut index = pinned;
                while index < palette.sections.len() {
                    let section = &palette.sections[index];
                    let (parent, _) = split_title(&section.title);
                    let Some(parent) = parent else {
                        let items: Vec<&PaletteItem> = section
                            .items
                            .iter()
                            .filter(|it| item_matches(it, &query))
                            .collect();
                        let open = !nested && (!many || index < OPEN_SECTIONS);
                        index += 1;
                        if items.is_empty() {
                            continue;
                        }
                        shown_any = true;
                        let title = section.title.as_str();
                        self.collapsing(
                            ui,
                            theme,
                            title,
                            title,
                            Level::Top,
                            open,
                            searching,
                            |p, ui| {
                                p.items_grid(ui, title, &items, None, theme, icon, ev);
                            },
                        );
                        continue;
                    };
                    // The run of sections sharing this parent.
                    let end = palette.sections[index..]
                        .iter()
                        .position(|x| split_title(&x.title).0 != Some(parent))
                        .map_or(palette.sections.len(), |n| index + n);
                    let children: Vec<(&str, Vec<&PaletteItem>)> = palette.sections[index..end]
                        .iter()
                        .map(|x| {
                            let items = x
                                .items
                                .iter()
                                .filter(|it| item_matches(it, &query))
                                .collect();
                            (split_title(&x.title).1, items)
                        })
                        .filter(|(_, items): &(&str, Vec<&PaletteItem>)| !items.is_empty())
                        .collect();
                    index = end;
                    if children.is_empty() {
                        continue;
                    }
                    shown_any = true;
                    self.collapsing(
                        ui,
                        theme,
                        parent,
                        parent,
                        Level::Top,
                        false,
                        searching,
                        |p, ui| {
                            for (child, items) in &children {
                                let salt = format!("{parent}{PARENT_SEP}{child}");
                                p.collapsing(
                                    ui,
                                    theme,
                                    &salt,
                                    child,
                                    Level::Kind,
                                    false,
                                    searching,
                                    |p, ui| {
                                        p.items_grid(ui, &salt, items, None, theme, icon, ev);
                                    },
                                );
                            }
                        },
                    );
                }
                shown_any |= self.other_shapes(ui, others, &query, theme, other_icon, ev);
                if !shown_any {
                    empty_state(ui, theme, ToolIcon::Search, &strings::no_match(), "");
                }
            });
        events
    }

    /// The "Other Shapes" section: category, then diagram type, then the type's items. Returns
    /// whether anything was shown (some item matches `query`).
    fn other_shapes(
        &mut self,
        ui: &mut Ui,
        others: &[OtherPalette],
        query: &str,
        theme: &Theme,
        other_icon: &dyn Fn(&str, &PaletteItem) -> Option<Scene>,
        events: &mut Vec<PaletteEvent>,
    ) -> bool {
        type Sections<'a> = Vec<(&'a str, Vec<&'a PaletteItem>)>;
        let searching = !query.is_empty();
        let matched: Vec<(&OtherPalette, Sections<'_>)> = others
            .iter()
            .filter_map(|o| {
                // Typing a type's name lists all of its items.
                let all = searching && text_matches(&o.title, query);
                let sections: Sections<'_> = o
                    .palette
                    .sections
                    .iter()
                    .filter_map(|s| {
                        let items: Vec<&PaletteItem> = s
                            .items
                            .iter()
                            .filter(|it| all || item_matches(it, query))
                            .collect();
                        (!items.is_empty()).then_some((s.title.as_str(), items))
                    })
                    .collect();
                (!sections.is_empty()).then_some((o, sections))
            })
            .collect();
        if matched.is_empty() {
            return false;
        }
        let mut groups: Vec<&str> = Vec::new();
        for (o, _) in &matched {
            if !groups.contains(&o.group.as_str()) {
                groups.push(&o.group);
            }
        }
        // Dev switch for screenshots (debug builds only): `ALPANA_PALETTE_EXPAND_OTHER=1` opens
        // Other Shapes, its categories and the first diagram type; `=groups` only the first two.
        let dev = cfg!(debug_assertions)
            .then(|| std::env::var("ALPANA_PALETTE_EXPAND_OTHER").ok())
            .flatten();
        let expand = dev.is_some();
        let first_key = matched
            .first()
            .map(|(o, _)| o.key.as_str())
            .filter(|_| dev.as_deref() != Some("groups"));
        let title = &strings::other_shapes();
        self.collapsing(
            ui,
            theme,
            title,
            title,
            Level::Top,
            expand,
            searching,
            |p, ui| {
                for group in groups {
                    let salt = format!("{FOREIGN_PREFIX}{group}");
                    p.collapsing(
                        ui,
                        theme,
                        &salt,
                        group,
                        Level::Group,
                        expand,
                        searching,
                        |p, ui| {
                            for (o, sections) in matched.iter().filter(|(o, _)| o.group == group) {
                                let open = expand && first_key == Some(o.key.as_str());
                                let salt = format!("{FOREIGN_PREFIX}{}", o.key);
                                let level = Level::Kind;
                                p.collapsing(
                                    ui,
                                    theme,
                                    &salt,
                                    &o.title,
                                    level,
                                    open,
                                    searching,
                                    |p, ui| {
                                        let icon = |it: &PaletteItem| other_icon(&o.key, it);
                                        for (title, items) in sections {
                                            if sections.len() > 1 {
                                                sub_caption(ui, theme, title);
                                            }
                                            let key = format!("{}/{title}", o.key);
                                            p.items_grid(
                                                ui,
                                                &key,
                                                items,
                                                Some(&o.key),
                                                theme,
                                                &icon,
                                                events,
                                            );
                                        }
                                    },
                                );
                            }
                        },
                    );
                }
            },
        );
        true
    }

    fn search_box(&mut self, ui: &mut Ui, theme: &Theme) {
        ui.horizontal(|ui| {
            let clear_w = if self.search.is_empty() {
                0.0
            } else {
                ICON_ONLY_SIZE.x + ui.spacing().item_spacing.x
            };
            let w = (ui.available_width() - clear_w).max(40.0);
            let out = ui
                .scope(|ui| {
                    // Field look: controlBg fill, 1 px border, radius 5; the focus ring is drawn
                    // below, so egui's own focus outline is hidden underneath it.
                    let v = ui.visuals_mut();
                    v.extreme_bg_color = theme.control_bg();
                    for (wv, stroke) in [
                        (&mut v.widgets.inactive, theme.border()),
                        (&mut v.widgets.hovered, theme.border_strong()),
                        (&mut v.widgets.active, theme.border_strong()),
                    ] {
                        wv.bg_stroke = Stroke::new(1.0, stroke);
                        wv.corner_radius = egui::CornerRadius::same(CORNER_RADIUS);
                    }
                    let search_id = ui.scope_id().with("alp_palette_search");
                    let out = TextEdit::singleline(&mut self.search)
                        .id(search_id)
                        .hint_text(strings::search_hint())
                        .margin(Margin {
                            left: SEARCH_GLYPH_INSET as i8,
                            right: 6,
                            top: 5,
                            bottom: 5,
                        })
                        .min_size(egui::vec2(0.0, SEARCH_H))
                        .desired_width(w)
                        .show(ui);
                    alp_canvas::name_widget(ui.ctx(), search_id, &strings::search_hint());
                    out
                })
                .inner;
            // The glyph is painted over the field's left margin; it adds no widget.
            let r = out.response.rect;
            let glyph = Rect::from_center_size(
                Pos2::new(r.left() + 16.0, r.center().y),
                egui::vec2(12.0, 12.0),
            );
            paint_icon(
                ui.painter(),
                ToolIcon::Search,
                glyph,
                Stroke::new(1.3, theme.text_secondary()),
            );
            if out.response.has_focus() {
                focus_ring(ui.painter(), r, theme);
            }
            if !self.search.is_empty()
                && icon_only(ui, ToolIcon::Close, &strings::clear_search(), false).clicked()
            {
                self.search.clear();
            }
        });
        ui.add_space(S2 * 2.0);
    }

    /// A collapsible section: the one place that paints a section header (chevron and title,
    /// styled by `level`). The open state lives in egui memory under `salt`. `force_open` (a
    /// search) shows the body under a separate id, so the remembered state survives the search.
    #[allow(clippy::too_many_arguments)]
    fn collapsing(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        salt: &str,
        title: &str,
        level: Level,
        default_open: bool,
        force_open: bool,
        body: impl FnOnce(&mut Self, &mut Ui),
    ) {
        let hue = section_hue(salt);
        let dot_color = theme.hue(hue);
        let chevron_color = theme.text_secondary();
        let (font_id, color) = match level {
            Level::Top => (font(ui.ctx(), Role::Heading), theme.text_primary()),
            Level::Group => (font(ui.ctx(), Role::Label), theme.text_secondary()),
            Level::Kind => (font(ui.ctx(), Role::Body), theme.text_primary()),
        };
        let mut header =
            egui::CollapsingHeader::new(RichText::new(title).font(font_id).color(color))
                .id_salt(("alp_palette_section", salt, force_open))
                .default_open(default_open)
                .icon(move |ui, openness, response| {
                    let icon = if openness > 0.5 {
                        ToolIcon::ChevronDown
                    } else {
                        ToolIcon::ChevronRight
                    };
                    let center = response.rect.center();
                    if level == Level::Top {
                        ui.painter().circle_filled(
                            Pos2::new(center.x - 4.0, center.y),
                            3.0,
                            dot_color,
                        );
                        let r = Rect::from_center_size(
                            Pos2::new(center.x + 5.0, center.y),
                            egui::vec2(9.0, 9.0),
                        );
                        paint_icon(ui.painter(), icon, r, Stroke::new(1.3, chevron_color));
                    } else {
                        let r = Rect::from_center_size(center, egui::vec2(10.0, 10.0));
                        paint_icon(ui.painter(), icon, r, Stroke::new(1.3, chevron_color));
                    }
                });
        if force_open {
            header = header.open(Some(true));
        }
        let indent = if level == Level::Top {
            0.0
        } else {
            NESTED_INDENT
        };
        ui.scope(|ui| {
            ui.spacing_mut().interact_size.y = if level == Level::Top {
                SECTION_H
            } else {
                SECTION_H - 4.0
            };
            ui.spacing_mut().indent = indent;
            ui.spacing_mut().icon_spacing = 10.0;
            header.show(ui, |ui| body(self, ui));
        });
    }

    /// Item cells of one section, wrapped into rows. `foreign` is the [`OtherPalette::key`] of
    /// an item of another diagram type.
    #[allow(clippy::too_many_arguments)]
    fn items_grid(
        &mut self,
        ui: &mut Ui,
        section: &str,
        items: &[&PaletteItem],
        foreign: Option<&str>,
        theme: &Theme,
        icon: &dyn Fn(&PaletteItem) -> Option<Scene>,
        events: &mut Vec<PaletteEvent>,
    ) {
        let gap = 6.0;
        let tile_w = ((ui.available_width() - gap) / 2.0).clamp(72.0, 136.0);
        let tile_h = 60.0;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
            for item in items {
                self.item_cell(
                    ui,
                    section,
                    item,
                    foreign,
                    (tile_w, tile_h),
                    theme,
                    icon,
                    events,
                );
            }
        });
        ui.add_space(S4);
    }

    #[allow(clippy::too_many_arguments)]
    fn item_cell(
        &mut self,
        ui: &mut Ui,
        section: &str,
        item: &PaletteItem,
        foreign: Option<&str>,
        size: (f32, f32),
        theme: &Theme,
        icon: &dyn Fn(&PaletteItem) -> Option<Scene>,
        events: &mut Vec<PaletteEvent>,
    ) {
        let id = match foreign {
            Some(key) => foreign_item_id(key, &item.id),
            None => item.id.clone(),
        };
        let is_edge = matches!(item.action, PaletteAction::EdgeStyle { .. });
        let selected = if is_edge {
            self.edge_style.as_deref() == Some(id.as_str())
        } else {
            self.armed.as_deref() == Some(id.as_str())
        };

        // No child ui here: the cells must take part in the parent's line wrapping.
        let (_, rect) = ui.allocate_space(egui::vec2(size.0, size.1));
        let resp = ui.interact(
            rect,
            ui.scope_id().with(("alp_palette_item", section, &id)),
            Sense::click_and_drag(),
        );
        resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, selected, &item.name));
        resp.dnd_set_drag_payload(PaletteDragPayload(id.clone()));

        if ui.is_rect_visible(rect) {
            self.paint_cell(
                ui,
                rect,
                item,
                &resp,
                (selected, section_hue(section)),
                theme,
                icon,
            );
        }
        if resp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            paint_drag_ghost(ui, item, theme, icon);
        }

        let hint_resp = resp.clone();
        hint_resp.on_hover_ui(|ui| {
            ui.label(RichText::new(&item.name).strong());
            if !item.syntax_hint.is_empty() {
                ui.label(RichText::new(&item.syntax_hint).monospace());
            }
            if !item.aliases.is_empty() {
                ui.label(RichText::new(item.aliases.join(", ")).color(theme.text_secondary()));
            }
        });

        // Items of another type are not remembered as recent (the Recent section shows the
        // current type's items), and an edge style of another type is not marked as the current
        // one: using either asks to change the diagram type first.
        let own = foreign.is_none();
        if resp.drag_started() {
            if own {
                self.touch_recent(&id);
            }
        } else if resp.double_clicked() {
            if own {
                self.touch_recent(&id);
            }
            if is_edge {
                if own {
                    self.edge_style = Some(id.clone());
                }
                events.push(PaletteEvent::EdgeStyle(id));
            } else {
                events.push(PaletteEvent::PlaceAtCentre(id));
                if self.armed.take().is_some() {
                    events.push(PaletteEvent::Disarm);
                }
            }
        } else if resp.clicked() {
            if is_edge {
                if own {
                    self.touch_recent(&id);
                    self.edge_style = Some(id.clone());
                }
                events.push(PaletteEvent::EdgeStyle(id));
            } else if selected {
                self.armed = None;
                events.push(PaletteEvent::Disarm);
            } else {
                if own {
                    self.touch_recent(&id);
                }
                self.armed = Some(id.clone());
                events.push(PaletteEvent::Arm(id));
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_cell(
        &self,
        ui: &Ui,
        rect: Rect,
        item: &PaletteItem,
        resp: &egui::Response,
        (selected, hue): (bool, usize),
        theme: &Theme,
        icon: &dyn Fn(&PaletteItem) -> Option<Scene>,
    ) {
        let painter = ui.painter();
        let radius_u8 = 10u8;
        let radius = egui::CornerRadius::same(radius_u8);
        let dark = theme.appearance.is_dark();
        let pressed = resp.is_pointer_button_down_on();
        let hue_color = theme.hue(hue);
        if selected {
            painter.rect_filled(rect, radius, theme.hue_soft(hue));
            paint_glass_highlight(painter, rect, radius_u8, dark);
            painter.rect_stroke(
                rect,
                radius,
                Stroke::new(1.5, hue_color),
                egui::StrokeKind::Inside,
            );
        } else if pressed {
            painter.rect_filled(rect, radius, theme.control_fill());
            painter.rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, theme.border_strong()),
                egui::StrokeKind::Inside,
            );
        } else if resp.hovered() {
            painter.rect_filled(
                rect,
                radius,
                theme
                    .card_bg()
                    .blend(theme.hue_soft(hue).gamma_multiply(0.45)),
            );
            paint_glass_highlight(painter, rect, radius_u8, dark);
            painter.rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, hue_color),
                egui::StrokeKind::Inside,
            );
        } else {
            painter.rect_filled(rect, radius, theme.card_bg());
            paint_glass_highlight(painter, rect, radius_u8, dark);
            painter.rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, theme.border()),
                egui::StrokeKind::Inside,
            );
        }
        if resp.has_focus() {
            focus_ring(painter, rect, theme);
        }

        let icon_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 10.0, rect.top() + 8.0),
            egui::vec2(rect.width() - 20.0, ICON_H + 4.0),
        );
        paint_item_icon(
            painter,
            icon_rect,
            item,
            icon(item).as_ref(),
            theme,
            Some(hue_color),
        );

        // Tile labels are a size smaller than section labels; the full name is in the tooltip.
        let mut label_font = font(ui.ctx(), Role::Label);
        label_font.size = (label_font.size - 2.0).max(9.0);
        // At most two lines, cut with an ellipsis: a long name must not climb over the icon.
        let mut job = egui::text::LayoutJob::simple(
            item.name.clone(),
            label_font,
            if selected {
                theme.hue_ink(hue)
            } else {
                theme.text_primary()
            },
            rect.width() - 10.0,
        );
        job.wrap.max_rows = 2;
        job.wrap.break_anywhere = true;
        let galley = painter.layout_job(job);
        let label_pos = Pos2::new(
            (rect.center().x - galley.size().x / 2.0).max(rect.left() + 4.0),
            rect.bottom() - galley.size().y - 6.0,
        );
        painter.galley(label_pos, galley, theme.text_primary());
    }
}

/// The pigment of a palette section: a stable pick from its id, so a section keeps its colour.
fn section_hue(salt: &str) -> usize {
    salt.bytes().fold(3usize, |a, b| {
        a.wrapping_mul(31).wrapping_add(usize::from(b))
    })
}

/// Finds an item by id in any section.
fn find_item<'a>(palette: &'a Palette, id: &str) -> Option<&'a PaletteItem> {
    palette
        .sections
        .iter()
        .flat_map(|s| s.items.iter())
        .find(|it| it.id == id)
}

/// True if every whitespace-separated term of `query` occurs in `text` (case-insensitive).
fn text_matches(text: &str, query: &str) -> bool {
    let text = text.to_lowercase();
    let query = query.trim().to_lowercase();
    !query.is_empty() && query.split_whitespace().all(|t| text.contains(t))
}

/// A small caption above the items of one section of another diagram type.
fn sub_caption(ui: &mut Ui, theme: &Theme, title: &str) {
    ui.label(
        RichText::new(title)
            .font(FontId::proportional(SMALL_SIZE))
            .color(theme.text_secondary()),
    );
}

/// True if `item` matches the search `query` (case-insensitive). Every whitespace-separated
/// term must occur in the id, the name, an alias or the syntax hint. An empty query matches
/// everything, so typing `cyl` finds an item with the alias `cyl` or the hint `id[(Text)]`.
pub fn item_matches(item: &PaletteItem, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    let hay: Vec<String> = std::iter::once(&item.id)
        .chain(std::iter::once(&item.name))
        .chain(item.aliases.iter())
        .chain(std::iter::once(&item.syntax_hint))
        .map(|s| s.to_lowercase())
        .collect();
    query
        .split_whitespace()
        .all(|term| hay.iter().any(|h| h.contains(term)))
}

fn paint_item_icon(
    painter: &Painter,
    rect: Rect,
    item: &PaletteItem,
    scene: Option<&Scene>,
    theme: &Theme,
    lit: Option<Color32>,
) {
    let tint = lit.unwrap_or_else(|| theme.text_primary().gamma_multiply(GLYPH_OPACITY));
    match scene {
        // A tile that is one bundled icon (cloud icons): drawn as the real artwork.
        Some(Scene { prims }) if matches!(&prims[..], [Prim::Icon { .. }]) => {
            if let [Prim::Icon {
                code,
                dark,
                tint,
                plate,
                ..
            }] = &prims[..]
            {
                let mut shapes = Vec::new();
                let side = rect.width().min(rect.height());
                let square = Rect::from_center_size(rect.center(), egui::vec2(side, side));
                alp_canvas::paint_icon_rect(
                    painter.ctx(),
                    square,
                    code,
                    *dark,
                    *tint,
                    *plate,
                    &mut shapes,
                );
                painter.extend(shapes);
            }
        }
        Some(scene) if !scene.is_empty() => {
            paint_scene_icon(painter, rect, scene, tint);
        }
        _ => {
            let stroke = Stroke::new(1.5, tint);
            if matches!(item.action, PaletteAction::EdgeStyle { .. }) {
                let y = rect.center().y;
                painter.line_segment(
                    [
                        Pos2::new(rect.left() + 2.0, y),
                        Pos2::new(rect.right() - 2.0, y),
                    ],
                    stroke,
                );
                let tip = Pos2::new(rect.right() - 2.0, y);
                painter.line_segment([tip, tip + egui::vec2(-6.0, -4.0)], stroke);
                painter.line_segment([tip, tip + egui::vec2(-6.0, 4.0)], stroke);
            } else {
                painter.rect_stroke(
                    rect.shrink2(egui::vec2(4.0, 3.0)),
                    4.0,
                    stroke,
                    egui::StrokeKind::Inside,
                );
            }
        }
    }
}

fn paint_drag_ghost(
    ui: &Ui,
    item: &PaletteItem,
    theme: &Theme,
    icon: &dyn Fn(&PaletteItem) -> Option<Scene>,
) {
    let Some(pos) = ui.ctx().pointer_interact_pos() else {
        return;
    };
    let painter = ui.ctx().layer_painter(LayerId::new(
        Order::Tooltip,
        Id::unique("alp_palette_ghost"),
    ));
    let rect = Rect::from_center_size(pos, egui::vec2(CELL_W - 12.0, ICON_H + 8.0));
    painter.add(theme.shadow(3).as_shape(rect, 8.0));
    painter.rect_filled(rect, 8.0, theme.card_bg());
    painter.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, theme.accent()),
        egui::StrokeKind::Inside,
    );
    paint_item_icon(
        &painter,
        rect.shrink(4.0),
        item,
        icon(item).as_ref(),
        theme,
        None,
    );
    painter.text(
        pos + egui::vec2(0.0, ICON_H / 2.0 + 10.0),
        Align2::CENTER_TOP,
        &item.name,
        FontId::proportional(crate::theme::SMALL_SIZE),
        theme.text_primary(),
    );
}

use alp_core::PARENT_SEP;

/// `(parent, child)` of a section title; a plain title has no parent.
fn split_title(title: &str) -> (Option<&str>, &str) {
    match title.split_once(PARENT_SEP) {
        Some((parent, child)) => (Some(parent), child),
        None => (None, title),
    }
}

/// A palette with more sections than this opens only the first [`OPEN_SECTIONS`].
const MANY_SECTIONS: usize = 8;
const OPEN_SECTIONS: usize = 2;

/// Smallest and largest stroke width of a scene icon, in points.
const ICON_STROKE: (f32, f32) = (1.0, 3.0);

/// Paints `scene` scaled to fit inside `rect`, keeping its aspect ratio. Only paths are drawn
/// (text is unreadable at icon size); curves are flattened. Every path is drawn as an outline
/// in `tint`, so an icon follows the light or dark appearance; fills are ignored.
pub(crate) fn paint_scene_icon(painter: &Painter, rect: Rect, scene: &Scene, tint: Color32) {
    let Some(bounds) = scene_bounds(&scene.prims) else {
        return;
    };
    let (bw, bh) = (bounds.width().max(1e-6), bounds.height().max(1e-6));
    let scale = (f64::from(rect.width()) / bw).min(f64::from(rect.height()) / bh);
    if !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let (cx, cy) = ((bounds.x0 + bounds.x1) / 2.0, (bounds.y0 + bounds.y1) / 2.0);
    let c = rect.center();
    let map = |p: kurbo::Point| {
        Pos2::new(
            c.x + ((p.x - cx) * scale) as f32,
            c.y + ((p.y - cy) * scale) as f32,
        )
    };
    let painter = painter.with_clip_rect(rect.expand(2.0));
    paint_prims(&painter, &scene.prims, &map, scale, tint, 0);
}

fn scene_bounds(prims: &[Prim]) -> Option<kurbo::Rect> {
    fn walk(prims: &[Prim], acc: &mut Option<kurbo::Rect>, depth: usize) {
        if depth > 64 {
            return;
        }
        for p in prims {
            match p {
                Prim::Path { path, .. } => {
                    let b = path.bounding_box();
                    if b.x0.is_finite() && b.y0.is_finite() && b.x1.is_finite() && b.y1.is_finite()
                    {
                        *acc = Some(acc.map_or(b, |a| a.union(b)));
                    }
                }
                Prim::Group { children, .. } => walk(children, acc, depth + 1),
                Prim::Icon { rect, .. } => *acc = Some(acc.map_or(*rect, |a| a.union(*rect))),
                Prim::Text { .. } | Prim::RotatedText { .. } => {}
            }
        }
    }
    let mut acc = None;
    walk(prims, &mut acc, 0);
    acc
}

fn paint_prims(
    painter: &Painter,
    prims: &[Prim],
    map: &dyn Fn(kurbo::Point) -> Pos2,
    scale: f64,
    tint: Color32,
    depth: usize,
) {
    if depth > 64 {
        return;
    }
    for prim in prims {
        match prim {
            Prim::Path { path, stroke, .. } => {
                let width = stroke.map_or(1.5, |s| s.width);
                let dash = stroke.and_then(|s| s.dash);
                let w = (width * scale) as f32;
                let line = Stroke::new(w.clamp(ICON_STROKE.0, ICON_STROKE.1), tint);
                let mut polys: Vec<(Vec<Pos2>, bool)> = Vec::new();
                let mut cur: Vec<Pos2> = Vec::new();
                kurbo::flatten(
                    path.elements().iter().copied(),
                    0.5 / scale.max(1e-6),
                    |el| match el {
                        PathEl::MoveTo(p) => {
                            if cur.len() > 1 {
                                polys.push((std::mem::take(&mut cur), false));
                            }
                            cur.clear();
                            cur.push(map(p));
                        }
                        PathEl::LineTo(p) => cur.push(map(p)),
                        PathEl::ClosePath => {
                            if cur.len() > 1 {
                                polys.push((std::mem::take(&mut cur), true));
                            }
                        }
                        PathEl::QuadTo(..) | PathEl::CurveTo(..) => {}
                    },
                );
                if cur.len() > 1 {
                    polys.push((cur, false));
                }
                for (mut points, closed) in polys {
                    if closed {
                        if let Some(first) = points.first().copied() {
                            points.push(first);
                        }
                    }
                    match dash {
                        Some((d, g)) => {
                            let (d, g) = ((d * scale) as f32, (g * scale) as f32);
                            painter.extend(Shape::dashed_line(
                                &points,
                                line,
                                d.max(1.0),
                                g.max(1.0),
                            ));
                        }
                        None => {
                            painter.add(Shape::line(points, line));
                        }
                    }
                }
            }
            Prim::Group { children, .. } => {
                paint_prims(painter, children, map, scale, tint, depth + 1)
            }
            // Vendor icons are drawn in their own artwork (spec §3.3), not in the tint.
            Prim::Icon {
                code,
                rect,
                dark,
                plate,
                ..
            } => {
                let (a, b) = (
                    map(kurbo::Point::new(rect.x0, rect.y0)),
                    map(kurbo::Point::new(rect.x1, rect.y1)),
                );
                let mut shapes = Vec::new();
                alp_canvas::paint_icon_rect(
                    painter.ctx(),
                    Rect::from_two_pos(a, b),
                    code,
                    *dark,
                    alp_render::Color(tint.r(), tint.g(), tint.b(), tint.a()),
                    *plate,
                    &mut shapes,
                );
                painter.extend(shapes);
            }
            Prim::Text { .. } | Prim::RotatedText { .. } => {}
        }
    }
}
