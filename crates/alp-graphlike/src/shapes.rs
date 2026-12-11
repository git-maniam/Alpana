//! The flowchart shape catalogue (spec Appendix A): 53 named shapes plus the two special forms
//! (icon and image), with every alias, the classic bracket syntax where one exists, the palette
//! section, a default label and a [`ShapeGeom`] telling the scene builder how to draw the shape.
//!
//! Lookup is by canonical key or alias ([`lookup`]); the parser reads the classic delimiters
//! through [`classic_for`] and [`classic_openers`].

/// Where a shape appears in the palette (spec §12.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PaletteGroup {
    /// The 15 everyday shapes.
    Basic,
    /// Every other shape of Appendix A (Mermaid 11.3+).
    Extended,
    /// Icon and image.
    Special,
}

/// How the scene builder draws a shape. One variant per distinct outline in Appendix A; shapes
/// that share an outline share a variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShapeGeom {
    /// Plain rectangle.
    Rect,
    /// Rounded rectangle.
    RoundedRect,
    /// Fully rounded ends (pill).
    Stadium,
    /// Rectangle with a vertical bar inside each side edge (subroutine).
    FramedRect,
    /// Vertical cylinder (database).
    Cylinder,
    /// Circle sized to the text.
    Circle,
    /// Flag-like asymmetric shape: a notch on the left edge.
    Odd,
    /// Diamond (rhombus).
    Diamond,
    /// Hexagon.
    Hexagon,
    /// Parallelogram leaning right (`[/ /]`).
    LeanRight,
    /// Parallelogram leaning left (`[\ \]`).
    LeanLeft,
    /// Trapezoid with the longer base at the bottom (`[/ \]`).
    TrapezoidBase,
    /// Trapezoid with the longer base at the top (`[\ /]`).
    TrapezoidTop,
    /// Two concentric circles.
    DoubleCircle,
    /// Text without an outline.
    Text,
    /// Rectangle with a notched top-left corner (card).
    NotchedRect,
    /// Rectangle with a vertical line near the left edge.
    LinedRect,
    /// Small filled circle (start).
    SmallCircle,
    /// Small circle inside a ring (stop).
    FramedCircle,
    /// Thin filled bar (fork/join).
    Fork,
    /// Two triangles meeting at a point (collate).
    Hourglass,
    /// Curly brace opening to the right (comment, brace on the left).
    BraceLeft,
    /// Curly brace opening to the left (comment, brace on the right).
    BraceRight,
    /// Curly braces on both sides.
    BracesBoth,
    /// Lightning bolt.
    Bolt,
    /// Rectangle with a wavy bottom edge.
    Document,
    /// Rectangle with a semicircular right end.
    Delay,
    /// Cylinder lying on its side.
    HorizontalCylinder,
    /// Cylinder with a second line near the top.
    LinedCylinder,
    /// Rectangle with a curved left side (display).
    CurvedTrapezoid,
    /// Rectangle with a horizontal divider.
    DividedRect,
    /// Triangle pointing up.
    Triangle,
    /// Rectangle with a cross-shaped window pane.
    WindowPane,
    /// Filled circle (junction).
    FilledCircle,
    /// Document with a vertical line near the left edge.
    LinedDocument,
    /// Pentagon with two notched top corners (loop limit).
    NotchedPentagon,
    /// Triangle pointing down.
    FlippedTriangle,
    /// Rectangle with a sloped top edge.
    SlopedRect,
    /// Three overlapping documents.
    StackedDocument,
    /// Three overlapping rectangles.
    StackedRect,
    /// Rectangle with a waved top and bottom (paper tape).
    Flag,
    /// Rectangle with concave left and right sides.
    BowRect,
    /// Circle with a cross inside.
    CrossedCircle,
    /// Document with a folded corner tag.
    TaggedDocument,
    /// Rectangle with a folded corner tag.
    TaggedRect,
    /// Rectangle with only top and bottom borders.
    DataStore,
    /// Spiky explosion outline.
    Bang,
    /// Cloud outline.
    Cloud,
    /// Browser window: title bar with three dots.
    Browser,
    /// Object storage bucket.
    Bucket,
    /// Terminal window.
    Console,
    /// Folder with a tab.
    Folder,
    /// Person: round head, rounded body.
    Person,
    /// An icon (from `icon:`), optionally with a label.
    Icon,
    /// An image (from `img:`), optionally with a label.
    Image,
}

