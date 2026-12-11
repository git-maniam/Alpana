//! Lexical rules of the Kanban grammar (Mermaid 12.3, checked against the pinned `mmdc`).
//!
//! A node is `id[Title]`, a bare `id`, or `[Title]`, optionally followed (with no space) by
//! `@{ key: value, … }`. The delimiters are `[ ]`, `( )`, `(( ))` and `{{ }}`. A bare id is the
//! text up to the first of `( [ { ) } @`. A plain title is the text up to the first of `) ] ( }`,
//! so a title with one of those needs quotes (`["Fix (urgent)"]`), and a quoted title cannot hold
//! a `"`. The word `kanban` (any case) cannot start an id or a bare title, because the lexer reads
//! it as the header.

/// The priority values Mermaid knows; `Medium` has no stripe.
pub const PRIORITIES: [&str; 5] = ["Very High", "High", "Medium", "Low", "Very Low"];

/// The metadata keys the inspector edits.
pub const META_ASSIGNED: &str = "assigned";
/// Ticket key.
pub const META_TICKET: &str = "ticket";
/// Priority key.
pub const META_PRIORITY: &str = "priority";
/// A `label` entry overrides the title Mermaid draws.
pub const META_LABEL: &str = "label";

/// Words a generated id must avoid.
pub const RESERVED: &[&str] = &["kanban"];

/// The bracket pair of a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delim {
    /// `[Title]`.
    Square,
    /// `(Title)`.
    Round,
    /// `((Title))`.
    Circle,
    /// `{{Title}}`.
    Hex,
}

impl Delim {
    /// The opening text.
    pub fn open(self) -> &'static str {
        match self {
            Delim::Square => "[",
            Delim::Round => "(",
            Delim::Circle => "((",
            Delim::Hex => "{{",
        }
    }

    /// The closing text.
    pub fn close(self) -> &'static str {
        match self {
            Delim::Square => "]",
            Delim::Round => ")",
            Delim::Circle => "))",
            Delim::Hex => "}}",
        }
    }

    /// The delimiter that `s` starts with, and the length of its opening text.
    pub fn at(s: &str) -> Option<(Delim, usize)> {
        if s.starts_with("((") {
            Some((Delim::Circle, 2))
        } else if s.starts_with("{{") {
            Some((Delim::Hex, 2))
        } else if s.starts_with('(') {
            Some((Delim::Round, 1))
        } else if s.starts_with('[') {
            Some((Delim::Square, 1))
        } else {
            None
        }
    }
}

/// The length of the closing token at the start of `s` (`))`, `)`, `]` or `}}`), if any.
pub fn closer_len(s: &str) -> Option<usize> {
    if s.starts_with("))") || s.starts_with("}}") {
        Some(2)
    } else if s.starts_with([')', ']']) {
        Some(1)
    } else {
        None
    }
}

/// True for the characters that end a bare id.
pub fn ends_bare(c: char) -> bool {
    matches!(c, '(' | '[' | '{' | ')' | '}' | '@' | '\n' | '\r')
}

/// True when `s` starts with the word `kanban` in any case, followed by a non-word character.
pub fn starts_with_header_word(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() < 6 || !b[..6].eq_ignore_ascii_case(b"kanban") {
        return false;
    }
    match s[6..].chars().next() {
        None => true,
        Some(c) => !(c.is_alphanumeric() || c == '_'),
    }
}

/// True when `s` can be written as an id: not empty, trimmed, one line, none of `( [ { ) } @`,
/// no `%%`, no leading `:` and not starting with the word `kanban`.
pub fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.trim() == s
        && !s.chars().any(ends_bare)
        && !s.contains("%%")
        && !s.starts_with(':')
        && !starts_with_header_word(s)
}

/// Replace line breaks and tabs by spaces and trim.
pub fn single_line(s: &str) -> String {
    let flat: String = s
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    flat.trim().to_owned()
}

/// True when a title needs the quoted form `["…"]`.
pub fn needs_quote(title: &str) -> bool {
    title.starts_with('"') || title.contains([')', ']', '(', '}'])
}

