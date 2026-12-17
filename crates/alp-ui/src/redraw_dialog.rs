//! The "Redraw Canvas?" confirmation (CR-007, spec §8.5).
//!
//! Redraw Canvas rebuilds the whole canvas from the code, so every position changes. The dialog
//! asks first. No is focused when it opens (Return answers No) and Escape is No; only a click on
//! Yes redraws.

use alp_i18n::tr;
use egui::{Context, Key, Modifiers};

/// The user's choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Redraw the canvas from the code.
    Yes,
    /// Leave the canvas as it is.
    No,
}

/// Turn the inputs of one frame into an answer. Escape and No win over Yes, so a stray double
/// input never redraws.
pub fn decide(escape: bool, no_clicked: bool, yes_clicked: bool) -> Option<Answer> {
    if escape || no_clicked {
        Some(Answer::No)
    } else if yes_clicked {
        Some(Answer::Yes)
    } else {
        None
    }
}

/// Show the dialog. Returns the answer once the user gives one.
pub fn show(ctx: &Context) -> Option<Answer> {
    let escape = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    let mut no = false;
    let mut yes = false;
    egui::Modal::new(egui::Id::NULL.with("alp_redraw_canvas")).show(ctx, |ui| {
        ui.set_max_width(420.0);
        ui.heading(tr("redraw-title"));
        ui.add_space(6.0);
        ui.label(tr("redraw-message"));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let yes_btn = ui.button(tr("redraw-yes"));
            yes = yes_btn.clicked();
            let no_btn = ui.button(tr("redraw-no"));
            if !yes_btn.has_focus() && !no_btn.has_focus() {
                no_btn.request_focus();
            }
            no = no_btn.clicked();
        });
    });
    decide(escape, no, yes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_click_on_yes_redraws() {
        assert_eq!(decide(false, false, false), None);
        assert_eq!(decide(false, false, true), Some(Answer::Yes));
        assert_eq!(decide(false, true, false), Some(Answer::No));
        assert_eq!(decide(true, false, false), Some(Answer::No));
        assert_eq!(decide(true, false, true), Some(Answer::No));
        assert_eq!(decide(false, true, true), Some(Answer::No));
    }
}
