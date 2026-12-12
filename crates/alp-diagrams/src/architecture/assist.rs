//! Code-tab help for icon codes (spec `docs/ENTERPRISE_HLD_SPEC.md` §11.1): completion inside the
//! parentheses of `service id(…)` and `group id(…)`, and a hover that names the icon.

use alp_core::{Completion, CompletionItem, HoverInfo};
use alp_icons::registry;
use std::ops::Range;

/// Longest list the popup gets.
const MAX_ITEMS: usize = 60;

/// Built-in icon names (no prefix).
const BUILTIN: [&str; 5] = ["cloud", "database", "disk", "internet", "server"];

fn is_code_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':' | '.')
}

/// The byte range of the icon code in the parentheses of a `service`/`group` statement on the
/// line that holds `at`, when `at` is inside or at the edge of it. An unclosed `(` runs to the end
/// of the code characters.
fn code_range(text: &str, at: usize) -> Option<Range<usize>> {
    let at = at.min(text.len());
    let start = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
    let line = &text[start..end];
    let trimmed = line.trim_start();
    let rest = trimmed
        .strip_prefix("service")
        .or_else(|| trimmed.strip_prefix("group"))?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let open = start + line.find('(')?;
    if at <= open {
        return None;
    }
    // The first `)` after the `(` closes it; the caret must be before it.
    let close = text[open..end].find(')').map(|i| open + i);
    if close.is_some_and(|c| at > c) {
        return None;
    }
    let from = open + 1;
    let mut to = from;
    for (i, c) in text[from..end].char_indices() {
        if !is_code_char(c) {
            break;
        }
        to = from + i + c.len_utf8();
    }
    (at >= from && at <= to.max(from)).then_some(from..to.max(at))
}

/// Rank `candidates` against `query`: 4 for a prefix of the code name, 3 for a substring of it, 2
/// for a substring of the display name, 1 for letters in order; `None` for no match.
fn score(query: &str, name: &str, display: &str) -> Option<u8> {
    if query.is_empty() {
        return Some(1);
    }
    let q = query.to_lowercase();
    let (n, d) = (name.to_lowercase(), display.to_lowercase());
    if n.starts_with(&q) {
        return Some(4);
    }
    if n.contains(&q) {
        return Some(3);
    }
    if d.contains(&q) {
        return Some(2);
    }
    let mut it = n.chars();
    q.chars().all(|c| it.any(|x| x == c)).then_some(1)
}

fn code_item(code: &str, score: u8) -> (u8, CompletionItem) {
    let detail = registry().meta(code).map_or_else(String::new, |m| {
        if m.category.is_empty() || m.category == m.name {
            m.name.clone()
        } else {
            format!("{} · {}", m.name, m.category)
        }
    });
    (
        score,
        CompletionItem {
            label: code.to_owned(),
            detail,
            insert: code.to_owned(),
            icon: Some(code.to_owned()),
        },
    )
}

/// Completions for the icon code at `cursor`.
pub fn complete(text: &str, cursor: usize) -> Option<Completion> {
    let range = code_range(text, cursor)?;
    let typed = &text[range.start..cursor.min(range.end).max(range.start)];
    let reg = registry();
    let mut scored: Vec<(u8, CompletionItem)> = Vec::new();
    match typed.split_once(':') {
        Some((prefix, rest)) => {
            for name in reg.names(prefix) {
                let code = format!("{prefix}:{name}");
                let display = reg.meta(&code).map_or("", |m| m.name.as_str());
                if let Some(s) = score(rest, &name, display) {
                    scored.push(code_item(&code, s));
                }
            }
        }
        None => {
            for p in reg.prefixes() {
                if p == "builtin" {
                    continue;
                }
                if p.starts_with(&typed.to_lowercase()) {
                    scored.push((
                        5,
                        CompletionItem {
                            label: format!("{p}:"),
                            detail: alp_icons::presets()
                                .iter()
                                .find(|x| x.prefix == p)
                                .map_or_else(|| "Icon pack".to_owned(), |x| x.name.clone()),
                            insert: format!("{p}:"),
                            icon: None,
                        },
                    ));
                }
            }
            for b in BUILTIN {
                if let Some(s) = score(typed, b, b).filter(|s| *s >= 3 || typed.is_empty()) {
                    scored.push((s + 1, CompletionItem {
                        label: b.to_owned(),
                        detail: "Built-in icon".to_owned(),
                        insert: b.to_owned(),
                        icon: Some(b.to_owned()),
                    }));
                }
            }
            // Two letters or more also search every vendor's codes ("ec2" finds the AWS one).
            if typed.chars().count() >= 2 {
                for p in reg.prefixes() {
                    if p == "builtin" {
                        continue;
                    }
                    for name in reg.names(p) {
                        let code = format!("{p}:{name}");
                        let display = reg.meta(&code).map_or("", |m| m.name.as_str());
                        if let Some(s) = score(typed, &name, display).filter(|s| *s >= 2) {
                            scored.push(code_item(&code, s));
                        }
                    }
                }
            }
        }
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.label.len().cmp(&b.1.label.len())).then(a.1.label.cmp(&b.1.label)));
    scored.truncate(MAX_ITEMS);
    let items: Vec<CompletionItem> = scored.into_iter().map(|(_, i)| i).collect();
    // Nothing to offer, or the one entry is exactly what is typed.
    if items.is_empty() || (items.len() == 1 && items[0].insert == typed) {
        return None;
    }
    Some(Completion { replace: range.start..range.end.max(cursor), items })
}

