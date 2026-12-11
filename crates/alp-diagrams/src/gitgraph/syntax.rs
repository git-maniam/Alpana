//! The lexical grammar of one GitGraph statement, checked against the pinned `mmdc` (Mermaid
//! 12.3, which parses GitGraph with a Langium grammar).
//!
//! Facts the oracle established: strings are `"…"` or `'…'` with no escapes and a bare id is a
//! syntax error; `key:` has no space before the colon and the value may follow immediately
//! (`id:"a"tag:"b"`); `type` words are upper case only; `order:` takes digits; a bare branch name
//! starts with a letter or `_`, continues with letters, digits and `_ - . /`, ends with a letter,
//! digit, `_` or `-`, and is not a keyword; `;` and `#` are not statement syntax; `%%` starts a
//! comment anywhere on a line.

use super::model::{Attr, Cmd, Kw, Name, COMMIT_TYPES};
use alp_mermaid_common::diag::{Diagnostic, Severity, Span};

/// Longest string or name the parser accepts.
pub const MAX_VALUE: usize = 4096;

/// Words that cannot be a bare branch name.
const RESERVED: [&str; 15] = [
    "gitGraph",
    "commit",
    "branch",
    "merge",
    "checkout",
    "switch",
    "cherry-pick",
    "title",
    "accDescr",
    "LR",
    "TB",
    "BT",
    "NORMAL",
    "REVERSE",
    "HIGHLIGHT",
];

/// True when `s` can be written as a branch name without quotes.
pub fn is_bare_name(s: &str) -> bool {
    let b = s.as_bytes();
    let (Some(first), Some(last)) = (b.first(), b.last()) else {
        return false;
    };
    (first.is_ascii_alphabetic() || *first == b'_')
        && (last.is_ascii_alphanumeric() || *last == b'_' || *last == b'-')
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.' | b'/'))
        && !RESERVED.contains(&s)
}

/// True when `s` can be written inside quotes (no line break, not both quote characters).
pub fn is_quotable(s: &str) -> bool {
    !s.contains(['\n', '\r']) && !(s.contains('"') && s.contains('\'')) && s.len() <= MAX_VALUE
}

/// A branch name as written: bare when possible, else quoted.
pub fn name_text(s: &str) -> String {
    if is_bare_name(s) {
        s.to_owned()
    } else {
        quoted(s, '"')
    }
}

/// `s` in quotes, switching quote character when `s` holds `q`.
pub fn quoted(s: &str, q: char) -> String {
    let q = super::model::fit_quote(s, q);
    format!("{q}{s}{q}")
}

/// The canonical text of one attribute.
pub fn attr_text(a: &Attr) -> String {
    match a.quote {
        Some(q) => format!("{}: {}", a.key, quoted(&a.value, q)),
        None => format!("{}: {}", a.key, a.value),
    }
}

/// A parsed statement line.
pub struct Parsed {
    /// The statement.
    pub cmd: Cmd,
    /// Where it ends (before blanks and a trailing comment).
    pub end: usize,
    /// The trailing `%%` comment, trimmed at the end.
    pub trail: Option<Span>,
}

fn err(span: Span, code: &'static str, msg: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Severity::Error, span, code, msg)
}

struct Lx<'a> {
    src: &'a str,
    pos: usize,
    end: usize,
}

