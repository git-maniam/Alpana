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

pub(crate) fn hsl_to_rgb(h: f64, s: f64, l: f64) -> (u8, u8, u8) {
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

/// An opaque colour from `0xrrggbb`.
pub(crate) const fn rgb(v: u32) -> Color {
    Color((v >> 16) as u8, (v >> 8) as u8, v as u8, 255)
}

/// A colour from `0xrrggbb` and an alpha byte.
const fn rgba(v: u32, a: u8) -> Color {
    Color((v >> 16) as u8, (v >> 8) as u8, v as u8, a)
}

/// Sequence diagram colours (Mermaid's `actor*`, `signal*`, `labelBox*`, `loopText`,
/// `activation*` and `sequenceNumberColor`). Notes use [`Theme::note_fill`], [`Theme::note_stroke`]
/// and [`Theme::note_text`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SequenceColors {
    /// Participant box fill (`actorBkg`).
    pub actor_bkg: Color,
    /// Participant box outline (`actorBorder`).
    pub actor_border: Color,
    /// Participant name (`actorTextColor`).
    pub actor_text: Color,
    /// Lifeline (`actorLineColor`).
    pub actor_line: Color,
    /// Message line and arrowhead (`signalColor`).
    pub signal: Color,
    /// Message text (`signalTextColor`).
    pub signal_text: Color,
    /// Fragment label tab fill (`labelBoxBkgColor`).
    pub label_box_bkg: Color,
    /// Fragment frame and tab outline (`labelBoxBorderColor`).
    pub label_box_border: Color,
    /// Fragment label text such as `loop` (`labelTextColor`).
    pub label_text: Color,
    /// Fragment condition text (`loopTextColor`).
    pub loop_text: Color,
    /// Activation bar fill (`activationBkgColor`).
    pub activation_bkg: Color,
    /// Activation bar outline (`activationBorderColor`).
    pub activation_border: Color,
    /// Autonumber badge text (`sequenceNumberColor`); the badge itself uses `signal`.
    pub sequence_number: Color,
}

/// Gantt colours (Mermaid's `*TaskBkgColor`, `sectionBkgColor*`, `gridColor` and friends).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GanttColors {
    /// Section bands 0 and 2 (`sectionBkgColor`).
    pub section_bkg: Color,
    /// Section band 2 in Mermaid's CSS (`sectionBkgColor2`).
    pub section_bkg2: Color,
    /// Section bands 1 and 3 (`altSectionBkgColor`).
    pub alt_section_bkg: Color,
    /// Excluded days (`excludeBkgColor`).
    pub exclude_bkg: Color,
    /// Grid lines (`gridColor`).
    pub grid: Color,
    /// Today marker (`todayLineColor`).
    pub today_line: Color,
    /// `vert` marker (`vertLineColor`).
    pub vert_line: Color,
    /// Task fill (`taskBkgColor`).
    pub task_bkg: Color,
    /// Task outline (`taskBorderColor`).
    pub task_border: Color,
    /// Task label inside its bar (`taskTextColor`).
    pub task_text: Color,
    /// Task label on a light bar (`taskTextLightColor`).
    pub task_text_light: Color,
    /// Task label on a dark bar (`taskTextDarkColor`).
    pub task_text_dark: Color,
    /// Task label outside its bar (`taskTextOutsideColor`).
    pub task_text_outside: Color,
    /// Label of a task with a `click` (`taskTextClickableColor`).
    pub task_text_clickable: Color,
    /// `active` fill (`activeTaskBkgColor`).
    pub active_bkg: Color,
    /// `active` outline (`activeTaskBorderColor`).
    pub active_border: Color,
    /// `done` fill (`doneTaskBkgColor`).
    pub done_bkg: Color,
    /// `done` outline (`doneTaskBorderColor`).
    pub done_border: Color,
    /// `crit` fill (`critBkgColor`).
    pub crit_bkg: Color,
    /// `crit` outline (`critBorderColor`).
    pub crit_border: Color,
}

/// GitGraph colours (`git0`..`git7` and the label variables).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GitColors {
    /// Branch lane colours (`git0`..`git7`); Mermaid cycles them.
    pub branch: [Color; 8],
    /// Highlight and merge-ring colours (`gitInv0`..`gitInv7`).
    pub branch_inv: [Color; 8],
    /// Branch label text (`gitBranchLabel0`..`gitBranchLabel7`).
    pub branch_label: [Color; 8],
    /// Commit label text (`commitLabelColor`).
    pub commit_label: Color,
    /// Commit label background (`commitLabelBackground`).
    pub commit_label_bg: Color,
    /// Tag text (`tagLabelColor`).
    pub tag_label: Color,
    /// Tag fill (`tagLabelBackground`).
    pub tag_label_bg: Color,
    /// Tag outline (`tagLabelBorder`).
    pub tag_label_border: Color,
    /// Branch guide lines (`commitLineColor`, else `lineColor`).
    pub commit_line: Color,
}

/// User Journey colours.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JourneyColors {
    /// Section and task fills (`fillType0`..`fillType7`).
    pub fill_type: [Color; 8],
    /// Actor legend circles (`journey.actorColours`, the same in every theme).
    pub actor: [Color; 6],
    /// Face fill (Mermaid's `.face`, `#FFF8DC` unless `faceColor` is set).
    pub face_fill: Color,
    /// Face outline.
    pub face_stroke: Color,
    /// Mouth line.
    pub mouth: Color,
}

/// Packet colours (`themeVariables.packet`; black on `#efefef` where the theme sets none).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PacketColors {
    /// Labels, bit numbers and the title.
    pub text: Color,
    /// Field outline.
    pub block_stroke: Color,
    /// Field fill.
    pub block_fill: Color,
}

