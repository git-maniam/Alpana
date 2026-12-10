//! In-place editing of the YAML inside a frontmatter block.
//!
//! `yaml-rust2` gives values but not source spans for scalars, so the structure needed for
//! editing comes from a small line-based scanner for **block mappings** (the style Mermaid
//! frontmatter is written in). It records, per `key: value` entry, the byte ranges of the key, the
//! inline value, and the lines the entry owns. Edits then touch only those ranges, so key order,
//! comments, quoting style, anchors and every other line stay byte-identical.
//!
//! Supported structure: nested block mappings with plain or quoted keys; values that are plain,
//! single- or double-quoted scalars, aliases, flow collections (also across lines), block scalars
//! (`|`, `>`) and block sequences (opaque, replaced as a whole). Anything else (complex `?` keys,
//! tab indentation, flow-style root) makes the scanner give up and the edit returns `None`.

use crate::diag::{Span, TextEdit};
use serde_json::{Map, Value};
use yaml_rust2::{Yaml, YamlLoader};

/// Deepest nesting accepted before the YAML is refused (spec §15.4).
const MAX_DEPTH: usize = 1000;

// ---- YAML -> JSON -------------------------------------------------------------------------

/// Refuse YAML whose nesting could overflow the stack in the (recursive) value conversion/drop.
fn depth_guard(text: &str) -> Result<(), String> {
    let mut flow = 0usize;
    for c in text.bytes() {
        match c {
            b'[' | b'{' => {
                flow += 1;
                if flow > MAX_DEPTH {
                    return Err("YAML is nested too deeply".into());
                }
            }
            b']' | b'}' => flow = flow.saturating_sub(1),
            _ => {}
        }
    }
    for line in text.lines() {
        let indent = line.len() - line.trim_start_matches(' ').len();
        if indent > MAX_DEPTH {
            return Err("YAML is nested too deeply".into());
        }
        // `- - - x`, `? ? ? x`: nesting without indentation.
        let mut rest = line.trim_start();
        let mut chain = 0usize;
        while let Some(r) = ["- ", "? ", ": "].iter().find_map(|m| rest.strip_prefix(m)) {
            chain += 1;
            rest = r.trim_start();
            if chain > MAX_DEPTH {
                return Err("YAML is nested too deeply".into());
            }
        }
    }
    Ok(())
}

fn yaml_key(y: &Yaml) -> String {
    match y {
        Yaml::String(s) | Yaml::Real(s) => s.clone(),
        Yaml::Integer(i) => i.to_string(),
        Yaml::Boolean(b) => b.to_string(),
        Yaml::Null => "null".into(),
        _ => String::new(),
    }
}

fn yaml_value(y: &Yaml, depth: usize) -> Value {
    if depth > MAX_DEPTH {
        return Value::Null;
    }
    match y {
        Yaml::Real(s) => {
            let v = match s.as_str() {
                ".inf" | ".Inf" | ".INF" | "+.inf" | "+.Inf" | "+.INF" | "-.inf" | "-.Inf"
                | "-.INF" | ".nan" | ".NaN" | ".NAN" => None,
                _ => s.parse::<f64>().ok(),
            };
            v.and_then(serde_json::Number::from_f64)
                .map_or_else(|| Value::String(s.clone()), Value::Number)
        }
        Yaml::Integer(i) => Value::from(*i),
        Yaml::String(s) => Value::String(s.clone()),
        Yaml::Boolean(b) => Value::Bool(*b),
        Yaml::Array(a) => Value::Array(a.iter().map(|v| yaml_value(v, depth + 1)).collect()),
        Yaml::Hash(h) => {
            let mut m = Map::new();
            for (k, v) in h {
                m.insert(yaml_key(k), yaml_value(v, depth + 1));
            }
            Value::Object(m)
        }
        Yaml::Alias(_) | Yaml::Null | Yaml::BadValue => Value::Null,
    }
}

/// Parse YAML text into JSON (first document; empty text is `null`). Never panics.
pub(super) fn yaml_to_value(text: &str) -> Result<Value, String> {
    depth_guard(text)?;
    match YamlLoader::load_from_str(text) {
        Ok(docs) => Ok(docs.first().map_or(Value::Null, |y| yaml_value(y, 0))),
        Err(e) => Err(e.to_string()),
    }
}

