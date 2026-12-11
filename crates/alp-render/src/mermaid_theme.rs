//! Mermaid's own theme colours and the small CSS subset that `classDef`, `style` and `linkStyle`
//! use. Shared by every diagram kind's scene builder.
//!
//! These are **Mermaid's** colours (read from mermaid 12.3.0's theme files), not Alpana brand
//! colours. This is the only file allowed to hold such hex constants; brand colours live in
//! `resources/brand/tokens.json`. The first nine [`Theme`] fields keep the exact values the
//! Flowchart scene has always used; the rest cover Class, State, ER, Requirement, Use Case,
//! Swimlanes, Agentflow and Block.

use crate::Color;

/// How a CSS property resolved.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Paint {
    /// Not mentioned: keep the theme value.
    #[default]
    Unset,
    /// `none` or `transparent`.
    None,
    /// A colour.
    Color(Color),
}

impl Paint {
    /// The paint to use given the theme fallback.
    pub fn or(self, fallback: Option<Color>) -> Option<Color> {
        match self {
            Paint::Unset => fallback,
            Paint::None => None,
            Paint::Color(c) => Some(c),
        }
    }
}

/// The CSS declarations the scene understands.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Css {
    /// `fill`.
    pub fill: Paint,
    /// `stroke`.
    pub stroke: Paint,
    /// `color` (text).
    pub color: Paint,
    /// `stroke-width` in px.
    pub stroke_width: Option<f64>,
    /// `stroke-dasharray` as (on, off).
    pub dash: Option<(f64, f64)>,
}

impl Css {
    /// Overlay `other` on `self`: its set properties win.
    pub fn merge(&mut self, other: &Css) {
        if other.fill != Paint::Unset {
            self.fill = other.fill;
        }
        if other.stroke != Paint::Unset {
            self.stroke = other.stroke;
        }
        if other.color != Paint::Unset {
            self.color = other.color;
        }
        if other.stroke_width.is_some() {
            self.stroke_width = other.stroke_width;
        }
        if other.dash.is_some() {
            self.dash = other.dash;
        }
    }
}

/// Split `css` at `,` and `;` that are not inside parentheses (so `rgb(1, 2, 3)` stays whole).
fn declarations(css: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0usize, 0usize);
    for (i, c) in css.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' | ';' if depth == 0 => {
                out.push(&css[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&css[start..]);
    out
}

/// Parse `fill:#f9f,stroke:#333,stroke-width:4px,color:#fff,stroke-dasharray: 5 5`.
/// Unknown properties and malformed values are ignored.
pub fn parse_css(css: &str) -> Css {
    let mut out = Css::default();
    for decl in declarations(css) {
        let Some((k, v)) = decl.split_once(':') else {
            continue;
        };
        let (k, v) = (k.trim(), v.trim().trim_end_matches("!important").trim());
        match k {
            "fill" => out.fill = paint(v),
            "stroke" => out.stroke = paint(v),
            "color" => out.color = paint(v),
            "stroke-width" => out.stroke_width = v.trim_end_matches("px").trim().parse().ok(),
            "stroke-dasharray" => {
                let nums: Vec<f64> = v
                    .split_whitespace()
                    .filter_map(|n| n.trim_end_matches("px").parse().ok())
                    .collect();
                out.dash = match nums.as_slice() {
                    [a] => Some((*a, *a)),
                    [a, b, ..] => Some((*a, *b)),
                    _ => None,
                };
            }
            _ => {}
        }
    }
    out
}

fn paint(v: &str) -> Paint {
    match v {
        "none" | "transparent" => Paint::None,
        _ => parse_color(v).map_or(Paint::Unset, Paint::Color),
    }
}

/// Numbers inside `name( … )`, split on commas, spaces and `/`.
fn func_args<'a>(v: &'a str, names: &[&str]) -> Option<Vec<&'a str>> {
    let open = v.find('(')?;
    let close = v.rfind(')')?;
    let head = v[..open].trim().to_ascii_lowercase();
    if close < open || !names.contains(&head.as_str()) {
        return None;
    }
    Some(
        v[open + 1..close]
            .split([',', ' ', '/'])
            .filter(|s| !s.is_empty())
            .collect(),
    )
}