impl<'a> Lx<'a> {
    fn rest(&self) -> &'a str {
        &self.src[self.pos..self.end]
    }

    fn skip_ws(&mut self) -> bool {
        let n = self
            .rest()
            .bytes()
            .take_while(|b| matches!(b, b' ' | b'\t'))
            .count();
        self.pos += n;
        n > 0
    }

    fn at_end(&self) -> bool {
        self.rest().is_empty() || self.rest().starts_with("%%")
    }

    /// A quoted string at the cursor: (text, whole span, quote).
    fn string(&mut self) -> Result<(String, Span, char), Diagnostic> {
        let start = self.pos;
        let q = self.rest().chars().next().unwrap_or(' ');
        let inner = &self.rest()[1..];
        let Some(close) = inner.find(q) else {
            return Err(err(
                start..start + 1,
                "unterminated-string",
                "This string has no closing quote.",
            ));
        };
        if close > MAX_VALUE {
            return Err(err(
                start..start + 1 + close,
                "string-too-long",
                "This string is too long.",
            ));
        }
        let text = inner[..close].to_owned();
        self.pos = start + close + 2;
        Ok((text, start..self.pos, q))
    }

    fn name(&mut self) -> Result<Name, Diagnostic> {
        let start = self.pos;
        if matches!(self.rest().chars().next(), Some('"' | '\'')) {
            let (text, span, _) = self.string()?;
            return Ok(Name { text, span });
        }
        let n = self
            .rest()
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'/'))
            .count();
        let text = &self.src[start..start + n];
        if !is_bare_name(text) {
            let at = if n == 0 { start..start + 1 } else { start..start + n };
            return Err(err(
                at,
                "bad-branch-name",
                "A branch name is quoted, or starts with a letter or `_`, uses letters, digits \
                 and `_ - . /`, ends with a letter, digit, `_` or `-`, and is not a keyword.",
            ));
        }
        self.pos += n;
        Ok(Name {
            text: text.to_owned(),
            span: start..self.pos,
        })
    }

    fn attr(&mut self, kw: Kw) -> Result<Attr, Diagnostic> {
        let start = self.pos;
        let n = self
            .rest()
            .bytes()
            .take_while(|b| b.is_ascii_lowercase())
            .count();
        let word = &self.src[start..start + n];
        let allowed = kw.attr_keys();
        let key = allowed.iter().copied().find(|k| *k == word);
        let colon = self.src.as_bytes().get(start + n) == Some(&b':') && start + n < self.end;
        let Some(key) = key.filter(|_| colon) else {
            let at = start..(start + n.max(1)).min(self.end);
            let list = if allowed.is_empty() {
                format!("`{}` takes no attributes", kw.word())
            } else {
                format!("`{}` takes {}", kw.word(), allowed.join(", "))
            };
            return Err(err(at, "bad-attribute", format!("Unexpected text; {list}.")));
        };
        self.pos = start + n + 1;
        self.skip_ws();
        let vstart = self.pos;
        match key {
            "type" => {
                let m = self
                    .rest()
                    .bytes()
                    .take_while(u8::is_ascii_alphabetic)
                    .count();
                let w = &self.src[vstart..vstart + m];
                if !COMMIT_TYPES.contains(&w) {
                    return Err(err(
                        vstart..(vstart + m.max(1)).min(self.end),
                        "bad-commit-type",
                        "The type is NORMAL, REVERSE or HIGHLIGHT.",
                    ));
                }
                self.pos += m;
                Ok(Attr {
                    key: "type",
                    value: w.to_owned(),
                    quote: None,
                    span: start..self.pos,
                    val_span: vstart..self.pos,
                })
            }
            "order" => {
                let m = self.rest().bytes().take_while(u8::is_ascii_digit).count();
                if m == 0 || m > 9 {
                    return Err(err(
                        vstart..(vstart + m.max(1)).min(self.end),
                        "bad-order",
                        "The order is a whole number.",
                    ));
                }
                self.pos += m;
                Ok(Attr {
                    key: "order",
                    value: self.src[vstart..self.pos].to_owned(),
                    quote: None,
                    span: start..self.pos,
                    val_span: vstart..self.pos,
                })
            }
            _ => {
                if !matches!(self.rest().chars().next(), Some('"' | '\'')) {
                    return Err(err(
                        vstart..(vstart + 1).min(self.end).max(vstart),
                        "bad-value",
                        "A value is a quoted string.",
                    ));
                }
                let (text, span, q) = self.string()?;
                Ok(Attr {
                    key,
                    value: text,
                    quote: Some(q),
                    span: start..span.end,
                    val_span: span,
                })
            }
        }
    }
}

/// Parse the statement whose first character is at `start` and which lies on one line ending at
/// `end` (exclusive, line break excluded). `None` when the line does not start with a statement
/// keyword; the caller decides what else it can be.
pub fn parse_cmd(src: &str, start: usize, end: usize) -> Option<Result<Parsed, Diagnostic>> {
    let n = src[start..end]
        .bytes()
        .take_while(|b| b.is_ascii_lowercase() || *b == b'-')
        .count();
    let kw = Kw::from_word(&src[start..start + n])?;
    let after = src.as_bytes().get(start + n).copied();
    if start + n < end && !matches!(after, Some(b' ' | b'\t')) && !src[start + n..end].starts_with("%%") {
        return None;
    }
    Some(parse_rest(src, start, end, kw, start + n))
}