// ---- scanner ------------------------------------------------------------------------------

struct Line {
    start: usize,
    content_end: usize,
    next: usize,
    indent: usize,
}

/// How an inline value is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Style {
    Plain,
    Single,
    Double,
    Flow,
    Block,
    Alias,
}

/// An inline value (the part after `key:` and any anchor/tag).
#[derive(Debug, Clone)]
pub(super) struct Val {
    pub span: Span,
    pub style: Style,
}

/// One `key: value` entry of a block mapping.
#[derive(Debug, Clone)]
pub(super) struct Entry {
    pub key: String,
    pub key_span: Span,
    pub indent: usize,
    /// Start of the key's line.
    pub line_start: usize,
    /// Offset of the `:`.
    pub colon: usize,
    /// Anchor / tag run between the colon and the value.
    pub props: Option<Span>,
    pub value: Option<Val>,
    /// Nested block mapping, if the entry has one.
    pub children: Option<Block>,
    /// A block sequence (kept opaque) follows the key.
    pub seq: bool,
    /// End (exclusive of the line break) of the last line the entry occupies.
    pub end: usize,
    /// Start of the line after the entry.
    pub next_line: usize,
    next_li: usize,
}

impl Entry {
    /// Position right after `key:` and its anchor/tag, where an inline value would start.
    fn after_head(&self) -> usize {
        self.props.as_ref().map_or(self.colon + 1, |p| p.end)
    }
}

/// The entries of one block mapping, in source order.
#[derive(Debug, Clone)]
pub(super) struct Block {
    pub indent: usize,
    pub entries: Vec<Entry>,
}

impl Block {
    fn find(&self, key: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.key == key)
    }
}

/// A scanned YAML region.
pub(super) struct Scan<'a> {
    src: &'a str,
    region: Span,
    lines: Vec<Line>,
    pub block: Block,
}

fn skip_spaces(b: &[u8], mut p: usize, end: usize) -> usize {
    while p < end && (b[p] == b' ' || b[p] == b'\t') {
        p += 1;
    }
    p
}

fn token_end(b: &[u8], mut p: usize, end: usize) -> usize {
    while p < end && b[p] != b' ' && b[p] != b'\t' {
        p += 1;
    }
    p
}

