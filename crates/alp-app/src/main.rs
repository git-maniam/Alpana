//! Alpana application shell. M0: a document window with a plain text editor, open/save,
//! native menu, Finder open-file handling and preferences.

mod macos;
mod prefs;

use alp_canvas::{CanvasView, Tool};
use alp_core::{Doc as CanvasDoc, UndoStack};
use alp_io::TextFile;
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use prefs::Prefs;
use std::path::PathBuf;

const DEFAULT_TEXT: &str = "flowchart TD\n    A[Start] --> B[End]\n";

struct Doc {
    file: TextFile,
    path: Option<PathBuf>,
    dirty: bool,
}

impl Doc {
    fn new() -> Self {
        Self {
            file: TextFile {
                text: DEFAULT_TEXT.into(),
                ..Default::default()
            },
            path: None,
            dirty: false,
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
    // No Cut/Copy/Paste/Undo menu items: they would swallow ⌘C/⌘V/⌘Z before egui sees them.
    let window = Submenu::new("Window", true);
    let _ = window.append_items(&[
        &PredefinedMenuItem::minimize(None),
        &PredefinedMenuItem::maximize(None),
    ]);
    let _ = menu.append_items(&[&app, &file, &window]);
    menu.init_for_nsapp();
    window.set_as_windows_menu_for_nsapp();
    let ids = Ids {
        new: new.id().clone(),
        open: open.id().clone(),
        save: save.id().clone(),
        save_as: save_as.id().clone(),
    };
    (menu, ids)
}

impl App {
    fn open_path(&mut self, p: PathBuf) {
        match alp_io::load(&p) {
            Ok(f) => {
                self.doc = Doc {
                    file: f,
                    path: Some(p.clone()),
                    dirty: false,
                };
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
        match alp_io::save_atomic(&path, &self.doc.file) {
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
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(ev) = self.menu_rx.try_recv() {
            if ev.id == self.ids.new {
                self.doc = Doc::new();
            } else if ev.id == self.ids.open {
                self.open_dialog();
            } else if ev.id == self.ids.save {
                self.save(false);
            } else if ev.id == self.ids.save_as {
                self.save(true);
            }
        }
        for p in macos::take_pending_files() {
            self.open_path(p);
        }
        let title = self.doc.title();
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, Tab::Canvas, "Canvas");
                ui.selectable_value(&mut self.tab, Tab::Code, "Code");
                if self.tab == Tab::Canvas {
                    ui.separator();
                    ui.selectable_value(&mut self.canvas.tool, Tool::Select, "Select (V)");
                    ui.selectable_value(&mut self.canvas.tool, Tool::Hand, "Hand (H)");
                    ui.selectable_value(&mut self.canvas.tool, Tool::Shape, "Shape (S)");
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
                    ui.separator();
                    let s = self.canvas.stats;
                    ui.label(format!(
                        "{:.0}%  ·  {} shapes  ·  {} drawn  ·  {:.1} ms",
                        self.canvas.camera.zoom_percent(),
                        self.cdoc.len(),
                        s.visible,
                        s.build_ms
                    ));
                }
            });
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.label(&self.status);
        });
        egui::CentralPanel::default().show(ui, |ui| match self.tab {
            Tab::Canvas => self.canvas.show(ui, &mut self.cdoc, &mut self.undo),
            Tab::Code => {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let r = ui.add_sized(
                        ui.available_size(),
                        egui::TextEdit::multiline(&mut self.doc.file.text).code_editor(),
                    );
                    if r.changed() {
                        self.doc.dirty = true;
                    }
                });
            }
        });
    }
}

impl App {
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
}

/// Trebuchet MS is loaded from the system at runtime (not bundled); egui's default fonts remain
/// as fallback for glyphs it lacks.
fn load_fonts(ctx: &egui::Context) {
    let path = "/System/Library/Fonts/Supplemental/Trebuchet MS.ttf";
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "Trebuchet MS".into(),
        std::sync::Arc::new(egui::FontData::from_owned(bytes)),
    );
    if let Some(f) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        f.insert(0, "Trebuchet MS".into());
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
            let (tx, menu_rx) = std::sync::mpsc::channel();
            let ctx = cc.egui_ctx.clone();
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
                let _ = tx.send(e);
                ctx.request_repaint();
            })));
            let (menu, ids) = build_menu();
            let mut app = App {
                tab: Tab::Canvas,
                canvas: CanvasView::default(),
                cdoc: alp_core::demo::grid(std::env::var("ALPANA_DEMO").ok().and_then(|v| v.parse().ok()).unwrap_or(12)),
                undo: UndoStack::default(),
                doc: Doc::new(),
                prefs: Prefs::load(),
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
