//! Small scanners for the pieces of Class diagram statements: ids, generics, labels, relation
//! operators and generic display. They work on [`Scanner`] and return absolute spans.

use super::model::{End, Line};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::scan::Scanner;

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// True for a plain id the serializer may write without backticks.
pub fn is_plain_id(s: &str) -> bool {
    let mut sc = Scanner::new(s, 0);
    scan_plain(&mut sc).is_some() && sc.eof()
}

/// An id as written in code: plain, or inside backticks.
pub fn fmt_id(id: &str) -> String {
    if is_plain_id(id) {
        id.to_owned()
    } else {
        format!("`{id}`")
    }
}

/// True when `id` can be a class id at all (`fmt_id` round-trips).
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty() && !id.contains(['`', '\n', '\r']) && id == id.trim()
}

fn scan_plain(sc: &mut Scanner<'_>) -> Option<Span> {
    let start = sc.pos();
    loop {
        sc.ident(is_word);
        let mut chars = sc.rest().chars();
        let sep = chars.next().filter(|c| matches!(c, '-' | '.'));
        match (sep, chars.next()) {
            (Some(c), Some(n)) if is_word(n) && sc.pos() > start => {
                sc.eat(if c == '-' { "-" } else { "." });
            }
            _ => break,
        }
    }
    (sc.pos() > start).then(|| start..sc.pos())
}

/// A class or namespace id: `word`, `a-b`, `a.b` or `` `any text` ``. Returns the id (without
/// backticks) and its span (with them).
pub fn scan_id(sc: &mut Scanner<'_>) -> Option<(String, Span)> {
    if let Some(body) = sc.rest().strip_prefix('`') {
        let inner = body.find(['`', '\n'])?;
        if inner == 0 || !body[inner..].starts_with('`') {
            return None;
        }
        let id = body[..inner].to_owned();
        let start = sc.pos();
        sc.eat(&format!("`{id}`"))?;
        return Some((id, start..sc.pos()));
    }
    let span = scan_plain(sc)?;
    Some((sc.text(&span).to_owned(), span))
}

/// `~generic~` with Mermaid's nesting (`List~List~int~~`). Returns the raw inner text and the
/// span with the tildes. `None` when it is not closed on this line.
pub fn scan_generic(sc: &mut Scanner<'_>) -> Option<(String, Span)> {
    let rest = sc.rest();
    if !rest.starts_with('~') {
        return None;
    }
    let chars: Vec<(usize, char)> = rest.char_indices().collect();
    let mut depth = 0usize;
    for (k, &(i, c)) in chars.iter().enumerate() {
        if c == '\n' || c == '\r' {
            return None;
        }
        if c != '~' {
            continue;
        }
        let next = chars.get(k + 1).map(|&(_, n)| n);
        let opens = depth == 0 || next.is_some_and(|n| n.is_alphanumeric() || n == '_');
        if opens {
            depth += 1;
        } else {
            depth -= 1;
            if depth == 0 {
                let start = sc.pos();
                let inner = rest[1..i].to_owned();
                sc.eat(&rest[..=i])?;
                return Some((inner, start..sc.pos()));
            }
        }
    }
    None
}

/// `["label"]`. Returns the label and the span with brackets.
pub fn scan_label(sc: &mut Scanner<'_>) -> Option<(String, Span)> {
    let mut probe = sc.clone();
    let start = probe.pos();
    probe.eat("[")?;
    let (_, inner) = probe.quoted()?;
    let text = probe.text(&inner).to_owned();
    if text.contains('\n') {
        return None;
    }
    probe.eat("]")?;
    *sc = probe;
    Some((text, start..sc.pos()))
}

/// `"card"`. Returns the text and the span with quotes.
pub fn scan_card(sc: &mut Scanner<'_>) -> Option<(String, Span)> {
    let mut probe = sc.clone();
    let (whole, inner) = probe.quoted()?;
    let text = probe.text(&inner).to_owned();
    if text.contains('\n') {
        return None;
    }
    *sc = probe;
    Some((text, whole))
}

/// A relation operator: optional left end, `--` or `..`, optional right end. Returns the ends,
/// the line and the span of the whole operator.
pub fn scan_op(sc: &mut Scanner<'_>) -> Option<(End, Line, End, Span)> {
    let mut probe = sc.clone();
    let start = probe.pos();
    let rest = probe.rest();
    let left = if probe.eat("<|").is_some() {
        End::Inherit
    } else if probe.eat("*").is_some() {
        End::Compose
    } else if probe.eat("()").is_some() {
        End::Lollipop
    } else if probe.eat("<").is_some() {
        End::Depend
    } else if rest.starts_with("o--") || rest.starts_with("o..") {
        probe.eat("o");
        End::Aggregate
    } else {
        End::None
    };
    let line = if probe.eat("--").is_some() {
        Line::Solid
    } else if probe.eat("..").is_some() {
        Line::Dashed
    } else {
        return None;
    };
    let right = if probe.eat("|>").is_some() {
        End::Inherit
    } else if probe.eat(">").is_some() {
        End::Depend
    } else if probe.eat("*").is_some() {
        End::Compose
    } else if probe.eat("()").is_some() {
        End::Lollipop
    } else if probe.eat_keyword("o").is_some() {
        End::Aggregate
    } else {
        End::None
    };
    let span = start..probe.pos();
    *sc = probe;
    Some((left, line, right, span))
}

