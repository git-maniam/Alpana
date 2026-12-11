//! Alpana application shell: document window with a canvas tab and a code tab, native menu,
//! Finder open-file handling, preferences and the brand theme.

mod macos;
mod prefs;
mod shot;

use alp_canvas::Tool;
use alp_io::TextFile;
use alp_mermaid_common::lex::{highlight_all, LexConfig, LineComment};
use alp_mermaid_common::{apply_edits, HighlightSpan, Severity, TokenClass};
use alp_sync::pipeline::Analysis;
use alp_sync::{Debounce, SourceChange};
use alp_ui::code_editor::{CodeEditor, CodeEditorCtx};
use alp_ui::editor::Editor;
use alp_ui::gallery::{Gallery, GalleryEvent};
use alp_ui::problems::{paint_severity_icon, ProblemAction, ProblemsPanel};
use alp_ui::theme::chrome::{
    bar_frame, floating_card, focus_ring, gutter_frame, hairline, pill, round_corner_mask,
    section_header, segmented, vdivider,
};
use alp_ui::theme::{AppearancePreference, Theme, RADIUS_LG, S3, SMALL_SIZE};
use alp_ui::toolbar::{icon_button, icon_only, paint_icon, ToolIcon};
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use prefs::Prefs;
use std::path::PathBuf;
use std::time::Instant;

const DEFAULT_TEXT: &str = "flowchart TD\n    A[Start] --> B[End]\n";

/// File-level facts the editor does not own: where it lives and how it is encoded.
struct FileInfo {
    bom: bool,
    line_ending: alp_io::LineEnding,
    path: Option<PathBuf>,
}

impl FileInfo {
    fn untitled() -> Self {
        Self {
            bom: false,
            line_ending: alp_io::LineEnding::default(),
            path: None,
        }
    }
}

fn window_title(file: &FileInfo, dirty: bool) -> String {
    let name = file
        .path
        .as_ref()
        .and_then(|p| p.file_name())
        .map_or("Untitled.mmd".into(), |n| n.to_string_lossy().into_owned());
    format!("{}{} — Alpana", if dirty { "• " } else { "" }, name)
}

struct Ids {
    new: MenuId,
    open: MenuId,
    save: MenuId,
    save_as: MenuId,
    problems: MenuId,
    canvas: MenuId,
    code: MenuId,
    arrange: MenuId,
    fit: MenuId,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Canvas,
    Code,
}

struct App {
    shot: Option<shot::Shot>,
    tab: Tab,
    editor: Editor,
    file: FileInfo,
    /// The text of the Code tab. It follows the document except while an edit is waiting for
    /// the debounce.
    buffer: String,
    /// Engine revision the buffer was last synchronised with.
    synced_revision: u64,
    code: CodeEditor,
    debounce: Debounce,
    /// How the pending edit reached the buffer.
    pending: SourceChange,
    burst: u64,
    problems: ProblemsPanel,
    show_problems: bool,
    appearance: AppearancePreference,
    prefs: Prefs,
    status: String,
    ids: Ids,
    _menu: Menu,
    menu_rx: std::sync::mpsc::Receiver<MenuEvent>,
    last_title: String,
    /// The New Diagram gallery, while it is open (it replaces the central area).
    gallery: Option<Gallery>,
}

fn accel(mods: Modifiers, code: Code) -> Option<Accelerator> {
    Some(Accelerator::new(mods, code))
}