/// True when `title` can be written: not empty, and not both quote-requiring and holding a `"`.
pub fn valid_title(title: &str) -> bool {
    !title.is_empty()
        && title.trim() == title
        && !title.contains(['\n', '\r'])
        && !(needs_quote(title) && title.contains('"'))
}

/// The text between the delimiters for `title`: plain, or quoted when needed. `None` for a title
/// that cannot be written ([`valid_title`]).
pub fn render_title(title: &str) -> Option<String> {
    if !valid_title(title) {
        None
    } else if needs_quote(title) {
        Some(format!("\"{title}\""))
    } else {
        Some(title.to_owned())
    }
}

/// True when a metadata value can be written without quotes and still reads back as the same
/// string (not a number, boolean or null, and nothing YAML would take as syntax).
fn plain_scalar(v: &str) -> bool {
    let Some(first) = v.chars().next() else {
        return false;
    };
    if !first.is_alphabetic() || v.ends_with(' ') {
        return false;
    }
    let lower = v.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "true" | "false" | "null" | "yes" | "no" | "on" | "off" | "y" | "n"
    ) {
        return false;
    }
    v.chars()
        .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '_' | '/' | '-'))
        && !v.contains("  ")
}

/// A metadata value as written by the canonical serializer: bare when that is safe, else in
/// single quotes.
pub fn scalar(v: &str) -> String {
    if plain_scalar(v) {
        v.to_owned()
    } else {
        format!("'{}'", v.replace('\'', "''"))
    }
}

/// A metadata key as written: bare when it is a plain word.
pub fn key_text(k: &str) -> String {
    if !k.is_empty() && k.chars().all(|c| c.is_alphanumeric() || c == '_') {
        k.to_owned()
    } else {
        format!("'{}'", k.replace('\'', "''"))
    }
}

/// `@{ key: value, … }` for `entries`; `None` when there are none.
pub fn render_meta(entries: &[(String, String)]) -> Option<String> {
    if entries.is_empty() {
        return None;
    }
    let body: Vec<String> = entries
        .iter()
        .map(|(k, v)| format!("{}: {}", key_text(k), scalar(v)))
        .collect();
    Some(format!("@{{ {} }}", body.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_titles() {
        for ok in ["a", "Ready for deploy", "id-3", "é"] {
            assert!(valid_id(ok), "{ok}");
        }
        for bad in ["", " a", "a ", "a[b", "kanban", "Kanban x", "%% c", ":x", "a@b", "a)"] {
            assert!(!valid_id(bad), "{bad}");
        }
        assert!(valid_id("kanbans"));
        assert_eq!(render_title("Fix it").as_deref(), Some("Fix it"));
        assert_eq!(render_title("Fix (it)").as_deref(), Some("\"Fix (it)\""));
        assert_eq!(render_title("\"x\" y"), None);
        assert_eq!(render_title("a \"q\" b").as_deref(), Some("a \"q\" b"));
        assert_eq!(render_title(""), None);
    }

    #[test]
    fn scalars_read_back_as_strings() {
        assert_eq!(scalar("knsv"), "knsv");
        assert_eq!(scalar("Very High"), "Very High");
        assert_eq!(scalar("MC-2037"), "MC-2037");
        assert_eq!(scalar("2037"), "'2037'");
        assert_eq!(scalar("true"), "'true'");
        assert_eq!(scalar("it's"), "'it''s'");
        assert_eq!(scalar("a, b"), "'a, b'");
        assert_eq!(
            render_meta(&[("ticket".into(), "MC-1".into()), ("priority".into(), "High".into())])
                .as_deref(),
            Some("@{ ticket: MC-1, priority: High }")
        );
    }

    #[test]
    fn delimiters() {
        assert_eq!(Delim::at("((x))"), Some((Delim::Circle, 2)));
        assert_eq!(Delim::at("(x)"), Some((Delim::Round, 1)));
        assert_eq!(Delim::at("{{x}}"), Some((Delim::Hex, 2)));
        assert_eq!(Delim::at("{x"), None);
        assert_eq!(closer_len("))x"), Some(2));
        assert_eq!(closer_len("]x"), Some(1));
        assert_eq!(closer_len("}x"), None);
    }
}
