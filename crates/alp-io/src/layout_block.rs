//! Layout-metadata block codec (spec §11.4, Appendix E).
//!
//! Canvas geometry travels inside the `.mmd` file as a trailing Mermaid comment block:
//!
//! ```text
//! %% @alpana v1
//! %% <base64 of raw-deflate of the JSON, wrapped at 100 characters>
//! %% @end
//! ```
//!
//! # Format decisions
//!
//! * Compression is **raw DEFLATE** (RFC 1951, no zlib header) at the best level. `flate2` with
//!   its default pure-Rust backend is deterministic: the same JSON always gives the same bytes
//!   for one `flate2` version, which keeps re-saves byte-identical.
//! * Base64 is the standard alphabet with padding, 100 characters per line, each line prefixed
//!   with `%% `.
//! * The *readable* mode ([`encode_readable`]) writes pretty-printed JSON, one `%% `-prefixed
//!   line per JSON line. Decoding tells the two apart because base64 never starts with `{`.
//! * Text is LF in memory (see `TextFile`). [`split_layout_block`] still accepts CRLF, and
//!   [`join`] follows the line ending of the body it is given.
//! * The block must be the **last** lines of the text (trailing blank lines are allowed).
//!   Anything else is treated as absent and reported as a [`LayoutWarning`].
//!
//! Elements without a Mermaid id use the keys from [`ordinal_key`] and [`edge_key`]; keys are
//! otherwise arbitrary strings.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::ops::Range;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::Compression;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// The block format version this build reads and writes.
pub const FORMAT_VERSION: u32 = 1;
/// Base64 characters per line (before the `%% ` prefix).
pub const WRAP_WIDTH: usize = 100;
/// Decompressed payload size cap (10 MB), against decompression bombs.
pub const MAX_PAYLOAD_BYTES: usize = 10 * 1024 * 1024;

const START_MARKER: &str = "%% @alpana";
const END_MARKER: &str = "%% @end";
const LINE_PREFIX: &str = "%% ";

/// Why a layout block could not be decoded.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LayoutError {
    /// The text does not start with a `%% @alpana vN` line.
    #[error("missing `%% @alpana` header")]
    MissingHeader,
    /// No `%% @end` line closes the block.
    #[error("missing `%% @end` line")]
    MissingEnd,
    /// A line between the markers is not a `%%` comment.
    #[error("block contains a line that is not a `%%` comment")]
    NotComment,
    /// The block has no payload.
    #[error("block has no payload")]
    EmptyPayload,
    /// The block was written by a newer or unknown format version.
    #[error("unsupported layout format version {0}")]
    UnsupportedVersion(u32),
    /// The payload is not valid base64.
    #[error("payload is not valid base64")]
    BadBase64,
    /// The payload is not a complete DEFLATE stream.
    #[error("payload is not valid deflate data")]
    BadDeflate,
    /// The payload exceeds the size cap.
    #[error("layout payload is too large")]
    TooLarge,
    /// The payload is not the expected JSON.
    #[error("layout JSON is invalid: {0}")]
    BadJson(String),
}

/// A non-fatal problem found while locating or decoding the block. The block is ignored and
/// auto-layout is used instead.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LayoutWarning {
    /// A `%% @alpana` header exists but it is not at the very end of the text.
    #[error("layout block is not the last thing in the file; ignored")]
    NotLast,
    /// A `%% @alpana` header exists without a closing `%% @end`.
    #[error("layout block is not terminated by `%% @end`; ignored")]
    Unterminated,
    /// A line inside the block is not a `%%` comment.
    #[error("layout block is malformed; ignored")]
    Malformed,
    /// The block was found but could not be decoded.
    #[error("layout block ignored: {0}")]
    Decode(LayoutError),
}

/// The camera at the time of saving.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    /// Canvas x of the view origin.
    pub x: f64,
    /// Canvas y of the view origin.
    pub y: f64,
    /// Zoom factor, 1.0 = 100 %.
    pub zoom: f64,
}

/// Manual route of an edge.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct EdgeRoute {
    /// Waypoints in canvas points.
    #[serde(default)]
    pub route: Vec<[f64; 2]>,
    /// Label position along the route, 0 to 1.
    #[serde(default, rename = "labelT", skip_serializing_if = "Option::is_none")]
    pub label_t: Option<f64>,
    /// Unknown fields, kept for forward compatibility.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// One entry of the `pos` map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PosEntry {
    /// `[x, y, width, height]` in canvas points.
    Rect([f64; 4]),
    /// Route data of an edge.
    Edge(EdgeRoute),
    /// Anything this version does not understand; written back unchanged.
    Unknown(Value),
}

