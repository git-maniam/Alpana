//! The free shapes, groups and links of a canvas as one Mermaid flowchart.
//!
//! Mermaid has one diagram type per file, so only what a flowchart can say is written; every
//! block, annotation detail and link into a block is reported in [`Flowchart::left_out`] rather
//! than dropped silently. Blocks are exported on their own (one file each).

use crate::{validate, Content, Document, Endpoint, Error, Item, ShapeKind};
use std::collections::HashMap;
use std::fmt::Write;

/// A flowchart and what could not be put in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flowchart {
    /// The Mermaid text. `None` when the canvas has no shape or group to draw.
    pub text: Option<String>,
    /// One line per thing that is not in `text`.
    pub left_out: Vec<String>,
}

/// A label as a quoted Mermaid string: quotes, angle brackets and `#` become entity codes and
/// line breaks become `<br/>`, so no label can end its quotes or start a statement.
pub fn label(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '#' => out.push_str("#35;"),
            '"' => out.push_str("#quot;"),
            '<' => out.push_str("#lt;"),
            '>' => out.push_str("#gt;"),
            '\n' => out.push_str("<br/>"),
            '\r' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn node(id: &str, item: &Item) -> Option<String> {
    let Content::Shape { shape, label: text } = &item.content else {
        return None;
    };
    let l = label(text);
    Some(match shape {
        ShapeKind::Box | ShapeKind::Text => format!("{id}[{l}]"),
        ShapeKind::Ellipse => format!("{id}([{l}])"),
        ShapeKind::Note => format!("{id}>{l}]"),
    })
}

/// Build the flowchart for `doc`.
pub fn flowchart(doc: &Document) -> Result<Flowchart, Error> {
    validate(doc)?;
    let mut left_out = Vec::new();
    let mut ids: HashMap<&str, String> = HashMap::new();
    for item in &doc.items {
        match &item.content {
            Content::Block { kind, .. } => {
                left_out.push(format!(
                    "{}: {kind} block (exported as its own file)",
                    item.id
                ));
            }
            _ => {
                ids.insert(item.id.as_str(), format!("n{}", ids.len()));
            }
        }
        if item.style.as_ref().is_some_and(|s| s.icon.is_some()) {
            left_out.push(format!(
                "{}: icon (Mermaid flowcharts have no cloud icons)",
                item.id
            ));
        }
    }
    if ids.is_empty() {
        return Ok(Flowchart {
            text: None,
            left_out,
        });
    }
    let mut text = String::from("flowchart TD\n");
    emit(doc, None, 1, &ids, &mut text);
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
            left_out.push(format!(
                "{}: link to a block element or a free point",
                link.id
            ));
            continue;
        };
        let (Some(a), Some(b)) = (ids.get(a.as_str()), ids.get(b.as_str())) else {
            left_out.push(format!("{}: link to a block", link.id));
            continue;
        };
        let arrow = if link.directed { "-->" } else { "---" };
        if link.label.is_empty() {
            let _ = writeln!(text, "    {a} {arrow} {b}");
        } else {
            let _ = writeln!(text, "    {a} {arrow}|{}| {b}", label(&link.label));
        }
    }
    Ok(Flowchart {
        text: Some(text),
        left_out,
    })
}

fn emit(
    doc: &Document,
    parent: Option<&str>,
    depth: usize,
    ids: &HashMap<&str, String>,
    out: &mut String,
) {
    let pad = "    ".repeat(depth);
    for item in &doc.items {
        if item.parent.as_deref() != parent {
            continue;
        }
        let Some(id) = ids.get(item.id.as_str()) else {
            continue;
        };
        match &item.content {
            Content::Group { label: text } => {
                let _ = writeln!(out, "{pad}subgraph {id}[{}]", label(text));
                emit(doc, Some(item.id.as_str()), depth + 1, ids, out);
                let _ = writeln!(out, "{pad}end");
            }
            _ => {
                if let Some(line) = node(id, item) {
                    let _ = writeln!(out, "{pad}{line}");
                }
            }
        }
    }
}