/// One entry of the shape catalogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapeDef {
    /// Canonical short name, the one the serializer writes (`"diam"`).
    pub key: &'static str,
    /// Other names accepted by the parser (`["decision", "diamond", "question"]`).
    pub aliases: &'static [&'static str],
    /// Semantic name shown in the palette (`"Decision"`).
    pub name: &'static str,
    /// Outline name (`"Diamond"`).
    pub outline: &'static str,
    /// Classic syntax delimiters `(open, close)`, when the shape has one (`("{", "}")`).
    pub classic: Option<(&'static str, &'static str)>,
    /// Palette section.
    pub group: PaletteGroup,
    /// Label given to a new node of this shape.
    pub default_label: &'static str,
    /// How the scene draws it.
    pub geom: ShapeGeom,
    /// True when Mermaid draws no label for this shape (fork bar, small circles, junction).
    pub hides_label: bool,
}

const fn def(
    key: &'static str,
    aliases: &'static [&'static str],
    name: &'static str,
    outline: &'static str,
    classic: Option<(&'static str, &'static str)>,
    group: PaletteGroup,
    geom: ShapeGeom,
) -> ShapeDef {
    ShapeDef {
        key,
        aliases,
        name,
        outline,
        classic,
        group,
        default_label: name,
        geom,
        hides_label: false,
    }
}

const fn hidden(mut d: ShapeDef) -> ShapeDef {
    d.hides_label = true;
    d
}

use PaletteGroup::{Basic, Extended, Special};
use ShapeGeom as G;