impl<'a> Scan<'a> {
    /// Scan `src[region]`. `None` when the YAML uses structure this scanner does not handle.
    pub fn new(src: &'a str, region: Span) -> Option<Scan<'a>> {
        if region.end > src.len() || region.start > region.end {
            return None;
        }
        let mut lines = Vec::new();
        let mut pos = region.start;
        while pos < region.end {
            let nl = src[pos..region.end].find('\n');
            let (raw_end, next) = match nl {
                Some(i) => (pos + i, pos + i + 1),
                None => (region.end, region.end),
            };
            let mut ce = raw_end;
            if ce > pos && src.as_bytes()[ce - 1] == b'\r' {
                ce -= 1;
            }
            let indent = src.as_bytes()[pos..ce]
                .iter()
                .take_while(|&&c| c == b' ')
                .count();
            lines.push(Line {
                start: pos,
                content_end: ce,
                next,
                indent,
            });
            pos = next;
        }
        let mut scan = Scan {
            src,
            region,
            lines,
            block: Block {
                indent: 0,
                entries: Vec::new(),
            },
        };
        let first = (0..scan.lines.len()).find(|&i| scan.sig(i));
        if let Some(f) = first {
            let mut li = f;
            let indent = scan.lines[f].indent;
            let block = scan.block_at(&mut li, indent)?;
            // Everything must be consumed.
            while li < scan.lines.len() {
                if scan.sig(li) {
                    return None;
                }
                li += 1;
            }
            scan.block = block;
        }
        Some(scan)
    }

    /// Byte range of the scanned region.
    pub fn region(&self) -> Span {
        self.region.clone()
    }

    /// Indent step used by the document (distance between a key and its nested keys).
    pub fn step(&self) -> usize {
        self.block
            .entries
            .iter()
            .find_map(|e| {
                e.children
                    .as_ref()
                    .map(|c| c.indent.saturating_sub(e.indent).max(1))
            })
            .unwrap_or(2)
    }

    fn sig(&self, li: usize) -> bool {
        let l = &self.lines[li];
        let b = self.src.as_bytes();
        let p = skip_spaces(b, l.start + l.indent, l.content_end);
        p < l.content_end && b[p] != b'#'
    }

    fn is_seq_item(&self, li: usize) -> bool {
        let l = &self.lines[li];
        let rest = &self.src[l.start + l.indent..l.content_end];
        rest == "-" || rest.starts_with("- ")
    }

    fn line_of(&self, offset: usize, from: usize) -> Option<usize> {
        (from..self.lines.len()).find(|&i| offset < self.lines[i].next)
    }

    fn block_at(&self, li: &mut usize, indent: usize) -> Option<Block> {
        let mut entries = Vec::new();
        loop {
            while *li < self.lines.len() && !self.sig(*li) {
                *li += 1;
            }
            if *li >= self.lines.len() {
                break;
            }
            let l = &self.lines[*li];
            if l.indent < indent {
                break;
            }
            if l.indent > indent {
                return None;
            }
            let e = self.entry(*li)?;
            *li = e.next_li;
            entries.push(e);
        }
        Some(Block { indent, entries })
    }

    fn parse_key(&self, cs: usize, ce: usize) -> Option<(String, Span, usize)> {
        let b = self.src.as_bytes();
        match b[cs] {
            q @ (b'"' | b'\'') => {
                let close = self.find_quote_end(cs, q, ce)?;
                let raw = &self.src[cs..close];
                let key = if q == b'"' {
                    serde_json::from_str::<String>(raw)
                        .unwrap_or_else(|_| raw[1..raw.len() - 1].to_string())
                } else {
                    raw[1..raw.len() - 1].replace("''", "'")
                };
                let p = skip_spaces(b, close, ce);
                if p < ce && b[p] == b':' && (p + 1 == ce || b[p + 1] == b' ' || b[p + 1] == b'\t')
                {
                    Some((key, cs..close, p))
                } else {
                    None
                }
            }
            b'-' if cs + 1 == ce || b[cs + 1] == b' ' => None,
            b'?' | b'[' | b'{' | b'*' | b'&' | b'!' | b'|' | b'>' | b'%' | b'@' | b'`' | b'\t' => {
                None
            }
            _ => {
                let mut i = cs;
                while i < ce {
                    if b[i] == b':' && (i + 1 == ce || b[i + 1] == b' ' || b[i + 1] == b'\t') {
                        let key = self.src[cs..i].trim_end();
                        if key.is_empty() {
                            return None;
                        }
                        return Some((key.to_string(), cs..cs + key.len(), i));
                    }
                    if b[i] == b'#' && i > cs && (b[i - 1] == b' ' || b[i - 1] == b'\t') {
                        return None;
                    }
                    i += 1;
                }
                None
            }
        }
    }

    /// End (exclusive) of the quoted scalar that starts at `start`, searching up to `limit`.
    fn find_quote_end(&self, start: usize, q: u8, limit: usize) -> Option<usize> {
        let b = self.src.as_bytes();
        let mut i = start + 1;
        while i < limit {
            if q == b'"' && b[i] == b'\\' {
                i += 2;
                continue;
            }
            if b[i] == q {
                if q == b'\'' && i + 1 < limit && b[i + 1] == b'\'' {
                    i += 2;
                    continue;
                }
                return Some(i + 1);
            }
            i += 1;
        }
        None
    }

    fn entry(&self, li: usize) -> Option<Entry> {
        let src = self.src;
        let b = src.as_bytes();
        let line = &self.lines[li];
        let ind = line.indent;
        let cs = line.start + ind;
        let ce = line.content_end;
        let (key, key_span, colon) = self.parse_key(cs, ce)?;
        let mut p = skip_spaces(b, colon + 1, ce);
        let mut props: Option<Span> = None;
        while p < ce && (b[p] == b'&' || b[p] == b'!') {
            let e = token_end(b, p, ce);
            props = Some(props.map_or(p..e, |r| r.start..e));
            p = skip_spaces(b, e, ce);
        }
        let no_inline = p >= ce || b[p] == b'#';
        let mut entry = Entry {
            key,
            key_span,
            indent: ind,
            line_start: line.start,
            colon,
            props,
            value: None,
            children: None,
            seq: false,
            end: ce,
            next_line: line.next,
            next_li: li + 1,
        };
        if !no_inline {
            let (span, style, last) = self.parse_value(p, li, ind)?;
            entry.value = Some(Val { span, style });
            entry.end = self.lines[last].content_end;
            entry.next_line = self.lines[last].next;
            entry.next_li = last + 1;
            return Some(entry);
        }
        // No inline value: look for nested content.
        let mut sj = li + 1;
        while sj < self.lines.len() && !self.sig(sj) {
            sj += 1;
        }
        if sj >= self.lines.len() {
            return Some(entry);
        }
        let sl = &self.lines[sj];
        if sl.indent > ind && !self.is_seq_item(sj) {
            let mut j = sj;
            let block = self.block_at(&mut j, sl.indent)?;
            let last = block.entries.last()?;
            entry.end = last.end;
            entry.next_line = last.next_line;
            entry.next_li = last.next_li;
            entry.children = Some(block);
        } else if (sl.indent > ind) || (sl.indent == ind && self.is_seq_item(sj)) {
            let mut last_sig = sj;
            let mut j = sj;
            while j < self.lines.len() {
                if self.sig(j) {
                    let l = &self.lines[j];
                    if l.indent > ind || (l.indent == ind && self.is_seq_item(j)) {
                        last_sig = j;
                    } else {
                        break;
                    }
                }
                j += 1;
            }
            entry.seq = true;
            entry.end = self.lines[last_sig].content_end;
            entry.next_line = self.lines[last_sig].next;
            entry.next_li = last_sig + 1;
        }
        Some(entry)
    }

    /// Parse the inline value starting at `p` on line `li`. Returns span, style, last line index.
    fn parse_value(&self, p: usize, li: usize, ind: usize) -> Option<(Span, Style, usize)> {
        let b = self.src.as_bytes();
        let line = &self.lines[li];
        let ce = line.content_end;
        match b[p] {
            b'*' => Some((p..token_end(b, p, ce), Style::Alias, li)),
            q @ (b'"' | b'\'') => {
                let end = self.find_quote_end(p, q, self.region.end)?;
                let last = self.line_of(end - 1, li)?;
                Some((
                    p..end,
                    if q == b'"' {
                        Style::Double
                    } else {
                        Style::Single
                    },
                    last,
                ))
            }
            b'[' | b'{' => {
                let end = self.flow_end(p)?;
                let last = self.line_of(end - 1, li)?;
                Some((p..end, Style::Flow, last))
            }
            b'|' | b'>' => {
                let head_end = token_end(b, p, ce);
                let mut last = li;
                let mut j = li + 1;
                while j < self.lines.len() {
                    let l = &self.lines[j];
                    let blank = self.src[l.start..l.content_end].trim().is_empty();
                    if blank {
                        j += 1;
                        continue;
                    }
                    if l.indent > ind {
                        last = j;
                        j += 1;
                    } else {
                        break;
                    }
                }
                let end = if last == li {
                    head_end
                } else {
                    self.lines[last].content_end
                };
                Some((p..end, Style::Block, last))
            }
            _ => {
                let mut e = p;
                while e < ce {
                    if b[e] == b'#' && e > p && (b[e - 1] == b' ' || b[e - 1] == b'\t') {
                        break;
                    }
                    e += 1;
                }
                let mut end = p + self.src[p..e].trim_end().len();
                let mut last = li;
                let mut j = li + 1;
                while j < self.lines.len() {
                    let l = &self.lines[j];
                    let first = skip_spaces(b, l.start + l.indent, l.content_end);
                    if first >= l.content_end || b[first] == b'#' || l.indent <= ind {
                        break;
                    }
                    end = l.start
                        + l.indent
                        + self.src[l.start + l.indent..l.content_end].trim_end().len();
                    last = j;
                    j += 1;
                }
                Some((p..end, Style::Plain, last))
            }
        }
    }

    /// End offset (exclusive) of the flow collection starting at `p`.
    fn flow_end(&self, p: usize) -> Option<usize> {
        let b = self.src.as_bytes();
        let limit = self.region.end;
        let mut depth = 0usize;
        let mut i = p;
        let mut prev = b'[';
        while i < limit {
            let c = b[i];
            match c {
                b'[' | b'{' => {
                    depth += 1;
                    prev = c;
                }
                b']' | b'}' => {
                    depth = depth.saturating_sub(1);
                    prev = c;
                    if depth == 0 {
                        return Some(i + 1);
                    }
                }
                b'"' | b'\'' if matches!(prev, b'[' | b'{' | b',' | b':') => {
                    let end = self.find_quote_end(i, c, limit)?;
                    i = end;
                    prev = c;
                    continue;
                }
                b'#' if i > p && (b[i - 1] == b' ' || b[i - 1] == b'\t' || b[i - 1] == b'\n') => {
                    while i < limit && b[i] != b'\n' {
                        i += 1;
                    }
                    continue;
                }
                b' ' | b'\t' | b'\n' | b'\r' => {}
                _ => prev = c,
            }
            i += 1;
        }
        None
    }

    /// The chain of entries along `path` (as far as block mappings reach).
    fn chain(&self, path: &[&str]) -> Vec<&Entry> {
        let mut out = Vec::new();
        let mut block = Some(&self.block);
        for seg in path {
            match block.and_then(|b| b.find(seg)) {
                Some(e) => {
                    out.push(e);
                    block = e.children.as_ref();
                }
                None => break,
            }
        }
        out
    }

    /// Key span of the entry at `path`.
    pub fn key_span(&self, path: &[&str]) -> Option<Span> {
        let c = self.chain(path);
        (c.len() == path.len() && !c.is_empty()).then(|| c[c.len() - 1].key_span.clone())
    }

    /// The JSON value of an inline entry value, via the YAML parser.
    fn inline_json(&self, v: &Val) -> Option<Value> {
        if v.style == Style::Alias {
            return None;
        }
        yaml_to_value(&self.src[v.span.clone()]).ok()
    }
}

// ---- emitting -----------------------------------------------------------------------------

fn is_plain_safe(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    if !s
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ' '))
    {
        return false;
    }
    if s.ends_with(' ') || s.contains("  ") {
        return false;
    }
    !matches!(
        s.to_ascii_lowercase().as_str(),
        "true" | "false" | "null" | "yes" | "no" | "on" | "off" | "y" | "n"
    )
}