/// The decoded layout block (Appendix E).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutBlock {
    /// Optional JSON-schema URL.
    #[serde(rename = "$schema", default, skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    /// Format version.
    #[serde(default = "default_version")]
    pub v: u32,
    /// Writer, such as `Alpana 1.0.0`.
    #[serde(default)]
    pub app: String,
    /// Diagram type keyword.
    #[serde(default)]
    pub kind: String,
    /// SHA-256 of the Mermaid text above the block, see [`hash_body`].
    #[serde(default)]
    pub hash: String,
    /// Last camera.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<Camera>,
    /// Geometry by element key, in insertion order.
    #[serde(default)]
    pub pos: IndexMap<String, PosEntry>,
    /// Collapsed element keys.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collapsed: Vec<String>,
    /// Locked element keys.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locked: Vec<String>,
    /// Z-order, back to front.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub z: Vec<String>,
    /// Document preset (a vendor look such as `aws`), written by diagram types that have them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// Canvas-only presentation by element key: `property → value` (for example
    /// `"a→b#0": {"line": "dotted", "curve": "curved"}`). Never part of the Mermaid text.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub style: IndexMap<String, IndexMap<String, String>>,
    /// Shapes of another diagram kind placed on this diagram, by key (ADR-0028). Untrusted:
    /// the reader validates them.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub foreign: IndexMap<String, ForeignEntry>,
    /// Connectors with a foreign shape at one end, by key (ADR-0028).
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub foreign_links: IndexMap<String, ForeignLinkEntry>,
    /// OpenTofu data (CR-010). Untrusted; typed and validated by the reader.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tofu: Option<Value>,
    /// Unknown top-level fields, preserved on write.
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// One foreign shape in the block (ADR-0028).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForeignEntry {
    /// Diagram kind id the shape comes from.
    pub kind: String,
    /// Palette item id inside that kind.
    pub item: String,
    /// Display name.
    #[serde(default)]
    pub name: String,
    /// Text on the shape.
    #[serde(default)]
    pub label: String,
    /// `[x, y, width, height]`.
    pub rect: [f64; 4],
}

/// One connector that touches a foreign shape (ADR-0028).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ForeignLinkEntry {
    /// Source key.
    pub from: String,
    /// Target key.
    pub to: String,
    /// Optional text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Line type (`solid`, `thick`, `dotted`, `invisible`); absent means `solid`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub line: String,
    /// Marker at the `from` end (`arrow`, `circle`, `cross`); absent means none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub start: String,
    /// Marker at the `to` end; absent means none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub end: String,
}

fn default_version() -> u32 {
    FORMAT_VERSION
}

impl LayoutBlock {
    /// An empty block for a diagram type, written by `app`.
    pub fn new(kind: impl Into<String>, app: impl Into<String>) -> Self {
        Self {
            schema: None,
            v: FORMAT_VERSION,
            app: app.into(),
            kind: kind.into(),
            hash: String::new(),
            camera: None,
            pos: IndexMap::new(),
            collapsed: Vec::new(),
            locked: Vec::new(),
            z: Vec::new(),
            preset: None,
            style: IndexMap::new(),
            foreign: IndexMap::new(),
            foreign_links: IndexMap::new(),
            tofu: None,
            extra: BTreeMap::new(),
        }
    }

    /// Records the hash of `body` (the Mermaid text above the block) and the current version.
    pub fn stamp(&mut self, body: &str) {
        self.v = FORMAT_VERSION;
        self.hash = hash_body(body);
    }

    /// True if `body` hashes to the stored hash, meaning nobody edited the code outside the app.
    pub fn matches_body(&self, body: &str) -> bool {
        !self.hash.is_empty() && self.hash == hash_body(body)
    }
}

/// Key for an element without a Mermaid id: `#<kind>:<ordinal>`, such as `#message:3`.
pub fn ordinal_key(kind: &str, ordinal: usize) -> String {
    format!("#{kind}:{ordinal}")
}

/// Key for an id-less edge: `from→to#k`, where `k` counts parallel edges between the same pair.
pub fn edge_key(from: &str, to: &str, k: usize) -> String {
    format!("{from}\u{2192}{to}#{k}")
}

fn fin(x: f64) -> f64 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

/// Copy of `b` with non-finite numbers replaced by 0, since JSON cannot hold them.
fn sanitized(b: &LayoutBlock) -> LayoutBlock {
    let mut b = b.clone();
    if let Some(c) = &mut b.camera {
        c.x = fin(c.x);
        c.y = fin(c.y);
        c.zoom = fin(c.zoom);
    }
    for f in b.foreign.values_mut() {
        f.rect.iter_mut().for_each(|n| *n = fin(*n));
    }
    for e in b.pos.values_mut() {
        match e {
            PosEntry::Rect(r) => r.iter_mut().for_each(|n| *n = fin(*n)),
            PosEntry::Edge(r) => {
                r.route
                    .iter_mut()
                    .for_each(|p| p.iter_mut().for_each(|n| *n = fin(*n)));
                r.label_t = r.label_t.map(fin);
            }
            PosEntry::Unknown(_) => {}
        }
    }
    b
}

fn to_json(b: &LayoutBlock, pretty: bool) -> String {
    let b = sanitized(b);
    let r = if pretty {
        serde_json::to_string_pretty(&b)
    } else {
        serde_json::to_string(&b)
    };
    // Serialising plain data (string keys, finite numbers) cannot fail.
    r.unwrap_or_else(|_| String::from("{}"))
}

fn deflate(bytes: &[u8]) -> Vec<u8> {
    let mut enc = DeflateEncoder::new(Vec::new(), Compression::best());
    // Writing to a `Vec` is infallible.
    let _ = enc.write_all(bytes);
    enc.finish().unwrap_or_default()
}

fn inflate(bytes: &[u8]) -> Result<Vec<u8>, LayoutError> {
    let mut out = Vec::new();
    DeflateDecoder::new(bytes)
        .take(MAX_PAYLOAD_BYTES as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|_| LayoutError::BadDeflate)?;
    if out.len() > MAX_PAYLOAD_BYTES {
        return Err(LayoutError::TooLarge);
    }
    Ok(out)
}

