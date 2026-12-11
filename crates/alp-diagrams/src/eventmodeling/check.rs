//! Checks across statements, run once after parsing.
//!
//! Errors are what Mermaid 12.3 rejects: a frame number used twice. Warnings are what it
//! renders anyway but the author probably did not mean: a `->>` or `[[ref]]` that names nothing,
//! a source of the wrong type (Mermaid's own validator, which the renderer does not run), a data
//! block defined twice (the first one counts).

use super::model::EventModeling;
use alp_mermaid_common::{Diagnostic, Severity};
use std::collections::HashMap;

/// Add the diagnostics of `m` to `out`.
pub(super) fn check(m: &EventModeling, out: &mut Vec<Diagnostic>) {
    let mut first: HashMap<&str, usize> = HashMap::new();
    for (i, f) in m.frames.iter().enumerate() {
        if first.contains_key(f.number.as_str()) {
            out.push(Diagnostic::new(
                Severity::Error,
                f.spans.number.clone(),
                "duplicate-frame",
                format!(
                    "Frame number {} is used twice; Mermaid refuses a diagram with duplicate frame numbers.",
                    f.number
                ),
            ));
        } else {
            first.insert(f.number.as_str(), i);
        }
    }
    for f in &m.frames {
        for r in &f.refs {
            match first.get(r.number.as_str()) {
                None => out.push(Diagnostic::new(
                    Severity::Warning,
                    r.span.clone(),
                    "unknown-frame",
                    format!("No frame is numbered {}; Mermaid draws no arrow for this reference.", r.number),
                )),
                Some(&i) => {
                    let src = &m.frames[i];
                    if !f.ty.accepts_from(src.ty) {
                        out.push(Diagnostic::new(
                            Severity::Warning,
                            r.span.clone(),
                            "bad-source-type",
                            format!(
                                "{} frame {} usually receives input from {}, not from {} frame {}.",
                                f.ty.name(),
                                f.number,
                                f.ty.expects(),
                                src.ty.name().to_lowercase(),
                                src.number
                            ),
                        ));
                    }
                }
            }
        }
        if let Some(d) = &f.data_ref {
            if m.data_by_name(&d.name).is_none() {
                out.push(Diagnostic::new(
                    Severity::Warning,
                    d.span.clone(),
                    "unknown-data",
                    format!("No `data {}` block exists; the frame shows no data.", d.name),
                ));
            }
        }
    }
    let mut names: HashMap<&str, ()> = HashMap::new();
    for d in &m.data {
        if names.insert(d.name.as_str(), ()).is_some() {
            out.push(Diagnostic::new(
                Severity::Warning,
                d.spans.name.clone(),
                "duplicate-data",
                format!("`data {}` is defined twice; Mermaid uses the first.", d.name),
            ));
        }
    }
    for p in &m.other {
        if let Some((n, span)) = &p.frame_ref {
            if !first.contains_key(n.as_str()) {
                out.push(Diagnostic::new(
                    Severity::Warning,
                    span.clone(),
                    "unknown-frame",
                    format!("No frame is numbered {n}."),
                ));
            }
        }
    }
}