/// A YAML scalar for a JSON string, in the requested quoting style when possible.
fn string_text(s: &str, style: Option<Style>) -> String {
    let simple = !s.chars().any(|c| c.is_control());
    match style {
        Some(Style::Single) if simple => format!("'{}'", s.replace('\'', "''")),
        Some(Style::Double) => serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()),
        _ if is_plain_safe(s) => s.to_string(),
        _ => serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()),
    }
}

/// Inline (single-line) YAML for any value; non-empty objects are written as flow JSON, which
/// is valid YAML.
fn inline_text(v: &Value, style: Option<Style>) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => string_text(s, style),
        Value::Array(a)
            if a.iter()
                .all(|x| !matches!(x, Value::Array(_) | Value::Object(_))) =>
        {
            let items: Vec<String> = a.iter().map(|x| inline_text(x, None)).collect();
            format!("[{}]", items.join(", "))
        }
        other => serde_json::to_string(other).unwrap_or_else(|_| "null".into()),
    }
}

fn is_block_object(v: &Value) -> bool {
    matches!(v, Value::Object(m) if !m.is_empty())
}

/// Lines for `key: value` at `indent`, including the line breaks.
fn emit_entry(key: &str, v: &Value, indent: usize, step: usize, eol: &str, out: &mut String) {
    out.push_str(&" ".repeat(indent));
    out.push_str(&string_text(key, None));
    out.push(':');
    match v {
        Value::Object(m) if !m.is_empty() => {
            out.push_str(eol);
            for (k, c) in m {
                emit_entry(k, c, indent + step, step, eol, out);
            }
        }
        _ => {
            out.push(' ');
            out.push_str(&inline_text(v, None));
            out.push_str(eol);
        }
    }
}