fn channel(s: &str) -> Option<u8> {
    let (num, scale) = match s.strip_suffix('%') {
        Some(n) => (n, 2.55),
        None => (s, 1.0),
    };
    let x: f64 = num.parse().ok()?;
    x.is_finite()
        .then(|| (x * scale).round().clamp(0.0, 255.0) as u8)
}

fn alpha(s: Option<&&str>) -> Option<u8> {
    let Some(s) = s else { return Some(255) };
    let (num, scale) = match s.strip_suffix('%') {
        Some(n) => (n, 2.55),
        None => (*s, 255.0),
    };
    let x: f64 = num.parse().ok()?;
    x.is_finite()
        .then(|| (x * scale).round().clamp(0.0, 255.0) as u8)
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (u8, u8, u8) {
    let h = h.rem_euclid(360.0);
    let (s, l) = (s.clamp(0.0, 100.0) / 100.0, l.clamp(0.0, 100.0) / 100.0);
    let a = s * l.min(1.0 - l);
    let f = |n: f64| {
        let k = (n + h / 30.0) % 12.0;
        let v = l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0);
        (v * 255.0).round().clamp(0.0, 255.0) as u8
    };
    (f(0.0), f(8.0), f(4.0))
}

/// `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()`, `hsl()`, `hsla()` and the common colour
/// names. Returns `None` for anything else.
pub fn parse_color(v: &str) -> Option<Color> {
    let v = v.trim();
    if let Some(hex) = v.strip_prefix('#') {
        let d = |i: usize, n: usize| u8::from_str_radix(hex.get(i..i + n)?, 16).ok();
        return match hex.len() {
            3 => Some(Color(d(0, 1)? * 17, d(1, 1)? * 17, d(2, 1)? * 17, 255)),
            6 => Some(Color(d(0, 2)?, d(2, 2)?, d(4, 2)?, 255)),
            8 => Some(Color(d(0, 2)?, d(2, 2)?, d(4, 2)?, d(6, 2)?)),
            _ => None,
        };
    }
    if let Some(a) = func_args(v, &["rgb", "rgba"]) {
        if a.len() < 3 {
            return None;
        }
        return Some(Color(
            channel(a[0])?,
            channel(a[1])?,
            channel(a[2])?,
            alpha(a.get(3))?,
        ));
    }
    if let Some(a) = func_args(v, &["hsl", "hsla"]) {
        if a.len() < 3 {
            return None;
        }
        let num = |s: &str| {
            s.trim_end_matches("deg")
                .trim_end_matches('%')
                .parse::<f64>()
                .ok()
        };
        let (h, s, l) = (num(a[0])?, num(a[1])?, num(a[2])?);
        if !(h.is_finite() && s.is_finite() && l.is_finite()) {
            return None;
        }
        let (r, g, b) = hsl_to_rgb(h, s, l);
        return Some(Color(r, g, b, alpha(a.get(3))?));
    }
    let named = match v.to_ascii_lowercase().as_str() {
        "white" => (255, 255, 255),
        "black" => (0, 0, 0),
        "red" => (255, 0, 0),
        "green" => (0, 128, 0),
        "lime" => (0, 255, 0),
        "blue" => (0, 0, 255),
        "yellow" => (255, 255, 0),
        "orange" => (255, 165, 0),
        "purple" => (128, 0, 128),
        "pink" => (255, 192, 203),
        "gray" | "grey" => (128, 128, 128),
        "lightgray" | "lightgrey" => (211, 211, 211),
        "brown" => (165, 42, 42),
        "cyan" | "aqua" => (0, 255, 255),
        "magenta" | "fuchsia" => (255, 0, 255),
        "navy" => (0, 0, 128),
        "teal" => (0, 128, 128),
        "gold" => (255, 215, 0),
        _ => return None,
    };
    Some(Color(named.0, named.1, named.2, 255))
}