/// Kanban card priority stripes (`colorFromPriority`; Medium has none).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KanbanColors {
    /// `Very High`.
    pub very_high: Color,
    /// `High`.
    pub high: Color,
    /// `Low`.
    pub low: Color,
    /// `Very Low`.
    pub very_low: Color,
}

impl KanbanColors {
    /// The stripe for a `priority` value, `None` for Medium and unknown values.
    pub fn stripe(&self, priority: &str) -> Option<Color> {
        match priority {
            "Very High" => Some(self.very_high),
            "High" => Some(self.high),
            "Low" => Some(self.low),
            "Very Low" => Some(self.very_low),
            _ => None,
        }
    }
}

pub(crate) const KANBAN_FIXED: KanbanColors = KanbanColors {
    very_high: rgb(0xff0000),
    high: rgb(0xffa500),
    low: rgb(0x0000ff),
    very_low: rgb(0xadd8e6),
};

pub(crate) const PACKET_FIXED: PacketColors = PacketColors {
    text: rgb(0x000000),
    block_stroke: rgb(0x000000),
    block_fill: rgb(0xefefef),
};

pub(crate) fn journey_colors(fill_type: [Color; 8]) -> JourneyColors {
    JourneyColors {
        fill_type,
        actor: [
            rgb(0x8fbc8f),
            rgb(0x7cfc00),
            rgb(0x00ffff),
            rgb(0x20b2aa),
            rgb(0xb0e0e6),
            rgb(0xffffe0),
        ],
        face_fill: rgb(0xfff8dc),
        face_stroke: rgb(0x999999),
        mouth: rgb(0x666666),
    }
}

pub(crate) fn to_hsl(c: Color) -> (f64, f64, f64) {
    let (r, g, b) = (c.0 as f64 / 255.0, c.1 as f64 / 255.0, c.2 as f64 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    let d = max - min;
    if d == 0.0 {
        return (0.0, 0.0, l * 100.0);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, s * 100.0, l * 100.0)
}

/// `c` with its HSL lightness raised by `amount` percentage points (khroma's `lighten`).
pub fn lighten(c: Color, amount: f64) -> Color {
    let (h, s, l) = to_hsl(c);
    let (r, g, b) = hsl_to_rgb(h, s, (l + amount).clamp(0.0, 100.0));
    Color(r, g, b, c.3)
}

/// `c` with its HSL lightness lowered by `amount` percentage points (khroma's `darken`).
pub fn darken(c: Color, amount: f64) -> Color {
    lighten(c, -amount)
}

/// Whether `c` is dark (khroma's `isDark`: relative luminance below 0.5).
pub fn is_dark(c: Color) -> bool {
    let lin = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.0) + 0.7152 * lin(c.1) + 0.0722 * lin(c.2) < 0.5
}

/// Quadrant chart colours (Mermaid's `quadrant*` theme variables).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuadrantColors {
    /// Background fill of quadrants 1..4 (`quadrant1Fill`..`quadrant4Fill`).
    pub fill: [Color; 4],
    /// Label text of quadrants 1..4 (`quadrant1TextFill`..`quadrant4TextFill`).
    pub text: [Color; 4],
    /// Default data point circle fill (`quadrantPointFill`).
    pub point_fill: Color,
    /// Data point label text (`quadrantPointTextFill`).
    pub point_text: Color,
    /// X-axis label text (`quadrantXAxisTextFill`).
    pub x_axis_text: Color,
    /// Y-axis label text (`quadrantYAxisTextFill`).
    pub y_axis_text: Color,
    /// Internal crosshair border (`quadrantInternalBorderStrokeFill`).
    pub internal_border: Color,
    /// External plot border (`quadrantExternalBorderStrokeFill`).
    pub external_border: Color,
    /// Chart title (`quadrantTitleFill`).
    pub title: Color,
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
    /// Page background (`background`).
    pub background: Color,
    /// The `dark` theme: Kanban and Timeline darken section fills instead of lightening them.
    pub dark_mode: bool,
    /// Sequence (and ZenUML) colours.
    pub sequence: SequenceColors,
    /// Gantt colours.
    pub gantt: GanttColors,
    /// GitGraph colours.
    pub git: GitColors,
    /// User Journey colours.
    pub journey: JourneyColors,
    /// Kanban priority stripes.
    pub kanban: KanbanColors,
    /// Packet colours.
    pub packet: PacketColors,
    /// Quadrant chart colours.
    pub quadrant: QuadrantColors,
    /// Section colours (`cScale0`..`cScale11`) for Timeline, Kanban and Journey sections.
    pub c_scale: [Color; 12],
    /// Text on `c_scale` fills (`cScaleLabel0`..`cScaleLabel11`).
    pub c_scale_label: [Color; 12],
    /// Contrast colours for `c_scale` (`cScaleInv0`..`cScaleInv11`); Kanban rules and Timeline
    /// lines derive from them.
    pub c_scale_inv: [Color; 12],
    /// `borderColorArray`: per-section outlines of the `redux-color` look; `None` elsewhere.
    pub border_color_array: Option<[Color; 12]>,
}

/// Theme for the `theme` and `look` of the effective config, without `themeVariables`. See
/// [`theme_with`].
pub fn theme_for(theme: &str, look: &str) -> Theme {
    theme_with(theme, look, &|_| None)
}