/// The catalogue, in Appendix A order. 53 named shapes, then `icon` and `img`.
pub static SHAPES: &[ShapeDef] = &[
    def(
        "rect",
        &["proc", "process", "rectangle"],
        "Process",
        "Rectangle",
        Some(("[", "]")),
        Basic,
        G::Rect,
    ),
    def(
        "rounded",
        &["event"],
        "Event",
        "Rounded rectangle",
        Some(("(", ")")),
        Basic,
        G::RoundedRect,
    ),
    def(
        "stadium",
        &["pill", "terminal"],
        "Terminal point",
        "Stadium",
        Some(("([", "])")),
        Basic,
        G::Stadium,
    ),
    def(
        "fr-rect",
        &["framed-rectangle", "subproc", "subprocess", "subroutine"],
        "Subprocess",
        "Framed rectangle",
        Some(("[[", "]]")),
        Basic,
        G::FramedRect,
    ),
    def(
        "cyl",
        &["cylinder", "database", "db"],
        "Database",
        "Cylinder",
        Some(("[(", ")]")),
        Basic,
        G::Cylinder,
    ),
    def(
        "circle",
        &["circ"],
        "Start",
        "Circle",
        Some(("((", "))")),
        Basic,
        G::Circle,
    ),
    def(
        "odd",
        &[],
        "Odd",
        "Odd (asymmetric)",
        Some((">", "]")),
        Basic,
        G::Odd,
    ),
    def(
        "diam",
        &["decision", "diamond", "question"],
        "Decision",
        "Diamond",
        Some(("{", "}")),
        Basic,
        G::Diamond,
    ),
    def(
        "hex",
        &["hexagon", "prepare"],
        "Prepare conditional",
        "Hexagon",
        Some(("{{", "}}")),
        Basic,
        G::Hexagon,
    ),
    def(
        "lean-r",
        &["in-out", "lean-right"],
        "Data input/output",
        "Lean right",
        Some(("[/", "/]")),
        Basic,
        G::LeanRight,
    ),
    def(
        "lean-l",
        &["lean-left", "out-in"],
        "Data output/input",
        "Lean left",
        Some(("[\\", "\\]")),
        Basic,
        G::LeanLeft,
    ),
    def(
        "trap-b",
        &["priority", "trapezoid", "trapezoid-bottom"],
        "Priority action",
        "Trapezoid base bottom",
        Some(("[/", "\\]")),
        Basic,
        G::TrapezoidBase,
    ),
    def(
        "trap-t",
        &["inv-trapezoid", "manual", "trapezoid-top"],
        "Manual operation",
        "Trapezoid base top",
        Some(("[\\", "/]")),
        Basic,
        G::TrapezoidTop,
    ),
    def(
        "dbl-circ",
        &["double-circle"],
        "Stop",
        "Double circle",
        Some(("(((", ")))")),
        Basic,
        G::DoubleCircle,
    ),
    def(
        "text",
        &[],
        "Text block",
        "Text block",
        None,
        Basic,
        G::Text,
    ),
    def(
        "notch-rect",
        &["card", "notched-rectangle"],
        "Card",
        "Notched rectangle",
        None,
        Extended,
        G::NotchedRect,
    ),
    def(
        "lin-rect",
        &[
            "lin-proc",
            "lined-process",
            "lined-rectangle",
            "shaded-process",
        ],
        "Lined/shaded process",
        "Lined rectangle",
        None,
        Extended,
        G::LinedRect,
    ),
    hidden(def(
        "sm-circ",
        &["small-circle", "start"],
        "Start (small)",
        "Small circle",
        None,
        Extended,
        G::SmallCircle,
    )),
    hidden(def(
        "fr-circ",
        &["framed-circle", "stop"],
        "Stop (framed)",
        "Framed circle",
        None,
        Extended,
        G::FramedCircle,
    )),
    hidden(def(
        "fork",
        &["join"],
        "Fork/Join",
        "Filled rectangle",
        None,
        Extended,
        G::Fork,
    )),
    def(
        "hourglass",
        &["collate"],
        "Collate",
        "Hourglass",
        None,
        Extended,
        G::Hourglass,
    ),
    def(
        "brace",
        &["brace-l", "comment"],
        "Comment",
        "Curly brace (left)",
        None,
        Extended,
        G::BraceLeft,
    ),
    def(
        "brace-r",
        &[],
        "Comment right",
        "Curly brace (right)",
        None,
        Extended,
        G::BraceRight,
    ),
    def(
        "braces",
        &[],
        "Comment both sides",
        "Curly braces",
        None,
        Extended,
        G::BracesBoth,
    ),
    def(
        "bolt",
        &["com-link", "lightning-bolt"],
        "Com link",
        "Lightning bolt",
        None,
        Extended,
        G::Bolt,
    ),
    def(
        "doc",
        &["document"],
        "Document",
        "Document",
        None,
        Extended,
        G::Document,
    ),
    def(
        "delay",
        &["half-rounded-rectangle"],
        "Delay",
        "Half-rounded rectangle",
        None,
        Extended,
        G::Delay,
    ),
    def(
        "h-cyl",
        &["das", "horizontal-cylinder"],
        "Direct access storage",
        "Horizontal cylinder",
        None,
        Extended,
        G::HorizontalCylinder,
    ),
    def(
        "lin-cyl",
        &["disk", "lined-cylinder"],
        "Disk storage",
        "Lined cylinder",
        None,
        Extended,
        G::LinedCylinder,
    ),
    def(
        "curv-trap",
        &["curved-trapezoid", "display"],
        "Display",
        "Curved trapezoid",
        None,
        Extended,
        G::CurvedTrapezoid,
    ),
    def(
        "div-rect",
        &["div-proc", "divided-process", "divided-rectangle"],
        "Divided process",
        "Divided rectangle",
        None,
        Extended,
        G::DividedRect,
    ),
    def(
        "tri",
        &["extract", "triangle"],
        "Extract",
        "Triangle",
        None,
        Extended,
        G::Triangle,
    ),
    def(
        "win-pane",
        &["internal-storage", "window-pane"],
        "Internal storage",
        "Window pane",
        None,
        Extended,
        G::WindowPane,
    ),
    hidden(def(
        "f-circ",
        &["filled-circle", "junction"],
        "Junction",
        "Filled circle",
        None,
        Extended,
        G::FilledCircle,
    )),
    def(
        "lin-doc",
        &["lined-document"],
        "Lined document",
        "Lined document",
        None,
        Extended,
        G::LinedDocument,
    ),
    def(
        "notch-pent",
        &["loop-limit", "notched-pentagon"],
        "Loop limit",
        "Trapezoidal pentagon",
        None,
        Extended,
        G::NotchedPentagon,
    ),
    def(
        "flip-tri",
        &["flipped-triangle", "manual-file"],
        "Manual file",
        "Flipped triangle",
        None,
        Extended,
        G::FlippedTriangle,
    ),
    def(
        "sl-rect",
        &["manual-input", "sloped-rectangle"],
        "Manual input",
        "Sloped rectangle",
        None,
        Extended,
        G::SlopedRect,
    ),
    def(
        "docs",
        &["documents", "st-doc", "stacked-document"],
        "Multi-document",
        "Stacked document",
        None,
        Extended,
        G::StackedDocument,
    ),
    def(
        "st-rect",
        &["processes", "procs", "stacked-rectangle"],
        "Multi-process",
        "Stacked rectangle",
        None,
        Extended,
        G::StackedRect,
    ),
    def(
        "flag",
        &["paper-tape"],
        "Paper tape",
        "Flag",
        None,
        Extended,
        G::Flag,
    ),
    def(
        "bow-rect",
        &["bow-tie-rectangle", "stored-data"],
        "Stored data",
        "Bow-tie rectangle",
        None,
        Extended,
        G::BowRect,
    ),
    def(
        "cross-circ",
        &["crossed-circle", "summary"],
        "Summary",
        "Crossed circle",
        None,
        Extended,
        G::CrossedCircle,
    ),
    def(
        "tag-doc",
        &["tagged-document"],
        "Tagged document",
        "Tagged document",
        None,
        Extended,
        G::TaggedDocument,
    ),
    def(
        "tag-rect",
        &["tag-proc", "tagged-process", "tagged-rectangle"],
        "Tagged process",
        "Tagged rectangle",
        None,
        Extended,
        G::TaggedRect,
    ),
    def(
        "datastore",
        &["data-store"],
        "Data store",
        "Data store (top and bottom border)",
        None,
        Extended,
        G::DataStore,
    ),
    def("bang", &[], "Bang", "Bang", None, Extended, G::Bang),
    def("cloud", &[], "Cloud", "Cloud", None, Extended, G::Cloud),
    def(
        "browser",
        &[],
        "Browser",
        "Browser window",
        None,
        Extended,
        G::Browser,
    ),
    def(
        "bucket",
        &[],
        "Bucket",
        "Object storage bucket",
        None,
        Extended,
        G::Bucket,
    ),
    def(
        "console",
        &[],
        "Console",
        "Terminal window",
        None,
        Extended,
        G::Console,
    ),
    def(
        "folder",
        &["directory"],
        "Folder",
        "Folder",
        None,
        Extended,
        G::Folder,
    ),
    def(
        "person",
        &[],
        "Person",
        "Person (round head, rounded body)",
        None,
        Extended,
        G::Person,
    ),
    def("icon", &[], "Icon", "Icon", None, Special, G::Icon),
    def("img", &[], "Image", "Image", None, Special, G::Image),
];

