//! Canonical serializer (spec §10.2, §12.8): `journey`, the title, accessibility statements,
//! the tasks before the first section, then each section with its tasks one level deeper.
//! A task is `Name: score: Actor, Actor`; without actors it is `Name: score`. Comments and
//! blank lines are not part of the model and are dropped; the minimal-edit planner never
//! regenerates them.

use super::model::{Journey, Task};
use alp_core::model::SerializeStyle;

/// The statement of `t` without indentation.
pub fn task_text(t: &Task) -> String {
    let score = if t.score.is_empty() { "0" } else { &t.score };
    if t.actors.is_empty() {
        format!("{}: {score}", t.name)
    } else {
        format!("{}: {score}: {}", t.name, t.actors.join(", "))
    }
}

/// Canonical Mermaid for the body (header line first, trailing newline).
pub fn serialize(j: &Journey, style: &SerializeStyle) -> String {
    let unit = " ".repeat(style.indent.max(1));
    let mut out = String::from("journey\n");
    if let Some(t) = &j.title {
        out.push_str(&format!("{unit}title {}\n", t.text));
    }
    for a in &j.acc {
        out.push_str(&unit);
        out.push_str(a);
        out.push('\n');
    }
    for t in &j.lead {
        out.push_str(&format!("{unit}{}\n", task_text(t)));
    }
    for s in &j.sections {
        out.push_str(&format!("{unit}section {}\n", s.name));
        for t in &s.tasks {
            out.push_str(&format!("{unit}{unit}{}\n", task_text(t)));
        }
    }
    out
}