/// YAML lines for a non-empty object's entries at `indent`.
pub(super) fn emit_entries(
    m: &Map<String, Value>,
    indent: usize,
    step: usize,
    eol: &str,
) -> String {
    let mut out = String::new();
    for (k, v) in m {
        emit_entry(k, v, indent, step, eol, &mut out);
    }
    out
}

// ---- planning edits -----------------------------------------------------------------------

fn nest(path: &[&str], value: &Value) -> Value {
    path.iter().rev().fold(value.clone(), |acc, k| {
        let mut m = Map::new();
        m.insert((*k).to_string(), acc);
        Value::Object(m)
    })
}

fn set_path(root: &mut Value, path: &[&str], value: &Value) {
    let mut cur = root;
    for k in path {
        if !cur.is_object() {
            *cur = Value::Object(Map::new());
        }
        let Value::Object(m) = cur else {
            unreachable!()
        };
        cur = m.entry((*k).to_string()).or_insert(Value::Null);
    }
    *cur = value.clone();
}

fn remove_path(root: &mut Value, path: &[&str]) -> bool {
    let Some((last, parents)) = path.split_last() else {
        return false;
    };
    let mut cur = root;
    for k in parents {
        match cur.get_mut(*k) {
            Some(n) => cur = n,
            None => return false,
        }
    }
    cur.as_object_mut()
        .is_some_and(|m| m.remove(*last).is_some())
}

