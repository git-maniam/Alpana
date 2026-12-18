//! The "Redraw the canvas from the new code?" dialog (spec §9.9).
//!
//! It is shown after code is pasted into the Code tab. The caller works out a [`Review`] of the
//! pasted text and acts on the [`Answer`]; this module only draws.

use alp_i18n::{tr, tr_count};
use egui::{Context, Key, Modifiers};

/// What the pasted code would do to the canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Review {
    /// A `graphviz` or `diagrams` program.
    Python {
        /// Nodes read.
        nodes: usize,
        /// Groups read.
        groups: usize,
        /// Edges read.
        edges: usize,
        /// Statements that are left out: (line, why), the first few.
        ignored: Vec<(usize, String)>,
        /// How many statements are left out in all.
        ignored_total: usize,
        /// The document changes type (a Python program is drawn as a Flowchart).
        becomes_flowchart: bool,
        /// Shapes of other diagram types on the canvas that the new drawing replaces (ADR-0028).
        drops_foreign: usize,
    },
    /// Mermaid text.
    Mermaid {
        /// Name of the detected diagram type.
        kind: String,
        /// Elements in it.
        elements: usize,
        /// Errors in it (the canvas then keeps the last valid diagram).
        errors: usize,
    },
    /// OpenTofu text (CR-010).
    OpenTofu {
        /// Elements that are added.
        additions: Vec<String>,
        /// Elements that are removed.
        removals: Vec<String>,
        /// Elements that stay and get different values.
        updates: usize,
        /// Resources drawn.
        resources: usize,
        /// Modules drawn as one group.
        modules: usize,
        /// Connections added and removed.
        links_added: Vec<String>,
        links_removed: Vec<String>,
        /// Resources drawn now that become text.
        becoming_kept: Vec<String>,
        /// The diagram changed after the draft was started.
        outdated: bool,
        /// The review followed a paste, so the earlier text can be put back.
        pasted: bool,
        /// Declarations kept as text: what and why.
        kept: Vec<(String, String)>,
        /// Literal secrets that become variables.
        replaced_secrets: Vec<String>,
        /// Kept declarations that run code or hold a likely secret.
        unsafe_kept: Vec<String>,
    },
    /// Nothing can be drawn from it.
    Error(String),
}

/// The user's choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// Draw the canvas from the new code.
    Redraw,
    /// Keep editing or put the old code back.
    Keep,
    /// Discard the complete OpenTofu draft.
    Rollback,
}

/// Show the dialog for `review`. Returns the answer once the user gives one: Return redraws (when
/// it can), Escape keeps the old code.
pub fn show(ctx: &Context, review: &Review) -> Option<Answer> {
    let can_redraw = !matches!(review, Review::Error(_));
    let mut answer = None;
    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        answer = Some(Answer::Keep);
    } else if can_redraw && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
        answer = Some(Answer::Redraw);
    }
    egui::Modal::new(egui::Id::unique("alp_paste_redraw")).show(ctx, |ui| {
        ui.set_max_width(420.0);
        ui.heading(tr("paste-redraw-title"));
        ui.add_space(6.0);
        match review {
            Review::Python {
                nodes,
                groups,
                edges,
                ignored,
                ignored_total,
                becomes_flowchart,
                drops_foreign,
            } => {
                ui.label(format!(
                    "{}, {}, {}",
                    tr_count("paste-count-nodes", *nodes),
                    tr_count("paste-count-groups", *groups),
                    tr_count("paste-count-edges", *edges)
                ));
                if *becomes_flowchart {
                    ui.label(tr("paste-becomes-flowchart"));
                }
                if *drops_foreign > 0 {
                    ui.label(tr_count("paste-drops-foreign", *drops_foreign));
                }
                if *ignored_total > 0 {
                    ui.add_space(4.0);
                    egui::CollapsingHeader::new(tr_count("paste-ignored", *ignored_total)).show(
                        ui,
                        |ui| {
                            for (line, why) in ignored {
                                ui.label(format!("{}: {why}", line));
                            }
                        },
                    );
                }
            }
            Review::Mermaid {
                kind,
                elements,
                errors,
            } => {
                ui.label(format!(
                    "{kind}, {}",
                    tr_count("paste-count-elements", *elements)
                ));
                if *errors > 0 {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        tr_count("paste-errors", *errors),
                    );
                }
            }
            Review::OpenTofu {
                additions,
                removals,
                updates,
                resources,
                modules,
                becoming_kept,
                links_added,
                links_removed,
                outdated,
                pasted: _,
                kept,
                replaced_secrets,
                unsafe_kept,
            } => {
                // Each declaration once (D6): drawn resources, drawn modules, kept only, ignored.
                ui.label(format!(
                    "{}, {}, {}, {}",
                    tr_count("paste-tofu-resources", *resources),
                    tr_count("paste-tofu-modules", *modules),
                    tr_count("paste-tofu-kept", kept.len()),
                    tr("paste-tofu-ignored")
                ));
                if *outdated {
                    ui.colored_label(ui.visuals().warn_fg_color, tr("paste-tofu-outdated"));
                }
                ui.label(format!(
                    "{}, {}, {}",
                    tr_count("paste-tofu-added", additions.len()),
                    tr_count("paste-tofu-updated", *updates),
                    tr_count("paste-tofu-removed", removals.len())
                ));
                let warn = ui.visuals().warn_fg_color;
                egui::ScrollArea::vertical()
                    .max_height(220.0)
                    .show(ui, |ui| {
                        for address in removals {
                            ui.colored_label(warn, format!("\u{2212} {address}"));
                        }
                        for link in links_removed {
                            ui.colored_label(warn, format!("\u{2212} {link}"));
                        }
                        for link in links_added {
                            ui.label(format!("+ {link}"));
                        }
                        for address in becoming_kept {
                            ui.colored_label(
                                warn,
                                format!("{}: {address}", tr("paste-tofu-becomes-kept")),
                            );
                        }
                        for address in additions {
                            ui.label(format!("+ {address}"));
                        }
                        if !kept.is_empty() {
                            ui.add_space(4.0);
                            ui.label(tr_count("paste-tofu-kept", kept.len()));
                            for (what, why) in kept {
                                ui.weak(format!("{what}: {why}"));
                            }
                        }
                        for name in replaced_secrets {
                            ui.colored_label(warn, format!("{}: {name}", tr("paste-tofu-secret")));
                        }
                        for name in unsafe_kept {
                            ui.colored_label(warn, format!("{}: {name}", tr("paste-tofu-unsafe")));
                        }
                    });
            }
            Review::Error(why) => {
                ui.colored_label(ui.visuals().error_fg_color, why);
            }
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(can_redraw, egui::Button::new(tr("paste-redraw")))
                .clicked()
            {
                answer = Some(Answer::Redraw);
            }
            // An OpenTofu draft is kept for editing: nothing is put back.
            let keep = if matches!(review, Review::OpenTofu { pasted: false, .. }) {
                "paste-tofu-cancel"
            } else {
                "paste-keep"
            };
            if ui.button(tr(keep)).clicked() {
                answer = Some(Answer::Keep);
            }
            if matches!(review, Review::OpenTofu { pasted: false, .. })
                && ui.button(tr("paste-tofu-rollback")).clicked()
            {
                answer = Some(Answer::Rollback);
            }
        });
    });
    answer
}