/// The colours of one Mermaid theme.
///
/// The first nine fields are what the Flowchart scene draws with. The others are Mermaid's
/// theme variables of the same meaning, named after the kind that uses them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    /// Node fill.
    pub node_fill: Color,
    /// Node outline.
    pub node_stroke: Color,
    /// Node text.
    pub text: Color,
    /// Edge lines and markers.
    pub line: Color,
    /// Subgraph fill.
    pub cluster_fill: Color,
    /// Subgraph outline.
    pub cluster_stroke: Color,
    /// Background behind edge labels.
    pub label_bg: Color,
    /// Outline width of nodes.
    pub stroke_width: f64,
    /// Edge width.
    pub edge_width: f64,
    /// `primaryColor`.
    pub primary: Color,
    /// `secondaryColor`.
    pub secondary: Color,
    /// `tertiaryColor`.
    pub tertiary: Color,
    /// `titleColor`.
    pub title: Color,
    /// `primaryTextColor`: text on primary fills.
    pub primary_text: Color,
    /// Note fill (`noteBkgColor`).
    pub note_fill: Color,
    /// Note outline (`noteBorderColor`).
    pub note_stroke: Color,
    /// Note text (`noteTextColor`).
    pub note_text: Color,
    /// ER odd attribute rows.
    pub row_odd: Color,
    /// ER even attribute rows.
    pub row_even: Color,
    /// State start and end dots (`specialStateColor`).
    pub special_state: Color,
    /// State end ring interior (`innerEndBackground`).
    pub inner_end: Color,
    /// State composite body (`compositeBackground`).
    pub composite_bg: Color,
    /// State composite title bar (`compositeTitleBackground`).
    pub composite_title_bg: Color,
    /// Use Case actor fill.
    pub actor_fill: Color,
    /// Use Case actor outline.
    pub actor_stroke: Color,
    /// Use Case ellipse fill.
    pub usecase_fill: Color,
    /// Use Case ellipse outline.
    pub usecase_stroke: Color,
    /// Use Case system boundary fill.
    pub boundary_fill: Color,
    /// Use Case system boundary outline.
    pub boundary_stroke: Color,
    /// Use Case `include` line.
    pub include_line: Color,
    /// Use Case `extend` line.
    pub extend_line: Color,
    /// Requirement box fill.
    pub requirement_bg: Color,
    /// Requirement box outline.
    pub requirement_border: Color,
    /// Requirement relation lines.
    pub relation: Color,
    /// `flowContainerStroke`.
    pub flow_container_stroke: Color,
    /// Odd swimlane band fill.
    pub lane_fill_odd: Color,
    /// Even swimlane band fill (the page background).
    pub lane_fill_even: Color,
    /// Swimlane band outline.
    pub lane_stroke: Color,
    /// Agentflow UI node fill.
    pub em_ui_fill: Color,
    /// Agentflow UI node outline.
    pub em_ui_stroke: Color,
    /// Agentflow processor fill.
    pub em_processor_fill: Color,
    /// Agentflow processor outline.
    pub em_processor_stroke: Color,
    /// Agentflow read model fill.
    pub em_read_model_fill: Color,
    /// Agentflow read model outline.
    pub em_read_model_stroke: Color,
    /// Agentflow command fill.
    pub em_command_fill: Color,
    /// Agentflow command outline.
    pub em_command_stroke: Color,
    /// Agentflow event fill.
    pub em_event_fill: Color,
    /// Agentflow event outline.
    pub em_event_stroke: Color,
}

/// Theme for the `theme` and `look` of the effective config. Unknown themes fall back to
/// `default` (the canvas still draws; the Problems panel already warns). `base` draws as
/// `neutral`.
pub fn theme_for(theme: &str, look: &str) -> Theme {
    let base = match theme {
        "dark" => dark(),
        "forest" => forest(),
        "neutral" | "base" => neutral(),
        "redux-color" => redux_color(),
        _ => default_theme(),
    };
    if look == "neo" {
        Theme {
            stroke_width: 1.5,
            ..base
        }
    } else {
        base
    }
}

