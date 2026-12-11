//! The words and value grammar of the Requirement diagram (Mermaid 12.3, checked against the
//! pinned `mmdc`).
//!
//! A bare value (name, `id`, `text`, `type`, `docref`) starts with an ASCII letter, digit or `_`,
//! may not contain `{ < > - = , :` or a line break, and may not start with a keyword as a whole
//! word (`test the system` fails, `tester` and `the test` pass). Anything else needs quotes, and a
//! quoted value is never empty. Every keyword is case-insensitive.

/// Longest accepted name or value, in bytes.
pub const MAX_VALUE: usize = 4096;

/// The six requirement block keywords, in the spelling the docs use.
pub const REQ_TYPES: [&str; 6] = [
    "requirement",
    "functionalRequirement",
    "interfaceRequirement",
    "performanceRequirement",
    "physicalRequirement",
    "designConstraint",
];

/// The seven relation words.
pub const RELS: [&str; 7] = [
    "contains", "copies", "derives", "satisfies", "verifies", "refines", "traces",
];

/// The risk levels.
pub const RISKS: [&str; 3] = ["low", "medium", "high"];

/// The verification methods.
pub const VERIFY: [&str; 4] = ["analysis", "demonstration", "inspection", "test"];

/// Words the lexer reserves: a bare value must not start with one of them.
const RESERVED: &[&str] = &[
    "requirementdiagram",
    "requirement",
    "functionalrequirement",
    "interfacerequirement",
    "performancerequirement",
    "physicalrequirement",
    "designconstraint",
    "element",
    "id",
    "text",
    "risk",
    "verifymethod",
    "type",
    "docref",
    "low",
    "medium",
    "high",
    "analysis",
    "demonstration",
    "inspection",
    "test",
    "contains",
    "copies",
    "derives",
    "satisfies",
    "verifies",
    "refines",
    "traces",
    "style",
    "class",
    "classdef",
    "title",
];

/// Words a generated id must avoid.
pub const RESERVED_IDS: &[&str] = RESERVED;

/// The canonical spelling of a requirement keyword, ignoring case.
pub fn canon_req_type(s: &str) -> Option<&'static str> {
    REQ_TYPES.iter().copied().find(|t| t.eq_ignore_ascii_case(s))
}

/// The canonical (lower-case) relation word, ignoring case.
pub fn canon_rel(s: &str) -> Option<&'static str> {
    RELS.iter().copied().find(|t| t.eq_ignore_ascii_case(s))
}

/// The canonical (lower-case) risk, ignoring case.
pub fn canon_risk(s: &str) -> Option<&'static str> {
    RISKS.iter().copied().find(|t| t.eq_ignore_ascii_case(s))
}

/// The canonical (lower-case) verification method, ignoring case.
pub fn canon_verify(s: &str) -> Option<&'static str> {
    VERIFY.iter().copied().find(|t| t.eq_ignore_ascii_case(s))
}

/// A field of a requirement or element block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// `id:` of a requirement.
    Id,
    /// `text:`.
    Text,
    /// `risk:`.
    Risk,
    /// `verifymethod:`.
    Verify,
    /// `type:` of an element.
    Type,
    /// `docref:` of an element.
    DocRef,
}

impl Key {
    /// The field named `word`, ignoring case.
    pub fn parse(word: &str) -> Option<Key> {
        Some(match word.to_ascii_lowercase().as_str() {
            "id" => Key::Id,
            "text" => Key::Text,
            "risk" => Key::Risk,
            "verifymethod" => Key::Verify,
            "type" => Key::Type,
            "docref" => Key::DocRef,
            _ => return None,
        })
    }

