//! The `.alpdiag` document: a free canvas of items (embedded Mermaid blocks, native shapes,
//! groups) joined by links. See `docs/DAC_SPEC.md` and ADR-0018.
//!
//! This crate only models, validates and encodes the file. It never executes code and is not
//! yet connected to the editor. Unknown fields are rejected rather than silently dropped.

pub mod graph;
pub mod mermaid;
pub mod persistence;
pub mod python;
pub mod render;

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::{self, Write};

pub const MAGIC: &str = "alpana.diagram";
pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_ITEMS: usize = 2_000;
pub const MAX_LINKS: usize = 5_000;
pub const MAX_DEPTH: usize = 32;
const MAX_ID_BYTES: usize = 256;
const MAX_KIND_BYTES: usize = 64;
const MAX_TEXT_BYTES: usize = 65_536;
/// Mermaid text of one block; the 10 MiB file cap still bounds the total.
pub const MAX_BLOCK_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub magic: String,
    pub schema_version: u32,
    pub id: String,
    pub revision: u64,
    pub items: Vec<Item>,
    pub links: Vec<Link>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: String,
    /// A `group` item that contains this one.
    pub parent: Option<String>,
    pub rect: Rect,
    pub z: i32,
    /// Colours and icon of a shape or group. Absent: the theme's look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<Style>,
    pub content: Content,
}

/// Presentation chosen by the user.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    /// Fill as `#rrggbb` or `#rrggbbaa`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    /// Outline as `#rrggbb` or `#rrggbbaa`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<String>,
    /// A bundled icon code (`aws:arch-amazon-ec2`), drawn on a shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// Parse `#rrggbb` or `#rrggbbaa` into RGBA.
pub fn parse_colour(text: &str) -> Option<[u8; 4]> {
    let hex = text.strip_prefix('#')?;
    if !(hex.len() == 6 || hex.len() == 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([
        byte(0)?,
        byte(2)?,
        byte(4)?,
        if hex.len() == 8 { byte(6)? } else { 255 },
    ])
}

fn valid_icon_code(code: &str) -> bool {
    let Some((prefix, name)) = code.split_once(':') else {
        return false;
    };
    let part = |s: &str| {
        !s.is_empty()
            && s.len() <= 100
            && s.bytes().all(|b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.')
            })
    };
    part(prefix) && part(name)
}

/// Canvas points at 100% zoom, top-left origin, x right, y down.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Content {
    /// An embedded Mermaid diagram of any registered kind, stored as its normal text (sidecar
    /// included). Parsed and edited by that kind's own engine.
    Block {
        kind: String,
        text: String,
    },
    Shape {
        shape: ShapeKind,
        label: String,
    },
    Group {
        label: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    Box,
    Ellipse,
    Note,
    Text,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub id: String,
    pub from: Endpoint,
    pub to: Endpoint,
    pub label: String,
    pub directed: bool,
    /// Line type, arrowheads and curvature (CR-009). Absent in older files and for links not drawn
    /// from the Connectors palette: [`Link::effective_style`] then derives it from `directed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<LinkStyle>,
}

impl Link {
    /// The style to draw: the stored one, else a solid straight line that has an end arrowhead
    /// when `directed`.
    #[must_use]
    pub fn effective_style(&self) -> LinkStyle {
        self.style.unwrap_or(LinkStyle {
            end_arrow: self.directed,
            ..LinkStyle::default()
        })
    }
}

/// How a link's line is stroked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineType {
    #[default]
    Solid,
    Dotted,
    Thick,
}

/// The look of a link (CR-009).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkStyle {
    #[serde(default)]
    pub line: LineType,
    /// Arrowhead at the `from` end.
    #[serde(default)]
    pub start_arrow: bool,
    /// Arrowhead at the `to` end.
    #[serde(default)]
    pub end_arrow: bool,
    /// A smooth cubic curve instead of a straight line.
    #[serde(default)]
    pub curved: bool,
}

/// The connectors of the Free Hand palette: `(id, style)`, in palette order.
pub const CONNECTOR_PRESETS: [(&str, LinkStyle); 9] = [
    ("line", LinkStyle::new(LineType::Solid, false, false, false)),
    ("arrow", LinkStyle::new(LineType::Solid, false, true, false)),
    (
        "double-arrow",
        LinkStyle::new(LineType::Solid, true, true, false),
    ),
    (
        "dotted-line",
        LinkStyle::new(LineType::Dotted, false, false, false),
    ),
    (
        "dotted-arrow",
        LinkStyle::new(LineType::Dotted, false, true, false),
    ),
    (
        "thick-line",
        LinkStyle::new(LineType::Thick, false, false, false),
    ),
    (
        "thick-arrow",
        LinkStyle::new(LineType::Thick, false, true, false),
    ),
    (
        "curved-line",
        LinkStyle::new(LineType::Solid, false, false, true),
    ),
    (
        "curved-arrow",
        LinkStyle::new(LineType::Solid, false, true, true),
    ),
];