/// Theme for the `theme` and `look` of the effective config, with `vars` answering
/// `themeVariables.<name>` (as text) for the diagram.
///
/// - `base` derives its palette from `primaryColor`, `background`, `lineColor` and the other seeds
///   like Mermaid's `theme-base`, then applies every override.
/// - `neo`, `neo-dark`, `redux`, `redux-dark` and `redux-dark-color` use Mermaid 12.3.0's values.
/// - `default`, `dark`, `forest`, `neutral` and `redux-color` are fixed tables; the overrides Mermaid
///   honours for the flowchart, quadrant and section colours are patched on top.
///
/// Unknown themes draw as `default` (the Problems panel already warns).
pub fn theme_with(theme: &str, look: &str, vars: &dyn Fn(&str) -> Option<String>) -> Theme {
    let mut t = match crate::theme_vars::from_name(theme, vars) {
        Some(t) => t,
        None => {
            let mut t = match theme {
                "dark" => dark(),
                "forest" => forest(),
                "neutral" => neutral(),
                "redux-color" => redux_color(),
                _ => default_theme(),
            };
            crate::theme_vars::overlay(&mut t, vars);
            t
        }
    };
    if look == "neo" {
        t.stroke_width = 1.5;
    }
    t
}

fn default_theme() -> Theme {
    Theme {
        background: rgb(0xffffff),
        dark_mode: false,
        sequence: SequenceColors {
            actor_bkg: rgb(0xececff),
            actor_border: rgb(0x9370db),
            actor_text: rgb(0x000000),
            actor_line: rgb(0x9370db),
            signal: rgb(0x333333),
            signal_text: rgb(0x333333),
            label_box_bkg: rgb(0xececff),
            label_box_border: rgb(0x9370db),
            label_text: rgb(0x000000),
            loop_text: rgb(0x000000),
            activation_bkg: rgb(0xf4f4f4),
            activation_border: rgb(0x666666),
            sequence_number: rgb(0xffffff),
        },
        gantt: GanttColors {
            section_bkg: rgba(0x6666ff, 125),
            section_bkg2: rgb(0xfff400),
            alt_section_bkg: rgb(0xffffff),
            exclude_bkg: rgb(0xeeeeee),
            grid: rgb(0xd3d3d3),
            today_line: rgb(0xff0000),
            vert_line: rgb(0x000080),
            task_bkg: rgb(0x8a90dd),
            task_border: rgb(0x534fbc),
            task_text: rgb(0xffffff),
            task_text_light: rgb(0xffffff),
            task_text_dark: rgb(0x000000),
            task_text_outside: rgb(0x000000),
            task_text_clickable: rgb(0x003163),
            active_bkg: rgb(0xbfc7ff),
            active_border: rgb(0x534fbc),
            done_bkg: rgb(0xd3d3d3),
            done_border: rgb(0x808080),
            crit_bkg: rgb(0xff0000),
            crit_border: rgb(0xff8888),
        },
        git: GitColors {
            branch: [
                rgb(0x0000ec),
                rgb(0xdede00),
                rgb(0x9dec00),
                rgb(0x0076ec),
                rgb(0x00ecec),
                rgb(0x00ec76),
                rgb(0xec00ec),
                rgb(0xec0000),
            ],
            branch_inv: [
                rgb(0x131300),
                rgb(0x0000a1),
                rgb(0x310093),
                rgb(0x934900),
                rgb(0x930000),
                rgb(0x930049),
                rgb(0x009300),
                rgb(0x009393),
            ],
            branch_label: [
                rgb(0xffffff),
                rgb(0x000000),
                rgb(0x000000),
                rgb(0xffffff),
                rgb(0x000000),
                rgb(0x000000),
                rgb(0x000000),
                rgb(0x000000),
            ],
            commit_label: rgb(0x000021),
            commit_label_bg: rgb(0xffffde),
            tag_label: rgb(0x131300),
            tag_label_bg: rgb(0xececff),
            tag_label_border: rgb(0xc7c7f1),
            commit_line: rgb(0x333333),
        },
        journey: journey_colors([
            rgb(0xececff),
            rgb(0xffffde),
            rgb(0xffecfe),
            rgb(0xdeffe0),
            rgb(0xecfffe),
            rgb(0xffdee0),
            rgb(0xffefec),
            rgb(0xdefbff),
        ]),
        kanban: KANBAN_FIXED,
        packet: PACKET_FIXED,
        c_scale: [
            rgb(0x8686ff),
            rgb(0xffff78),
            rgb(0xd7ff86),
            rgb(0xc286ff),
            rgb(0xff86ff),
            rgb(0xff86c2),
            rgb(0xff8686),
            rgb(0xffc286),
            rgb(0xc2ff86),
            rgb(0x86ffc2),
            rgb(0x86ffff),
            rgb(0x86c2ff),
        ],
        c_scale_label: [
            rgb(0xffffff),
            rgb(0x000000),
            rgb(0x000000),
            rgb(0xffffff),
            rgb(0x000000),
            rgb(0x000000),
            rgb(0x000000),
            rgb(0x000000),
            rgb(0x000000),
            rgb(0x000000),
            rgb(0x000000),
            rgb(0x000000),
        ],
        c_scale_inv: [
            rgb(0xffffb9),
            rgb(0xababff),
            rgb(0xd0b9ff),
            rgb(0xdcffb9),
            rgb(0xb9ffb9),
            rgb(0xb9ffdc),
            rgb(0xb9ffff),
            rgb(0xb9dcff),
            rgb(0xdcb9ff),
            rgb(0xffb9dc),
            rgb(0xffb9b9),
            rgb(0xffdcb9),
        ],
        border_color_array: None,
        quadrant: QuadrantColors {
            fill: [rgb(0xececff), rgb(0xf1f1ff), rgb(0xf6f6ff), rgb(0xfbfbfe)],
            text: [rgb(0x131300); 4],
            point_fill: rgb(0x131300),
            point_text: rgb(0x131300),
            x_axis_text: rgb(0x131300),
            y_axis_text: rgb(0x131300),
            internal_border: rgb(0xc7c7f1),
            external_border: rgb(0xc7c7f1),
            title: rgb(0x131300),
        },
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
        background: rgb(0x333333),
        dark_mode: true,
        sequence: SequenceColors {
            actor_bkg: rgb(0x1f2020),
            actor_border: rgb(0xcccccc),
            actor_text: rgb(0xd3d3d3),
            actor_line: rgb(0xcccccc),
            signal: rgb(0xd3d3d3),
            signal_text: rgb(0xd3d3d3),
            label_box_bkg: rgb(0x1f2020),
            label_box_border: rgb(0xcccccc),
            label_text: rgb(0xd3d3d3),
            loop_text: rgb(0xd3d3d3),
            activation_bkg: rgb(0x474949),
            activation_border: rgb(0xcccccc),
            sequence_number: rgb(0x000000),
        },
        gantt: GanttColors {
            section_bkg: rgb(0xb4ac76),
            section_bkg2: rgb(0xeae8d9),
            alt_section_bkg: rgb(0x333333),
            exclude_bkg: rgb(0x9f9758),
            grid: rgb(0xd3d3d3),
            today_line: rgb(0xdb5757),
            vert_line: rgb(0x00bfff),
            task_bkg: rgb(0x595c5c),
            task_border: rgb(0xffffff),
            task_text: rgb(0xe2dcd6),
            task_text_light: rgb(0xd3d3d3),
            task_text_dark: rgb(0x2c2c2c),
            task_text_outside: rgb(0xd3d3d3),
            task_text_clickable: rgb(0x003163),
            active_bkg: rgb(0x81b1db),
            active_border: rgb(0xffffff),
            done_bkg: rgb(0xd3d3d3),
            done_border: rgb(0x808080),
            crit_bkg: rgb(0xe83737),
            crit_border: rgb(0xe83737),
        },
        git: GitColors {
            branch: [
                rgb(0x797d7d),
                rgb(0xa12273),
                rgb(0x6a8993),
                rgb(0x9b5c35),
                rgb(0xcb1313),
                rgb(0x65007b),
                rgb(0xcc7801),
                rgb(0x31a50e),
            ],
            branch_inv: [
                rgb(0x868282),
                rgb(0x5edd8c),
                rgb(0x95766c),
                rgb(0x64a3ca),
                rgb(0x34eded),
                rgb(0x9aff84),
                rgb(0x3387fe),
                rgb(0xce5af1),
            ],
            branch_label: [
                rgb(0x2c2c2c),
                rgb(0xd3d3d3),
                rgb(0xd3d3d3),
                rgb(0x2c2c2c),
                rgb(0xd3d3d3),
                rgb(0xd3d3d3),
                rgb(0xd3d3d3),
                rgb(0xd3d3d3),
            ],
            commit_label: rgb(0xb8b6b6),
            commit_label_bg: rgb(0x474949),
            tag_label: rgb(0xe0dfdf),
            tag_label_bg: rgb(0x1f2020),
            tag_label_border: rgb(0xcccccc),
            commit_line: rgb(0xd3d3d3),
        },
        journey: journey_colors([
            rgb(0x1f2020),
            rgb(0x474949),
            rgb(0x1f1f20),
            rgb(0x474749),
            rgb(0x1f201f),
            rgb(0x474947),
            rgb(0x201f20),
            rgb(0x494749),
        ]),
        kanban: KANBAN_FIXED,
        packet: PacketColors {
            text: rgb(0xe0dfdf),
            block_stroke: rgb(0xe0dfdf),
            block_fill: rgb(0x333333),
        },
        c_scale: [
            rgb(0x1f2020),
            rgb(0x0b0000),
            rgb(0x4d1037),
            rgb(0x3f5258),
            rgb(0x4f2f1b),
            rgb(0x6e0a0a),
            rgb(0x3b0048),
            rgb(0x995a01),
            rgb(0x154706),
            rgb(0x161722),
            rgb(0x00296f),
            rgb(0x01629c),
        ],
        c_scale_label: [
            rgb(0xd3d3d3),
            rgb(0xd3d3d3),
            rgb(0xd3d3d3),
            rgb(0xd3d3d3),
            rgb(0xd3d3d3),
            rgb(0xd3d3d3),
            rgb(0xd3d3d3),
            rgb(0xd3d3d3),
            rgb(0xd3d3d3),
            rgb(0xd3d3d3),
            rgb(0xd3d3d3),
            rgb(0xd3d3d3),
        ],
        c_scale_inv: [
            rgb(0xe0dfdf),
            rgb(0xf4ffff),
            rgb(0xb2efc8),
            rgb(0xc0ada7),
            rgb(0xb0d0e4),
            rgb(0x91f5f5),
            rgb(0xc4ffb7),
            rgb(0x66a5fe),
            rgb(0xeab8f9),
            rgb(0xe9e8dd),
            rgb(0xffd690),
            rgb(0xfe9d63),
        ],
        border_color_array: None,
        quadrant: QuadrantColors {
            fill: [rgb(0x1f2020), rgb(0x242525), rgb(0x292a2a), rgb(0x2e2f2f)],
            text: [rgb(0xe0dfdf); 4],
            point_fill: rgb(0x81b1db),
            point_text: rgb(0xe0dfdf),
            x_axis_text: rgb(0xe0dfdf),
            y_axis_text: rgb(0xe0dfdf),
            internal_border: rgb(0x81b1db),
            external_border: rgb(0x81b1db),
            title: rgb(0xf9fffe),
        },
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
        background: rgb(0xffffff),
        dark_mode: false,
        sequence: SequenceColors {
            actor_bkg: rgb(0xcde498),
            actor_border: rgb(0xa6cf47),
            actor_text: rgb(0x000000),
            actor_line: rgb(0xa6cf47),
            signal: rgb(0x333333),
            signal_text: rgb(0x333333),
            label_box_bkg: rgb(0xcde498),
            label_box_border: rgb(0x326932),
            label_text: rgb(0x000000),
            loop_text: rgb(0x000000),
            activation_bkg: rgb(0xf4f4f4),
            activation_border: rgb(0x666666),
            sequence_number: rgb(0xffffff),
        },
        gantt: GanttColors {
            section_bkg: rgb(0x6eaa49),
            section_bkg2: rgb(0x6eaa49),
            alt_section_bkg: rgb(0xffffff),
            exclude_bkg: rgb(0xeeeeee),
            grid: rgb(0xd3d3d3),
            today_line: rgb(0xff0000),
            vert_line: rgb(0x00bfff),
            task_bkg: rgb(0x487e3a),
            task_border: rgb(0x13540c),
            task_text: rgb(0xffffff),
            task_text_light: rgb(0xffffff),
            task_text_dark: rgb(0x000000),
            task_text_outside: rgb(0x000000),
            task_text_clickable: rgb(0x003163),
            active_bkg: rgb(0xcde498),
            active_border: rgb(0x13540c),
            done_bkg: rgb(0xd3d3d3),
            done_border: rgb(0x808080),
            crit_bkg: rgb(0xff0000),
            crit_border: rgb(0xff8888),
        },
        git: GitColors {
            branch: [
                rgb(0x9bc834),
                rgb(0x7aff32),
                rgb(0xb0d45b),
                rgb(0xc8ab34),
                rgb(0xc86134),
                rgb(0xc83452),
                rgb(0x34c861),
                rgb(0x349bc8),
            ],
            branch_inv: [
                rgb(0x6437cb),
                rgb(0x8500cd),
                rgb(0x4f2ba4),
                rgb(0x3754cb),
                rgb(0x379ecb),
                rgb(0x37cbad),
                rgb(0xcb379e),
                rgb(0xcb6437),
            ],
            branch_label: [
                rgb(0xffffff),
                rgb(0x000000),
                rgb(0x000000),
                rgb(0xffffff),
                rgb(0x000000),
                rgb(0x000000),
                rgb(0x000000),
                rgb(0x000000),
            ],
            commit_label: rgb(0x32004d),
            commit_label_bg: rgb(0xcdffb2),
            tag_label: rgb(0x321b67),
            tag_label_bg: rgb(0xcde498),
            tag_label_border: rgb(0xabb594),
            commit_line: rgb(0x000000),
        },
        journey: journey_colors([
            rgb(0xcde498),
            rgb(0xcdffb2),
            rgb(0x98e4b4),
            rgb(0xb2ffe9),
            rgb(0xe4aa98),
            rgb(0xffdfb2),
            rgb(0x98c3e4),
            rgb(0xb2c3ff),
        ]),
        kanban: KANBAN_FIXED,
        packet: PacketColors {
            text: rgb(0x321b67),
            block_stroke: rgb(0x321b67),
            block_fill: rgb(0xcde498),
        },
        c_scale: [
            rgb(0xb9d970),
            rgb(0xacff7f),
            rgb(0xcde498),
            rgb(0x84d970),
            rgb(0x70d990),
            rgb(0x70d9c5),
            rgb(0x70b9d9),
            rgb(0x7084d9),
            rgb(0xc570d9),
            rgb(0xd97084),
            rgb(0xd99070),
            rgb(0xd9c570),
        ],
        c_scale_label: [
            rgb(0x000000),
            rgb(0x000000),
            rgb(0x000000),
            rgb(0x000000),
            rgb(0x000000),
            rgb(0x000000),
            rgb(0x000000),
            rgb(0x000000),
            rgb(0x000000),
            rgb(0x000000),
            rgb(0x000000),
            rgb(0x000000),
        ],
        c_scale_inv: [
            rgb(0x9070d9),
            rgb(0xd27fff),
            rgb(0xaf98e4),
            rgb(0xc570d9),
            rgb(0xd970b9),
            rgb(0xd97084),
            rgb(0xd99070),
            rgb(0xd9c570),
            rgb(0x84d970),
            rgb(0x70d9c5),
            rgb(0x70b9d9),
            rgb(0x7084d9),
        ],
        border_color_array: None,
        quadrant: QuadrantColors {
            fill: [rgb(0xcde498), rgb(0xd2e99d), rgb(0xd7eea2), rgb(0xdcf3a7)],
            text: [rgb(0x13540c); 4],
            point_fill: rgb(0x13540c),
            point_text: rgb(0x13540c),
            x_axis_text: rgb(0x13540c),
            y_axis_text: rgb(0x13540c),
            internal_border: rgb(0xa6cf47),
            external_border: rgb(0xa6cf47),
            title: rgb(0x13540c),
        },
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
        background: rgb(0xffffff),
        dark_mode: false,
        sequence: SequenceColors {
            actor_bkg: rgb(0xeeeeee),
            actor_border: rgb(0xd4d4d4),
            actor_text: rgb(0x333333),
            actor_line: rgb(0xd4d4d4),
            signal: rgb(0x333333),
            signal_text: rgb(0x333333),
            label_box_bkg: rgb(0xeeeeee),
            label_box_border: rgb(0xd4d4d4),
            label_text: rgb(0x333333),
            loop_text: rgb(0x333333),
            activation_bkg: rgb(0xf4f4f4),
            activation_border: rgb(0x666666),
            sequence_number: rgb(0xffffff),
        },
        gantt: GanttColors {
            section_bkg: rgb(0xbdbdbd),
            section_bkg2: rgb(0xbdbdbd),
            alt_section_bkg: rgb(0xffffff),
            exclude_bkg: rgb(0xeeeeee),
            grid: rgb(0xe6e6e6),
            today_line: rgb(0xdd4422),
            vert_line: rgb(0xdd4422),
            task_bkg: rgb(0x707070),
            task_border: rgb(0x575757),
            task_text: rgb(0xffffff),
            task_text_light: rgb(0xffffff),
            task_text_dark: rgb(0x333333),
            task_text_outside: rgb(0x333333),
            task_text_clickable: rgb(0x003163),
            active_bkg: rgb(0xeeeeee),
            active_border: rgb(0x575757),
            done_bkg: rgb(0xbbbbbb),
            done_border: rgb(0x666666),
            crit_bkg: rgb(0xdd4422),
            crit_border: rgb(0xb1361b),
        },
        git: GitColors {
            branch: [
                rgb(0xb4b4b4),
                rgb(0x555555),
                rgb(0xbbbbbb),
                rgb(0x777777),
                rgb(0x999999),
                rgb(0xdddddd),
                rgb(0xffffff),
                rgb(0xdddddd),
            ],
            branch_inv: [
                rgb(0x4b4b4b),
                rgb(0xaaaaaa),
                rgb(0x444444),
                rgb(0x888888),
                rgb(0x666666),
                rgb(0x222222),
                rgb(0x000000),
                rgb(0x222222),
            ],
            branch_label: [
                rgb(0x333333),
                rgb(0xffffff),
                rgb(0x333333),
                rgb(0xffffff),
                rgb(0x333333),
                rgb(0x333333),
                rgb(0x333333),
                rgb(0x333333),
            ],
            commit_label: rgb(0x030303),
            commit_label_bg: rgb(0xfcfcfc),
            tag_label: rgb(0x111111),
            tag_label_bg: rgb(0xeeeeee),
            tag_label_border: rgb(0xd4d4d4),
            commit_line: rgb(0x666666),
        },
        journey: journey_colors([
            rgb(0xeeeeee),
            rgb(0xfcfcfc),
            rgb(0xeeeeee),
            rgb(0xfcfcfc),
            rgb(0xeeeeee),
            rgb(0xfcfcfc),
            rgb(0xeeeeee),
            rgb(0xfcfcfc),
        ]),
        kanban: KANBAN_FIXED,
        packet: PACKET_FIXED,
        c_scale: [
            rgb(0x555555),
            rgb(0xf4f4f4),
            rgb(0x555555),
            rgb(0xbbbbbb),
            rgb(0x777777),
            rgb(0x999999),
            rgb(0xdddddd),
            rgb(0xffffff),
            rgb(0xdddddd),
            rgb(0xbbbbbb),
            rgb(0x999999),
            rgb(0x777777),
        ],
        c_scale_label: [
            rgb(0xf4f4f4),
            rgb(0x333333),
            rgb(0xf4f4f4),
            rgb(0x333333),
            rgb(0x333333),
            rgb(0x333333),
            rgb(0x333333),
            rgb(0x333333),
            rgb(0x333333),
            rgb(0x333333),
            rgb(0x333333),
            rgb(0x333333),
        ],
        c_scale_inv: [
            rgb(0xaaaaaa),
            rgb(0x0b0b0b),
            rgb(0xaaaaaa),
            rgb(0x444444),
            rgb(0x888888),
            rgb(0x666666),
            rgb(0x222222),
            rgb(0x000000),
            rgb(0x222222),
            rgb(0x444444),
            rgb(0x666666),
            rgb(0x888888),
        ],
        border_color_array: None,
        quadrant: QuadrantColors {
            fill: [rgb(0xeeeeee), rgb(0xf3f3f3), rgb(0xf8f8f8), rgb(0xfcfcfc)],
            text: [rgb(0x333333); 4],
            point_fill: rgb(0x333333),
            point_text: rgb(0x333333),
            x_axis_text: rgb(0x333333),
            y_axis_text: rgb(0x333333),
            internal_border: rgb(0xd4d4d4),
            external_border: rgb(0xd4d4d4),
            title: rgb(0x333333),
        },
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
        background: rgb(0xffffff),
        dark_mode: false,
        sequence: SequenceColors {
            actor_bkg: rgb(0xffffff),
            actor_border: rgb(0x28253d),
            actor_text: rgb(0x28253d),
            actor_line: rgb(0x28253d),
            signal: rgb(0x28253d),
            signal_text: rgb(0x28253d),
            label_box_bkg: rgb(0xffffff),
            label_box_border: rgb(0x28253d),
            label_text: rgb(0x28253d),
            loop_text: rgb(0x28253d),
            activation_bkg: rgb(0xcccccc),
            activation_border: rgb(0xb3b3b3),
            sequence_number: rgb(0xffffff),
        },
        gantt: GanttColors {
            section_bkg: rgb(0xf4a8ff),
            section_bkg2: rgb(0x46ecd5),
            alt_section_bkg: rgb(0xffffff),
            exclude_bkg: rgb(0xeeeeee),
            grid: rgb(0xd3d3d3),
            today_line: rgb(0xff0000),
            vert_line: rgb(0x171717),
            task_bkg: rgb(0xececfe),
            task_border: rgb(0x171717),
            task_text: rgb(0x28253d),
            task_text_light: rgb(0x28253d),
            task_text_dark: rgb(0x28253d),
            task_text_outside: rgb(0x28253d),
            task_text_clickable: rgb(0x003163),
            active_bkg: rgb(0xffffff),
            active_border: rgb(0xececfe),
            done_bkg: rgb(0xd3d3d3),
            done_border: rgb(0x808080),
            crit_bkg: rgb(0xff0000),
            crit_border: rgb(0xff8888),
        },
        git: GitColors {
            branch: [
                rgb(0x7373f8),
                rgb(0x9b9bbf),
                rgb(0xf9f986),
                rgb(0x73b5f8),
                rgb(0x73f8f8),
                rgb(0x73f8b5),
                rgb(0xf873f8),
                rgb(0xf87373),
            ],
            branch_inv: [
                rgb(0x8c8c07),
                rgb(0x646440),
                rgb(0x060679),
                rgb(0x8c4a07),
                rgb(0x8c0707),
                rgb(0x8c074a),
                rgb(0x078c07),
                rgb(0x078c8c),
            ],
            branch_label: [
                rgb(0x28253d),
                rgb(0x28253d),
                rgb(0x28253d),
                rgb(0x28253d),
                rgb(0x28253d),
                rgb(0x28253d),
                rgb(0x28253d),
                rgb(0x28253d),
            ],
            commit_label: rgb(0x333333),
            commit_label_bg: rgb(0xcccccc),
            tag_label: rgb(0x28253d),
            tag_label_bg: rgb(0xcccccc),
            tag_label_border: rgb(0x171717),
            commit_line: rgb(0xbdbccc),
        },
        journey: journey_colors([
            rgb(0xfdf4ff),
            rgb(0xf0fdfa),
            rgb(0xfff7ed),
            rgb(0xecfeff),
            rgb(0xf0fdf4),
            rgb(0xf5f3ff),
            rgb(0xfef2f2),
            rgb(0xfefce8),
        ]),
        kanban: KANBAN_FIXED,
        packet: PACKET_FIXED,
        c_scale: [
            rgb(0xf4a8ff),
            rgb(0x46ecd5),
            rgb(0xffb86a),
            rgb(0xdab2ff),
            rgb(0x7bf1a8),
            rgb(0xc4b4ff),
            rgb(0xffa2a2),
            rgb(0xffdf20),
            rgb(0xa3b3ff),
            rgb(0xbbf451),
            rgb(0x74d4ff),
            rgb(0xffa1ad),
        ],
        c_scale_label: [
            rgb(0x28253d),
            rgb(0x28253d),
            rgb(0x28253d),
            rgb(0x28253d),
            rgb(0x28253d),
            rgb(0x28253d),
            rgb(0x28253d),
            rgb(0x28253d),
            rgb(0x28253d),
            rgb(0x28253d),
            rgb(0x28253d),
            rgb(0x28253d),
        ],
        c_scale_inv: [
            rgb(0x0b5700),
            rgb(0xb9132a),
            rgb(0x004795),
            rgb(0x254d00),
            rgb(0x840e57),
            rgb(0x3b4b00),
            rgb(0x005d5d),
            rgb(0x0020df),
            rgb(0x5c4c00),
            rgb(0x440bae),
            rgb(0x8b2b00),
            rgb(0x005e52),
        ],
        border_color_array: Some([
            rgb(0xe879f9),
            rgb(0x2dd4bf),
            rgb(0xfb923c),
            rgb(0x22d3ee),
            rgb(0x4ade80),
            rgb(0xa78bfa),
            rgb(0xf87171),
            rgb(0xfacc15),
            rgb(0x818cf8),
            rgb(0xa3e635),
            rgb(0x38bdf8),
            rgb(0xfb7185),
        ]),
        node_fill: Color(0xf4, 0xf3, 0xff, 255),
        quadrant: QuadrantColors {
            fill: [rgb(0xececfe), rgb(0xf1f1fe), rgb(0xf6f6fe), rgb(0xfafafe)],
            text: [rgb(0x28253d); 4],
            point_fill: rgb(0x28253d),
            point_text: rgb(0x28253d),
            x_axis_text: rgb(0x28253d),
            y_axis_text: rgb(0x28253d),
            internal_border: rgb(0xbdbccc),
            external_border: rgb(0x28253d),
            title: rgb(0x28253d),
        },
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

    const THEMES: [&str; 11] = [
        "default",
        "dark",
        "forest",
        "neutral",
        "redux-color",
        "base",
        "neo",
        "neo-dark",
        "redux",
        "redux-dark",
        "redux-dark-color",
    ];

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
    fn structured_values_come_from_mermaid_12_3() {
        let d = theme_for("default", "classic");
        assert_eq!(d.sequence.actor_border, Color(0x93, 0x70, 0xdb, 255));
        assert_eq!(d.sequence.activation_bkg, Color(0xf4, 0xf4, 0xf4, 255));
        assert_eq!(d.gantt.section_bkg, Color(102, 102, 255, 125));
        assert_eq!(d.gantt.task_border, Color(0x53, 0x4f, 0xbc, 255));
        assert_eq!(d.gantt.crit_bkg, Color(255, 0, 0, 255));
        // hsl(240, 100%, 46.27%) is #0000ec.
        assert_eq!(d.git.branch[0], Color(0, 0, 0xec, 255));
        assert_eq!(d.git.branch_label[1], Color(0, 0, 0, 255));
        assert_eq!(d.c_scale[0], Color(0x86, 0x86, 0xff, 255));
        assert_eq!(d.c_scale_label[0], Color(255, 255, 255, 255));
        assert_eq!(d.journey.fill_type[0], d.primary);
        assert_eq!(d.packet.block_fill, Color(0xef, 0xef, 0xef, 255));
        assert_eq!(d.background, Color(255, 255, 255, 255));
        assert!(!d.dark_mode);
        assert!(d.border_color_array.is_none());

        let k = theme_for("dark", "classic");
        assert!(k.dark_mode);
        assert_eq!(k.packet.block_fill, Color(0x33, 0x33, 0x33, 255));
        assert_eq!(k.gantt.today_line, Color(0xdb, 0x57, 0x57, 255));

        let r = theme_for("redux-color", "classic");
        let b = r.border_color_array.expect("redux has a border array");
        assert_eq!(b[0], Color(0xe8, 0x79, 0xf9, 255));
        // The source has a trailing space on entry 9.
        assert_eq!(b[9], Color(0xa3, 0xe6, 0x35, 255));
        assert_eq!(r.git.commit_line, Color(0xbd, 0xbc, 0xcc, 255));
        // Themes without `commitLineColor` use the line colour.
        assert_eq!(d.git.commit_line, Color(0x33, 0x33, 0x33, 255));
    }

    #[test]
    fn every_theme_fills_every_scale_with_opaque_text() {
        for name in THEMES {
            let t = theme_for(name, "classic");
            for c in t.c_scale_label.iter().chain(&t.git.branch_label) {
                assert_eq!(c.3, 255, "{name}");
            }
            // Mermaid's plain `redux` themes use one grey for every section.
            if !matches!(name, "redux" | "redux-dark") {
                assert_ne!(t.c_scale[0], t.c_scale[1], "{name}");
            }
            assert_ne!(t.git.branch[0], t.git.branch[1], "{name}");
        }
    }

    #[test]
    fn kanban_stripes() {
        let s = theme_for("default", "classic").kanban;
        assert_eq!(s.stripe("Very High"), Some(Color(255, 0, 0, 255)));
        assert_eq!(s.stripe("Very Low"), Some(Color(173, 216, 230, 255)));
        assert_eq!(s.stripe("Medium"), None);
        assert_eq!(s.stripe("whatever"), None);
    }

    #[test]
    fn lighten_darken_and_dark() {
        let grey = Color(128, 128, 128, 255);
        // 128 is 50.2 % lightness: 60.2 % is 153.5 and 40.2 % is 102.5.
        assert_eq!(lighten(grey, 10.0), Color(154, 154, 154, 255));
        assert_eq!(darken(grey, 10.0), Color(103, 103, 103, 255));
        // Clamped at the ends, alpha kept.
        assert_eq!(
            lighten(Color(250, 250, 250, 7), 50.0),
            Color(255, 255, 255, 7)
        );
        assert_eq!(darken(Color(5, 5, 5, 255), 50.0), Color(0, 0, 0, 255));
        // Hue survives a round trip.
        let blue = Color(0, 0, 0xec, 255);
        assert_eq!(lighten(blue, 0.0), blue);
        assert!(is_dark(Color(0x1f, 0x20, 0x20, 255)));
        assert!(!is_dark(Color(0xec, 0xec, 0xff, 255)));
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
    }

    #[test]
    fn new_themes_have_mermaids_values() {
        // From mermaid 12.3.0 `getThemeVariables()`.
        let neo = theme_for("neo", "classic");
        assert_eq!(neo.node_fill, Color(255, 255, 255, 255));
        assert_eq!(neo.node_stroke, Color(0, 0, 0, 255));
        assert_eq!(neo.text, Color(0x33, 0x33, 0x33, 255));
        assert!(!neo.dark_mode);
        let redux = theme_for("redux", "classic");
        assert_eq!(redux.node_stroke, Color(0x28, 0x25, 0x3d, 255));
        assert_eq!(redux.border_color_array, None);
        let rdc = theme_for("redux-dark-color", "classic");
        assert!(rdc.dark_mode);
        assert_eq!(
            rdc.border_color_array.map(|a| a[0]),
            Some(Color(0xe8, 0x79, 0xf9, 255))
        );
        assert!(theme_for("neo-dark", "classic").dark_mode);
        assert!(theme_for("redux-dark", "classic").dark_mode);
        assert_ne!(theme_for("neo", "classic"), theme_for("default", "classic"));
    }

    #[test]
    fn base_derives_from_theme_variables() {
        let vars = |k: &str| match k {
            "primaryColor" => Some("#ff0000".to_string()),
            "lineColor" => Some("#00aa00".to_string()),
            "background" => Some("#112233".to_string()),
            _ => None,
        };
        let t = theme_with("base", "classic", &vars);
        assert_eq!(t.primary, Color(255, 0, 0, 255));
        assert_eq!(t.node_fill, Color(255, 0, 0, 255));
        assert_eq!(t.line, Color(0, 0xaa, 0, 255));
        assert_eq!(t.background, Color(0x11, 0x22, 0x33, 255));
        assert!(t.dark_mode);
        // Derived: the secondary colour is the primary rotated by -120 degrees.
        assert_eq!(t.secondary, theme_with("base", "classic", &vars).secondary);
        assert_ne!(t.secondary, t.primary);
        assert_ne!(t, theme_for("base", "classic"));
    }

    #[test]
    fn overrides_patch_the_fixed_themes_too() {
        let vars = |k: &str| (k == "lineColor").then(|| "#123456".to_string());
        assert_eq!(
            theme_with("forest", "classic", &vars).line,
            Color(0x12, 0x34, 0x56, 255)
        );
        assert_eq!(
            theme_with("neo", "classic", &vars).line,
            Color(0x12, 0x34, 0x56, 255)
        );
    }

    #[test]
    fn snapshots_per_theme() {
        for name in [
            "neo",
            "neo-dark",
            "redux",
            "redux-dark",
            "redux-dark-color",
            "base",
        ] {
            insta::assert_debug_snapshot!(format!("theme_{name}"), theme_for(name, "classic"));
        }
        let vars = |k: &str| match k {
            "primaryColor" => Some("#ff0000".to_string()),
            "lineColor" => Some("#00aa00".to_string()),
            "background" => Some("#112233".to_string()),
            _ => None,
        };
        insta::assert_debug_snapshot!("theme_base_vars", theme_with("base", "classic", &vars));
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