/// The key of the default shape (`rect`).
pub const DEFAULT_SHAPE: &str = "rect";

/// Find a shape by canonical key or alias (exact, case-sensitive like Mermaid).
pub fn lookup(name: &str) -> Option<&'static ShapeDef> {
    SHAPES
        .iter()
        .find(|s| s.key == name || s.aliases.contains(&name))
}

/// The canonical key for `name`, if it is a known key or alias.
pub fn canonical_key(name: &str) -> Option<&'static str> {
    lookup(name).map(|s| s.key)
}

/// The shape with canonical key `key`.
pub fn by_key(key: &str) -> Option<&'static ShapeDef> {
    SHAPES.iter().find(|s| s.key == key)
}

/// Classic delimiters `(open, close)` for the shape with canonical key `key`.
pub fn classic_for(key: &str) -> Option<(&'static str, &'static str)> {
    by_key(key).and_then(|s| s.classic)
}

/// The shape for a classic `(open, close)` delimiter pair as the parser reads it.
pub fn from_classic(open: &str, close: &str) -> Option<&'static ShapeDef> {
    SHAPES.iter().find(|s| s.classic == Some((open, close)))
}

/// Classic opening delimiters, longest first, so a scanner can try them in order.
pub const CLASSIC_OPENERS: &[&str] = &[
    "(((", "((", "([", "(", "[[", "[(", "[/", "[\\", "[", "{{", "{", ">",
];