fn default_theme() -> Theme {
    Theme {
        node_fill: Color(0xec, 0xec, 0xff, 255),
        node_stroke: Color(0x93, 0x70, 0xdb, 255),
        text: Color(0x33, 0x33, 0x33, 255),
        line: Color(0x33, 0x33, 0x33, 255),
        cluster_fill: Color(0xff, 0xff, 0xde, 255),
        cluster_stroke: Color(0xaa, 0xaa, 0x33, 255),
        label_bg: Color(0xe8, 0xe8, 0xe8, 204),
        stroke_width: 1.0,
        edge_width: 2.0,
        primary: Color(0xec, 0xec, 0xff, 255),
        secondary: Color(0xff, 0xff, 0xde, 255),
        tertiary: Color(0xf9, 0xff, 0xec, 255),
        title: Color(0x33, 0x33, 0x33, 255),
        primary_text: Color(0x13, 0x13, 0x00, 255),
        note_fill: Color(0xff, 0xf5, 0xad, 255),
        note_stroke: Color(0xaa, 0xaa, 0x33, 255),
        note_text: Color(0x00, 0x00, 0x00, 255),
        row_odd: Color(0xff, 0xff, 0xff, 255),
        row_even: Color(0xf2, 0xf2, 0xf2, 255),
        special_state: Color(0x33, 0x33, 0x33, 255),
        inner_end: Color(0x93, 0x70, 0xdb, 255),
        composite_bg: Color(0xff, 0xff, 0xff, 255),
        composite_title_bg: Color(0xec, 0xec, 0xff, 255),
        actor_fill: Color(0xec, 0xec, 0xff, 255),
        actor_stroke: Color(0x93, 0x70, 0xdb, 255),
        usecase_fill: Color(0xec, 0xec, 0xff, 255),
        usecase_stroke: Color(0x93, 0x70, 0xdb, 255),
        boundary_fill: Color(0xff, 0xff, 0xde, 255),
        boundary_stroke: Color(0xaa, 0xaa, 0x33, 255),
        include_line: Color(0x33, 0x33, 0x33, 255),
        extend_line: Color(0x33, 0x33, 0x33, 255),
        requirement_bg: Color(0xec, 0xec, 0xff, 255),
        requirement_border: Color(0xc7, 0xc7, 0xf1, 255),
        relation: Color(0x33, 0x33, 0x33, 255),
        flow_container_stroke: Color(0xee, 0xee, 0xbc, 255),
        lane_fill_odd: Color(0xfa, 0xfa, 0xfa, 255),
        lane_fill_even: Color(0xff, 0xff, 0xff, 255),
        lane_stroke: Color(0xf0, 0xf0, 0xf0, 255),
        em_ui_fill: Color(0xff, 0xff, 0xff, 255),
        em_ui_stroke: Color(0xdb, 0xda, 0xda, 255),
        em_processor_fill: Color(0xed, 0xb3, 0xf6, 255),
        em_processor_stroke: Color(0xb8, 0x8c, 0xbf, 255),
        em_read_model_fill: Color(0xd3, 0xf1, 0xa2, 255),
        em_read_model_stroke: Color(0xa3, 0xb7, 0x32, 255),
        em_command_fill: Color(0xbc, 0xd6, 0xfe, 255),
        em_command_stroke: Color(0x67, 0x9a, 0xc3, 255),
        em_event_fill: Color(0xff, 0xb7, 0x78, 255),
        em_event_stroke: Color(0xc1, 0x9a, 0x0f, 255),
    }
}