fn build_menu() -> (Menu, Ids) {
    let menu = Menu::new();
    let app = Submenu::new("Alpana", true);
    let _ = app.append_items(&[
        &PredefinedMenuItem::about(Some("About Alpana"), None),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::services(None),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::hide(None),
        &PredefinedMenuItem::hide_others(None),
        &PredefinedMenuItem::show_all(None),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::quit(None),
    ]);
    let new = MenuItem::new("New Diagram…", true, accel(Modifiers::META, Code::KeyN));
    let open = MenuItem::new("Open…", true, accel(Modifiers::META, Code::KeyO));
    let save = MenuItem::new("Save", true, accel(Modifiers::META, Code::KeyS));
    let save_as = MenuItem::new(
        "Save As…",
        true,
        accel(Modifiers::META | Modifiers::SHIFT, Code::KeyS),
    );
    let file = Submenu::new("File", true);
    let _ = file.append_items(&[
        &new,
        &open,
        &PredefinedMenuItem::separator(),
        &save,
        &save_as,
    ]);
    let canvas = MenuItem::new("Canvas", true, accel(Modifiers::META, Code::Digit1));
    let code = MenuItem::new("Code", true, accel(Modifiers::META, Code::Digit2));
    let problems = MenuItem::new(
        "Show Problems",
        true,
        accel(Modifiers::META | Modifiers::SHIFT, Code::KeyE),
    );
    let fit = MenuItem::new(
        "Zoom to Fit",
        true,
        accel(Modifiers::META | Modifiers::SHIFT, Code::Digit1),
    );
    let arrange = MenuItem::new(
        "Auto-arrange Diagram",
        true,
        accel(Modifiers::META | Modifiers::SHIFT, Code::KeyL),
    );
    let view = Submenu::new("View", true);
    let _ = view.append_items(&[
        &canvas,
        &code,
        &PredefinedMenuItem::separator(),
        &fit,
        &arrange,
        &PredefinedMenuItem::separator(),
        &problems,
    ]);
    // No Cut/Copy/Paste/Undo menu items: they would swallow ⌘C/⌘V/⌘Z before egui sees them.
    let window = Submenu::new("Window", true);
    let _ = window.append_items(&[
        &PredefinedMenuItem::minimize(None),
        &PredefinedMenuItem::maximize(None),
    ]);
    let _ = menu.append_items(&[&app, &file, &view, &window]);
    menu.init_for_nsapp();
    window.set_as_windows_menu_for_nsapp();
    let ids = Ids {
        new: new.id().clone(),
        open: open.id().clone(),
        save: save.id().clone(),
        save_as: save_as.id().clone(),
        problems: problems.id().clone(),
        canvas: canvas.id().clone(),
        code: code.id().clone(),
        arrange: arrange.id().clone(),
        fit: fit.id().clone(),
    };
    (menu, ids)
}

/// The lexer configuration for the detected diagram type.
fn lex_config(analysis: &Analysis) -> (Vec<&'static str>, Vec<&'static str>, LineComment) {
    let reg = alp_diagrams::registry();
    let kind = analysis.kind.and_then(|k| reg.get(k));
    let headers = kind.map_or_else(|| reg.header_keywords(), |k| k.header_keywords().to_vec());
    let keywords = kind.map_or_else(Vec::new, |k| k.keywords().to_vec());
    let comment = if analysis.kind.is_some_and(|k| k.as_str() == "zenuml") {
        LineComment::SlashSlash
    } else {
        LineComment::Percent
    };
    (keywords, headers, comment)
}

impl App {
    fn analysis(&self) -> &Analysis {
        self.editor.engine().analysis()
    }

    /// Show the document's text in the Code tab.
    fn sync_buffer(&mut self) {
        self.buffer = self.editor.source().to_owned();
        self.synced_revision = self.editor.engine().revision();
        self.debounce.cancel();
        self.code.invalidate_highlight();
    }

    /// Apply the Code tab's text to the document now (debounce fired, or before saving).
    fn flush_code(&mut self) {
        if self.buffer != self.editor.source() {
            let change = self.pending;
            self.editor.set_source(&self.buffer, change);
        }
        self.synced_revision = self.editor.engine().revision();
        self.debounce.cancel();
        self.burst += 1;
        self.pending = SourceChange::Typing { burst: self.burst };
    }

    fn load(&mut self, text: &str, file: FileInfo) {
        self.gallery = None;
        self.editor.open_text(text);
        self.file = file;
        self.sync_buffer();
    }

    fn open_path(&mut self, p: PathBuf) {
        match alp_io::load(&p) {
            Ok(f) => {
                self.load(
                    &f.text,
                    FileInfo {
                        bom: f.bom,
                        line_ending: f.line_ending,
                        path: Some(p.clone()),
                    },
                );
                self.prefs.add_recent(p.clone());
                self.prefs.save();
                self.status = format!("Opened {}", p.display());
            }
            Err(e) => self.status = format!("Cannot open {}: {e}", p.display()),
        }
    }

    /// Show the New Diagram gallery (File > New Diagram, ⌘N, launch).
    fn open_gallery(&mut self) {
        self.gallery = Some(Gallery::new(alp_diagrams::registry().all()));
    }

    fn gallery_event(&mut self, ev: GalleryEvent) {
        match ev {
            GalleryEvent::Create { text, .. } => self.load(&text, FileInfo::untitled()),
            GalleryEvent::OpenFile => self.open_dialog(),
            GalleryEvent::Cancel => self.gallery = None,
        }
    }