fn edit(range: Span, new_text: impl Into<String>) -> TextEdit {
    TextEdit {
        range,
        new_text: new_text.into(),
    }
}

struct Planner<'a, 'b> {
    scan: &'b Scan<'a>,
    eol: &'b str,
    step: usize,
}

impl Planner<'_, '_> {
    /// Edits that make the entry's value equal `value`, changing as little as possible.
    fn set_entry(&self, e: &Entry, value: &Value, edits: &mut Vec<TextEdit>) -> Option<()> {
        // Object into an existing block mapping: merge key by key.
        if let (Some(block), Value::Object(m)) = (&e.children, value) {
            if !m.is_empty() {
                let mut new_keys = String::new();
                for (k, v) in m {
                    match block.find(k) {
                        Some(child) => self.set_entry(child, v, edits)?,
                        None => emit_entry(k, v, block.indent, self.step, self.eol, &mut new_keys),
                    }
                }
                for child in &block.entries {
                    if !m.contains_key(&child.key) {
                        edits.push(edit(child.line_start..child.next_line, ""));
                    }
                }
                if !new_keys.is_empty() {
                    edits.push(edit(e.next_line..e.next_line, new_keys));
                }
                return Some(());
            }
        }
        if let Some(v) = &e.value {
            if v.style != Style::Alias && self.scan.inline_json(v).as_ref() == Some(value) {
                return Some(());
            }
        }
        if is_block_object(value) {
            let Value::Object(m) = value else { return None };
            let child_indent = e
                .children
                .as_ref()
                .map_or(e.indent + self.step, |b| b.indent);
            let block_text = emit_entries(m, child_indent, self.step, self.eol);
            match (&e.value, e.children.is_some() || e.seq) {
                (Some(v), _) => {
                    // `key: inline` becomes `key:` plus a nested block after the entry.
                    edits.push(edit(e.after_head()..v.span.end, ""));
                    edits.push(edit(e.next_line..e.next_line, block_text));
                }
                (None, true) => edits.push(edit(self.body_start(e)..e.next_line, block_text)),
                (None, false) => edits.push(edit(e.next_line..e.next_line, block_text)),
            }
            return Some(());
        }
        let style = e.value.as_ref().map(|v| v.style);
        let text = inline_text(value, style);
        match &e.value {
            Some(v) => edits.push(edit(v.span.clone(), text)),
            None => {
                edits.push(edit(e.after_head()..e.after_head(), format!(" {text}")));
                if e.children.is_some() || e.seq {
                    edits.push(edit(self.body_start(e)..e.next_line, ""));
                }
            }
        }
        Some(())
    }

    /// Start of the first line after the key line (where nested content begins).
    fn body_start(&self, e: &Entry) -> usize {
        self.scan.src[e.line_start..]
            .find('\n')
            .map_or(e.next_line, |i| e.line_start + i + 1)
    }