fn dark() -> Theme {
    Theme {
        node_fill: Color(0x1f, 0x20, 0x20, 255),
        node_stroke: Color(0xcc, 0xcc, 0xcc, 255),
        text: Color(0xcc, 0xcc, 0xcc, 255),
        line: Color(0xc8, 0xc8, 0xc8, 255),
        cluster_fill: Color(0x2c, 0x2c, 0x2e, 255),
        cluster_stroke: Color(0x58, 0x58, 0x5c, 255),
        label_bg: Color(0x3a, 0x3a, 0x3c, 220),
        stroke_width: 1.0,
        edge_width: 2.0,
        primary: Color(0x1f, 0x20, 0x20, 255),
        secondary: Color(0x47, 0x49, 0x49, 255),
        tertiary: Color(0x20, 0x1f, 0x1f, 255),
        title: Color(0xf9, 0xff, 0xfe, 255),
        primary_text: Color(0xe0, 0xdf, 0xdf, 255),
        note_fill: Color(0x47, 0x49, 0x49, 255),
        note_stroke: Color(0x2f, 0x2f, 0x2f, 255),
        note_text: Color(0xb8, 0xb6, 0xb6, 255),
        row_odd: Color(0x52, 0x52, 0x52, 255),
        row_even: Color(0x38, 0x38, 0x38, 255),
        special_state: Color(0xf4, 0xf4, 0xf4, 255),
        inner_end: Color(0xcc, 0xcc, 0xcc, 255),
        composite_bg: Color(0x33, 0x33, 0x33, 255),
        composite_title_bg: Color(0x1f, 0x20, 0x20, 255),
        actor_fill: Color(0x1f, 0x20, 0x20, 255),
        actor_stroke: Color(0xcc, 0xcc, 0xcc, 255),
        usecase_fill: Color(0x1f, 0x20, 0x20, 255),
        usecase_stroke: Color(0xcc, 0xcc, 0xcc, 255),
        boundary_fill: Color(0x47, 0x49, 0x49, 255),
        boundary_stroke: Color(0xff, 0xff, 0xff, 64),
        include_line: Color(0xd3, 0xd3, 0xd3, 255),
        extend_line: Color(0xd3, 0xd3, 0xd3, 255),
        requirement_bg: Color(0x1f, 0x20, 0x20, 255),
        requirement_border: Color(0xcc, 0xcc, 0xcc, 255),
        relation: Color(0xd3, 0xd3, 0xd3, 255),
        flow_container_stroke: Color(0x2f, 0x2f, 0x2f, 255),
        lane_fill_odd: Color(0x40, 0x40, 0x40, 255),
        lane_fill_even: Color(0x33, 0x33, 0x33, 255),
        lane_stroke: Color(0x52, 0x52, 0x52, 255),
        em_ui_fill: Color(0x2d, 0x2d, 0x2d, 255),
        em_ui_stroke: Color(0x55, 0x55, 0x55, 255),
        em_processor_fill: Color(0x78, 0x51, 0x7b, 255),
        em_processor_stroke: Color(0x8a, 0x6d, 0x8c, 255),
        em_read_model_fill: Color(0x54, 0x7c, 0x3e, 255),
        em_read_model_stroke: Color(0x6d, 0x8c, 0x5c, 255),
        em_command_fill: Color(0x3e, 0x54, 0x7c, 255),
        em_command_stroke: Color(0x5c, 0x6d, 0x8c, 255),
        em_event_fill: Color(0x7c, 0x5f, 0x3e, 255),
        em_event_stroke: Color(0x8c, 0x75, 0x5c, 255),
    }
}

fn forest() -> Theme {
    Theme {
        node_fill: Color(0xcd, 0xe4, 0x98, 255),
        node_stroke: Color(0x13, 0x54, 0x0c, 255),
        text: Color(0x33, 0x33, 0x33, 255),
        line: Color(0x00, 0x80, 0x00, 255),
        cluster_fill: Color(0xff, 0xff, 0xde, 255),
        cluster_stroke: Color(0xaa, 0xaa, 0x33, 255),
        label_bg: Color(0xe8, 0xe8, 0xe8, 204),
        stroke_width: 1.0,
        edge_width: 2.0,
        primary: Color(0xcd, 0xe4, 0x98, 255),
        secondary: Color(0xcd, 0xff, 0xb2, 255),
        tertiary: Color(0xe1, 0xef, 0xc0, 255),
        title: Color(0x33, 0x33, 0x33, 255),
        primary_text: Color(0x32, 0x1b, 0x67, 255),
        note_fill: Color(0xff, 0xf5, 0xad, 255),
        note_stroke: Color(0x6e, 0xaa, 0x49, 255),
        note_text: Color(0x00, 0x00, 0x00, 255),
        row_odd: Color(0xff, 0xff, 0xff, 255),
        row_even: Color(0xf2, 0xf2, 0xf2, 255),
        special_state: Color(0x00, 0x00, 0x00, 255),
        inner_end: Color(0xab, 0xb5, 0x94, 255),
        composite_bg: Color(0xff, 0xff, 0xff, 255),
        composite_title_bg: Color(0xcd, 0xe4, 0x98, 255),
        actor_fill: Color(0xcd, 0xe4, 0x98, 255),
        actor_stroke: Color(0xa6, 0xcf, 0x47, 255),
        usecase_fill: Color(0xcd, 0xe4, 0x98, 255),
        usecase_stroke: Color(0x13, 0x54, 0x0c, 255),
        boundary_fill: Color(0xcd, 0xff, 0xb2, 255),
        boundary_stroke: Color(0x6e, 0xaa, 0x49, 255),
        include_line: Color(0x00, 0x00, 0x00, 255),
        extend_line: Color(0x00, 0x00, 0x00, 255),
        requirement_bg: Color(0xcd, 0xe4, 0x98, 255),
        requirement_border: Color(0xab, 0xb5, 0x94, 255),
        relation: Color(0x00, 0x00, 0x00, 255),
        flow_container_stroke: Color(0xb4, 0xe5, 0x99, 255),
        lane_fill_odd: Color(0xfa, 0xfa, 0xfa, 255),
        lane_fill_even: Color(0xff, 0xff, 0xff, 255),
        lane_stroke: Color(0xf0, 0xf0, 0xf0, 255),
        em_ui_fill: Color(0xff, 0xff, 0xff, 255),
        em_ui_stroke: Color(0xdb, 0xda, 0xda, 255),
        em_processor_fill: Color(0xed, 0xb3, 0xf6, 255),
        em_processor_stroke: Color(0xb8, 0x8c, 0xbf, 255),
        em_read_model_fill: Color(0xd3, 0xf1, 0xa2, 255),
        em_read_model_stroke: Color(0xa3, 0xb7, 0x32, 255),
        em_command_fill: Color(0xbc, 0xd6, 0xfe, 255),
        em_command_stroke: Color(0x67, 0x9a, 0xc3, 255),
        em_event_fill: Color(0xff, 0xb7, 0x78, 255),
        em_event_stroke: Color(0xc1, 0x9a, 0x0f, 255),
    }
}

