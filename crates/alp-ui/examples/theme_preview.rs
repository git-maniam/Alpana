//! Manual check of the Alpana theme: light and dark panes side by side.
//!
//! Run with `cargo run -p alp-ui --example theme_preview`.

use alp_ui::theme::{self, Appearance, AppearancePreference, Theme};

struct Preview {
    pref: AppearancePreference,
}

impl eframe::App for Preview {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let active = self.pref.apply(&ctx);
        egui::Panel::top("prefs").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Appearance:");
                for p in AppearancePreference::ALL {
                    ui.selectable_value(&mut self.pref, p, p.as_str());
                }
                ui.label(format!("(resolved: {:?})", active.appearance));
            });
        });
        egui::CentralPanel::default().show(ui, |ui| {
            ui.columns(2, |cols| {
                for (col, appearance) in cols.iter_mut().zip([Appearance::Light, Appearance::Dark])
                {
                    let t = Theme::new(appearance);
                    col.scope(|ui| {
                        ui.set_style(t.style());
                        theme::preview_with(ui, &t);
                    });
                }
            });
        });
    }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1180.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Alpana theme preview",
        options,
        Box::new(|_cc| {
            Ok(Box::new(Preview {
                pref: AppearancePreference::System,
            }))
        }),
    )
}