    fn append_at_block(
        &self,
        block: &Block,
        parent: Option<&Entry>,
        key: &str,
        v: &Value,
    ) -> TextEdit {
        let (at, indent) = match (block.entries.last(), parent) {
            (Some(last), _) => (last.next_line, block.indent),
            (None, Some(p)) => (p.next_line, p.indent + self.step),
            (None, None) => (self.scan.region().end, 0),
        };
        let mut text = String::new();
        let src = self.scan.src;
        // Region not ending in a line break (only possible for a comment-only region).
        if at == self.scan.region().end
            && at > self.scan.region().start
            && !src[..at].ends_with('\n')
        {
            text.push_str(self.eol);
        }
        emit_entry(key, v, indent, self.step, self.eol, &mut text);
        edit(at..at, text)
    }
}

fn detect_eol(src: &str) -> &'static str {
    match src.find('\n') {
        Some(i) if i > 0 && src.as_bytes()[i - 1] == b'\r' => "\r\n",
        _ => "\n",
    }
}

/// Edits that set the YAML node at `path` (relative to the region root) to `value`.
pub(super) fn plan_set(
    src: &str,
    region: Span,
    path: &[&str],
    value: &Value,
) -> Option<Vec<TextEdit>> {
    if path.is_empty() {
        return None;
    }
    let scan = Scan::new(src, region)?;
    let planner = Planner {
        scan: &scan,
        eol: detect_eol(src),
        step: scan.step(),
    };
    let mut edits = Vec::new();
    let mut block = &scan.block;
    let mut parent: Option<&Entry> = None;
    for (i, seg) in path.iter().enumerate() {
        let rest = &path[i + 1..];
        let Some(entry) = block.find(seg) else {
            edits.push(planner.append_at_block(block, parent, seg, &nest(rest, value)));
            return Some(edits);
        };
        if rest.is_empty() {
            planner.set_entry(entry, value, &mut edits)?;
            return Some(edits);
        }
        match (&entry.children, &entry.value, entry.seq) {
            (Some(b), _, _) => {
                block = b;
                parent = Some(entry);
            }
            (None, None, false) => {
                // `key:` with nothing below: add the nested entries beneath it.
                let (first, tail) = rest.split_first()?;
                let at = entry.next_line;
                let mut text = String::new();
                emit_entry(
                    first,
                    &nest(tail, value),
                    entry.indent + planner.step,
                    planner.step,
                    planner.eol,
                    &mut text,
                );
                edits.push(edit(at..at, text));
                return Some(edits);
            }
            (None, Some(v), _) => {
                // Inline flow/scalar value: rewrite it as a whole.
                let mut cur = match scan.inline_json(v)? {
                    Value::Object(m) => Value::Object(m),
                    _ => Value::Object(Map::new()),
                };
                set_path(&mut cur, rest, value);
                planner.set_entry(entry, &cur, &mut edits)?;
                return Some(edits);
            }
            (None, None, true) => return None,
        }
    }
    None
}

/// Edits that remove the YAML node at `path`, pruning parents left without children.
pub(super) fn plan_remove(src: &str, region: Span, path: &[&str]) -> Option<Vec<TextEdit>> {
    if path.is_empty() {
        return None;
    }
    let scan = Scan::new(src, region)?;
    let planner = Planner {
        scan: &scan,
        eol: detect_eol(src),
        step: scan.step(),
    };
    let chain = scan.chain(path);
    if chain.len() == path.len() {
        // Walk up while the parent has no other children.
        let mut top = chain.len() - 1;
        while top > 0
            && chain[top - 1]
                .children
                .as_ref()
                .is_some_and(|b| b.entries.len() == 1)
        {
            top -= 1;
        }
        let e = chain[top];
        return Some(vec![edit(e.line_start..e.next_line, "")]);
    }
    // The path continues inside an inline flow value.
    let last = chain.last()?;
    let v = last.value.as_ref()?;
    let rest = &path[chain.len()..];
    let mut cur = scan.inline_json(v)?;
    if !remove_path(&mut cur, rest) {
        return None;
    }
    let mut edits = Vec::new();
    planner.set_entry(last, &cur, &mut edits)?;
    Some(edits)
}

/// Key span of the entry at `path`, if the scanner can find it.
pub(super) fn locate_key(src: &str, region: Span, path: &[&str]) -> Option<Span> {
    Scan::new(src, region)?.key_span(path)
}