/// The operator text of a relation.
pub fn op_text(left: End, line: Line, right: End) -> String {
    format!("{}{}{}", left.left_text(), line.text(), right.right_text())
}

/// Member or label text as drawn: Mermaid's `~T~` generics become `<T>`.
pub fn generics_to_angle(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut depth = 0usize;
    for (k, &c) in chars.iter().enumerate() {
        if c != '~' {
            out.push(c);
            continue;
        }
        let next = chars.get(k + 1).copied();
        if depth == 0 || next.is_some_and(|n| n.is_alphanumeric() || n == '_') {
            depth += 1;
            out.push('<');
        } else {
            depth -= 1;
            out.push('>');
        }
    }
    // Unclosed generics stay readable: close them.
    out.extend(std::iter::repeat_n('>', depth));
    out
}

/// A member is a method when it has a closing parenthesis after the first character (Mermaid's
/// rule).
pub fn is_method(member: &str) -> bool {
    member.find(')').is_some_and(|i| i > 0)
}

/// `<<x>>` text of an annotation line, or `None`.
pub fn annotation_text(s: &str) -> Option<&str> {
    let t = s.trim();
    let inner = t.strip_prefix("<<")?.strip_suffix(">>")?;
    (!inner.contains(['<', '>'])).then_some(inner.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(s: &str) -> Option<(String, Span)> {
        scan_id(&mut Scanner::new(s, 0))
    }

    #[test]
    fn ids() {
        assert_eq!(id("Animal x").unwrap().0, "Animal");
        assert_eq!(id("a-b--c").unwrap().0, "a-b");
        assert_eq!(id("A.B..>").unwrap().0, "A.B");
        assert_eq!(id("`A B` x").unwrap(), ("A B".into(), 0..5));
        assert_eq!(id("A-->B").unwrap().0, "A");
        assert_eq!(id("été").unwrap().0, "été");
        assert!(id("``").is_none() && id("`x").is_none() && id("-a").is_none());
        assert!(is_plain_id("a.b") && !is_plain_id("a b") && !is_plain_id("a-"));
        assert_eq!(fmt_id("A B"), "`A B`");
    }

    #[test]
    fn generics_nest() {
        let g = |s: &str| scan_generic(&mut Scanner::new(s, 0)).map(|(t, sp)| (t, sp.end));
        assert_eq!(g("~T~ x"), Some(("T".into(), 3)));
        assert_eq!(g("~List~int~~ x"), Some(("List~int~".into(), 11)));
        assert_eq!(g("~K, V~"), Some(("K, V".into(), 6)));
        assert_eq!(g("~T"), None);
        assert_eq!(generics_to_angle("List~List~int~~"), "List<List<int>>");
        assert_eq!(generics_to_angle("Map~K,V~ m"), "Map<K,V> m");
        assert_eq!(generics_to_angle("a~b"), "a<b>");
    }

    #[test]
    fn operators() {
        let op = |s: &str| scan_op(&mut Scanner::new(s, 0)).map(|(l, ln, r, sp)| (l, ln, r, sp.end));
        assert_eq!(op("<|--"), Some((End::Inherit, Line::Solid, End::None, 4)));
        assert_eq!(op("..|>"), Some((End::None, Line::Dashed, End::Inherit, 4)));
        assert_eq!(op("<|--|>"), Some((End::Inherit, Line::Solid, End::Inherit, 6)));
        assert_eq!(op("o--o B"), Some((End::Aggregate, Line::Solid, End::Aggregate, 4)));
        assert_eq!(op("()--"), Some((End::Lollipop, Line::Solid, End::None, 4)));
        assert_eq!(op("--() bar"), Some((End::None, Line::Solid, End::Lollipop, 4)));
        assert_eq!(op("--order"), Some((End::None, Line::Solid, End::None, 2)));
        assert_eq!(op("-> x"), None);
        assert_eq!(op_text(End::Compose, Line::Dashed, End::Depend), "*..>");
    }

    #[test]
    fn labels_and_cards() {
        let mut sc = Scanner::new("[\"a b\"]:::c", 0);
        assert_eq!(scan_label(&mut sc), Some(("a b".into(), 0..7)));
        assert_eq!(scan_card(&mut Scanner::new("\"1..*\" x", 0)), Some(("1..*".into(), 0..6)));
        assert_eq!(scan_label(&mut Scanner::new("[x]", 0)), None);
        assert!(is_method("+a() int") && !is_method(")a") && !is_method("+x"));
        assert_eq!(annotation_text(" <<interface>> "), Some("interface"));
        assert_eq!(annotation_text("<<a>> b"), None);
    }
}
