//! Canonical serializer for Quadrant Chart.

use super::model::{PointDef, QuadrantChart};
use alp_core::model::SerializeStyle;
use std::fmt::Write;

/// Format a coordinate in `0.0..=1.0` cleanly (up to 4 decimals, stripping trailing zeros after
/// at least 1 decimal digit so `0.3` stays `0.3` and `0.35` stays `0.35`).
pub fn format_coord(v: f64) -> String {
    let clamped = v.clamp(0.0, 1.0);
    let rounded = (clamped * 10000.0).round() / 10000.0;
    let s = format!("{rounded:.4}");
    let s = s.trim_end_matches('0');
    if s.ends_with('.') {
        format!("{s}0")
    } else {
        s.to_owned()
    }
}

/// Format a point name, quoting if needed (contains `:`, `[`, `]`, `-->`, leading/trailing space,
/// or non-ASCII/special punctuation).
pub fn format_point_name(name: &str, prefer_quoted: bool) -> String {
    let needs_quotes = prefer_quoted
        || name.is_empty()
        || name.starts_with(' ')
        || name.ends_with(' ')
        || name.contains(':')
        || name.contains('[')
        || name.contains(']')
        || name.contains('"');
    if needs_quotes {
        let escaped = name.replace('"', "\\\"");
        format!("\"{escaped}\"")
    } else {
        name.to_owned()
    }
}

/// Format an axis label, quoting if it contains `-->` or leading/trailing whitespace or quotes.
pub fn format_axis_label(label: &str) -> String {
    let needs_quotes = label.is_empty()
        || label.starts_with(' ')
        || label.ends_with(' ')
        || label.contains("-->")
        || label.contains('"');
    if needs_quotes {
        let escaped = label.replace('"', "\\\"");
        format!("\"{escaped}\"")
    } else {
        label.to_owned()
    }
}

/// Format inline style attributes for a point (everything after `]`).
pub fn format_point_attrs(p: &PointDef) -> String {
    let mut parts = Vec::new();
    if let Some(r) = p.radius {
        if (r - r.round()).abs() < 1e-6 {
            parts.push(format!("radius: {}", r.round() as i64));
        } else {
            parts.push(format!("radius: {r}"));
        }
    }
    if let Some(c) = &p.color {
        if !c.is_empty() {
            parts.push(format!("color: {c}"));
        }
    }
    if let Some(sc) = &p.stroke_color {
        if !sc.is_empty() {
            parts.push(format!("stroke-color: {sc}"));
        }
    }
    if let Some(sw) = &p.stroke_width {
        if !sw.is_empty() {
            parts.push(format!("stroke-width: {sw}"));
        }
    }
    parts.join(", ")
}

/// Format a single point line (without leading indent or trailing newline).
pub fn format_point_line(p: &PointDef) -> String {
    let mut out = format_point_name(&p.name, p.quoted);
    if let Some(cls) = &p.class_name {
        if !cls.is_empty() {
            let _ = write!(out, ":::{cls}");
        }
    }
    let _ = write!(
        out,
        ": [{}, {}]",
        format_coord(p.x),
        format_coord(p.y)
    );
    let attrs = format_point_attrs(p);
    if !attrs.is_empty() {
        let _ = write!(out, " {attrs}");
    }
    out
}

/// Canonical serialization of `QuadrantChart`.
pub fn serialize(m: &QuadrantChart, style: &SerializeStyle) -> String {
    let indent = " ".repeat(style.indent);
    let mut out = String::new();
    out.push_str(&m.header);
    out.push('\n');

    if let Some(t) = &m.title {
        let _ = writeln!(out, "{indent}title {}", t.text);
    }
    if let Some(ax) = &m.x_axis {
        if let Some(sec) = &ax.second {
            let _ = writeln!(
                out,
                "{indent}x-axis {} --> {}",
                format_axis_label(&ax.first),
                format_axis_label(sec)
            );
        } else {
            let _ = writeln!(out, "{indent}x-axis {}", format_axis_label(&ax.first));
        }
    }
    if let Some(ay) = &m.y_axis {
        if let Some(sec) = &ay.second {
            let _ = writeln!(
                out,
                "{indent}y-axis {} --> {}",
                format_axis_label(&ay.first),
                format_axis_label(sec)
            );
        } else {
            let _ = writeln!(out, "{indent}y-axis {}", format_axis_label(&ay.first));
        }
    }
    for (i, q) in m.quadrants.iter().enumerate() {
        if let Some(ql) = q {
            let _ = writeln!(out, "{indent}quadrant-{} {}", i + 1, ql.text);
        }
    }
    for p in &m.points {
        let _ = writeln!(out, "{indent}{}", format_point_line(p));
    }
    for cd in &m.class_defs {
        let _ = writeln!(out, "{indent}classDef {} {}", cd.name, cd.raw_attrs);
    }
    out
}
