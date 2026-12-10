//! Alpana application shell. M0: a document window with a plain text editor, open/save,
//! native menu, Finder open-file handling and preferences.

mod macos;
mod prefs;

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

struct App {
    doc: Doc,
    prefs: Prefs,
    status: String,
    ids: Ids,
    _menu: Menu,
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
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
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
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.label(&self.status);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                let r = ui.add_sized(
                    ui.available_size(),
                    egui::TextEdit::multiline(&mut self.doc.file.text).code_editor(),
                );
                if r.changed() {
                    self.doc.dirty = true;
                }
            });
        });
    }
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
        Box::new(move |_cc| {
            let (menu, ids) = build_menu();
            let mut app = App {
                doc: Doc::new(),
                prefs: Prefs::load(),
                status: String::new(),
                ids,
                _menu: menu,
                last_title: String::new(),
            };
            if let Some(p) = initial {
                app.open_path(p);
            }
            Ok(Box::new(app))
        }),
    )
}