fn parse_rest(src: &str, start: usize, end: usize, kw: Kw, from: usize) -> Result<Parsed, Diagnostic> {
    let mut lx = Lx { src, pos: from, end };
    let mut cmd = Cmd::new(kw);
    let mut stmt_end = from;
    let mut pending_gap = lx.skip_ws();
    if kw.has_name() {
        if lx.at_end() {
            return Err(err(
                start..from,
                "missing-name",
                format!("`{}` needs a branch name.", kw.word()),
            ));
        }
        let name = lx.name()?;
        stmt_end = name.span.end;
        cmd.name = Some(name);
        pending_gap = false;
    }
    loop {
        let gap = lx.skip_ws() || pending_gap;
        pending_gap = false;
        if lx.at_end() {
            break;
        }
        // A quoted value may be followed by the next attribute without a space.
        let glued = stmt_end == lx.pos && cmd.attrs.last().is_some_and(|a| a.quote.is_some());
        if !gap && !glued {
            let at = lx.pos..(lx.pos + 1).min(end);
            return Err(err(at, "bad-attribute", "Separate attributes with a space."));
        }
        let a = lx.attr(kw)?;
        stmt_end = a.span.end;
        cmd.attrs.push(a);
    }
    let trail = lx.rest().starts_with("%%").then(|| {
        let t = lx.rest().trim_end();
        lx.pos..lx.pos + t.len()
    });
    Ok(Parsed {
        cmd,
        end: stmt_end,
        trail,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Parsed, Diagnostic> {
        parse_cmd(line, 0, line.len()).expect("a statement keyword")
    }

    #[test]
    fn bare_names_follow_the_oracle() {
        for ok in ["a", "dev", "v1.0", "feature/x", "a-", "_a", "a--b", "id", "order", "main2"] {
            assert!(is_bare_name(ok), "{ok}");
        }
        for bad in ["1abc", "a.", "a/", "-a", "café", "merge", "LR", "NORMAL", "title", "", "a b"] {
            assert!(!is_bare_name(bad), "{bad}");
        }
        assert_eq!(name_text("feat/x y"), "\"feat/x y\"");
    }

    #[test]
    fn commit_attributes_in_any_order_and_glued() {
        let p = parse("commit id:\"a\"tag:\"t\" type:HIGHLIGHT %% hi").unwrap();
        assert_eq!(p.cmd.get("id"), Some("a"));
        assert_eq!(p.cmd.get("tag"), Some("t"));
        assert_eq!(p.cmd.get("type"), Some("HIGHLIGHT"));
        assert!(p.trail.is_some());
        let p = parse("commit id: 'it\"s'").unwrap();
        assert_eq!(p.cmd.get("id"), Some("it\"s"));
    }

    #[test]
    fn syntax_errors_the_oracle_reports() {
        for bad in [
            "commit foo",
            "commit id: A",
            "commit id : \"a\"",
            "commit type: normal",
            "commit id: \"a",
            "branch",
            "branch 1abc",
            "branch a order : 3",
            "branch a order: -1",
            "merge b msg: \"x\"",
            "cherry-pick id: \"a\" type: REVERSE",
            "checkout",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse("branch a order:3").is_ok());
        assert!(parse("branch \"a b\" order: 2").is_ok());
        assert!(parse("cherry-pick id:\"M\" parent:\"B\"").is_ok());
    }

    #[test]
    fn spans_are_exact() {
        let line = "merge dev id: \"M\"  %% x";
        let p = parse(line).unwrap();
        assert_eq!(&line[p.end..], "  %% x");
        let a = &p.cmd.attrs[0];
        assert_eq!(&line[a.span.clone()], "id: \"M\"");
        assert_eq!(&line[a.val_span.clone()], "\"M\"");
        assert_eq!(&line[p.cmd.name.as_ref().unwrap().span.clone()], "dev");
    }
}
