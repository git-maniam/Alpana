//! Canonical serializer (spec §10.2, §12.17): the header with its direction, `title`, the
//! accessibility statements, loose periods, then each section with its periods. A period is
//! `period : first event`; every further event is a continuation line `: event` one level in.
//! Indentation is one unit for sections and loose periods and two for the periods of a section.

use super::model::{Period, Timeline};
use alp_core::model::SerializeStyle;

/// The lines of one period at `depth` units of indentation.
pub fn period_lines(p: &Period, unit: &str, depth: usize) -> String {
    let ind = unit.repeat(depth);
    let mut out = format!("{ind}{}", p.text);
    for (i, e) in p.events.iter().enumerate() {
        if i == 0 {
            out.push_str(" : ");
            out.push_str(&e.text);
            out.push('\n');
        } else {
            out.push_str(&format!("{ind}{unit}: {}\n", e.text));
        }
    }
    if p.events.is_empty() {
        out.push('\n');
    }
    out
}

/// Canonical Mermaid for the body (header line first, trailing newline).
pub fn serialize(t: &Timeline, style: &SerializeStyle) -> String {
    let unit = " ".repeat(style.indent.max(1));
    let mut out = String::from("timeline");
    if let Some(d) = t.direction {
        out.push(' ');
        out.push_str(d.word());
    }
    out.push('\n');
    if let Some(title) = &t.title {
        out.push_str(&format!("{unit}title {}\n", title.text));
    }
    for a in &t.acc {
        let mut lines = a.text.split('\n');
        if let Some(first) = lines.next() {
            out.push_str(&format!("{unit}{first}\n"));
        }
        for l in lines {
            out.push_str(l);
            out.push('\n');
        }
    }
    for p in &t.loose {
        out.push_str(&period_lines(p, &unit, 1));
    }
    for s in &t.sections {
        out.push_str(&format!("{unit}section {}\n", s.name));
        for p in &s.periods {
            out.push_str(&period_lines(p, &unit, 2));
        }
    }
    out
}