    fn open_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Mermaid", &["mmd", "mermaid", "md"])
            .pick_file()
        {
            self.open_path(p);
        }
    }

    fn save(&mut self, as_new: bool) {
        self.flush_code();
        let path = match (&self.file.path, as_new) {
            (Some(p), false) => p.clone(),
            _ => match rfd::FileDialog::new()
                .add_filter("Mermaid", &["mmd"])
                .set_file_name("Untitled.mmd")
                .save_file()
            {
                Some(p) => p,
                None => return,
            },
        };
        let file = TextFile {
            text: self.editor.save_text(),
            bom: self.file.bom,
            line_ending: self.file.line_ending,
        };
        match alp_io::save_atomic(&path, &file) {
            Ok(()) => {
                self.file.path = Some(path.clone());
                self.editor.mark_saved();
                self.prefs.add_recent(path.clone());
                self.prefs.save();
                self.status = format!("Saved {}", path.display());
            }
            Err(e) => self.status = format!("Save failed: {e}"),
        }
    }

    fn export_svg(&mut self) {
        self.flush_code();
        let Some(svg) = self.editor.export_svg() else {
            self.status = "Nothing to export".into();
            return;
        };
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("SVG", &["svg"])
            .set_file_name("diagram.svg")
            .save_file()
        {
            self.status = match std::fs::write(&p, svg) {
                Ok(()) => format!("Exported {}", p.display()),
                Err(e) => format!("Export failed: {e}"),
            };
        }
    }

    /// Debounce Code tab edits (150 ms, spec §9.5) and pick up changes made on the canvas.
    fn drive_sync(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if self.debounce.poll(now).is_some() {
            self.flush_code();
            self.code.invalidate_highlight();
        }
        if let Some(deadline) = self.debounce.deadline() {
            ctx.request_repaint_after(deadline.saturating_duration_since(now));
        } else if self.editor.engine().revision() != self.synced_revision {
            // A canvas edit, undo or inspector change rewrote the text.
            self.sync_buffer();
        }
    }

    fn apply_fix(&mut self, diag: usize, fix: usize) {
        if self.buffer != self.editor.source() {
            self.status = "Wait a moment: the code changed since this problem was found".into();
            return;
        }
        let Some(edits) = self
            .analysis()
            .diagnostics
            .get(diag)
            .and_then(|d| d.fixes.get(fix))
            .map(|f| f.edits.clone())
        else {
            return;
        };
        if let Some(new_body) = apply_edits(&self.buffer, &edits) {
            self.editor.set_source(&new_body, SourceChange::External);
            self.sync_buffer();
        }
    }
}

/// Toolbar height including its margins: a slim 48 pt bar with 32 pt buttons.
const TOOLBAR_H: f32 = 48.0;
/// Status bar height including its margins.
const STATUS_H: f32 = 28.0;
/// Height of the vertical dividers in the toolbar.
const DIVIDER_H: f32 = 16.0;

/// The glyph in front of a status bar chip.
#[derive(Clone, Copy)]
enum ChipGlyph {
    Check,
    Severity(Severity),
}

