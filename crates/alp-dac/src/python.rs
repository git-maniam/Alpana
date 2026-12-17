//! Deterministic Python for the Diagrams library, generated from the validated model only.
//!
//! Nothing in a document is ever executed or passed through as code: every string is emitted as a
//! quoted ASCII literal, identifiers are generated (`n0`, `n1`, ...), and class names come from
//! the fixed allowlist below. The architecture subset is free shapes, groups and links between
//! them; blocks and everything else are listed in [`Generated::skipped`] instead of being guessed
//! at. Pinned against `diagrams` 0.25.1.

use crate::{validate, Content, Document, Endpoint, Error, LineType, ShapeKind};
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::OnceLock;

/// Icon code, module and class of every icon that is known to be a class of the pinned Diagrams
/// release (`tools/diagrams_map.py` makes the table; a test checks it against the package).
const ICON_MAP: &str = include_str!("../../../resources/icon-packs/diagrams-map.tsv");

/// The Diagrams class of a bundled icon, as `(module, class)`.
pub fn icon_class(code: &str) -> Option<(&'static str, &'static str)> {
    static MAP: OnceLock<HashMap<&'static str, (&'static str, &'static str)>> = OnceLock::new();
    MAP.get_or_init(|| {
        ICON_MAP
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .filter_map(|l| {
                let mut f = l.split('\t');
                Some((f.next()?, (f.next()?, f.next()?)))
            })
            .collect()
    })
    .get(code)
    .copied()
}

/// The bundled icon code of a Diagrams class, the reverse of [`icon_class`].
pub fn icon_code(module: &str, class: &str) -> Option<&'static str> {
    static MAP: OnceLock<HashMap<(&'static str, &'static str), &'static str>> = OnceLock::new();
    MAP.get_or_init(|| {
        ICON_MAP
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .filter_map(|l| {
                let mut f = l.split('\t');
                let code = f.next()?;
                Some(((f.next()?, f.next()?), code))
            })
            .collect()
    })
    .get(&(module, class))
    .copied()
}

/// The name an icon class is imported under, unique per module.
pub fn icon_alias(module: &str, class: &str) -> String {
    format!("{}_{class}", module.replace('.', "_"))
}

/// What one shape is drawn as.
enum Node {
    Generic(&'static str, &'static str),
    Icon(&'static str, &'static str),
}

fn node_for(shape: ShapeKind, icon: Option<&str>) -> Option<Node> {
    if matches!(shape, ShapeKind::Note | ShapeKind::Text) {
        return None;
    }
    if let Some((module, class)) = icon.and_then(icon_class) {
        return Some(Node::Icon(module, class));
    }
    node_class(shape).map(|(m, c)| Node::Generic(m, c))
}

/// The Python for a canvas and what it left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generated {
    /// The program text.
    pub code: String,
    /// One line per item or link that is not part of the architecture subset.
    pub skipped: Vec<String>,
}

/// `(module, class)` of the Diagrams node a free shape becomes. `None`: annotations (notes and
/// text) are not nodes.
fn node_class(shape: ShapeKind) -> Option<(&'static str, &'static str)> {
    match shape {
        ShapeKind::Box => Some(("diagrams.generic.compute", "Rack")),
        ShapeKind::Ellipse => Some(("diagrams.generic.blank", "Blank")),
        ShapeKind::Note | ShapeKind::Text => None,
    }
}

/// A Python string literal using only printable ASCII: everything else is escaped, so no input
/// can end the literal or start a new line.
pub fn literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ' '..='~' => out.push(c),
            c if (c as u32) <= 0xFFFF => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => {
                let _ = write!(out, "\\U{:08x}", c as u32);
            }
        }
    }
    out.push('"');
    out
}

/// A label as Graphviz should show it. The Python `graphviz` package treats a string that starts
/// with `<` and ends with `>` as an HTML label, so such a label gets a leading space, and
/// backslashes are doubled so DOT escapes such as `\l` show literally.
pub fn label(text: &str) -> String {
    let text = text.replace('\\', "\\\\");
    if text.starts_with('<') && text.ends_with('>') {
        format!(" {text}")
    } else {
        text
    }
}

/// Generate the program for `doc`, drawing an SVG. Fails only if the document itself is invalid.
pub fn generate(doc: &Document) -> Result<Generated, Error> {
    generate_for(doc, OutFormat::Svg)
}

/// The image format the generated program asks Diagrams for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutFormat {
    Svg,
    Png,
}