/// [`CLASSIC_OPENERS`] as a function, for other kinds that read the same delimiters.
pub fn classic_openers() -> &'static [&'static str] {
    CLASSIC_OPENERS
}

/// The closing delimiters that may follow `open` in classic syntax. `[/` and `[\` accept two
/// each (the parallelogram and the trapezoid).
pub fn closers_for(open: &str) -> &'static [&'static str] {
    match open {
        "(((" => &[")))"],
        "((" => &["))"],
        "([" => &["])"],
        "(" => &[")"],
        "[[" => &["]]"],
        "[(" => &[")]"],
        "[/" => &["/]", "\\]"],
        "[\\" => &["\\]", "/]"],
        "[" => &["]"],
        "{{" => &["}}"],
        "{" => &["}"],
        ">" => &["]"],
        _ => &[],
    }
}

/// Keys of the shapes shown in a palette section, in catalogue order.
pub fn group_keys(group: PaletteGroup) -> impl Iterator<Item = &'static ShapeDef> {
    SHAPES.iter().filter(move |s| s.group == group)
}

/// The closest known shape name to `name` (key or alias), for "did you mean" hints.
pub fn suggest(name: &str) -> Option<&'static str> {
    let mut best: Option<(usize, &'static str)> = None;
    for s in SHAPES {
        for cand in std::iter::once(&s.key).chain(s.aliases.iter()) {
            let d = edit_distance(name, cand);
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, cand));
            }
        }
    }
    best.filter(|&(d, _)| d <= 2.max(name.len() / 3))
        .map(|(_, c)| c)
}

/// Levenshtein distance (bounded inputs: shape names and user-typed names).
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().take(64).collect();
    let b: Vec<char> = b.chars().take(64).collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut cur = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let sub = prev[j] + usize::from(ca != cb);
            cur.push(sub.min(prev[j + 1] + 1).min(cur[j] + 1));
        }
        prev = cur;
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalogue_has_53_shapes_plus_icon_and_image() {
        assert_eq!(SHAPES.len(), 55);
        assert_eq!(group_keys(Basic).count(), 15);
        assert_eq!(group_keys(Special).count(), 2);
        assert_eq!(group_keys(Extended).count(), 38);
    }

    #[test]
    fn names_are_unique() {
        let mut seen = HashSet::new();
        for s in SHAPES {
            assert!(seen.insert(s.key), "duplicate {}", s.key);
            for a in s.aliases {
                assert!(seen.insert(a), "duplicate alias {a}");
            }
        }
    }

    #[test]
    fn every_name_resolves_to_its_shape() {
        for s in SHAPES {
            assert_eq!(lookup(s.key).unwrap().key, s.key);
            for a in s.aliases {
                assert_eq!(lookup(a).unwrap().key, s.key);
            }
        }
        assert_eq!(canonical_key("decision"), Some("diam"));
        assert_eq!(canonical_key("DIAM"), None);
        assert_eq!(canonical_key("nope"), None);
    }

    #[test]
    fn classic_delimiters_are_unambiguous() {
        let mut seen = HashSet::new();
        for s in SHAPES {
            if let Some(pair) = s.classic {
                assert!(seen.insert(pair), "duplicate classic {pair:?}");
                assert!(CLASSIC_OPENERS.contains(&pair.0));
                assert!(closers_for(pair.0).contains(&pair.1));
                assert_eq!(from_classic(pair.0, pair.1).unwrap().key, s.key);
            }
        }
        assert_eq!(seen.len(), 14);
    }

    #[test]
    fn openers_are_longest_first() {
        for (i, a) in CLASSIC_OPENERS.iter().enumerate() {
            for b in &CLASSIC_OPENERS[i + 1..] {
                assert!(!b.starts_with(a) || a.len() >= b.len(), "{a} shadows {b}");
            }
        }
    }

    #[test]
    fn suggestions() {
        assert_eq!(suggest("diamnd"), Some("diamond"));
        assert_eq!(suggest("stadum"), Some("stadium"));
        assert_eq!(suggest("zzzzzzzzzz"), None);
    }
}
