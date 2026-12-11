//! The palette panel (spec §7.4): the items of the current diagram type in collapsible
//! sections, with search, a "Recent" section, click-to-arm, double-click-to-place and drag.
//!
//! The panel knows nothing about diagram types. Its content is an [`alp_core::schema::Palette`];
//! item icons come from the caller as small [`alp_render::Scene`]s. Colours come from [`Theme`]
//! accessors only.

use alp_core::schema::{Palette, PaletteAction, PaletteItem};
use alp_render::{Prim, Scene};
use egui::{
    Align2, Color32, CursorIcon, FontId, Id, Key, LayerId, Margin, Modifiers, Order, Painter, Pos2,
    Rect, RichText, ScrollArea, Sense, Shape, Stroke, TextEdit, Ui, WidgetInfo,
};
use kurbo::{PathEl, Shape as _};

use crate::theme::chrome::{bindu, empty_state, focus_ring};
use crate::theme::{font, Role, Theme, CORNER_RADIUS, S2};
use crate::toolbar::{icon_only, paint_icon, ToolIcon, ICON_ONLY_SIZE};

/// Number of items the "Recent" section remembers.
pub const RECENT_MAX: usize = 6;

/// Width of an item cell in points.
const CELL_W: f32 = 40.0;
/// Height of an item cell in points.
const CELL_H: f32 = 36.0;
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
/// Title of the synthesised "Recent" section.
const RECENT_TITLE: &str = "Recent";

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
        let mut events = Vec::new();

        if self.armed.is_some() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.armed = None;
            events.push(PaletteEvent::Disarm);
        }

        self.search_box(ui, theme);

        let query = self.search.trim().to_owned();
        let searching = !query.is_empty();
        let mut shown_any = false;

        ScrollArea::vertical()
            .id_salt("alp_palette_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if !searching {
                    let recent: Vec<&PaletteItem> = self
                        .recent
                        .iter()
                        .filter_map(|id| find_item(palette, id))
                        .collect();
                    if !recent.is_empty() {
                        shown_any = true;
                        self.section(ui, RECENT_TITLE, &recent, false, theme, icon, &mut events);
                    }
                }
                for section in &palette.sections {
                    let items: Vec<&PaletteItem> = section
                        .items
                        .iter()
                        .filter(|it| item_matches(it, &query))
                        .collect();
                    if items.is_empty() {
                        continue;
                    }
                    shown_any = true;
                    self.section(
                        ui,
                        &section.title,
                        &items,
                        searching,
                        theme,
                        icon,
                        &mut events,
                    );
                }
                if !shown_any {
                    empty_state(ui, theme, ToolIcon::Search, "No matching items", "");
                }
            });
        events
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
                    TextEdit::singleline(&mut self.search)
                        .id(ui.scope_id().with("alp_palette_search"))
                        .hint_text("Search shapes")
                        .margin(Margin {
                            left: SEARCH_GLYPH_INSET as i8,
                            right: 6,
                            top: 5,
                            bottom: 5,
                        })
                        .min_size(egui::vec2(0.0, SEARCH_H))
                        .desired_width(w)
                        .show(ui)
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
                && icon_only(ui, ToolIcon::Close, "Clear search", false).clicked()
            {
                self.search.clear();
            }
        });
        ui.add_space(S2 * 2.0);
    }

    #[allow(clippy::too_many_arguments)]
    fn section(
        &mut self,
        ui: &mut Ui,
        title: &str,
        items: &[&PaletteItem],
        force_open: bool,
        theme: &Theme,
        icon: &dyn Fn(&PaletteItem) -> Option<Scene>,
        events: &mut Vec<PaletteEvent>,
    ) {
        let chevron_color = theme.text_secondary();
        let mut header = egui::CollapsingHeader::new(
            RichText::new(title)
                .font(font(ui.ctx(), Role::Heading))
                .color(theme.text_secondary()),
        )
        .id_salt(("alp_palette_section", title))
        .default_open(true)
        .icon(move |ui, openness, response| {
            let icon = if openness > 0.5 {
                ToolIcon::ChevronDown
            } else {
                ToolIcon::ChevronRight
            };
            let r = Rect::from_center_size(response.rect.center(), egui::vec2(10.0, 10.0));
            paint_icon(ui.painter(), icon, r, Stroke::new(1.3, chevron_color));
        });
        if force_open {
            header = header.open(Some(true));
        }
        ui.scope(|ui| {
            ui.spacing_mut().interact_size.y = SECTION_H;
            ui.spacing_mut().indent = 0.0;
            ui.spacing_mut().icon_spacing = 6.0;
            header.show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(S2, S2);
                    for item in items {
                        self.item_cell(ui, title, item, theme, icon, events);
                    }
                });
                ui.add_space(S2);
            });
        });
    }

    fn item_cell(
        &mut self,
        ui: &mut Ui,
        section: &str,
        item: &PaletteItem,
        theme: &Theme,
        icon: &dyn Fn(&PaletteItem) -> Option<Scene>,
        events: &mut Vec<PaletteEvent>,
    ) {
        let is_edge = matches!(item.action, PaletteAction::EdgeStyle { .. });
        let selected = if is_edge {
            self.edge_style.as_deref() == Some(item.id.as_str())
        } else {
            self.armed.as_deref() == Some(item.id.as_str())
        };

        // No child ui here: the cells must take part in the parent's line wrapping.
        let (_, rect) = ui.allocate_space(egui::vec2(CELL_W, CELL_H));
        let resp = ui.interact(
            rect,
            ui.scope_id().with(("alp_palette_item", section, &item.id)),
            Sense::click_and_drag(),
        );
        resp.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, selected, &item.name));
        resp.dnd_set_drag_payload(PaletteDragPayload(item.id.clone()));

        if ui.is_rect_visible(rect) {
            self.paint_cell(ui, rect, item, &resp, selected, theme, icon);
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

        if resp.drag_started() {
            self.touch_recent(&item.id);
        } else if resp.double_clicked() {
            self.touch_recent(&item.id);
            if is_edge {
                self.edge_style = Some(item.id.clone());
                events.push(PaletteEvent::EdgeStyle(item.id.clone()));
            } else {
                events.push(PaletteEvent::PlaceAtCentre(item.id.clone()));
                if self.armed.take().is_some() {
                    events.push(PaletteEvent::Disarm);
                }
            }
        } else if resp.clicked() {
            if is_edge {
                self.touch_recent(&item.id);
                self.edge_style = Some(item.id.clone());
                events.push(PaletteEvent::EdgeStyle(item.id.clone()));
            } else if selected {
                self.armed = None;
                events.push(PaletteEvent::Disarm);
            } else {
                self.touch_recent(&item.id);
                self.armed = Some(item.id.clone());
                events.push(PaletteEvent::Arm(item.id.clone()));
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
        selected: bool,
        theme: &Theme,
        icon: &dyn Fn(&PaletteItem) -> Option<Scene>,
    ) {
        let painter = ui.painter();
        let radius = egui::CornerRadius::same(CORNER_RADIUS);
        let pressed = resp.is_pointer_button_down_on();
        if selected {
            painter.rect_filled(rect, radius, theme.control_bg());
            painter.rect_stroke(
                rect,
                radius,
                Stroke::new(1.0, theme.border_strong()),
                egui::StrokeKind::Inside,
            );
            bindu(
                painter,
                Pos2::new(rect.right() - 5.0, rect.top() + 5.0),
                theme.accent(),
            );
        } else if pressed {
            painter.rect_filled(rect, radius, theme.control_fill());
        } else if resp.hovered() {
            painter.rect_filled(rect, radius, theme.control_bg());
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
            rect.min + egui::vec2(6.0, 7.0),
            egui::vec2(CELL_W - 12.0, ICON_H),
        );
        paint_item_icon(painter, icon_rect, item, icon(item).as_ref(), theme);
    }
}

/// Finds an item by id in any section.
fn find_item<'a>(palette: &'a Palette, id: &str) -> Option<&'a PaletteItem> {
    palette
        .sections
        .iter()
        .flat_map(|s| s.items.iter())
        .find(|it| it.id == id)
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
) {
    let tint = theme.text_primary().gamma_multiply(GLYPH_OPACITY);
    match scene {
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
    paint_item_icon(&painter, rect.shrink(4.0), item, icon(item).as_ref(), theme);
    painter.text(
        pos + egui::vec2(0.0, ICON_H / 2.0 + 10.0),
        Align2::CENTER_TOP,
        &item.name,
        FontId::proportional(crate::theme::SMALL_SIZE),
        theme.text_primary(),
    );
}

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
                Prim::Text { .. } => {}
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
            Prim::Text { .. } => {}
        }
    }
}