/// [`generate`] for a chosen output format (a closed set: never text from the document).
pub fn generate_for(doc: &Document, format: OutFormat) -> Result<Generated, Error> {
    validate(doc)?;
    let outformat = match format {
        OutFormat::Svg => "svg",
        OutFormat::Png => "png",
    };
    let mut skipped = Vec::new();
    let mut names: HashMap<&str, String> = HashMap::new();
    let mut imports: Vec<(&str, &str, bool)> = Vec::new();
    let mut count = 0;
    for item in &doc.items {
        match &item.content {
            Content::Shape { shape, .. } => {
                let icon = item.style.as_ref().and_then(|s| s.icon.as_deref());
                match node_for(*shape, icon) {
                    Some(node) => {
                        names.insert(item.id.as_str(), format!("n{count}"));
                        count += 1;
                        let entry = match node {
                            Node::Generic(m, c) => (m, c, false),
                            Node::Icon(m, c) => (m, c, true),
                        };
                        if !imports.contains(&entry) {
                            imports.push(entry);
                        }
                        if let Some(code) = icon.filter(|c| icon_class(c).is_none()) {
                            skipped.push(format!(
                                "{}: icon {code} has no Diagrams class, drawn as a generic node",
                                item.id
                            ));
                        }
                    }
                    None => skipped.push(format!("{}: annotation, not a node", item.id)),
                }
            }
            Content::Block { kind, .. } => {
                skipped.push(format!(
                    "{}: {kind} block has no Diagrams equivalent",
                    item.id
                ));
            }
            Content::Group { .. } => {}
        }
    }
    imports.sort_unstable();

    let mut code = String::new();
    code.push_str("# Generated by Alpana from a validated diagram model. Do not edit.\n");
    code.push_str("from diagrams import Cluster, Diagram, Edge\n");
    for (module, class, icon) in &imports {
        if *icon {
            let alias = icon_alias(module, class);
            let _ = writeln!(code, "from {module} import {class} as {alias}");
        } else {
            let _ = writeln!(code, "from {module} import {class}");
        }
    }
    code.push('\n');
    let _ = writeln!(
        code,
        "with Diagram(\"Diagram\", filename=\"diagram\", outformat=\"{outformat}\", show=False, direction=\"LR\"):"
    );
    let before = code.len();
    emit_children(doc, None, 1, &names, &mut code);
    if code.len() == before {
        code.push_str("    pass\n");
    }
    for link in &doc.links {
        let (
            Endpoint::Item {
                item: a,
                element: None,
            },
            Endpoint::Item {
                item: b,
                element: None,
            },
        ) = (&link.from, &link.to)
        else {
            skipped.push(format!(
                "{}: link to a block element or a free point",
                link.id
            ));
            continue;
        };
        let (Some(a), Some(b)) = (names.get(a.as_str()), names.get(b.as_str())) else {
            skipped.push(format!("{}: link end is not a node", link.id));
            continue;
        };
        let style = link.effective_style();
        let mut args = Vec::new();
        if !link.label.is_empty() {
            args.push(format!("label={}", literal(&label(&link.label))));
        }
        // Diagrams edges take a Graphviz `style`; solid is the default and is not written.
        match style.line {
            LineType::Solid => {}
            LineType::Dotted => args.push("style=\"dotted\"".to_owned()),
            LineType::Thick => args.push("style=\"bold\"".to_owned()),
        }
        // `>>` draws an arrow at the end; Diagrams draws a plain line with `-`. An arrowhead at
        // the start needs explicit flags. Diagrams has no per-edge curve, so `curved` is not
        // written (docs/DAC_SPEC.md).
        let op = if style.start_arrow || !style.end_arrow {
            if style.end_arrow {
                args.push("forward=True".to_owned());
            }
            if style.start_arrow {
                args.push("reverse=True".to_owned());
            }
            "-"
        } else {
            ">>"
        };
        let args = args.join(", ");
        let _ = writeln!(code, "    {a} {op} Edge({args}) {op} {b}");
    }
    Ok(Generated { code, skipped })
}

/// Nodes and clusters whose parent is `parent`, in document order.
fn emit_children(
    doc: &Document,
    parent: Option<&str>,
    depth: usize,
    names: &HashMap<&str, String>,
    code: &mut String,
) {
    let pad = "    ".repeat(depth);
    for item in &doc.items {
        if item.parent.as_deref() != parent {
            continue;
        }
        match &item.content {
            Content::Shape { shape, label: text } => {
                let icon = item.style.as_ref().and_then(|s| s.icon.as_deref());
                if let (Some(name), Some(node)) =
                    (names.get(item.id.as_str()), node_for(*shape, icon))
                {
                    let class = match node {
                        Node::Generic(_, class) => class.to_owned(),
                        Node::Icon(module, class) => icon_alias(module, class),
                    };
                    let _ = writeln!(code, "{pad}{name} = {class}({})", literal(&label(text)));
                }
            }
            Content::Group { label: text } => {
                let _ = writeln!(code, "{pad}with Cluster({}):", literal(&label(text)));
                let before = code.len();
                emit_children(doc, Some(item.id.as_str()), depth + 1, names, code);
                if code.len() == before {
                    let _ = writeln!(code, "{pad}    pass");
                }
            }
            Content::Block { .. } => {}
        }
    }
}