fn neutral() -> Theme {
    Theme {
        node_fill: Color(0xee, 0xee, 0xee, 255),
        node_stroke: Color(0x66, 0x66, 0x66, 255),
        text: Color(0x33, 0x33, 0x33, 255),
        line: Color(0x66, 0x66, 0x66, 255),
        cluster_fill: Color(0xf8, 0xf8, 0xf8, 255),
        cluster_stroke: Color(0xaa, 0xaa, 0xaa, 255),
        label_bg: Color(0xe8, 0xe8, 0xe8, 204),
        stroke_width: 1.0,
        edge_width: 2.0,
        primary: Color(0xee, 0xee, 0xee, 255),
        secondary: Color(0xfc, 0xfc, 0xfc, 255),
        tertiary: Color(0xee, 0xee, 0xee, 255),
        title: Color(0x33, 0x33, 0x33, 255),
        primary_text: Color(0x11, 0x11, 0x11, 255),
        note_fill: Color(0x66, 0x66, 0x66, 255),
        note_stroke: Color(0x99, 0x99, 0x99, 255),
        note_text: Color(0xff, 0xff, 0xff, 255),
        row_odd: Color(0xff, 0xff, 0xff, 255),
        row_even: Color(0xf2, 0xf2, 0xf2, 255),
        special_state: Color(0x22, 0x22, 0x22, 255),
        inner_end: Color(0xd4, 0xd4, 0xd4, 255),
        composite_bg: Color(0xff, 0xff, 0xff, 255),
        composite_title_bg: Color(0xee, 0xee, 0xee, 255),
        actor_fill: Color(0xee, 0xee, 0xee, 255),
        actor_stroke: Color(0xd4, 0xd4, 0xd4, 255),
        usecase_fill: Color(0xee, 0xee, 0xee, 255),
        usecase_stroke: Color(0x99, 0x99, 0x99, 255),
        boundary_fill: Color(0xfc, 0xfc, 0xfc, 255),
        boundary_stroke: Color(0x70, 0x70, 0x70, 255),
        include_line: Color(0x66, 0x66, 0x66, 255),
        extend_line: Color(0x66, 0x66, 0x66, 255),
        requirement_bg: Color(0xee, 0xee, 0xee, 255),
        requirement_border: Color(0xd4, 0xd4, 0xd4, 255),
        relation: Color(0x66, 0x66, 0x66, 255),
        flow_container_stroke: Color(0xe3, 0xe3, 0xe3, 255),
        lane_fill_odd: Color(0xfa, 0xfa, 0xfa, 255),
        lane_fill_even: Color(0xff, 0xff, 0xff, 255),
        lane_stroke: Color(0xf0, 0xf0, 0xf0, 255),
        em_ui_fill: Color(0xff, 0xff, 0xff, 255),
        em_ui_stroke: Color(0xdb, 0xda, 0xda, 255),
        em_processor_fill: Color(0xed, 0xb3, 0xf6, 255),
        em_processor_stroke: Color(0xb8, 0x8c, 0xbf, 255),
        em_read_model_fill: Color(0xd3, 0xf1, 0xa2, 255),
        em_read_model_stroke: Color(0xa3, 0xb7, 0x32, 255),
        em_command_fill: Color(0xbc, 0xd6, 0xfe, 255),
        em_command_stroke: Color(0x67, 0x9a, 0xc3, 255),
        em_event_fill: Color(0xff, 0xb7, 0x78, 255),
        em_event_stroke: Color(0xc1, 0x9a, 0x0f, 255),
    }
}

