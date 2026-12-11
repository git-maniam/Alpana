//! Attribute rows of an entity: `type name [PK, FK, UK] ["comment"]` (spec §12.7).
//!
//! The scanner follows the lexer of Mermaid's `block` state: a type is a letter-led word (or a
//! generic such as `List~int~`) with an optional `?`, followed by a name, optional keys and an
//! optional quoted comment.

use super::syntax::MAX_TEXT;
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::scan::Scanner;

/// One row of an entity's attribute table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    /// The type, with a trailing `?` when optional (`string?`, `varchar(255)`).
    pub ty: String,
    /// The name; it may start with `*`.
    pub name: String,
    /// `PK`, `FK`, `UK` in the order written (upper case).
    pub keys: Vec<String>,
    /// The comment without quotes.
    pub comment: Option<String>,
}

impl Attribute {
    /// The canonical line: `type name PK, FK "comment"`.
    pub fn text(&self) -> String {
        let mut s = format!("{} {}", self.ty, self.name);
        if !self.keys.is_empty() {
            s.push(' ');
            s.push_str(&self.keys.join(", "));
        }
        if let Some(c) = &self.comment {
            s.push_str(&format!(" \"{c}\""));
        }
        s
    }
}

fn is_attr_start(c: char) -> bool {
    c == '*' || c.is_ascii_alphabetic() || c == '_' || c >= '\u{c0}'
}

fn is_attr_char(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(c, '-' | '_' | '[' | ']' | '(' | ')' | '.' | ',' | '*')
        || c >= '\u{c0}'
}

fn is_key(word: &str) -> bool {
    ["PK", "FK", "UK"]
        .iter()
        .any(|k| word.eq_ignore_ascii_case(k))
}

/// An attribute word: a generic type such as `List~int~`, or the letter-led word of the lexer.
fn eat_word(sc: &mut Scanner<'_>) -> Option<Span> {
    let rest = sc.rest();
    let line = &rest[..rest.find(['\n', '\r']).unwrap_or(rest.len())];
    let first_ws = line.find(char::is_whitespace).unwrap_or(line.len());
    if let Some(t1) = line[..first_ws].find('~') {
        if let Some(t2) = line.rfind('~').filter(|t2| *t2 > t1) {
            let tail = line[t2 + 1..]
                .find(char::is_whitespace)
                .unwrap_or(line.len() - t2 - 1);
            return sc.eat(&rest[..t2 + 1 + tail]);
        }
    }
    let first = rest.chars().next().filter(|c| is_attr_start(*c))?;
    let n = first.len_utf8()
        + rest[first.len_utf8()..]
            .chars()
            .take_while(|c| is_attr_char(*c))
            .map(char::len_utf8)
            .sum::<usize>();
    sc.eat(&rest[..n])
}

/// Where an error points: the next character.
fn here(sc: &Scanner<'_>) -> Span {
    sc.pos()..sc.pos() + sc.rest().chars().next().map_or(0, char::len_utf8)
}

/// Scan one attribute (`type name [KEYS] ["comment"]`, all on one line). The error carries a
/// message and the span it points at.
pub fn eat_attribute(sc: &mut Scanner<'_>) -> Result<(Attribute, Span), (String, Span)> {
    let start = sc.pos();
    let ty_span = match eat_word(sc) {
        Some(s) if !is_key(sc.text(&s)) => s,
        _ => {
            return Err((
                "Expected an attribute type such as `string`.".into(),
                here(sc),
            ))
        }
    };
    let mut ty = sc.text(&ty_span).to_owned();
    if sc.eat("?").is_some() {
        ty.push('?');
    }
    sc.skip_spaces();
    let Some(name_span) = eat_word(sc) else {
        return Err((
            "Expected the attribute name after its type.".into(),
            here(sc),
        ));
    };
    let name = sc.text(&name_span).to_owned();
    let mut keys = Vec::new();
    let mut end = sc.pos();
    loop {
        sc.skip_spaces();
        let before = sc.clone();
        let key = sc
            .ident(|c| c.is_ascii_alphanumeric())
            .filter(|k| is_key(sc.text(k)));
        let Some(k) = key else {
            *sc = before;
            break;
        };
        keys.push(sc.text(&k).to_ascii_uppercase());
        end = sc.pos();
        sc.skip_spaces();
        if sc.eat(",").is_none() {
            break;
        }
    }
    sc.skip_spaces();
    let mut comment = None;
    if sc.rest().starts_with('"') {
        match sc.quoted() {
            Some((whole, inner)) if !sc.text(&whole).contains('\n') => {
                comment = Some(sc.text(&inner).to_owned());
                end = sc.pos();
            }
            _ => {
                return Err((
                    "This comment is not closed on its line.".into(),
                    here(sc),
                ))
            }
        }
    }
    if ty.len() + name.len() > MAX_TEXT {
        return Err(("This attribute is too long.".into(), start..end));
    }
    let attr = Attribute {
        ty,
        name,
        keys,
        comment,
    };
    Ok((attr, start..end))
}

/// Parse the attribute lines of the `attributes` property: one attribute per non-empty line.
pub fn parse_lines(text: &str) -> Result<Vec<Attribute>, String> {
    let mut out = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let mut sc = Scanner::new(line, 0);
        let (a, _) = eat_attribute(&mut sc).map_err(|(m, _)| format!("`{line}`: {m}"))?;
        sc.skip_spaces();
        if !sc.eof() {
            return Err(format!("`{line}`: unexpected text after the attribute."));
        }
        out.push(a);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(s: &str) -> Attribute {
        parse_lines(s).unwrap().remove(0)
    }

    #[test]
    fn type_grammar() {
        assert_eq!(one("string? middleName").ty, "string?");
        assert_eq!(one("varchar(255) name").ty, "varchar(255)");
        assert_eq!(one("string[] parts").ty, "string[]");
        assert_eq!(one("List~int~ xs").ty, "List~int~");
        assert_eq!(one("string *id").name, "*id");
        assert_eq!(one("héllo wörld").name, "wörld");
    }

    #[test]
    fn keys_and_comments() {
        let a = one("string k pk, fk \"a, b\"");
        assert_eq!(a.keys, ["PK", "FK"]);
        assert_eq!(a.comment.as_deref(), Some("a, b"));
        assert_eq!(a.text(), "string k PK, FK \"a, b\"");
        assert_eq!(one("int n UK").keys, ["UK"]);
        assert_eq!(one("int n \"c\"").comment.as_deref(), Some("c"));
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_lines("string").is_err());
        assert!(parse_lines("string a b").is_err());
        assert!(parse_lines("1 a").is_err());
        assert!(parse_lines("string a \"open").is_err());
        assert!(parse_lines("PK a").is_err());
    }
}