/// A clickable status bar chip: glyph and SMALL text in `color`, hover wash, tooltip.
fn status_chip(
    ui: &mut egui::Ui,
    theme: &Theme,
    glyph: ChipGlyph,
    text: &str,
    color: egui::Color32,
    tooltip: &str,
) -> egui::Response {
    const GLYPH: f32 = 12.0;
    const GAP: f32 = 4.0;
    let galley = egui::WidgetText::from(egui::RichText::new(text).size(SMALL_SIZE).color(color))
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Small,
        );
    let size = egui::vec2(
        S3 * 2.0 + GLYPH + GAP + galley.size().x,
        STATUS_H - 2.0 * S3,
    );
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let wash = if resp.is_pointer_button_down_on() {
            Some(theme.control_active())
        } else if resp.hovered() {
            Some(theme.control_hover())
        } else {
            None
        };
        if let Some(fill) = wash {
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same((rect.height() / 2.0) as u8),
                fill,
            );
        }
        let g = egui::Rect::from_center_size(
            egui::pos2(rect.left() + S3 + GLYPH / 2.0, rect.center().y),
            egui::vec2(GLYPH, GLYPH),
        );
        match glyph {
            ChipGlyph::Check => {
                paint_icon(
                    ui.painter(),
                    ToolIcon::Check,
                    g,
                    egui::Stroke::new(1.5, color),
                );
            }
            ChipGlyph::Severity(s) => paint_severity_icon(ui.painter(), g, s, ui.visuals()),
        }
        let pos = egui::pos2(g.right() + GAP, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(pos, galley, color);
        if resp.has_focus() {
            focus_ring(ui.painter(), rect, theme);
        }
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), text));
    resp.on_hover_text(tooltip)
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl App {
    /// The 44 pt toolbar: view and tool switches on the left, panel toggles and the appearance
    /// control on the right.
    fn toolbar(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let ctx = ui.ctx().clone();
        egui::Panel::top("toolbar")
            .frame(bar_frame(theme))
            .show_separator_line(false)
            .exact_size(TOOLBAR_H)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let before = self.tab;
                    let tabs = [
                        (Some(ToolIcon::Canvas), "Canvas"),
                        (Some(ToolIcon::Code), "Code"),
                    ];
                    let selected = usize::from(self.tab == Tab::Code);
                    match segmented(ui, theme, "tabs", &tabs, selected, false) {
                        Some(0) => self.tab = Tab::Canvas,
                        Some(_) => self.tab = Tab::Code,
                        None => {}
                    }
                    if before == Tab::Code && self.tab == Tab::Canvas {
                        self.flush_code();
                    }
                    if self.tab == Tab::Canvas {
                        self.canvas_tools(ui, theme);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.appearance_control(ui, theme, &ctx);
                        if self.tab == Tab::Canvas {
                            vdivider(ui, theme, DIVIDER_H);
                            self.panel_toggles(ui);
                        }
                    });
                });
            });
    }

    /// Tool switch, zoom controls and arrange/export (Canvas tab only).
    fn canvas_tools(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        vdivider(ui, theme, DIVIDER_H);
        let tools = [
            (Some(ToolIcon::Select), "Select (V)"),
            (Some(ToolIcon::Hand), "Hand (H)"),
        ];
        let selected = usize::from(self.editor.view.tool == Tool::Hand);
        match segmented(ui, theme, "tools", &tools, selected, true) {
            Some(0) => self.editor.view.tool = Tool::Select,
            Some(_) => self.editor.view.tool = Tool::Hand,
            None => {}
        }
        vdivider(ui, theme, DIVIDER_H);
        if icon_only(ui, ToolIcon::Fit, "Zoom to Fit \u{21e7}\u{2318}1", false).clicked() {
            self.editor.view.request_fit_all();
        }
        if icon_only(ui, ToolIcon::ActualSize, "Actual Size (100%)", false).clicked() {
            self.editor.view.request_zoom_100();
        }
        let zoom = format!("{:.0}%", self.editor.view.camera.zoom_percent());
        pill(ui, theme, &zoom, theme.text_secondary(), theme.control_bg());
        vdivider(ui, theme, DIVIDER_H);
        if icon_button(ui, ToolIcon::Arrange, "Auto-arrange", false).clicked() {
            self.flush_code();
            self.editor.auto_arrange();
        }
        if icon_only(ui, ToolIcon::Export, "Export SVG\u{2026}", false).clicked() {
            self.export_svg();
        }
    }

    /// Grid snap, minimap and side panel toggles. Added right to left, so the last one added
    /// ends up leftmost.
    fn panel_toggles(&mut self, ui: &mut egui::Ui) {
        let e = &mut self.editor;
        if icon_only(ui, ToolIcon::SidebarRight, "Inspector", e.show_inspector).clicked() {
            e.show_inspector = !e.show_inspector;
        }
        if icon_only(ui, ToolIcon::SidebarLeft, "Palette", e.show_palette).clicked() {
            e.show_palette = !e.show_palette;
        }
        if icon_only(ui, ToolIcon::Minimap, "Minimap", e.view.show_minimap).clicked() {
            e.view.show_minimap = !e.view.show_minimap;
        }
        if icon_only(ui, ToolIcon::Grid, "Snap to grid", e.view.snap_grid).clicked() {
            e.view.snap_grid = !e.view.snap_grid;
        }
    }

    /// The Auto | Light | Dark switch; persists the choice.
    fn appearance_control(&mut self, ui: &mut egui::Ui, theme: &Theme, ctx: &egui::Context) {
        let items = [
            (Some(ToolIcon::Auto), "Auto (match system)"),
            (Some(ToolIcon::Sun), "Light"),
            (Some(ToolIcon::Moon), "Dark"),
        ];
        let selected = AppearancePreference::ALL
            .iter()
            .position(|a| *a == self.appearance)
            .unwrap_or(0);
        if let Some(i) = segmented(ui, theme, "appearance", &items, selected, true) {
            let choice = AppearancePreference::ALL[i];
            if choice != self.appearance {
                self.appearance = choice;
                self.appearance.apply(ctx);
                self.prefs.appearance = self.appearance.as_str().to_owned();
                self.prefs.save();
            }
        }
    }
}

