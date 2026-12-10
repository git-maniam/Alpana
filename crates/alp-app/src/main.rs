//! Alpana application shell: document window with a canvas tab and a code tab, native menu,
//! Finder open-file handling, preferences and the brand theme.

mod macos;
mod prefs;

use alp_canvas::{CanvasColors, CanvasView, Tool};
use alp_core::{Doc as CanvasDoc, UndoStack};
use alp_io::TextFile;
use alp_mermaid_common::lex::{highlight_all, LexConfig, LineComment};
use alp_mermaid_common::{apply_edits, HighlightSpan, TokenClass};
use alp_sync::pipeline::{analyze, split_tail, Analysis};
use alp_sync::{Debounce, Worker, WorkerResult};
use alp_ui::code_editor::{CodeEditor, CodeEditorCtx};
use alp_ui::problems::{ProblemAction, ProblemsPanel};
use alp_ui::theme::{AppearancePreference, Theme};
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use prefs::Prefs;
use std::path::PathBuf;
use std::time::Instant;

const DEFAULT_TEXT: &str = "flowchart TD\n    A[Start] --> B[End]\n";

/// The open file. `body` is what the code editor edits; `tail` is the layout block exactly as it
/// was on disk, so an unedited document saves byte-identical (spec §16.3).
struct Doc {
    body: String,
    tail: String,
    bom: bool,
    line_ending: alp_io::LineEnding,
    path: Option<PathBuf>,
    dirty: bool,
}

impl Doc {
    fn new() -> Self {
        Self::from_file(
            TextFile {
                text: DEFAULT_TEXT.into(),
                ..Default::default()
            },
            None,
        )
    }

    fn from_file(f: TextFile, path: Option<PathBuf>) -> Self {
        let (body, tail) = split_tail(&f.text);
        Self {
            body: body.to_owned(),
            tail: tail.to_owned(),
            bom: f.bom,
            line_ending: f.line_ending,
            path,
            dirty: false,
        }
    }

    fn to_file(&self) -> TextFile {
        TextFile {
            text: format!("{}{}", self.body, self.tail),
            bom: self.bom,
            line_ending: self.line_ending,
        }
    }

    fn title(&self) -> String {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or("Untitled.mmd".into(), |n| n.to_string_lossy().into_owned());
        format!("{}{} — Alpana", if self.dirty { "• " } else { "" }, name)
    }
}

struct Ids {
    new: MenuId,
    open: MenuId,
    save: MenuId,
    save_as: MenuId,
    problems: MenuId,
    canvas: MenuId,
    code: MenuId,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Canvas,
    Code,
}

struct App {
    tab: Tab,
    canvas: CanvasView,
    cdoc: CanvasDoc,
    undo: UndoStack,
    doc: Doc,
    editor: CodeEditor,
    analysis: Analysis,
    /// True while an edit has not been analysed yet.
    stale: bool,
    debounce: Debounce,
    worker: Worker<String, Analysis>,
    problems: ProblemsPanel,
    show_problems: bool,
    appearance: AppearancePreference,
    prefs: Prefs,
    status: String,
    ids: Ids,
    _menu: Menu,
    menu_rx: std::sync::mpsc::Receiver<MenuEvent>,
    last_title: String,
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
    let new = MenuItem::new("New", true, accel(Modifiers::META, Code::KeyN));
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
    let view = Submenu::new("View", true);
    let _ = view.append_items(&[&canvas, &code, &PredefinedMenuItem::separator(), &problems]);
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
    fn load(&mut self, doc: Doc) {
        self.doc = doc;
        self.analysis = analyze(&self.doc.body);
        self.stale = false;
        self.debounce.cancel();
    }