fn redux_color() -> Theme {
    Theme {
        node_fill: Color(0xf4, 0xf3, 0xff, 255),
        node_stroke: Color(0x7c, 0x6c, 0xd8, 255),
        text: Color(0x1f, 0x29, 0x37, 255),
        line: Color(0x4b, 0x55, 0x63, 255),
        cluster_fill: Color(0xf8, 0xfa, 0xfc, 255),
        cluster_stroke: Color(0xcb, 0xd5, 0xe1, 255),
        label_bg: Color(0xff, 0xff, 0xff, 230),
        stroke_width: 1.0,
        edge_width: 2.0,
        primary: Color(0xcc, 0xcc, 0xcc, 255),
        secondary: Color(0xcc, 0xcc, 0xcc, 255),
        tertiary: Color(0xff, 0xff, 0xff, 255),
        title: Color(0x00, 0x00, 0x00, 255),
        primary_text: Color(0x28, 0x25, 0x3d, 255),
        note_fill: Color(0xff, 0xf5, 0xad, 255),
        note_stroke: Color(0xfa, 0xcc, 0x15, 255),
        note_text: Color(0x28, 0x25, 0x3d, 255),
        row_odd: Color(0xff, 0xff, 0xff, 255),
        row_even: Color(0xf2, 0xf2, 0xf2, 255),
        special_state: Color(0x00, 0x00, 0x00, 255),
        inner_end: Color(0x28, 0x25, 0x3d, 255),
        composite_bg: Color(0xff, 0xff, 0xff, 255),
        composite_title_bg: Color(0xf9, 0xf9, 0xfb, 255),
        actor_fill: Color(0xff, 0xff, 0xff, 255),
        actor_stroke: Color(0x28, 0x25, 0x3d, 255),
        usecase_fill: Color(0xff, 0xff, 0xff, 255),
        usecase_stroke: Color(0x28, 0x25, 0x3d, 255),
        boundary_fill: Color(0xf9, 0xf9, 0xfb, 255),
        boundary_stroke: Color(0xbd, 0xbc, 0xcc, 255),
        include_line: Color(0x00, 0x00, 0x00, 255),
        extend_line: Color(0x00, 0x00, 0x00, 255),
        requirement_bg: Color(0xec, 0xec, 0xfe, 255),
        requirement_border: Color(0x17, 0x17, 0x17, 255),
        relation: Color(0x00, 0x00, 0x00, 255),
        flow_container_stroke: Color(0xb3, 0xb3, 0xb3, 255),
        lane_fill_odd: Color(0xfa, 0xfa, 0xfa, 255),
        lane_fill_even: Color(0xff, 0xff, 0xff, 255),
        lane_stroke: Color(0xf0, 0xf0, 0xf0, 255),
        em_ui_fill: Color(0xff, 0xff, 0xff, 255),
        em_ui_stroke: Color(0xdb, 0xda, 0xda, 255),
        em_processor_fill: Color(0xed, 0xb3, 0xf6, 255),
        em_processor_stroke: Color(0xb8, 0x8c, 0xbf, 255),
        em_read_model_fill: Color(0xd3, 0xf1, 0xa2, 255),
        em_read_model_stroke: Color(0xa3, 0xb7, 0x32, 255),
        em_command_fill: Color(0xbc, 0xd6, 0xfe, 255),
        em_command_stroke: Color(0x67, 0x9a, 0xc3, 255),
        em_event_fill: Color(0xff, 0xb7, 0x78, 255),
        em_event_stroke: Color(0xc1, 0x9a, 0x0f, 255),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const THEMES: [&str; 5] = ["default", "dark", "forest", "neutral", "redux-color"];

    #[test]
    fn css_subset() {
        let c =
            parse_css("fill:#f9f,stroke:#333,stroke-width:4px,color:white,stroke-dasharray: 5 5");
        assert_eq!(c.fill, Paint::Color(Color(255, 153, 255, 255)));
        assert_eq!(c.stroke, Paint::Color(Color(51, 51, 51, 255)));
        assert_eq!(c.color, Paint::Color(Color(255, 255, 255, 255)));
        assert_eq!(c.stroke_width, Some(4.0));
        assert_eq!(c.dash, Some((5.0, 5.0)));
        assert_eq!(parse_css("fill:none").fill, Paint::None);
        assert_eq!(parse_css("nonsense").fill, Paint::Unset);
    }

    #[test]
    fn css_functions_keep_their_commas() {
        let c = parse_css("fill:rgb(255, 0, 128);stroke:hsl(120, 100%, 25%),stroke-width:2");
        assert_eq!(c.fill, Paint::Color(Color(255, 0, 128, 255)));
        assert_eq!(c.stroke, Paint::Color(Color(0, 128, 0, 255)));
        assert_eq!(c.stroke_width, Some(2.0));
    }

    #[test]
    fn colours_parse_and_reject() {
        assert_eq!(parse_color("#abc"), Some(Color(0xaa, 0xbb, 0xcc, 255)));
        assert_eq!(
            parse_color("#11223344"),
            Some(Color(0x11, 0x22, 0x33, 0x44))
        );
        assert_eq!(
            parse_color("rgba(232,232,232, 0.8)"),
            Some(Color(232, 232, 232, 204))
        );
        assert_eq!(
            parse_color("hsl(240, 100%, 100%)"),
            Some(Color(255, 255, 255, 255))
        );
        for bad in [
            "#12",
            "#ggg",
            "rgb(1,2)",
            "hsl(a,b,c)",
            "bogus",
            "",
            "rgb(",
            ")(",
        ] {
            assert_eq!(parse_color(bad), None, "{bad}");
        }
    }

    #[test]
    fn paint_overlay() {
        let mut a = parse_css("fill:#fff,stroke:#000");
        a.merge(&parse_css("fill:none"));
        assert_eq!(a.fill, Paint::None);
        assert_eq!(a.stroke.or(None), Some(Color(0, 0, 0, 255)));
        assert_eq!(
            Paint::Unset.or(Some(Color(1, 2, 3, 4))),
            Some(Color(1, 2, 3, 4))
        );
    }

    #[test]
    fn unknown_theme_falls_back() {
        assert_eq!(
            theme_for("nope", "classic"),
            theme_for("default", "classic")
        );
        assert!(
            theme_for("default", "neo").stroke_width > theme_for("default", "classic").stroke_width
        );
        assert_eq!(
            theme_for("base", "classic"),
            theme_for("neutral", "classic")
        );
    }

    #[test]
    fn values_come_from_mermaid() {
        let d = theme_for("default", "classic");
        assert_eq!(d.primary, Color(0xec, 0xec, 0xff, 255));
        assert_eq!(d.note_fill, Color(0xff, 0xf5, 0xad, 255));
        assert_eq!(d.row_even, Color(0xf2, 0xf2, 0xf2, 255));
        let k = theme_for("dark", "classic");
        assert_eq!(k.primary, Color(0x1f, 0x20, 0x20, 255));
        assert_eq!(k.special_state, Color(0xf4, 0xf4, 0xf4, 255));
    }

    #[test]
    fn every_theme_is_distinct_and_opaque_where_it_matters() {
        let all: Vec<Theme> = THEMES.iter().map(|t| theme_for(t, "classic")).collect();
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
            for c in [
                a.primary,
                a.note_fill,
                a.composite_bg,
                a.requirement_bg,
                a.lane_fill_even,
            ] {
                assert_eq!(c.3, 255);
            }
        }
    }
}