fn frame(payload_lines: impl Iterator<Item = String>) -> String {
    let mut s = format!("{START_MARKER} v{FORMAT_VERSION}\n");
    for l in payload_lines {
        s.push_str(LINE_PREFIX);
        s.push_str(&l);
        s.push('\n');
    }
    s.push_str(END_MARKER);
    s.push('\n');
    s
}

/// Encodes a block: header, base64(deflate(JSON)) wrapped at [`WRAP_WIDTH`], footer. LF endings,
/// ends with a newline. Deterministic. Non-finite numbers are written as 0.
pub fn encode(block: &LayoutBlock) -> String {
    let b64 = STANDARD.encode(deflate(to_json(block, false).as_bytes()));
    // Base64 is ASCII, so slicing by byte at any index is safe.
    let lines = b64
        .as_bytes()
        .chunks(WRAP_WIDTH)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>();
    frame(lines.into_iter())
}

/// Like [`encode`] but with pretty-printed, uncompressed JSON (the "human-readable" preference).
pub fn encode_readable(block: &LayoutBlock) -> String {
    let json = to_json(block, true);
    frame(
        json.lines()
            .map(str::to_owned)
            .collect::<Vec<_>>()
            .into_iter(),
    )
}

/// Brings an older payload up to [`FORMAT_VERSION`]. There is only version 1 so far; this is
/// where future migrations go. Versions this build does not know are rejected.
pub fn migrate(from: u32, value: Value) -> Result<Value, LayoutError> {
    match from {
        FORMAT_VERSION => Ok(value),
        other => Err(LayoutError::UnsupportedVersion(other)),
    }
}

fn parse_header(line: &str) -> Result<u32, LayoutError> {
    let rest = line
        .trim()
        .strip_prefix(START_MARKER)
        .ok_or(LayoutError::MissingHeader)?;
    let rest = rest.trim();
    let digits = rest.strip_prefix('v').ok_or(LayoutError::MissingHeader)?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(LayoutError::MissingHeader);
    }
    // Absurdly large versions are unsupported all the same.
    Ok(digits.parse::<u32>().unwrap_or(u32::MAX))
}

/// Decodes the text of one block (as returned in [`RawBlock::text`]). CRLF is accepted.
///
/// Fails with [`LayoutError::UnsupportedVersion`] for any version other than 1; callers treat
/// every error as "no layout".
pub fn decode_block_text(text: &str) -> Result<LayoutBlock, LayoutError> {
    if text.len() > MAX_PAYLOAD_BYTES * 2 {
        return Err(LayoutError::TooLarge);
    }
    let mut lines = text.lines().skip_while(|l| l.trim().is_empty());
    let version = parse_header(lines.next().ok_or(LayoutError::MissingHeader)?)?;
    if version != FORMAT_VERSION {
        return Err(LayoutError::UnsupportedVersion(version));
    }
    let mut payload = Vec::new();
    let mut ended = false;
    for line in lines.by_ref() {
        let t = line.trim_end();
        if t == END_MARKER {
            ended = true;
            break;
        }
        let body = t
            .strip_prefix(LINE_PREFIX)
            .or_else(|| t.strip_prefix("%%"))
            .ok_or(LayoutError::NotComment)?;
        payload.push(body);
    }
    if !ended {
        return Err(LayoutError::MissingEnd);
    }
    let first = payload
        .iter()
        .find(|l| !l.trim().is_empty())
        .ok_or(LayoutError::EmptyPayload)?;
    let json_bytes = if first.trim_start().starts_with('{') {
        payload.join("\n").into_bytes()
    } else {
        let joined: String = payload
            .iter()
            .flat_map(|l| l.chars().filter(|c| !c.is_whitespace()))
            .collect();
        let raw = STANDARD
            .decode(joined.as_bytes())
            .map_err(|_| LayoutError::BadBase64)?;
        inflate(&raw)?
    };
    if json_bytes.len() > MAX_PAYLOAD_BYTES {
        return Err(LayoutError::TooLarge);
    }
    let value: Value =
        serde_json::from_slice(&json_bytes).map_err(|e| LayoutError::BadJson(e.to_string()))?;
    let value = migrate(version, value)?;
    let mut block: LayoutBlock =
        serde_json::from_value(value).map_err(|e| LayoutError::BadJson(e.to_string()))?;
    block.v = FORMAT_VERSION;
    Ok(block)
}

/// The block as found in the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawBlock<'a> {
    /// Byte range from the start of the `%% @alpana` line to the end of the text, including
    /// any trailing blank lines.
    pub span: Range<usize>,
    /// The block lines, from `%% @alpana` through `%% @end` (line ending of the `@end` line
    /// excluded).
    pub text: &'a str,
    /// Whether one blank separator line sat between the body and the block. [`split_layout_block`]
    /// already removed it from the body.
    pub blank_line_before: bool,
}

/// Result of [`split_layout_block_checked`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitResult<'a> {
    /// The Mermaid text above the block, without the blank separator line.
    pub body: &'a str,
    /// The block, if one sits at the very end.
    pub block: Option<RawBlock<'a>>,
    /// Why a present-looking block was ignored.
    pub warnings: Vec<LayoutWarning>,
}