    /// The key as written by the serializer and used in property names.
    pub fn name(self) -> &'static str {
        match self {
            Key::Id => "id",
            Key::Text => "text",
            Key::Risk => "risk",
            Key::Verify => "verifymethod",
            Key::Type => "type",
            Key::DocRef => "docref",
        }
    }

    /// The fields of a requirement block in canonical order.
    pub const REQUIREMENT: [Key; 4] = [Key::Id, Key::Text, Key::Risk, Key::Verify];
    /// The fields of an element block in canonical order.
    pub const ELEMENT: [Key; 2] = [Key::Type, Key::DocRef];

    /// True for the keys that only take a fixed word.
    pub fn is_enum(self) -> bool {
        matches!(self, Key::Risk | Key::Verify)
    }
}

/// A diagram direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    /// Top to bottom.
    TB,
    /// Bottom to top.
    BT,
    /// Left to right.
    LR,
    /// Right to left.
    RL,
}

impl Dir {
    /// `TB`, `BT`, `LR` or `RL` in any case.
    pub fn parse(s: &str) -> Option<Dir> {
        match s.to_ascii_uppercase().as_str() {
            "TB" => Some(Dir::TB),
            "BT" => Some(Dir::BT),
            "LR" => Some(Dir::LR),
            "RL" => Some(Dir::RL),
            _ => None,
        }
    }

    /// The upper-case spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            Dir::TB => "TB",
            Dir::BT => "BT",
            Dir::LR => "LR",
            Dir::RL => "RL",
        }
    }
}

/// True for a character a bare value may not contain.
pub fn is_forbidden(c: char) -> bool {
    matches!(c, '\r' | '\n' | '{' | '<' | '>' | '-' | '=' | ',' | ':')
}

/// The first word of `s` (a run of ASCII letters, digits and `_`).
fn first_word(s: &str) -> &str {
    let n = s
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
        .count();
    &s[..n]
}

/// True when `s` can be written without quotes.
pub fn is_bare(s: &str) -> bool {
    let Some(c) = s.chars().next() else {
        return false;
    };
    s.len() <= MAX_VALUE
        && (c.is_ascii_alphanumeric() || c == '_')
        && s == s.trim()
        && !s.chars().any(is_forbidden)
        && !s.contains('"')
        && !RESERVED.iter().any(|r| r.eq_ignore_ascii_case(first_word(s)))
}

/// True when `s` can be written at all: not empty, within the limit and without a `"`.
pub fn is_writable(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_VALUE && !s.contains('"')
}

/// `s` as it is written: bare when the grammar allows it, quoted otherwise. Only call with a
/// writable value (see [`is_writable`]); a `"` is dropped.
pub fn write_value(s: &str) -> String {
    if is_bare(s) {
        s.to_owned()
    } else {
        format!("\"{}\"", s.replace('"', ""))
    }
}

/// Line breaks as `<br/>`, which a quoted value can hold on one line.
pub fn one_line(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\n', "<br/>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_values_follow_the_lexer() {
        for ok in ["r1", "my req", "the test", "tester", "test_1", "a.b", "1.1", "x test", "word doc"] {
            assert!(is_bare(ok), "{ok}");
        }
        for bad in [
            "", "test", "test the system", "id 1", "Low risk", "test.1", "a-b", "a:b", "a,b", "a<b",
            "é", "été", "#x", " a", "a ", "a\"b", "title",
        ] {
            assert!(!is_bare(bad), "{bad}");
        }
    }

    #[test]
    fn written_values_are_quoted_when_needed() {
        assert_eq!(write_value("r1"), "r1");
        assert_eq!(write_value("a-b"), "\"a-b\"");
        assert_eq!(write_value("test it"), "\"test it\"");
    }

    #[test]
    fn words_are_case_insensitive() {
        assert_eq!(canon_req_type("FUNCTIONALREQUIREMENT"), Some("functionalRequirement"));
        assert_eq!(canon_rel("Satisfies"), Some("satisfies"));
        assert_eq!(Key::parse("verifyMethod"), Some(Key::Verify));
        assert_eq!(Dir::parse("lr"), Some(Dir::LR));
        assert_eq!(Dir::parse("TD"), None);
    }
}