    fn open_path(&mut self, p: PathBuf) {
        match alp_io::load(&p) {
            Ok(f) => {
                self.load(Doc::from_file(f, Some(p.clone())));
                self.prefs.add_recent(p.clone());
                self.prefs.save();
                self.status = format!("Opened {}", p.display());
            }
            Err(e) => self.status = format!("Cannot open {}: {e}", p.display()),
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
        let path = match (&self.doc.path, as_new) {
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
        match alp_io::save_atomic(&path, &self.doc.to_file()) {
            Ok(()) => {
                self.doc.path = Some(path.clone());
                self.doc.dirty = false;
                self.prefs.add_recent(path.clone());
                self.prefs.save();
                self.status = format!("Saved {}", path.display());
            }
            Err(e) => self.status = format!("Save failed: {e}"),
        }
    }

    fn export_svg(&mut self) {
        let Some(svg) = alp_canvas::export_svg(&self.cdoc) else {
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

    /// Debounce, submit and collect analyses (spec §9.5).
    fn drive_analysis(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if let Some(generation) = self.debounce.poll(now) {
            self.worker.submit(generation, self.doc.body.clone());
        }
        while let Some((_, result)) = self.worker.poll() {
            if let WorkerResult::Done(a) = result {
                self.analysis = a;
                self.stale = false;
            }
        }
        if let Some(deadline) = self.debounce.deadline() {
            ctx.request_repaint_after(deadline.saturating_duration_since(now));
        }
    }

    fn apply_fix(&mut self, diag: usize, fix: usize) {
        if self.stale {
            self.status = "Wait a moment: the code changed since this problem was found".into();
            return;
        }
        let Some(edits) = self
            .analysis
            .diagnostics
            .get(diag)
            .and_then(|d| d.fixes.get(fix))
            .map(|f| f.edits.clone())
        else {
            return;
        };
        if let Some(new_body) = apply_edits(&self.doc.body, &edits) {
            self.doc.body = new_body;
            self.doc.dirty = true;
            self.analysis = analyze(&self.doc.body);
            self.editor.invalidate_highlight();
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(ev) = self.menu_rx.try_recv() {
            if ev.id == self.ids.new {
                self.load(Doc::new());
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
            }
        }
        for p in macos::take_pending_files() {
            self.open_path(p);
        }
        self.drive_analysis(ctx);
        let title = self.doc.title();
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let theme = Theme::new(self.appearance.resolve(&ctx));

        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Canvas, "Canvas");
                ui.selectable_value(&mut self.tab, Tab::Code, "Code");
                if self.tab == Tab::Canvas {
                    ui.separator();
                    ui.selectable_value(&mut self.canvas.tool, Tool::Select, "Select");
                    ui.selectable_value(&mut self.canvas.tool, Tool::Hand, "Hand");
                    ui.selectable_value(&mut self.canvas.tool, Tool::Shape, "Shape");
                    ui.separator();
                    ui.checkbox(&mut self.canvas.snap_grid, "Snap");
                    ui.checkbox(&mut self.canvas.show_minimap, "Minimap");
                    if ui.button("Fit").clicked() {
                        self.canvas.request_fit_all();
                    }
                    if ui.button("100%").clicked() {
                        self.canvas.request_zoom_100();
                    }
                    ui.separator();
                    if ui.button("Demo 5,000").clicked() {
                        self.cdoc = alp_core::demo::grid(5000);
                        self.undo = UndoStack::default();
                        self.canvas.selection.clear();
                        self.canvas.request_fit_all();
                    }
                    if ui.button("Export SVG…").clicked() {
                        self.export_svg();
                    }
                    let s = self.canvas.stats;
                    ui.label(format!(
                        "{:.0}%  ·  {} shapes  ·  {:.1} ms",
                        self.canvas.camera.zoom_percent(),
                        self.cdoc.len(),
                        s.build_ms
                    ));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let before = self.appearance;
                    egui::ComboBox::from_id_salt("appearance")
                        .selected_text(self.appearance.as_str())
                        .show_ui(ui, |ui| {
                            for a in AppearancePreference::ALL {
                                ui.selectable_value(&mut self.appearance, a, a.as_str());
                            }
                        });
                    if before != self.appearance {
                        self.appearance.apply(&ctx);
                        self.prefs.appearance = self.appearance.as_str().to_owned();
                        self.prefs.save();
                    }
                });
            });
        });

        egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (e, w) = (self.analysis.errors(), self.analysis.warnings());
                    let text = format!(
                        "{e} error{}, {w} warning{}",
                        if e == 1 { "" } else { "s" },
                        if w == 1 { "" } else { "s" }
                    );
                    let color = if e > 0 {
                        theme.error()
                    } else if w > 0 {
                        theme.warning_text()
                    } else {
                        theme.success()
                    };
                    if ui
                        .add(egui::Button::new(egui::RichText::new(text).color(color)).frame(false))
                        .clicked()
                    {
                        self.show_problems = !self.show_problems;
                    }
                    ui.label(self.analysis.kind_name.unwrap_or("Unknown diagram type"));
                });
            });
        });

        if self.show_problems {
            egui::Panel::bottom("problems")
                .resizable(true)
                .default_size(150.0)
                .show(ui, |ui| {
                    let action = self
                        .problems
                        .show(ui, &self.analysis.diagnostics, &self.doc.body);
                    match action {
                        Some(ProblemAction::Goto(span)) => {
                            self.tab = Tab::Code;
                            self.editor.set_cursor(span.start);
                            self.editor.scroll_to(span.start);
                        }
                        Some(ProblemAction::ApplyFix {
                            diag_index,
                            fix_index,
                        }) => self.apply_fix(diag_index, fix_index),
                        None => {}
                    }
                });
        }

        let has_errors = self.analysis.has_errors();
        egui::CentralPanel::default().show(ui, |ui| match self.tab {
            Tab::Canvas => {
                if has_errors {
                    ui.colored_label(theme.error(), format!("The code has {} error(s). The canvas is read-only until they are fixed (Code tab).", self.analysis.errors()));
                }
                self.canvas.colors = Some(CanvasColors {
                    bg: theme.canvas_bg(),
                    grid_dot: theme.grid_dot(),
                    selection: theme.selection(),
                    handle_fill: theme.handle(),
                    guide: theme.guide(),
                    minimap_bg: theme.minimap_bg(),
                    minimap_item: theme.text_secondary(),
                    minimap_border: theme.border(),
                });
                ui.add_enabled_ui(!has_errors, |ui| self.canvas.show(ui, &mut self.cdoc, &mut self.undo));
            }
            Tab::Code => {
                let (keywords, headers, comment) = lex_config(&self.analysis);
                let highlight = move |t: &str| -> Vec<HighlightSpan> {
                    highlight_all(t, &LexConfig { keywords: &keywords, header_keywords: &headers, line_comment: comment })
                };
                let color = |c: TokenClass| theme.syntax_color(c);
                let tail = (!self.doc.tail.is_empty()).then_some(self.doc.tail.as_str());
                let cx = CodeEditorCtx::new(&highlight, &color).diagnostics(&self.analysis.diagnostics).folded_tail(tail);
                let out = self.editor.show(ui, &mut self.doc.body, &cx);
                if out.changed {
                    self.doc.dirty = true;
                    self.stale = true;
                    let pasted = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))));
                    self.debounce.on_edit(Instant::now(), pasted);
                }
            }
        });
    }
}

/// Trebuchet MS (diagram text, spec F.7) and Menlo (code) are loaded from the system at runtime,
/// not bundled; egui's built-in fonts remain as fallback for glyphs they lack.
fn load_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let mut add = |name: &str, path: &str, family: egui::FontFamily| {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(
                name.into(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            if let Some(f) = fonts.families.get_mut(&family) {
                f.insert(0, name.into());
            }
        }
    };
    add(
        "Trebuchet MS",
        "/System/Library/Fonts/Supplemental/Trebuchet MS.ttf",
        egui::FontFamily::Proportional,
    );
    add(
        "Menlo",
        "/System/Library/Fonts/Menlo.ttc",
        egui::FontFamily::Monospace,
    );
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
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Alpana")
            .with_inner_size([1100.0, 760.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Alpana",
        opts,
        Box::new(move |cc| {
            macos::set_repaint_context(cc.egui_ctx.clone());
            load_fonts(&cc.egui_ctx);
            let prefs = Prefs::load();
            let appearance = AppearancePreference::parse(&prefs.appearance)
                .unwrap_or(AppearancePreference::System);
            appearance.apply(&cc.egui_ctx);
            let (tx, menu_rx) = std::sync::mpsc::channel();
            let ctx = cc.egui_ctx.clone();
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
                let _ = tx.send(e);
                ctx.request_repaint();
            })));
            let (menu, ids) = build_menu();
            let ctx = cc.egui_ctx.clone();
            let worker = Worker::with_on_ready(
                |text: String| analyze(&text),
                Box::new(move || ctx.request_repaint()),
            )
            .expect("spawn analysis worker");
            let doc = Doc::new();
            let analysis = analyze(&doc.body);
            let mut app = App {
                tab: if std::env::var("ALPANA_TAB").is_ok_and(|v| v == "code") {
                    Tab::Code
                } else {
                    Tab::Canvas
                },
                canvas: CanvasView::default(),
                cdoc: alp_core::demo::grid(
                    std::env::var("ALPANA_DEMO")
                        .ok()
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(12),
                ),
                undo: UndoStack::default(),
                doc,
                editor: CodeEditor::new("code"),
                analysis,
                stale: false,
                debounce: Debounce::default(),
                worker,
                problems: ProblemsPanel::new(),
                show_problems: false,
                appearance,
                prefs,
                status: String::new(),
                ids,
                _menu: menu,
                menu_rx,
                last_title: String::new(),
            };
            if let Some(p) = initial {
                app.open_path(p);
            }
            Ok(Box::new(app))
        }),
    )
}
