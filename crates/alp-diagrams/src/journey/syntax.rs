//! Lexical rules of the User Journey grammar (Mermaid 12.3, checked against the pinned `mmdc`).
//!
//! Mermaid reads one statement per line:
//!
//! - `title <text>`: the text stops at `#` or `;`, and an empty one is an error;
//! - `section <name>`: the name stops at `#` and cannot hold `:` or `;`;
//! - `Task name: <score>: <actor>, <actor>`: the name cannot hold `:`, `#` or `;`. The data after
//!   the first colon is split at colons: piece one is the score (read as a JavaScript `Number`,
//!   so `0`, `7`, `3.5`, `-2` and even an empty text are accepted), piece two the actors split at
//!   commas, any further piece is ignored. A task needs no actors and no section;
//! - `accTitle: …`, `accDescr: …` and `accDescr { … }` for accessibility;
//! - `#` starts a comment anywhere on a line; `%%` only at the start of a line. A `;` outside a
//!   comment is an error.
//!
//! A line that starts with `title` or `section` followed by a blank is that statement, so a task
//! cannot be named like that.

/// The metadata of the grammar: the words a generated name must not start with.
const KEYWORD_WORDS: [&str; 2] = ["title", "section"];

/// What a statement line is, decided by its first word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// `title …`.
    Title,
    /// `section …`.
    Section,
    /// `accTitle: …` or `accDescr: …` on one line.
    AccLine,
    /// `accDescr { …`, closed by a `}`.
    AccBlock,
    /// Everything else: a task.
    Task,
}

/// The byte length of the keyword at the start of `s` when it is followed by a blank (or ends
/// the text), else `None`.
fn keyword_len(s: &str, kw: &str) -> Option<usize> {
    let rest = s.strip_prefix(kw)?;
    match rest.chars().next() {
        None => Some(kw.len()),
        Some(c) if c.is_whitespace() => Some(kw.len()),
        Some(_) => None,
    }
}

/// Classify a statement (the text after the indentation, without trailing blanks).
pub fn classify(s: &str) -> Class {
    if keyword_len(s, "title").is_some() {
        return Class::Title;
    }
    if keyword_len(s, "section").is_some() {
        return Class::Section;
    }
    for kw in ["accTitle", "accDescr"] {
        if let Some(rest) = s.strip_prefix(kw) {
            let rest = rest.trim_start();
            if rest.starts_with(':') {
                return Class::AccLine;
            }
            if kw == "accDescr" && rest.starts_with('{') {
                return Class::AccBlock;
            }
        }
    }
    Class::Task
}

/// The text after `keyword` in `s` (which `classify` said starts with it).
pub fn after_keyword<'a>(s: &'a str, keyword: &str) -> (&'a str, usize) {
    let rest = s.get(keyword.len()..).unwrap_or("");
    let trimmed = rest.trim_start();
    (trimmed, keyword.len() + (rest.len() - trimmed.len()))
}

/// Flatten line breaks to blanks and trim.
pub fn single_line(s: &str) -> String {
    s.split(['\n', '\r'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Why `name` cannot be a section or task name, or `None` when it can.
pub fn name_problem(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some("A name cannot be empty.");
    }
    if name.contains([':', '#', ';', '\n', '\r']) {
        return Some("A name cannot contain `:`, `#` or `;`.");
    }
    if name.starts_with("%%") {
        return Some("A name cannot start with `%%`.");
    }
    if KEYWORD_WORDS
        .iter()
        .any(|kw| keyword_len(name, kw).is_some())
        || name.starts_with("accTitle")
        || name.starts_with("accDescr")
    {
        return Some("Mermaid would read this name as a keyword (`title`, `section`, `acc…`).");
    }
    None
}

/// Why `title` cannot be a title, or `None`.
pub fn title_problem(title: &str) -> Option<&'static str> {
    if title.is_empty() {
        return Some("A title cannot be empty.");
    }
    if title.contains(['#', ';', '\n', '\r']) {
        return Some("A title cannot contain `#` or `;`.");
    }
    None
}

/// True when `name` can be written as an actor.
pub fn valid_actor(name: &str) -> bool {
    !name.is_empty() && !name.contains([',', ':', '#', ';', '\n', '\r'])
}

/// The actors of a comma separated list: trimmed, empty entries dropped.
pub fn split_actors(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The numeric value of a score text the way JavaScript's `Number(text)` reads it: an empty
/// text is 0. `None` for text Mermaid turns into `NaN` (and for forms such as hexadecimal that
/// are not read here).
pub fn score_value(raw: &str) -> Option<f64> {
    let t = raw.trim();
    if t.is_empty() {
        return Some(0.0);
    }
    if !t.chars().all(|c| c.is_ascii_digit() || "+-.eE".contains(c)) {
        return None;
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// The canonical text of a score: an integer without a fraction, else the shortest form.
pub fn format_score(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// The score the canvas shows and snaps from: the nearest integer of the value, 3 when it is
/// not a number.
pub fn display_score(raw: &str) -> f64 {
    score_value(raw).unwrap_or(3.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statements_are_classified_by_their_first_word() {
        assert_eq!(classify("title My day"), Class::Title);
        assert_eq!(classify("title"), Class::Title);
        assert_eq!(classify("titled: 3: Me"), Class::Task);
        assert_eq!(classify("section Go"), Class::Section);
        assert_eq!(classify("sectional: 3"), Class::Task);
        assert_eq!(classify("accTitle: x"), Class::AccLine);
        assert_eq!(classify("accDescr : x"), Class::AccLine);
        assert_eq!(classify("accDescr {"), Class::AccBlock);
        assert_eq!(classify("accTitleX: 3: Me"), Class::Task);
        assert_eq!(classify("Make tea: 5: Me"), Class::Task);
    }

    #[test]
    fn scores_read_like_javascript_numbers() {
        assert_eq!(score_value("5"), Some(5.0));
        assert_eq!(score_value(" 3.5 "), Some(3.5));
        assert_eq!(score_value("-2"), Some(-2.0));
        assert_eq!(score_value("+3"), Some(3.0));
        assert_eq!(score_value("1e1"), Some(10.0));
        assert_eq!(score_value(""), Some(0.0));
        assert_eq!(score_value("abc"), None);
        assert_eq!(score_value("inf"), None);
        assert_eq!(format_score(4.0), "4");
        assert_eq!(format_score(3.5), "3.5");
        assert_eq!(display_score("abc"), 3.0);
    }

    #[test]
    fn names_and_actors() {
        assert!(name_problem("Make tea").is_none());
        assert!(name_problem("Make: tea").is_some());
        assert!(name_problem("title page").is_some());
        assert!(name_problem("titles").is_none());
        assert!(name_problem("section 1").is_some());
        assert!(name_problem("").is_some());
        assert!(valid_actor("Me"));
        assert!(!valid_actor("A, B"));
        assert_eq!(split_actors(" Me ,, Cat"), ["Me", "Cat"]);
    }
}
