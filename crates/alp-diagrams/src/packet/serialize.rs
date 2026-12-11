//! The canonical Packet text (spec §10.2): the header as written, `title`, accessibility
//! statements, then one field per line in model order, each as written (`5`, `0-7`, `+8`) with a
//! double-quoted name. Four-space indent.

use super::model::Packet;
use alp_core::model::SerializeStyle;

/// Resolve the escapes of a string body (between the quotes), the way Mermaid's lexer does:
/// `\b \f \n \r \t \v \0` are control characters, any other `\c` is `c`.
pub fn decode_label(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut it = raw.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('b') => out.push('\u{8}'),
            Some('f') => out.push('\u{c}'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('v') => out.push('\u{b}'),
            Some('0') => out.push('\0'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// The double-quoted source text of a name; the inverse of [`decode_label`].
pub fn encode_label(label: &str) -> String {
    let mut out = String::with_capacity(label.len() + 2);
    out.push('"');
    for c in label.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\u{b}' => out.push_str("\\v"),
            '\0' => out.push_str("\\0"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// One field line without indentation: `0-7: "Name"`.
pub fn field_line(spec: &str, label: &str) -> String {
    format!("{spec}: {}", encode_label(label))
}

/// The canonical body of `m`.
pub fn serialize(m: &Packet, style: &SerializeStyle) -> String {
    let pad = " ".repeat(style.indent);
    let mut out = String::new();
    out.push_str(&m.header);
    out.push('\n');
    if let Some(t) = &m.title {
        out.push_str(&pad);
        out.push_str("title");
        if !t.text.is_empty() {
            out.push(' ');
            out.push_str(&t.text);
        }
        out.push('\n');
    }
    for a in &m.acc {
        for line in a.lines() {
            out.push_str(&pad);
            out.push_str(line.trim());
            out.push('\n');
        }
    }
    for f in &m.fields {
        out.push_str(&pad);
        out.push_str(&field_line(&f.spec_text(), &f.label));
        out.push('\n');
    }
    out
}
