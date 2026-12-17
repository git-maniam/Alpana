//! Canonical HCL text in `tofu fmt` style (`docs/OPENTOFU.md` §8).
//!
//! Everything written here may come from an edited layout block, so names are validated and
//! strings escaped: stored data can never break out of the construct it is written into.

use alp_core::TofuValue;

/// Letters, digits, `_` and `-`, not starting with a digit or `-`.
pub fn is_identifier(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn is_number(s: &str) -> bool {
    let digits = s.strip_prefix('-').unwrap_or(s);
    let digits = match digits.split_once(['e', 'E']) {
        None => digits,
        Some((mantissa, exponent)) => {
            let power = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
            if power.is_empty() || !power.bytes().all(|c| c.is_ascii_digit()) {
                return false;
            }
            mantissa
        }
    };
    digits.starts_with(|c: char| c.is_ascii_digit())
        && digits.ends_with(|c: char| c.is_ascii_digit())
        && digits.matches('.').count() <= 1
        && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// `aws_vpc.main.id`, with optional `[0]` indexes.
pub(crate) fn is_traversal(s: &str) -> bool {
    s.split('.').all(|part| {
        let (name, index) = part
            .split_once('[')
            .map_or((part, None), |(n, i)| (n, Some(i)));
        let index_ok = index.is_none_or(|i| {
            i.strip_suffix(']')
                .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
        });
        is_identifier(name) && index_ok
    })
}

/// A quoted string.
pub fn quoted(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // A literal template opener is doubled.
            '$' | '%' if chars.peek() == Some(&'{') => {
                out.push(c);
                out.push(c);
            }
            // Controls, and invisible or bidirectional characters that could disguise code.
            '\u{0}'..='\u{1f}'
            | '\u{7f}'..='\u{9f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
            | '\u{feff}' => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

fn indented(text: &str, by: &str) -> String {
    text.replace('\n', &format!("\n{by}"))
}

/// A value as an expression; more than one line for objects.
pub fn value(v: &TofuValue) -> String {
    match v {
        TofuValue::String { value } => quoted(value),
        TofuValue::Bool { value } => value.to_string(),
        TofuValue::Number { value } if is_number(value) => value.clone(),
        TofuValue::Number { value } => quoted(value),
        TofuValue::Null => "null".to_owned(),
        TofuValue::Var { name } if is_identifier(name) => format!("var.{name}"),
        TofuValue::Var { name } => quoted(name),
        TofuValue::Ref { address, path } => {
            let full = if path.is_empty() {
                address.clone()
            } else {
                format!("{address}.{path}")
            };
            if is_traversal(&full) {
                full
            } else {
                quoted(&full)
            }
        }
        TofuValue::List { value: items } => {
            let items: Vec<String> = items.iter().map(value).collect();
            if items.iter().any(|i| i.contains('\n')) {
                let lines: String = items
                    .iter()
                    .map(|i| format!("  {},\n", indented(i, "  ")))
                    .collect();
                format!("[\n{lines}]")
            } else {
                format!("[{}]", items.join(", "))
            }
        }
        TofuValue::Object { value: members } => {
            if members.is_empty() {
                return "{}".to_owned();
            }
            let attrs: Vec<(String, String)> = members
                .iter()
                .map(|(k, v)| {
                    let key = if is_identifier(k) {
                        k.clone()
                    } else {
                        quoted(k)
                    };
                    (key, value(v))
                })
                .collect();
            let mut body = Body::new(1);
            body.attributes(&attrs);
            format!("{{\n{}}}", body.text)
        }
    }
}

/// The lines inside a pair of braces.
pub struct Body {
    depth: usize,
    /// The text so far, each line ended.
    pub text: String,
}

impl Body {
    pub fn new(depth: usize) -> Self {
        Self {
            depth,
            text: String::new(),
        }
    }

    fn pad(&self) -> String {
        "  ".repeat(self.depth)
    }

    /// Attribute lines. `=` is aligned across neighbouring single-line values; a value that opens
    /// a multiline literal is not padded and ends the group (`tofu fmt` 1.13).
    pub fn attributes(&mut self, attrs: &[(String, String)]) {
        let mut at = 0;
        while at < attrs.len() {
            let run = attrs[at..]
                .iter()
                .take_while(|(_, v)| !v.contains('\n'))
                .count();
            let width = attrs[at..at + run]
                .iter()
                .map(|(k, _)| k.chars().count())
                .max()
                .unwrap_or(0);
            for (k, v) in &attrs[at..at + run] {
                let line = format!("{}{k:<width$} = {v}\n", self.pad());
                self.text.push_str(&line);
            }
            at += run;
            if let Some((k, v)) = attrs.get(at) {
                let pad = self.pad();
                let line = format!("{pad}{k} = {}\n", indented(v, &pad));
                self.text.push_str(&line);
                at += 1;
            }
        }
    }

    pub fn comment(&mut self, text: &str) {
        let line = format!("{}# {text}\n", self.pad());
        self.text.push_str(&line);
    }

    /// A nested block, separated from what came before by one blank line.
    pub fn block(&mut self, header: &str, inner: &Body) {
        if !self.text.is_empty() {
            self.text.push('\n');
        }
        let pad = self.pad();
        self.text
            .push_str(&format!("{pad}{header} {{\n{}{pad}}}\n", inner.text));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    /// The layout `tofu fmt` 1.13 produced (`docs/opentofu/fmt-goldens/`), checked without
    /// `tofu` installed.
    #[test]
    fn alignment_and_escapes_match_the_tofu_fmt_golden() {
        let escaped = quoted("${v} %{ if x } \u{e9} \u{202e}");
        let mut body = Body::new(1);
        body.attributes(&pairs(&[
            ("a", "1"),
            ("bbbbbb", "2"),
            ("cc", "[\n  \"x\",\n]"),
            ("ddddddddd", "3"),
            ("e", "4"),
            ("ffff", "{ k = \"v\" }"),
            ("m", "{\n  k = 1\n}"),
            ("n", "5"),
            ("escaped", &escaped),
        ]));
        body.comment("note");
        body.attributes(&pairs(&[("o", "6")]));
        let mut inner = Body::new(2);
        inner.attributes(&pairs(&[("q", "1")]));
        body.block("blk", &inner);
        body.attributes(&pairs(&[("yy", "2")]));
        assert_eq!(
            format!("locals {{\n{}}}\n", body.text),
            include_str!("../../../docs/opentofu/fmt-goldens/alignment.out.tofu")
        );
    }
}
