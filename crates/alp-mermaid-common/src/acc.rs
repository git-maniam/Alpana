//! `accTitle` and `accDescr` statements kept as written, read and written as diagram text.
//!
//! A statement is `accTitle: text`, `accDescr: text` or the block form
//! `accDescr {` … `}` (lines separated by `\n`). Kinds that keep these statements verbatim use
//! [`get`] and [`set`] to expose them as the two diagram properties `accTitle` and `accDescr`.

/// The text of the last `kw` statement in `stmts` (`accTitle` or `accDescr`).
pub fn get(stmts: &[&str], kw: &str) -> Option<String> {
    stmts.iter().rev().find_map(|s| parse(s, kw))
}

fn parse(stmt: &str, kw: &str) -> Option<String> {
    let rest = stmt.trim_start().strip_prefix(kw)?;
    let rest = rest.trim_start();
    if let Some(block) = rest.strip_prefix('{') {
        let inner = block.rsplit_once('}').map_or(block, |(a, _)| a);
        let lines: Vec<&str> = inner.lines().map(str::trim).collect();
        return Some(lines.join("\n").trim_matches('\n').to_owned());
    }
    let rest = rest.strip_prefix(':')?;
    Some(rest.trim().to_owned())
}

/// The statement that says `text` for `kw`: one line, or the block form for `accDescr` text with
/// line breaks. `Err` carries the reason the text cannot be written.
pub fn statement(kw: &str, text: &str) -> Result<String, &'static str> {
    if text.contains('}') && kw == "accDescr" {
        return Err("A description cannot contain `}`.");
    }
    if text.contains('\n') {
        if kw != "accDescr" {
            return Err("A title is one line.");
        }
        let body: Vec<String> = text.lines().map(|l| format!("  {}", l.trim())).collect();
        return Ok(format!("accDescr {{\n{}\n}}", body.join("\n")));
    }
    if text.contains('#') && kw == "accTitle" || text.contains(';') {
        return Err("Mermaid reads `#` and `;` in these statements as the end of the text.");
    }
    Ok(format!("{kw}: {}", text.trim()))
}

/// Replace the `kw` statements in `stmts` with one that says `text` (none when `text` is blank).
/// The new statement takes the place of the first old one, or goes last.
pub fn set(stmts: &mut Vec<String>, kw: &str, text: &str) -> Result<(), &'static str> {
    let new = (!text.trim().is_empty())
        .then(|| statement(kw, text))
        .transpose()?;
    let is_kw = |s: &String| parse(s, kw).is_some();
    let at = stmts.iter().position(is_kw);
    stmts.retain(|s| !is_kw(s));
    if let Some(n) = new {
        stmts.insert(at.unwrap_or(stmts.len()).min(stmts.len()), n);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_forms() {
        assert_eq!(get(&["accTitle: Hi"], "accTitle").as_deref(), Some("Hi"));
        assert_eq!(
            get(&["accDescr {\n  a\n  b\n}"], "accDescr").as_deref(),
            Some("a\nb")
        );
        assert_eq!(get(&["accTitle: x"], "accDescr"), None);
    }

    #[test]
    fn writes_and_removes() {
        let mut v = vec!["accTitle: Old".to_owned(), "accDescr: d".to_owned()];
        set(&mut v, "accTitle", "New").unwrap();
        assert_eq!(v, ["accTitle: New", "accDescr: d"]);
        set(&mut v, "accDescr", "l1\nl2").unwrap();
        assert_eq!(v[1], "accDescr {\n  l1\n  l2\n}");
        set(&mut v, "accTitle", "  ").unwrap();
        assert_eq!(v.len(), 1);
        assert!(set(&mut v, "accTitle", "a\nb").is_err());
    }
}