fn strip_eol(s: &str) -> Option<&str> {
    s.strip_suffix("\r\n").or_else(|| s.strip_suffix('\n'))
}

fn is_start_line(line: &str) -> bool {
    let t = line.trim_end();
    t == START_MARKER
        || t.strip_prefix(START_MARKER)
            .is_some_and(|r| r.starts_with(char::is_whitespace))
}

/// Locates the layout block, reporting warnings for anything block-like that is ignored.
pub fn split_layout_block_checked(text: &str) -> SplitResult<'_> {
    let absent = |w: LayoutWarning| SplitResult {
        body: text,
        block: None,
        warnings: vec![w],
    };
    // Byte offset of every line start.
    let mut starts = Vec::new();
    let mut off = 0;
    for l in text.split_inclusive('\n') {
        starts.push(off);
        off += l.len();
    }
    let line = |i: usize| -> &str {
        let end = starts.get(i + 1).copied().unwrap_or(text.len());
        &text[starts[i]..end]
    };
    let Some(s) = (0..starts.len()).rev().find(|&i| is_start_line(line(i))) else {
        return SplitResult {
            body: text,
            block: None,
            warnings: Vec::new(),
        };
    };
    let Some(e) = (s + 1..starts.len()).find(|&i| line(i).trim_end() == END_MARKER) else {
        return absent(LayoutWarning::Unterminated);
    };
    if (e + 1..starts.len()).any(|i| !line(i).trim().is_empty()) {
        return absent(LayoutWarning::NotLast);
    }
    if (s + 1..e).any(|i| !line(i).starts_with("%%")) {
        return absent(LayoutWarning::Malformed);
    }
    let block_start = starts[s];
    let end_line = line(e);
    let block_end = starts[e] + end_line.trim_end().len();
    let before = &text[..block_start];
    let (body, blank) = match strip_eol(before) {
        Some(rest) if !rest.is_empty() && strip_eol(rest).is_some() => (rest, true),
        _ => (before, false),
    };
    SplitResult {
        body,
        block: Some(RawBlock {
            span: block_start..text.len(),
            text: &text[block_start..block_end],
            blank_line_before: blank,
        }),
        warnings: Vec::new(),
    }
}

/// Splits text into the Mermaid body and the layout block at its end. If the block is absent,
/// not last, or structurally broken, the whole text is the body and the block is `None`. Use
/// [`split_layout_block_checked`] to learn why.
pub fn split_layout_block(text: &str) -> (&str, Option<RawBlock<'_>>) {
    let r = split_layout_block_checked(text);
    (r.body, r.block)
}