impl App {
    /// "kind · direction · n elements · zoom %" in the facts line.
    fn facts_line(&self) -> String {
        let a = self.analysis();
        let mut parts = vec![a.kind_name.unwrap_or("Unknown diagram type").to_owned()];
        let direction = a
            .model
            .as_ref()
            .and_then(|m| m.diagram_property("direction"))
            .and_then(|v| v.as_str().map(str::to_owned));
        parts.extend(direction);
        parts.push(plural(
            self.editor.engine().elements().len(),
            "element",
            "elements",
        ));
        if self.tab == Tab::Canvas {
            parts.push(format!("{:.0}%", self.editor.view.camera.zoom_percent()));
        }
        parts.join(" \u{b7} ")
    }

    /// The 24 pt status bar: facts and status text on the left, validity chips on the right.
    fn status_bar(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let facts = self.facts_line();
        let (errors, warnings) = (self.analysis().errors(), self.analysis().warnings());
        let error_text = self.editor.last_error.clone();
        let status = self.status.clone();
        let mut toggle = false;
        egui::Panel::bottom("status")
            .frame(bar_frame(theme).inner_margin(egui::Margin::symmetric(16, 4)))
            .show_separator_line(false)
            .exact_size(STATUS_H)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        egui::RichText::new(facts)
                            .size(SMALL_SIZE)
                            .color(theme.text_secondary()),
                    );
                    if let Some(e) = &error_text {
                        ui.label(egui::RichText::new(e).size(SMALL_SIZE).color(theme.error()));
                    } else if !status.is_empty() {
                        ui.label(
                            egui::RichText::new(&status)
                                .size(SMALL_SIZE)
                                .color(theme.text_secondary()),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let tip = "Toggle Problems (\u{21e7}\u{2318}E)";
                        // Right to left: warnings first so errors end up on the left.
                        if errors == 0 && warnings == 0 {
                            let c = theme.success();
                            toggle |=
                                status_chip(ui, theme, ChipGlyph::Check, "Valid Mermaid", c, tip)
                                    .clicked();
                        }
                        if warnings > 0 {
                            let text = plural(warnings, "warning", "warnings");
                            let glyph = ChipGlyph::Severity(Severity::Warning);
                            toggle |=
                                status_chip(ui, theme, glyph, &text, theme.warning_text(), tip)
                                    .clicked();
                        }
                        if errors > 0 {
                            let text = plural(errors, "error", "errors");
                            let glyph = ChipGlyph::Severity(Severity::Error);
                            toggle |=
                                status_chip(ui, theme, glyph, &text, theme.error(), tip).clicked();
                        }
                    });
                });
            });
        if toggle {
            self.show_problems = !self.show_problems;
        }
    }

    /// The resizable Problems dock above the status bar.
    fn problems_dock(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        // The callback captures this frame's theme, so the colour follows appearance changes.
        let t = *theme;
        self.problems = std::mem::take(&mut self.problems).ok_color(move || t.success());
        egui::Panel::bottom("problems")
            .frame(gutter_frame())
            .show_separator_line(false)
            .resizable(true)
            .default_size(176.0)
            .show(ui, |ui| {
                floating_card(ui, theme, |ui| {
                    ui.horizontal(|ui| {
                        section_header(ui, theme, "Problems", false);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_only(ui, ToolIcon::Close, "Close Problems", false).clicked() {
                                self.show_problems = false;
                            }
                        });
                    });
                    hairline(ui, theme);
                    let action = self.problems.show(
                        ui,
                        &self.editor.engine().analysis().diagnostics,
                        self.editor.source(),
                    );
                    match action {
                        Some(ProblemAction::Goto(span)) => {
                            self.tab = Tab::Code;
                            self.code.set_cursor(span.start);
                            self.code.scroll_to(span.start);
                        }
                        Some(ProblemAction::ApplyFix {
                            diag_index,
                            fix_index,
                        }) => self.apply_fix(diag_index, fix_index),
                        None => {}
                    }
                });
            });
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(shot) = &mut self.shot {
            shot.tick(ctx);
        }
        while let Ok(ev) = self.menu_rx.try_recv() {
            if ev.id == self.ids.new {
                self.open_gallery();
            } else if ev.id == self.ids.open {
                self.open_dialog();
            } else if ev.id == self.ids.save {
                self.save(false);
            } else if ev.id == self.ids.save_as {
                self.save(true);
            } else if ev.id == self.ids.problems {
                self.show_problems = !self.show_problems;
            } else if ev.id == self.ids.canvas {
                self.tab = Tab::Canvas;
            } else if ev.id == self.ids.code {
                self.tab = Tab::Code;
            } else if ev.id == self.ids.fit {
                self.editor.view.request_fit_all();
            } else if ev.id == self.ids.arrange {
                self.flush_code();
                self.editor.auto_arrange();
            }
        }
        for p in macos::take_pending_files() {
            self.open_path(p);
        }
        self.drive_sync(ctx);
        let title = window_title(
            &self.file,
            self.editor.dirty() || self.buffer != self.editor.source(),
        );
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let theme = Theme::new(self.appearance.resolve(&ctx));
        if let Some(gallery) = self.gallery.as_mut() {
            // The gallery owns the whole window: no toolbar, status bar or Problems dock.
            let ev = egui::CentralPanel::default()
                .show(ui, |ui| gallery.show(ui, &theme))
                .inner;
            if let Some(ev) = ev {
                self.gallery_event(ev);
            }
            return;
        }

        self.toolbar(ui, &theme);
        self.status_bar(ui, &theme);
        if self.show_problems {
            self.problems_dock(ui, &theme);
        }

        // The canvas paints its own background edge to edge; the code tab is a rounded card on the
        // app background.
        let central = match self.tab {
            Tab::Canvas => egui::Frame::NONE,
            Tab::Code => egui::Frame::new()
                .fill(theme.panel_bg())
                .inner_margin(egui::Margin::symmetric(12, 4)),
        };
        egui::CentralPanel::default()
            .frame(central)
            .show(ui, |ui| match self.tab {
                Tab::Canvas => {
                    self.editor.ui_with_theme(ui, &theme);
                    if let Some((_, span)) = self.editor.take_reveal() {
                        self.tab = Tab::Code;
                        self.code.set_cursor(span.start);
                        self.code.scroll_to(span.start);
                    }
                }
                Tab::Code => {
                    let (keywords, headers, comment) = lex_config(self.analysis());
                    let highlight = move |t: &str| -> Vec<HighlightSpan> {
                        highlight_all(
                            t,
                            &LexConfig {
                                keywords: &keywords,
                                header_keywords: &headers,
                                line_comment: comment,
                            },
                        )
                    };
                    let color = |c: TokenClass| theme.syntax_color(c);
                    let tail = self.editor.engine().tail().to_owned();
                    let tail = (!tail.is_empty()).then_some(tail.as_str());
                    let diagnostics = self.editor.engine().analysis().diagnostics.clone();
                    let cx = CodeEditorCtx::new(&highlight, &color)
                        .diagnostics(&diagnostics)
                        .folded_tail(tail);
                    let card = ui.available_rect_before_wrap();
                    let radius = f32::from(RADIUS_LG);
                    let shadow = theme.shadow(2).as_shape(card, radius);
                    ui.painter().add(shadow);
                    let out = self.code.show(ui, &mut self.buffer, &cx);
                    round_corner_mask(ui.painter(), card, radius, theme.panel_bg());
                    if out.changed {
                        let pasted = ctx
                            .input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))));
                        self.pending = if pasted {
                            SourceChange::Paste
                        } else {
                            SourceChange::Typing { burst: self.burst }
                        };
                        self.debounce.on_edit(Instant::now(), pasted);
                    }
                }
            });
    }
}

