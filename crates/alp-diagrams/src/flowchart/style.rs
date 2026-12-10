//! Colours and CSS for the flowchart scene: Mermaid's theme colours (constants, not brand
//! colours) and the small CSS subset `classDef`, `style` and `linkStyle` use.

use alp_render::Color;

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

/// Parse `fill:#f9f,stroke:#333,stroke-width:4px,color:#fff,stroke-dasharray: 5 5`.
pub fn parse_css(css: &str) -> Css {
    let mut out = Css::default();
    for decl in css.split([',', ';']) {
        // `rgb(1, 2, 3)` contains commas: re-join is handled by the colour parser below.
        let Some((k, v)) = decl.split_once(':') else { continue };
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

/// `#rgb`, `#rrggbb`, `#rrggbbaa` and the common colour names.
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
}

/// Theme for the `theme` and `look` of the effective config. Unknown themes fall back to
/// `default` (the canvas still draws; the Problems panel already warns).
pub fn theme_for(theme: &str, look: &str) -> Theme {
    let neo = look == "neo";
    let base = match theme {
        "dark" => Theme {
            node_fill: Color(0x1f, 0x20, 0x20, 255),
            node_stroke: Color(0xcc, 0xcc, 0xcc, 255),
            text: Color(0xcc, 0xcc, 0xcc, 255),
            line: Color(0xc8, 0xc8, 0xc8, 255),
            cluster_fill: Color(0x2c, 0x2c, 0x2e, 255),
            cluster_stroke: Color(0x58, 0x58, 0x5c, 255),
            label_bg: Color(0x3a, 0x3a, 0x3c, 220),
            stroke_width: 1.0,
            edge_width: 2.0,
        },
        "forest" => Theme {
            node_fill: Color(0xcd, 0xe4, 0x98, 255),
            node_stroke: Color(0x13, 0x54, 0x0c, 255),
            text: Color(0x33, 0x33, 0x33, 255),
            line: Color(0x00, 0x80, 0x00, 255),
            cluster_fill: Color(0xff, 0xff, 0xde, 255),
            cluster_stroke: Color(0xaa, 0xaa, 0x33, 255),
            label_bg: Color(0xe8, 0xe8, 0xe8, 204),
            stroke_width: 1.0,
            edge_width: 2.0,
        },
        "neutral" | "base" => Theme {
            node_fill: Color(0xee, 0xee, 0xee, 255),
            node_stroke: Color(0x66, 0x66, 0x66, 255),
            text: Color(0x33, 0x33, 0x33, 255),
            line: Color(0x66, 0x66, 0x66, 255),
            cluster_fill: Color(0xf8, 0xf8, 0xf8, 255),
            cluster_stroke: Color(0xaa, 0xaa, 0xaa, 255),
            label_bg: Color(0xe8, 0xe8, 0xe8, 204),
            stroke_width: 1.0,
            edge_width: 2.0,
        },
        "redux-color" => Theme {
            node_fill: Color(0xf4, 0xf3, 0xff, 255),
            node_stroke: Color(0x7c, 0x6c, 0xd8, 255),
            text: Color(0x1f, 0x29, 0x37, 255),
            line: Color(0x4b, 0x55, 0x63, 255),
            cluster_fill: Color(0xf8, 0xfa, 0xfc, 255),
            cluster_stroke: Color(0xcb, 0xd5, 0xe1, 255),
            label_bg: Color(0xff, 0xff, 0xff, 230),
            stroke_width: 1.0,
            edge_width: 2.0,
        },
        _ => Theme {
            node_fill: Color(0xec, 0xec, 0xff, 255),
            node_stroke: Color(0x93, 0x70, 0xdb, 255),
            text: Color(0x33, 0x33, 0x33, 255),
            line: Color(0x33, 0x33, 0x33, 255),
            cluster_fill: Color(0xff, 0xff, 0xde, 255),
            cluster_stroke: Color(0xaa, 0xaa, 0x33, 255),
            label_bg: Color(0xe8, 0xe8, 0xe8, 204),
            stroke_width: 1.0,
            edge_width: 2.0,
        },
    };
    if neo {
        Theme {
            stroke_width: 1.5,
            ..base
        }
    } else {
        base
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_subset() {
        let c = parse_css("fill:#f9f,stroke:#333,stroke-width:4px,color:white,stroke-dasharray: 5 5");
        assert_eq!(c.fill, Paint::Color(Color(255, 153, 255, 255)));
        assert_eq!(c.stroke, Paint::Color(Color(51, 51, 51, 255)));
        assert_eq!(c.color, Paint::Color(Color(255, 255, 255, 255)));
        assert_eq!(c.stroke_width, Some(4.0));
        assert_eq!(c.dash, Some((5.0, 5.0)));
        assert_eq!(parse_css("fill:none").fill, Paint::None);
        assert_eq!(parse_css("nonsense").fill, Paint::Unset);
    }

    #[test]
    fn unknown_theme_falls_back() {
        assert_eq!(theme_for("nope", "classic"), theme_for("default", "classic"));
        assert!(theme_for("default", "neo").stroke_width > theme_for("default", "classic").stroke_width);
    }
}
