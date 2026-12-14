//! Word completion for the Code tab, offered only on an explicit request (Option+Esc or
//! Ctrl+Space).
//!
//! [`word_completions`] is pure: it offers the diagram type's keywords plus the identifiers
//! already in the buffer that start with the word before the caret. It stays silent inside
//! `%%` comments, quoted strings and frontmatter, for prefixes shorter than two characters, and
//! never offers the word that was typed.

use alp_core::{Completion, CompletionItem};

/// Shortest prefix (in characters) that gets completions.
pub const MIN_PREFIX: usize = 2;
/// Most entries one popup lists.
pub const MAX_ITEMS: usize = 20;

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether `byte` lies inside the frontmatter block (`---` ... `---` at the top of the file).
fn in_frontmatter(text: &str, byte: usize) -> bool {
    let mut lines = text.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return false;
    };
    if first.trim_end() != "---" {
        return false;
    }
    let mut pos = first.len();
    if byte < pos {
        return true;
    }
    for line in lines {
        let end = pos + line.len();
        if line.trim_end() == "---" {
            // The closing line itself still belongs to the block.
            return byte < end || (byte == end && !line.ends_with('\n'));
        }
        if byte < end {
            return true;
        }
        pos = end;
    }
    // Unclosed frontmatter runs to the end of the buffer.
    true
}

/// Whether the caret at `byte` sits in a `%%` comment or an open double-quoted string of its line.
fn in_comment_or_string(text: &str, byte: usize) -> bool {
    let start = text[..byte].rfind('\n').map_or(0, |i| i + 1);
    let before = &text[start..byte];
    let mut quoted = false;
    let mut prev = '\0';
    for c in before.chars() {
        if c == '"' {
            quoted = !quoted;
        } else if c == '%' && prev == '%' && !quoted {
            return true;
        }
        prev = c;
    }
    quoted
}

/// Word completions for the caret at `cursor_byte` of `text`, or `None` when there is nothing
/// to offer. `keywords` are the diagram type's keywords; they are listed first, then the
/// identifiers of the buffer in order of first appearance, at most [`MAX_ITEMS`] in all.
pub fn word_completions(text: &str, cursor_byte: usize, keywords: &[&str]) -> Option<Completion> {
    let mut cursor = cursor_byte.min(text.len());
    while !text.is_char_boundary(cursor) {
        cursor -= 1;
    }
    let start = text[..cursor]
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_word(*c))
        .last()
        .map_or(cursor, |(i, _)| i);
    let prefix = &text[start..cursor];
    if prefix.chars().count() < MIN_PREFIX {
        return None;
    }
    if in_frontmatter(text, cursor) || in_comment_or_string(text, cursor) {
        return None;
    }
    let lower = prefix.to_lowercase();
    let matches = |w: &str| w != prefix && w.to_lowercase().starts_with(&lower);
    let mut items: Vec<CompletionItem> = Vec::new();
    let push = |label: &str, detail_key: &str, items: &mut Vec<CompletionItem>| {
        if items.len() < MAX_ITEMS && !items.iter().any(|i| i.label == label) {
            items.push(CompletionItem {
                label: label.to_owned(),
                detail: alp_i18n::tr(detail_key),
                insert: label.to_owned(),
                icon: None,
            });
        }
    };
    for k in keywords.iter().filter(|k| matches(k)) {
        push(k, "code-complete-keyword", &mut items);
    }
    for word in text.split(|c: char| !is_word(c)) {
        let w_start = word.as_ptr() as usize - text.as_ptr() as usize;
        if word.is_empty() || w_start == start || word.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if matches(word) {
            push(word, "code-complete-identifier", &mut items);
        }
    }
    (!items.is_empty()).then_some(Completion {
        replace: start..cursor,
        items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(c: &Completion) -> Vec<&str> {
        c.items.iter().map(|i| i.label.as_str()).collect()
    }

    #[test]
    fn offers_keywords_then_identifiers() {
        let text = "flowchart TD\n    Start --> Stage\n    sub";
        let c = word_completions(text, text.len(), &["subgraph", "style"]).unwrap();
        assert_eq!(labels(&c), ["subgraph"]);
        assert_eq!(c.replace, text.len() - 3..text.len());
        let text = "A[Start] --> B[Stage]\nSt";
        let c = word_completions(text, text.len(), &["style", "stroke"]).unwrap();
        assert_eq!(labels(&c), ["style", "stroke", "Start", "Stage"]);
        assert_eq!(c.items[0].insert, "style");
    }

    #[test]
    fn typed_word_is_never_offered() {
        let text = "Stage --> Stage2\nStage";
        let c = word_completions(text, text.len(), &["Stage"]).unwrap();
        assert_eq!(labels(&c), ["Stage2"]);
        let text = "Stage";
        assert!(word_completions(text, text.len(), &["Stage"]).is_none());
    }

    #[test]
    fn needs_two_characters() {
        let text = "Start\nS";
        assert!(word_completions(text, text.len(), &["subgraph"]).is_none());
        let text = "Start\n S";
        assert!(word_completions(text, text.len(), &["subgraph"]).is_none());
        let text = "Start\nSt";
        assert!(word_completions(text, text.len(), &[]).is_some());
    }

    #[test]
    fn silent_in_comments_strings_and_frontmatter() {
        let t = "graph TD\n%% sub";
        assert!(word_completions(t, t.len(), &["subgraph"]).is_none());
        let t = "graph TD\nA --> B %% sub";
        assert!(word_completions(t, t.len(), &["subgraph"]).is_none());
        let t = "graph TD\nA[\"sub";
        assert!(word_completions(t, t.len(), &["subgraph"]).is_none());
        let t = "---\ntitle: sub";
        assert!(word_completions(t, t.len(), &["subgraph"]).is_none());
        // After the frontmatter closes, and after a closed string, it works again.
        let t = "---\ntitle: x\n---\ngraph TD\nsub";
        assert!(word_completions(t, t.len(), &["subgraph"]).is_some());
        let t = "graph TD\nA[\"x\"] --> sub";
        assert!(word_completions(t, t.len(), &["subgraph"]).is_some());
    }

    #[test]
    fn at_most_twenty_items_keywords_first() {
        let mut text = String::new();
        for i in 0..40 {
            text.push_str(&format!("node{i:02} "));
        }
        text.push_str("\nno");
        let c = word_completions(&text, text.len(), &["note"]).unwrap();
        assert_eq!(c.items.len(), MAX_ITEMS);
        assert_eq!(c.items[0].label, "note");
        assert_eq!(c.items[1].label, "node00");
    }

    #[test]
    fn deduplicates_and_ignores_numbers() {
        let text = "ab1 ab1 ab12\nab";
        let c = word_completions(text, text.len(), &["ab1"]).unwrap();
        assert_eq!(labels(&c), ["ab1", "ab12"]);
    }

    #[test]
    fn caret_in_the_middle_of_a_word_uses_the_text_before_it() {
        let text = "Stage\nStrange";
        let c = word_completions(text, 8, &[]).unwrap();
        assert_eq!(c.replace, 6..8);
        assert_eq!(labels(&c), ["Stage"]);
    }
}