/// SHA-256 (lowercase hex) of the Mermaid text above the block: BOM removed, CRLF turned into
/// LF and trailing newlines dropped, so the blank separator line and the file's line-ending
/// style never change the hash.
pub fn hash_body(body: &str) -> String {
    let s = body.strip_prefix('\u{FEFF}').unwrap_or(body);
    let normalised = s.replace("\r\n", "\n");
    let trimmed = normalised.trim_end_matches('\n');
    let digest = Sha256::digest(trimmed.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Appends an encoded `block` to `body`. Ensures the body ends with a newline, then a blank
/// separator line. An empty body gives just the block. If the body uses CRLF, the block does too.
/// Splitting the result returns the body unchanged, as long as it already ended with a newline.
pub fn join(body: &str, block: &LayoutBlock) -> String {
    join_encoded(body, &encode(block), true)
}

/// Like [`join`] with a choice of the blank separator line and an already-encoded block
/// (for example from [`encode_readable`]).
pub fn join_encoded(body: &str, encoded: &str, blank_line: bool) -> String {
    let crlf = body.contains("\r\n");
    let eol = if crlf { "\r\n" } else { "\n" };
    let mut out = String::with_capacity(body.len() + encoded.len() + 4);
    out.push_str(body);
    if !body.is_empty() {
        if !body.ends_with('\n') {
            out.push_str(eol);
        }
        if blank_line {
            out.push_str(eol);
        }
    }
    if crlf {
        out.push_str(&encoded.replace('\n', "\r\n"));
    } else {
        out.push_str(encoded);
    }
    out
}

/// Returns `text` with `block` as its layout block. If the text already holds an equal block,
/// the text is returned untouched (an unchanged document re-saves byte-identical, even when the
/// old block was written by another encoder). Otherwise the old block is replaced, keeping the
/// body bytes and the separator convention.
pub fn rewrite(text: &str, block: &LayoutBlock) -> String {
    let (body, raw) = split_layout_block(text);
    if let Some(raw) = &raw {
        if decode_block_text(raw.text).as_ref() == Ok(block) {
            return text.to_owned();
        }
    }
    let blank = raw.as_ref().is_none_or(|r| r.blank_line_before);
    join_encoded(body, &encode(block), blank)
}

/// The text without any layout block, the body unchanged.
pub fn strip_layout_block(text: &str) -> &str {
    split_layout_block(text).0
}

/// Everything [`read_layout`] learned from a file's text.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutRead<'a> {
    /// The Mermaid text above the block.
    pub body: &'a str,
    /// The decoded block, if present and valid.
    pub block: Option<LayoutBlock>,
    /// The block as found, if a structurally valid one exists (even when decoding failed).
    pub raw: Option<RawBlock<'a>>,
    /// `Some(true)` when the block's hash matches the body, `Some(false)` when the code was
    /// edited outside the app, `None` without a decoded block. Positions may still be used.
    pub hash_matches: Option<bool>,
    /// Problems that made the block be ignored.
    pub warnings: Vec<LayoutWarning>,
}

/// Splits and decodes in one step. Never fails: problems become warnings.
pub fn read_layout(text: &str) -> LayoutRead<'_> {
    let SplitResult {
        body,
        block: raw,
        mut warnings,
    } = split_layout_block_checked(text);
    let block = raw.as_ref().and_then(|r| match decode_block_text(r.text) {
        Ok(b) => Some(b),
        Err(e) => {
            warnings.push(LayoutWarning::Decode(e));
            None
        }
    });
    let hash_matches = block.as_ref().map(|b| b.matches_body(body));
    LayoutRead {
        body,
        block,
        raw,
        hash_matches,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_and_style_round_trip_and_stay_optional() {
        let mut b = LayoutBlock::new("architecture", "Alpana test");
        b.preset = Some("aws".into());
        b.style.insert(
            "a\u{2192}b#0".into(),
            [
                ("line".to_owned(), "dotted".to_owned()),
                ("curve".to_owned(), "curved".to_owned()),
            ]
            .into_iter()
            .collect(),
        );
        let back = decode_block_text(&encode(&b)).unwrap();
        assert_eq!(back.preset.as_deref(), Some("aws"));
        assert_eq!(back.style["a\u{2192}b#0"]["curve"], "curved");
        // A block written by an older Alpana (no `preset`, no `style`) still decodes, and a block
        // without them writes neither key.
        let old = LayoutBlock::new("architecture", "Alpana 0.1");
        assert!(
            !encode_readable(&old).contains("preset") && !encode_readable(&old).contains("style")
        );
        let back = decode_block_text(&encode(&old)).unwrap();
        assert!(back.preset.is_none() && back.style.is_empty());
    }
    use proptest::prelude::*;
    use serde_json::json;

    fn sample() -> LayoutBlock {
        let mut b = LayoutBlock::new("flowchart", "Alpana 1.0.0");
        b.camera = Some(Camera {
            x: -120.0,
            y: -80.5,
            zoom: 1.0,
        });
        b.pos
            .insert("n1".into(), PosEntry::Rect([0.0, 0.0, 140.0, 48.0]));
        b.pos
            .insert("n2".into(), PosEntry::Rect([200.0, 0.0, 100.0, 100.0]));
        b.pos.insert(
            edge_key("n1", "n2", 0),
            PosEntry::Edge(EdgeRoute {
                route: vec![[140.0, 24.0], [170.0, 24.0]],
                label_t: Some(0.5),
                extra: BTreeMap::new(),
            }),
        );
        b.collapsed = vec!["sg1".into()];
        b.locked = vec!["n1".into()];
        b.z = vec!["n2".into(), "n1".into()];
        b.stamp("flowchart TD\n    n1 --> n2\n");
        b
    }

    const BODY: &str = "flowchart TD\n    n1 --> n2\n";

    #[test]
    fn exact_framing() {
        let e = encode(&sample());
        let lines: Vec<&str> = e.lines().collect();
        assert_eq!(lines[0], "%% @alpana v1");
        assert_eq!(*lines.last().unwrap(), "%% @end");
        assert!(e.ends_with("%% @end\n"));
        for l in &lines[1..lines.len() - 1] {
            assert!(l.starts_with("%% "));
        }
    }

    #[test]
    fn wrap_width() {
        let mut b = sample();
        for i in 0..300 {
            b.pos.insert(
                format!("node{i}"),
                PosEntry::Rect([i as f64 * 1.37, 3.0, 9.0, 11.0]),
            );
        }
        let e = encode(&b);
        let lines: Vec<&str> = e.lines().collect();
        let payload = &lines[1..lines.len() - 1];
        assert!(payload.len() > 2);
        for l in &payload[..payload.len() - 1] {
            assert_eq!(l.len(), 3 + WRAP_WIDTH);
        }
        assert!(payload.last().unwrap().len() <= 3 + WRAP_WIDTH);
        assert_eq!(decode_block_text(&e).unwrap(), b);
    }

    #[test]
    fn deterministic() {
        assert_eq!(encode(&sample()), encode(&sample()));
        assert_eq!(encode_readable(&sample()), encode_readable(&sample()));
    }

    #[test]
    fn roundtrip_both_modes() {
        let b = sample();
        assert_eq!(decode_block_text(&encode(&b)).unwrap(), b);
        let r = encode_readable(&b);
        assert!(r.contains("%%   \"kind\": \"flowchart\""));
        assert_eq!(decode_block_text(&r).unwrap(), b);
    }

    #[test]
    fn pos_order_is_preserved() {
        let b = sample();
        let d = decode_block_text(&encode(&b)).unwrap();
        let keys: Vec<_> = d.pos.keys().cloned().collect();
        assert_eq!(keys, vec!["n1", "n2", "n1\u{2192}n2#0"]);
    }

    #[test]
    fn unknown_fields_are_kept() {
        let json = json!({
            "v": 1, "kind": "flowchart", "future": {"a": [1, 2]},
            "pos": {"n1": [1, 2, 3, 4], "e": {"route": [[1, 2]], "labelT": 0.25, "style": "dashed"},
                    "weird": "text"}
        });
        let payload = STANDARD.encode(deflate(json.to_string().as_bytes()));
        let text = format!("%% @alpana v1\n%% {payload}\n%% @end\n");
        let b = decode_block_text(&text).unwrap();
        assert_eq!(b.extra["future"], json!({"a": [1, 2]}));
        assert!(matches!(&b.pos["e"], PosEntry::Edge(e) if e.extra["style"] == json!("dashed")));
        assert_eq!(b.pos["weird"], PosEntry::Unknown(json!("text")));
        let again = decode_block_text(&encode(&b)).unwrap();
        assert_eq!(again, b);
        let v: Value = serde_json::from_str(&to_json(&b, false)).unwrap();
        assert_eq!(v["future"], json!({"a": [1, 2]}));
        assert_eq!(v["pos"]["e"]["style"], json!("dashed"));
    }

    #[test]
    fn schema_field_roundtrips() {
        let mut b = sample();
        b.schema = Some("https://alpana.app/schemas/layout-v1.json".into());
        let d = decode_block_text(&encode(&b)).unwrap();
        assert_eq!(d.schema, b.schema);
    }

    #[test]
    fn non_finite_numbers_become_zero() {
        let mut b = sample();
        b.pos.insert(
            "bad".into(),
            PosEntry::Rect([f64::NAN, f64::INFINITY, 1.0, 2.0]),
        );
        let d = decode_block_text(&encode(&b)).unwrap();
        assert_eq!(d.pos["bad"], PosEntry::Rect([0.0, 0.0, 1.0, 2.0]));
    }

    #[test]
    fn corrupt_inputs() {
        assert_eq!(decode_block_text(""), Err(LayoutError::MissingHeader));
        assert_eq!(
            decode_block_text("%% @alpana\n%% x\n%% @end\n"),
            Err(LayoutError::MissingHeader)
        );
        assert_eq!(
            decode_block_text("%% @alpana v1\n%% AAAA\n"),
            Err(LayoutError::MissingEnd)
        );
        assert_eq!(
            decode_block_text("%% @alpana v1\n%% @end\n"),
            Err(LayoutError::EmptyPayload)
        );
        assert_eq!(
            decode_block_text("%% @alpana v1\nflowchart\n%% @end\n"),
            Err(LayoutError::NotComment)
        );
        assert_eq!(
            decode_block_text("%% @alpana v1\n%% !!!not base64!!!\n%% @end\n"),
            Err(LayoutError::BadBase64)
        );
        let good = encode(&sample());
        let lines: Vec<&str> = good.lines().collect();
        // Truncated deflate stream.
        let payload: String = lines[1..lines.len() - 1].iter().map(|l| &l[3..]).collect();
        let raw = STANDARD.decode(payload).unwrap();
        let cut = STANDARD.encode(&raw[..raw.len() / 2]);
        let t = format!("%% @alpana v1\n%% {cut}\n%% @end\n");
        assert!(matches!(
            decode_block_text(&t),
            Err(LayoutError::BadDeflate | LayoutError::BadJson(_))
        ));
        // Valid deflate of non-JSON.
        let t = format!(
            "%% @alpana v1\n%% {}\n%% @end\n",
            STANDARD.encode(deflate(b"hello"))
        );
        assert!(matches!(
            decode_block_text(&t),
            Err(LayoutError::BadJson(_))
        ));
        // Valid JSON of the wrong shape.
        let t = format!(
            "%% @alpana v1\n%% {}\n%% @end\n",
            STANDARD.encode(deflate(b"[1,2]"))
        );
        assert!(matches!(
            decode_block_text(&t),
            Err(LayoutError::BadJson(_))
        ));
    }

    #[test]
    fn decompression_bomb_is_refused() {
        let big = vec![b' '; MAX_PAYLOAD_BYTES + 10];
        let t = format!(
            "%% @alpana v1\n%% {}\n%% @end\n",
            STANDARD.encode(deflate(&big))
        );
        assert_eq!(decode_block_text(&t), Err(LayoutError::TooLarge));
    }

    #[test]
    fn future_versions_are_ignored_with_warning() {
        let text = format!(
            "flowchart TD\n    a --> b\n\n{}",
            encode(&sample()).replace("v1", "v2")
        );
        let r = read_layout(&text);
        assert!(r.block.is_none());
        assert_eq!(
            r.warnings,
            vec![LayoutWarning::Decode(LayoutError::UnsupportedVersion(2))]
        );
        assert_eq!(r.body, "flowchart TD\n    a --> b\n");
        assert_eq!(migrate(1, json!({})), Ok(json!({})));
        assert_eq!(
            migrate(0, json!({})),
            Err(LayoutError::UnsupportedVersion(0))
        );
        assert_eq!(
            decode_block_text("%% @alpana v99999999999\n%% x\n%% @end\n"),
            Err(LayoutError::UnsupportedVersion(u32::MAX))
        );
    }

    #[test]
    fn split_basic() {
        let b = sample();
        let text = join(BODY, &b);
        assert_eq!(text, format!("{BODY}\n{}", encode(&b)));
        let (body, raw) = split_layout_block(&text);
        assert_eq!(body, BODY);
        let raw = raw.unwrap();
        assert!(raw.blank_line_before);
        assert_eq!(raw.span.end, text.len());
        assert_eq!(&text[raw.span.start..], encode(&b));
        assert!(raw.text.ends_with("%% @end"));
        assert_eq!(decode_block_text(raw.text).unwrap(), b);
    }

    #[test]
    fn split_without_blank_line_and_trailing_blank_lines() {
        let enc = encode(&sample());
        let text = format!("{BODY}{enc}\n\n");
        let (body, raw) = split_layout_block(&text);
        assert_eq!(body, BODY);
        let raw = raw.unwrap();
        assert!(!raw.blank_line_before);
        assert!(decode_block_text(raw.text).is_ok());
        // Unchanged document re-saves byte-identical.
        assert_eq!(rewrite(&text, &sample()), text);
    }

    #[test]
    fn block_not_last_is_absent() {
        let text = format!("{BODY}\n{}flowchart X\n", encode(&sample()));
        let r = split_layout_block_checked(&text);
        assert!(r.block.is_none());
        assert_eq!(r.body, text);
        assert_eq!(r.warnings, vec![LayoutWarning::NotLast]);
    }

    #[test]
    fn unterminated_and_malformed() {
        let t = "a --> b\n\n%% @alpana v1\n%% AAAA\n";
        let r = split_layout_block_checked(t);
        assert!(r.block.is_none());
        assert_eq!(r.warnings, vec![LayoutWarning::Unterminated]);
        let t = "a --> b\n\n%% @alpana v1\nstray\n%% @end\n";
        let r = split_layout_block_checked(t);
        assert!(r.block.is_none());
        assert_eq!(r.warnings, vec![LayoutWarning::Malformed]);
        let r = split_layout_block_checked("a --> b\n");
        assert!(r.block.is_none() && r.warnings.is_empty());
        let r = split_layout_block_checked("");
        assert!(r.block.is_none() && r.warnings.is_empty());
    }

    #[test]
    fn corrupt_block_is_a_warning_in_read_layout() {
        let t = "a --> b\n\n%% @alpana v1\n%% !!!\n%% @end\n";
        let r = read_layout(t);
        assert!(r.block.is_none() && r.raw.is_some());
        assert_eq!(
            r.warnings,
            vec![LayoutWarning::Decode(LayoutError::BadBase64)]
        );
        assert_eq!(r.body, "a --> b\n");
    }

    #[test]
    fn crlf_files() {
        let b = sample();
        let lf = join(BODY, &b);
        let crlf = lf.replace('\n', "\r\n");
        let (body, raw) = split_layout_block(&crlf);
        assert_eq!(body, BODY.replace('\n', "\r\n"));
        let raw = raw.unwrap();
        assert!(raw.blank_line_before);
        assert_eq!(decode_block_text(raw.text).unwrap(), b);
        // Joining onto a CRLF body yields all-CRLF text that splits back.
        let joined = join(body, &b);
        assert_eq!(joined, crlf);
        assert_eq!(hash_body(body), hash_body(BODY));
        let r = read_layout(&crlf);
        assert_eq!(r.hash_matches, Some(true));
        assert_eq!(rewrite(&crlf, &b), crlf);
        // Readable mode survives CRLF too.
        let readable = join_encoded(BODY, &encode_readable(&b), true).replace('\n', "\r\n");
        assert_eq!(read_layout(&readable).block, Some(b));
    }

    #[test]
    fn hash_is_stable_across_eol_bom_and_separator() {
        let h = hash_body(BODY);
        assert_eq!(h.len(), 64);
        assert!(h
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()));
        assert_eq!(h, hash_body(&BODY.replace('\n', "\r\n")));
        assert_eq!(h, hash_body(&format!("\u{FEFF}{BODY}")));
        assert_eq!(h, hash_body(BODY.trim_end()));
        assert_eq!(h, hash_body(&format!("{BODY}\n\n")));
        assert_ne!(h, hash_body("flowchart LR\n    n1 --> n2\n"));
        // Known SHA-256 of the empty string.
        assert_eq!(
            hash_body(""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn read_layout_detects_external_edits() {
        let text = join(BODY, &sample());
        let r = read_layout(&text);
        assert_eq!(r.hash_matches, Some(true));
        assert!(r.warnings.is_empty());
        let edited = text.replace("n1 --> n2", "n1 --> n3");
        let r = read_layout(&edited);
        assert_eq!(r.hash_matches, Some(false));
        assert!(r.block.is_some());
        assert_eq!(read_layout(BODY).hash_matches, None);
    }

    #[test]
    fn bom_text_keeps_bytes() {
        let body = format!("\u{FEFF}{BODY}");
        let text = join(&body, &sample());
        let (b, raw) = split_layout_block(&text);
        assert_eq!(b, body);
        assert!(raw.is_some());
        assert_eq!(read_layout(&text).hash_matches, Some(true));
    }

    #[test]
    fn rewrite_replaces_and_strips() {
        let mut b = sample();
        let text = join(BODY, &b);
        b.pos
            .insert("n3".into(), PosEntry::Rect([1.0, 2.0, 3.0, 4.0]));
        let new = rewrite(&text, &b);
        assert_ne!(new, text);
        assert!(new.starts_with(BODY));
        assert_eq!(new.matches("%% @alpana").count(), 1);
        assert_eq!(read_layout(&new).block, Some(b));
        assert_eq!(strip_layout_block(&new), BODY);
        assert_eq!(strip_layout_block(BODY), BODY);
        // Body without a trailing newline gets one.
        let text = rewrite("a --> b", &sample());
        assert!(text.starts_with("a --> b\n\n%% @alpana v1\n"));
        // Empty body.
        let text = rewrite("", &sample());
        assert_eq!(text, encode(&sample()));
        assert_eq!(split_layout_block(&text).0, "");
    }

    #[test]
    fn readable_block_resave_is_byte_identical() {
        let b = sample();
        let text = join_encoded(BODY, &encode_readable(&b), true);
        assert_eq!(rewrite(&text, &b), text);
    }

    #[test]
    fn key_helpers() {
        assert_eq!(ordinal_key("message", 3), "#message:3");
        assert_eq!(edge_key("a", "b", 1), "a\u{2192}b#1");
    }

    fn arb_rect() -> impl Strategy<Value = [f64; 4]> {
        proptest::array::uniform4(-1.0e6f64..1.0e6)
    }

    fn arb_extra() -> impl Strategy<Value = BTreeMap<String, Value>> {
        proptest::collection::btree_map(
            "x_[a-z]{1,6}",
            prop_oneof![
                any::<i32>().prop_map(|n| json!(n)),
                "[ -~]{0,8}".prop_map(|s| json!(s)),
                any::<bool>().prop_map(|b| json!(b)),
            ],
            0..3,
        )
    }

    fn arb_block() -> impl Strategy<Value = LayoutBlock> {
        let entry = prop_oneof![
            arb_rect().prop_map(PosEntry::Rect),
            (
                proptest::collection::vec(proptest::array::uniform2(-1.0e6f64..1.0e6), 0..5),
                proptest::option::of(0.0f64..1.0),
                arb_extra()
            )
                .prop_map(|(route, label_t, extra)| PosEntry::Edge(EdgeRoute {
                    route,
                    label_t,
                    extra
                })),
        ];
        (
            "[a-z]{0,10}",
            "[ -~]{0,20}",
            proptest::option::of((-1e5f64..1e5, -1e5f64..1e5, 0.1f64..10.0)),
            proptest::collection::vec(("[a-zA-Z0-9_#:\u{2192}]{1,12}", entry), 0..40),
            proptest::collection::vec("[a-z0-9]{1,6}", 0..5),
            proptest::collection::vec("[a-z0-9]{1,6}", 0..5),
            proptest::collection::vec("[a-z0-9]{1,6}", 0..5),
            arb_extra(),
        )
            .prop_map(|(kind, app, cam, pos, collapsed, locked, z, extra)| {
                let mut b = LayoutBlock::new(kind, app);
                b.camera = cam.map(|(x, y, zoom)| Camera { x, y, zoom });
                b.pos = pos.into_iter().collect();
                b.collapsed = collapsed;
                b.locked = locked;
                b.z = z;
                b.extra = extra;
                b.hash = hash_body("x");
                b
            })
    }

    fn arb_body() -> impl Strategy<Value = String> {
        proptest::collection::vec("[a-zA-Z0-9 >\\[\\](){}\"-]{0,24}", 0..8).prop_map(|ls| {
            let mut s = ls.join("\n");
            if !ls.is_empty() {
                s.push('\n');
            }
            s
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(128))]

        #[test]
        fn prop_roundtrip(b in arb_block()) {
            prop_assert_eq!(decode_block_text(&encode(&b)).unwrap(), b.clone());
            prop_assert_eq!(decode_block_text(&encode_readable(&b)).unwrap(), b);
        }

        #[test]
        fn prop_decode_never_panics(s in "\\PC{0,400}") {
            let _ = decode_block_text(&s);
            let _ = split_layout_block_checked(&s);
            let _ = read_layout(&s);
            let _ = hash_body(&s);
        }

        #[test]
        fn prop_decode_never_panics_with_header(payload in "[ -~\\n]{0,300}") {
            let t = format!("%% @alpana v1\n%% {}\n%% @end\n", payload.replace('\n', "\n%% "));
            let _ = decode_block_text(&t);
            let t = format!("body\n\n{t}");
            let _ = read_layout(&t);
        }

        #[test]
        fn prop_body_survives_append_and_remove(body in arb_body(), b in arb_block(), crlf in any::<bool>()) {
            let body = if crlf { body.replace('\n', "\r\n") } else { body };
            let joined = join(&body, &b);
            let (got, raw) = split_layout_block(&joined);
            prop_assert_eq!(got, body.as_str());
            prop_assert!(raw.is_some());
            prop_assert_eq!(strip_layout_block(&joined), body.as_str());
            prop_assert_eq!(read_layout(&joined).block, Some(b.clone()));
            // Replacing keeps the body, and an unchanged block is byte-identical.
            prop_assert_eq!(rewrite(&joined, &b), joined.clone());
            let mut b2 = b;
            b2.z.push("new".into());
            let again = rewrite(&joined, &b2);
            prop_assert_eq!(strip_layout_block(&again), body.as_str());
        }

        #[test]
        fn prop_hash_ignores_eol_and_bom(body in arb_body()) {
            let h = hash_body(&body);
            prop_assert_eq!(&h, &hash_body(&body.replace('\n', "\r\n")));
            prop_assert_eq!(&h, &hash_body(&format!("\u{FEFF}{body}")));
        }
    }
}