impl LinkStyle {
    #[must_use]
    pub const fn new(line: LineType, start_arrow: bool, end_arrow: bool, curved: bool) -> Self {
        Self {
            line,
            start_arrow,
            end_arrow,
            curved,
        }
    }

    /// The style of the connector preset `id` (`"arrow"`, `"curved-line"`, ...).
    #[must_use]
    pub fn preset(id: &str) -> Option<Self> {
        CONNECTOR_PRESETS
            .iter()
            .find(|(name, _)| *name == id)
            .map(|(_, style)| *style)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Endpoint {
    /// An item, or an element inside a block (`element` is the block's own element id).
    Item {
        item: String,
        element: Option<String>,
    },
    Point {
        x: f64,
        y: f64,
    },
}

#[derive(Debug, PartialEq)]
pub enum OpenDocument {
    Editable(Document),
    /// Unknown future schemas are never interpreted or written by this version.
    ReadOnlyFuture {
        schema_version: u32,
        original: Vec<u8>,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("document exceeds the size limit")]
    TooLarge,
    #[error("invalid document JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("document is not valid UTF-8")]
    InvalidUtf8,
    #[error("document structures must be JSON objects")]
    InvalidShape,
    #[error("not an Alpana diagram")]
    InvalidMagic,
    #[error("unsupported schema version")]
    UnsupportedVersion,
    #[error("invalid document: {0}")]
    Invalid(&'static str),
}

#[derive(Deserialize)]
struct Header {
    magic: String,
    schema_version: u32,
}

/// Decode the version discriminator before interpreting the body. Unknown future versions retain
/// exact original bytes and cannot be saved through [`encode`].
pub fn decode(bytes: &[u8]) -> Result<OpenDocument, Error> {
    if bytes.len() > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Error::InvalidUtf8)?;
    if !text
        .trim_start_matches([' ', '\t', '\n', '\r'])
        .starts_with('{')
    {
        return Err(Error::InvalidShape);
    }
    let header: Header = serde_json::from_slice(bytes)?;
    if header.magic != MAGIC {
        return Err(Error::InvalidMagic);
    }
    if header.schema_version > SCHEMA_VERSION {
        return Ok(OpenDocument::ReadOnlyFuture {
            schema_version: header.schema_version,
            original: bytes.to_vec(),
        });
    }
    if header.schema_version != SCHEMA_VERSION {
        return Err(Error::UnsupportedVersion);
    }
    // Serde's derived structs accept positional arrays as well as objects; require objects.
    let value: serde_json::Value = serde_json::from_slice(bytes)?;
    validate_shapes(&value)?;
    let doc: Document = serde_json::from_slice(bytes)?;
    validate(&doc)?;
    Ok(OpenDocument::Editable(doc))
}

fn object(
    value: Option<&serde_json::Value>,
) -> Result<&serde_json::Map<String, serde_json::Value>, Error> {
    value
        .and_then(serde_json::Value::as_object)
        .ok_or(Error::InvalidShape)
}

fn validate_shapes(value: &serde_json::Value) -> Result<(), Error> {
    let root = value.as_object().ok_or(Error::InvalidShape)?;
    let list = |key: &str| {
        root.get(key)
            .and_then(serde_json::Value::as_array)
            .ok_or(Error::InvalidShape)
    };
    for item in list("items")? {
        let item = item.as_object().ok_or(Error::InvalidShape)?;
        object(item.get("rect"))?;
        object(item.get("content"))?;
    }
    for link in list("links")? {
        let link = link.as_object().ok_or(Error::InvalidShape)?;
        object(link.get("from"))?;
        object(link.get("to"))?;
    }
    Ok(())
}

/// Validate and encode one complete envelope. This function does not write files.
pub fn encode(doc: &Document) -> Result<Vec<u8>, Error> {
    validate(doc)?;
    let mut output = BoundedOutput::default();
    if let Err(error) = serde_json::to_writer(&mut output, doc) {
        return if output.exceeded {
            Err(Error::TooLarge)
        } else {
            Err(Error::Json(error))
        };
    }
    Ok(output.bytes)
}

#[derive(Default)]
struct BoundedOutput {
    bytes: Vec<u8>,
    exceeded: bool,
}

impl Write for BoundedOutput {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.len() > MAX_BYTES.saturating_sub(self.bytes.len()) {
            self.exceeded = true;
            return Err(io::Error::other("document exceeds size limit"));
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn identifier(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

fn valid_text(value: &str, max: usize) -> bool {
    value.len() <= max && !value.contains('\0')
}

fn valid_rect(r: Rect) -> bool {
    [r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) && r.w >= 0.0 && r.h >= 0.0
}

/// Check the colours and icon of one item's style.
pub fn validate_item_style(item: &Item) -> Result<(), Error> {
    let Some(style) = &item.style else {
        return Ok(());
    };
    let colour_ok = |c: &Option<String>| c.as_deref().is_none_or(|c| parse_colour(c).is_some());
    let icon_ok = style.icon.as_deref().is_none_or(valid_icon_code)
        && (style.icon.is_none() || matches!(item.content, Content::Shape { .. }));
    if colour_ok(&style.fill) && colour_ok(&style.stroke) && icon_ok {
        Ok(())
    } else {
        Err(Error::Invalid("invalid item style"))
    }
}

/// Validate every reference before consumers use the document. Counts are checked first.
pub fn validate(doc: &Document) -> Result<(), Error> {
    if doc.magic != MAGIC {
        return Err(Error::InvalidMagic);
    }
    if doc.schema_version != SCHEMA_VERSION {
        return Err(Error::UnsupportedVersion);
    }
    if !identifier(&doc.id, MAX_ID_BYTES) {
        return Err(Error::Invalid("invalid document identifier"));
    }
    if doc.items.len() > MAX_ITEMS || doc.links.len() > MAX_LINKS {
        return Err(Error::Invalid("count limit exceeded"));
    }
    let mut ids = HashSet::new();
    // item id -> (parent, is_group, is_block)
    let mut items: HashMap<&str, (Option<&str>, bool, bool)> = HashMap::new();
    for item in &doc.items {
        if !identifier(&item.id, MAX_ID_BYTES) || !ids.insert(item.id.as_str()) {
            return Err(Error::Invalid("invalid or duplicate identifier"));
        }
        if !valid_rect(item.rect) {
            return Err(Error::Invalid("invalid rectangle"));
        }
        validate_item_style(item)?;
        let ok = match &item.content {
            Content::Block { kind, text } => {
                identifier(kind, MAX_KIND_BYTES) && valid_text(text, MAX_BLOCK_BYTES)
            }
            Content::Shape { label, .. } | Content::Group { label } => {
                valid_text(label, MAX_TEXT_BYTES)
            }
        };
        if !ok {
            return Err(Error::Invalid("invalid item content"));
        }
        items.insert(
            item.id.as_str(),
            (
                item.parent.as_deref(),
                matches!(item.content, Content::Group { .. }),
                matches!(item.content, Content::Block { .. }),
            ),
        );
    }
    for item in &doc.items {
        if let Some(parent) = item.parent.as_deref() {
            if !items.get(parent).is_some_and(|p| p.1) {
                return Err(Error::Invalid("parent is missing or not a group"));
            }
        }
        let mut current = Some(item.id.as_str());
        let mut depth = 0;
        while let Some(id) = current {
            depth += 1;
            if depth > MAX_DEPTH {
                return Err(Error::Invalid("nesting cycle or depth limit exceeded"));
            }
            current = items[id].0;
        }
    }
    for link in &doc.links {
        if !identifier(&link.id, MAX_ID_BYTES) || !ids.insert(link.id.as_str()) {
            return Err(Error::Invalid("invalid or duplicate identifier"));
        }
        if !valid_text(&link.label, MAX_TEXT_BYTES) {
            return Err(Error::Invalid("invalid link label"));
        }
        for end in [&link.from, &link.to] {
            match end {
                Endpoint::Item { item, element } => {
                    let Some(info) = items.get(item.as_str()) else {
                        return Err(Error::Invalid("missing link endpoint"));
                    };
                    if let Some(element) = element {
                        if !info.2 || !identifier(element, MAX_ID_BYTES) {
                            return Err(Error::Invalid("element endpoint needs a block"));
                        }
                    }
                }
                Endpoint::Point { x, y } => {
                    if !x.is_finite() || !y.is_finite() {
                        return Err(Error::Invalid("non-finite link point"));
                    }
                }
            }
        }
    }
    Ok(())
}
