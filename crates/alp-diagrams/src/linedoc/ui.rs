//! Small builders for palettes, inspectors and scene pieces shared by the line-oriented kinds.

use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{
    Field, FieldType, InspectorSection, Palette, PaletteAction, PaletteItem, PaletteSection,
};
use alp_render::{Color, Prim, Stroke};
use kurbo::{Arc, BezPath, Point, Vec2};

/// A palette item that adds one element.
#[must_use]
pub fn item(
    id: &str,
    name: &str,
    aliases: &[&str],
    hint: &str,
    kind: &str,
    props: Vec<(&str, PropValue)>,
) -> PaletteItem {
    PaletteItem {
        id: id.to_owned(),
        name: name.to_owned(),
        aliases: aliases.iter().map(|s| (*s).to_owned()).collect(),
        syntax_hint: hint.to_owned(),
        icon_shape: id.to_owned(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new(kind),
            props: props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect(),
        },
    }
}

/// A palette item for the Hierarchy "Branch" connector (CR-008): arms edge drawing, no props.
#[must_use]
pub fn branch_item(id: &str, name: &str, hint: &str) -> PaletteItem {
    PaletteItem {
        id: id.to_owned(),
        name: name.to_owned(),
        aliases: Vec::new(),
        syntax_hint: hint.to_owned(),
        icon_shape: id.to_owned(),
        action: PaletteAction::EdgeStyle { props: vec![] },
    }
}

/// A palette from `(title, items)` sections.
#[must_use]
pub fn palette(sections: Vec<(&str, Vec<PaletteItem>)>) -> Palette {
    Palette {
        sections: sections
            .into_iter()
            .map(|(t, items)| PaletteSection {
                title: t.to_owned(),
                items,
            })
            .collect(),
    }
}

/// An inspector field.
#[must_use]
pub fn field(key: &str, label: &str, ty: FieldType) -> Field {
    Field {
        key: key.to_owned(),
        label: label.to_owned(),
        ty,
        help: None,
    }
}

/// An inspector section for `kinds` (empty: the diagram itself).
#[must_use]
pub fn section(title: &str, kinds: &[&str], fields: Vec<Field>) -> InspectorSection {
    InspectorSection {
        title: title.to_owned(),
        applies_to: kinds.iter().map(|k| ElementKind::new(k)).collect(),
        fields,
    }
}

/// `PropValue` as text, if it is text.
#[must_use]
pub fn as_text(v: &PropValue) -> Option<String> {
    match v {
        PropValue::Str(s) => Some(s.clone()),
        _ => None,
    }
}

/// `PropValue` as a number (text is parsed).
#[must_use]
pub fn as_num(v: &PropValue) -> Option<f64> {
    let n = match v {
        PropValue::Num(n) => *n,
        PropValue::Int(i) => *i as f64,
        PropValue::Str(s) => s.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    n.is_finite().then_some(n)
}

/// A number as Mermaid text: no trailing `.0`, no exponent for ordinary values.
#[must_use]
pub fn num_text(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        let s = format!("{n}");
        s
    }
}

/// A pie wedge from `start` radians (0 = 12 o'clock, clockwise) over `sweep` radians.
#[must_use]
pub fn wedge(center: Point, radius: f64, start: f64, sweep: f64) -> BezPath {
    let a0 = start - std::f64::consts::FRAC_PI_2;
    let arc = Arc::new(center, Vec2::new(radius, radius), a0, sweep, 0.0);
    let mut p = BezPath::new();
    p.move_to(center);
    p.line_to(center + Vec2::new(radius * a0.cos(), radius * a0.sin()));
    for el in arc.append_iter(0.1) {
        p.push(el);
    }
    p.close_path();
    p
}

/// A filled, outlined path.
#[must_use]
pub fn filled(path: BezPath, fill: Color, stroke: Color, width: f64) -> Prim {
    Prim::Path {
        path,
        fill: Some(fill),
        stroke: Some(Stroke {
            color: stroke,
            width,
            dash: None,
        }),
    }
}

/// Centred text.
#[must_use]
pub fn text(center: Point, s: &str, size: f64, color: Color, bold: bool) -> Prim {
    Prim::Text {
        center,
        text: s.to_owned(),
        size,
        color,
        bold,
    }
}

/// Splits `s` at commas that are outside double quotes; pieces are trimmed.
#[must_use]
pub fn split_top(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in s.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                cur.push(c);
            }
            ',' if !quoted => {
                out.push(cur.trim().to_owned());
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() || !out.is_empty() {
        out.push(cur.trim().to_owned());
    }
    out
}

/// `s` without one pair of surrounding double quotes.
#[must_use]
pub fn unquote(s: &str) -> &str {
    s.strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .unwrap_or(s)
}

/// `s` in double quotes when it has anything but letters, digits and `_`/`-`/`.`.
#[must_use]
pub fn quote_if_needed(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        s.to_owned()
    } else {
        format!("\"{s}\"")
    }
}

/// A generic palette icon for item `id` (strokes only; the UI tints it): one of four outlines
/// picked from the id, so neighbouring items differ.
#[must_use]
pub fn generic_icon(id: &str) -> alp_render::Scene {
    use kurbo::Shape;
    let h = id
        .bytes()
        .fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(u32::from(b)));
    let stroke = Stroke {
        color: Color(60, 56, 52, 255),
        width: 1.5,
        dash: None,
    };
    if id.contains("branch") {
        // An S-curve between two dots.
        let mut p = BezPath::new();
        p.move_to((-7.0, 4.0));
        p.curve_to((0.0, 4.0), (0.0, -4.0), (7.0, -4.0));
        for c in [(-7.0, 4.0), (7.0, -4.0)] {
            p.extend(kurbo::Circle::new(c, 1.6).to_path(0.1));
        }
        let mut s = alp_render::Scene::new();
        s.push(Prim::Path {
            path: p,
            fill: None,
            stroke: Some(stroke),
        });
        return s;
    }
    // Item ids that name a shape get that shape; the rest are told apart by a hash.
    let pick = if id.contains("circle") || id.contains("set") || id.contains("anchor") {
        1
    } else if id.contains("square")
        || id.contains("rect")
        || id.contains("leaf")
        || id.contains("file")
    {
        2
    } else if id.contains("rounded") || id.contains("cloud") || id.contains("bang") {
        3
    } else if id.contains("diamond") || id.contains("component") {
        4
    } else {
        h % 4 + 1
    };
    let path = match pick - 1 {
        0 => kurbo::Circle::new((0.0, 0.0), 6.0).to_path(0.1),
        1 => kurbo::Rect::new(-6.0, -5.0, 6.0, 5.0).to_path(0.1),
        2 => kurbo::RoundedRect::new(-7.0, -4.0, 7.0, 4.0, 3.0).to_path(0.1),
        _ => {
            let mut p = BezPath::new();
            p.move_to((0.0, -7.0));
            p.line_to((7.0, 0.0));
            p.line_to((0.0, 7.0));
            p.line_to((-7.0, 0.0));
            p.close_path();
            p
        }
    };
    let mut s = alp_render::Scene::new();
    s.push(Prim::Path {
        path,
        fill: None,
        stroke: Some(stroke),
    });
    s
}