/// The hover of an icon code.
pub fn hover(text: &str, at: usize) -> Option<HoverInfo> {
    let range = code_range(text, at)?;
    let code = &text[range];
    if code.is_empty() {
        return None;
    }
    let reg = registry();
    let Some(r) = reg.resolve(code) else {
        return Some(HoverInfo {
            title: "Unknown icon".to_owned(),
            lines: vec![format!("`{code}` is not in a bundled icon pack; Mermaid draws a placeholder.")],
            icon: None,
        });
    };
    let mut lines = vec![r.code.clone()];
    let title = match reg.meta(&r.code) {
        Some(m) => {
            if !m.category.is_empty() && m.category != m.name {
                lines.push(format!("Category: {}", m.category));
            }
            if !m.set.is_empty() {
                lines.push(format!("Set: {}", m.set));
            }
            if !m.confidence.is_empty() {
                lines.push(format!("Name confidence: {}", m.confidence));
            }
            m.name.clone()
        }
        None => r.code.clone(),
    };
    if r.aliased {
        lines.push(format!("`{code}` is an older code; the preferred one is `{}`.", r.code));
    }
    Some(HoverInfo { title, lines, icon: Some(r.code) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at_end(src: &str) -> (String, usize) {
        let i = src.find('|').expect("caret");
        (src.replace('|', ""), i)
    }

    #[test]
    fn prefixes_are_offered_after_the_open_paren() {
        let (t, c) = at_end("architecture-beta\n    service a(|)[A]\n");
        let comp = complete(&t, c).expect("completion");
        let labels: Vec<&str> = comp.items.iter().map(|i| i.label.as_str()).collect();
        for p in ["aws:", "azure:", "gcp:", "shape:", "cloud"] {
            assert!(labels.contains(&p), "{p} in {labels:?}");
        }
        assert!(!labels.contains(&"builtin:"));
        assert_eq!(comp.replace, c..c);
    }

    #[test]
    fn codes_are_ranked_by_name_and_display_name() {
        let (t, c) = at_end("architecture-beta\n    service a(aws:ec2|)[A]\n");
        let comp = complete(&t, c).expect("completion");
        assert!(comp.items.iter().any(|i| i.label == "aws:arch-amazon-ec2"), "{:?}", comp.items.iter().map(|i| &i.label).collect::<Vec<_>>());
        let top = &comp.items[0];
        assert!(top.icon.is_some());
        assert!(!top.detail.is_empty());
        assert_eq!(comp.replace, c - "aws:ec2".len()..c);
    }

    #[test]
    fn a_bare_word_searches_every_vendor() {
        let (t, c) = at_end("architecture-beta\n    group g(lambda|)[G]\n");
        let comp = complete(&t, c).expect("completion");
        assert!(comp.items.iter().any(|i| i.label == "aws:arch-aws-lambda"));
    }

    #[test]
    fn nothing_outside_the_parentheses_or_on_other_statements() {
        for src in [
            "architecture-beta\n    service a(aws:ec2)[A|]\n",
            "architecture-beta\n    service a(aws:ec2)|\n",
            "architecture-beta\n    a:R -- L:b|\n",
            "architecture-beta\n    junction j|\n",
            "flowchart TD\n    A(|)\n",
        ] {
            let (t, c) = at_end(src);
            assert!(complete(&t, c).is_none(), "{src}");
        }
    }

    #[test]
    fn hover_names_the_icon() {
        let src = "architecture-beta\n    service a(aws:arch-amazon-ec2)[A]\n";
        let at = src.find("amazon-ec2").unwrap() + 3;
        let h = hover(src, at).expect("hover");
        assert_eq!(h.title, "Amazon EC2");
        assert_eq!(h.icon.as_deref(), Some("aws:arch-amazon-ec2"));
        assert!(h.lines.iter().any(|l| l.starts_with("Category")));
        let bad = "architecture-beta\n    service a(aws:nope)[A]\n";
        let h = hover(bad, bad.find("nope").unwrap()).expect("hover");
        assert_eq!(h.title, "Unknown icon");
        assert!(hover(src, src.find("[A]").unwrap()).is_none());
    }
}