/// System fonts are loaded at runtime from /System/Library/Fonts, never bundled; egui's built-in
/// fonts remain as fallback for glyphs they lack.
///
/// - Chrome body: SF Pro (variable `SFNS.ttf`), else Helvetica Neue.
/// - `ui-semibold`: the same SF Pro file at wght 590; `ui-rounded`: SF Rounded at wght 600
///   (real weights through `FontTweak.coords`). Without the files `theme::font` falls back to
///   the proportional family.
/// - Diagram text: Trebuchet MS, in its own family (spec F.7).
/// - Code: SF Mono, then Menlo, ahead of egui's monospace font.
fn load_fonts(ctx: &egui::Context) {
    use alp_ui::theme::{FONT_ROUNDED, FONT_SEMIBOLD};
    use egui::{FontData, FontFamily};
    use std::sync::Arc;

    let mut fonts = egui::FontDefinitions::default();
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    // Reads a font file into shared bytes, so a face can be registered twice without copying.
    let read = |path: &str| -> Option<Arc<Vec<u8>>> { std::fs::read(path).ok().map(Arc::new) };
    let register = |fonts: &mut egui::FontDefinitions, name: &str, data: FontData| {
        fonts.font_data.insert(name.into(), Arc::new(data));
    };
    // Variable font axes: `opsz` 17 is SF's text cut (looser spacing; the default is the 28 pt
    // display cut), `wght` the weight.
    let tuned = |bytes: &Arc<Vec<u8>>, axes: &[(&[u8; 4], f32)]| {
        FontData::from_blob(bytes.clone(), 0).tweak(egui::FontTweak {
            coords: egui::epaint::text::VariationCoords::new(axes.iter().copied()),
            ..Default::default()
        })
    };

    // The chrome uses the system UI font (spec F.7): the variable SF font, else Helvetica Neue.
    let sf = read("/System/Library/Fonts/SFNS.ttf");
    let ui_font = if let Some(bytes) = &sf {
        register(&mut fonts, "SF UI", tuned(bytes, &[(b"opsz", 17.0)]));
        register(
            &mut fonts,
            "SF UI Semibold",
            tuned(bytes, &[(b"wght", 590.0), (b"opsz", 17.0)]),
        );
        Some("SF UI")
    } else if let Some(bytes) = read("/System/Library/Fonts/HelveticaNeue.ttc") {
        register(&mut fonts, "Helvetica Neue", FontData::from_blob(bytes, 0));
        Some("Helvetica Neue")
    } else {
        None
    };
    if let Some(name) = ui_font {
        if let Some(f) = fonts.families.get_mut(&FontFamily::Proportional) {
            f.insert(0, name.into());
        }
    }
    if sf.is_some() {
        let mut stack = vec!["SF UI Semibold".to_owned(), "SF UI".to_owned()];
        stack.extend(fallback.iter().cloned());
        fonts
            .families
            .insert(FontFamily::Name(FONT_SEMIBOLD.into()), stack);
    }
    if let Some(bytes) = read("/System/Library/Fonts/SFNSRounded.ttf") {
        register(&mut fonts, "SF Rounded", tuned(&bytes, &[(b"wght", 600.0)]));
        let mut stack = vec!["SF Rounded".to_owned()];
        if sf.is_some() {
            stack.push("SF UI".to_owned());
        }
        stack.extend(fallback.iter().cloned());
        fonts
            .families
            .insert(FontFamily::Name(FONT_ROUNDED.into()), stack);
    }
    // Diagram text keeps Trebuchet MS, in its own family, with egui's default fonts as fallback.
    if let Some(bytes) = read("/System/Library/Fonts/Supplemental/Trebuchet MS.ttf") {
        register(&mut fonts, "Trebuchet MS", FontData::from_blob(bytes, 0));
        let mut stack = vec!["Trebuchet MS".to_owned()];
        stack.extend(fallback.iter().cloned());
        fonts
            .families
            .insert(FontFamily::Name(alp_canvas::DIAGRAM_FONT.into()), stack);
    }
    // Code: SF Mono first, Menlo next (inserted in reverse so the order is SF Mono, Menlo).
    if let Some(bytes) = read("/System/Library/Fonts/Menlo.ttc") {
        register(&mut fonts, "Menlo", FontData::from_blob(bytes, 0));
        if let Some(f) = fonts.families.get_mut(&FontFamily::Monospace) {
            f.insert(0, "Menlo".into());
        }
    }
    if let Some(bytes) = read("/System/Library/Fonts/SFNSMono.ttf") {
        register(&mut fonts, "SF Mono", FontData::from_blob(bytes, 0));
        if let Some(f) = fonts.families.get_mut(&FontFamily::Monospace) {
            f.insert(0, "SF Mono".into());
        }
    }
    ctx.set_fonts(fonts);
}

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    let initial = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .filter(|p| p.is_file());
    macos::install_open_files_early();
    let shot = shot::Shot::from_env();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Alpana")
        .with_inner_size([1100.0, 760.0])
        // The threshold band is the title bar: content runs under it, the traffic lights stay.
        .with_fullsize_content_view(true)
        .with_title_shown(false)
        .with_titlebar_shown(false);
    if shot.is_some() {
        viewport = shot::Shot::viewport(viewport);
    }
    let opts = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Alpana",
        opts,
        Box::new(move |cc| {
            macos::set_repaint_context(cc.egui_ctx.clone());
            load_fonts(&cc.egui_ctx);
            let prefs = Prefs::load();
            let appearance = std::env::var("ALPANA_APPEARANCE")
                .ok()
                .and_then(|v| AppearancePreference::parse(&v))
                .or_else(|| AppearancePreference::parse(&prefs.appearance))
                .unwrap_or(AppearancePreference::System);
            appearance.apply(&cc.egui_ctx);
            let (tx, menu_rx) = std::sync::mpsc::channel();
            let ctx = cc.egui_ctx.clone();
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
                let _ = tx.send(e);
                ctx.request_repaint();
            })));
            let (menu, ids) = build_menu();
            let editor = Editor::with_context(&cc.egui_ctx, DEFAULT_TEXT);
            let buffer = editor.source().to_owned();
            let synced_revision = editor.engine().revision();
            let mut app = App {
                shot,
                tab: if std::env::var("ALPANA_TAB").is_ok_and(|v| v == "code") {
                    Tab::Code
                } else {
                    Tab::Canvas
                },
                editor,
                file: FileInfo::untitled(),
                buffer,
                synced_revision,
                code: CodeEditor::new("code"),
                debounce: Debounce::default(),
                pending: SourceChange::Typing { burst: 0 },
                burst: 0,
                problems: ProblemsPanel::new(),
                show_problems: false,
                appearance,
                prefs,
                status: String::new(),
                ids,
                _menu: menu,
                menu_rx,
                last_title: String::new(),
                gallery: None,
            };
            if let Some(p) = initial {
                app.open_path(p);
            } else if std::env::var_os("ALPANA_TAB").is_none() {
                // Launch window: the gallery. `ALPANA_TAB` is a dev switch that skips it.
                app.open_gallery();
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use alp_ui::gallery::Filter;

    fn gallery() -> Gallery {
        Gallery::new(alp_diagrams::registry().all())
    }

    fn pick(g: &mut Gallery, name: &str) -> GalleryEvent {
        let i = g
            .entries()
            .iter()
            .position(|e| e.name() == name)
            .unwrap_or_else(|| panic!("{name} in the registry"));
        g.select(Some(i));
        g.create_event().expect("an entry is selected")
    }

    #[test]
    fn gallery_lists_every_registered_kind_in_categories() {
        let g = gallery();
        let all = alp_diagrams::registry().all().len();
        assert_eq!(g.entries().len(), all);
        let shown: usize = g.groups().iter().map(|(_, ids)| ids.len()).sum();
        assert_eq!(shown, all, "every kind is in exactly one category group");
    }

    #[test]
    fn gallery_search_finds_class_by_synonym_and_filters_by_category() {
        let mut g = gallery();
        g.set_query("uml");
        let names: Vec<&str> = g
            .groups()
            .iter()
            .flat_map(|(_, ids)| ids.iter().map(|i| g.entries()[*i].name()))
            .collect();
        assert!(names.contains(&"Class"), "{names:?}");
        g.set_query("");
        g.set_filter(Filter::Category(alp_core::GalleryCategory::Planning));
        assert_eq!(g.groups().len(), 1);
    }

    #[test]
    fn creating_a_card_yields_text_that_the_pipeline_detects_as_that_type() {
        let mut g = gallery();
        for i in 0..g.entries().len() {
            g.select(Some(i));
            let Some(GalleryEvent::Create { kind, text }) = g.create_event() else {
                panic!("create event");
            };
            let a = alp_sync::pipeline::analyze(&text);
            assert!(
                a.kind == Some(kind) || kind.as_str() == "grid_layout",
                "{kind}: detected as {:?} from {text:?}",
                a.kind
            );
        }
    }

    #[test]
    fn picking_swimlanes_opens_a_swimlane_document() {
        let mut g = gallery();
        let GalleryEvent::Create { text, .. } = pick(&mut g, "Swimlanes") else {
            panic!("create event");
        };
        assert!(text.starts_with("swimlane-beta"), "{text:?}");
    }
}
