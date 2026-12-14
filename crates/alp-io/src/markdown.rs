//! Markdown container documents: find the Mermaid fences in a `.md` file, replace one block's
//! body without touching any other byte, and format a diagram as a Markdown fence.
//!
//! Fences follow CommonMark: three or more backticks or tildes, up to three spaces of indent,
//! a closing fence of the same character and at least the same length, and an unterminated fence
//! that runs to the end of the file. Fences inside other containers (block quotes, list items) are
//! not recognised. Fences of other languages are tracked so a `mermaid` fence quoted inside them
//! is not mistaken for a block.
//!
//! Offsets are byte offsets into the text as given. A leading BOM is skipped, never altered, and
//! `\r\n` line endings are handled without normalising the text.

use std::ops::Range;

/// One Mermaid fence. A block is identified by its ordinal in [`scan`]'s result (ADR-0021).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// From the start of the opening fence line to the end of the closing fence line, excluding
    /// its line terminator. For an unterminated fence, to the end of the text.
    pub range: Range<usize>,
    /// The info string, trimmed (for example `mermaid`).
    pub info: String,
    /// The diagram text: from the line after the opening fence to the start of the closing fence
    /// line (or the end of the text). Includes the final line terminator.
    pub body: Range<usize>,
}

struct Fence {
    ch: u8,
    len: usize,
}

/// Parses `line` (without terminator) as an opening fence. Returns the fence and the info string.
fn open_fence(line: &str) -> Option<(Fence, &str)> {
    let b = line.as_bytes();
    let indent = b.iter().take_while(|&&c| c == b' ').count();
    if indent > 3 {
        return None;
    }
    let ch = *b.get(indent)?;
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let len = b[indent..].iter().take_while(|&&c| c == ch).count();
    if len < 3 {
        return None;
    }
    let info = line[indent + len..].trim();
    if ch == b'`' && info.contains('`') {
        return None;
    }
    Some((Fence { ch, len }, info))
}

fn closes(line: &str, f: &Fence) -> bool {
    let b = line.as_bytes();
    let indent = b.iter().take_while(|&&c| c == b' ').count();
    if indent > 3 {
        return false;
    }
    let run = b[indent..].iter().take_while(|&&c| c == f.ch).count();
    run >= f.len && line[indent + run..].trim().is_empty()
}

fn is_mermaid(info: &str) -> bool {
    let word = info.split(|c: char| c.is_whitespace() || c == '{').next();
    matches!(word, Some(w) if w.eq_ignore_ascii_case("mermaid") || w.eq_ignore_ascii_case("mmd"))
}

/// Splits `text` into lines as `(start, end_without_terminator, next_start)`.
fn lines(text: &str) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
    let mut pos = if text.starts_with('\u{feff}') { 3 } else { 0 };
    std::iter::from_fn(move || {
        if pos >= text.len() {
            return None;
        }
        let start = pos;
        let (end, next) = match text[start..].find('\n') {
            Some(i) => (start + i, start + i + 1),
            None => (text.len(), text.len()),
        };
        pos = next;
        let end = if end > start && text.as_bytes()[end - 1] == b'\r' {
            end - 1
        } else {
            end
        };
        Some((start, end, next))
    })
}

/// Finds every Mermaid fence, in document order.
pub fn scan(text: &str) -> Vec<Block> {
    let mut blocks = Vec::new();
    // The open fence: (fence, line start, body start, info, is_mermaid).
    let mut open: Option<(Fence, usize, usize, &str, bool)> = None;
    for (start, end, next) in lines(text) {
        let line = &text[start..end];
        match open.take() {
            None => {
                if let Some((f, info)) = open_fence(line) {
                    open = Some((f, start, next, info, is_mermaid(info)));
                }
            }
            Some((f, ostart, body_start, info, mermaid)) => {
                if closes(line, &f) {
                    if mermaid {
                        blocks.push(Block {
                            range: ostart..end,
                            info: info.to_owned(),
                            body: body_start..start,
                        });
                    }
                } else {
                    open = Some((f, ostart, body_start, info, mermaid));
                }
            }
        }
    }
    if let Some((_, ostart, body_start, info, true)) = open {
        blocks.push(Block {
            range: ostart..text.len(),
            info: info.to_owned(),
            body: body_start..text.len(),
        });
    }
    blocks
}

fn to_lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// Replaces the body of `block` in `text` with `new_body`; every byte outside the body stays
/// identical. `new_body` may use `\n` or `\r\n`; it is converted to the block's own line ending
/// (CRLF when the opening fence line ends in `\r\n`), and a final line terminator is added to a
/// non-empty body of a terminated fence so the closing fence stays on its own line. A body equal
/// to the current one (ignoring line endings) leaves the text untouched.
///
/// The caller must pass a `block` found by [`scan`] on this same `text`. A `new_body` containing
/// a line that closes the fence would end the block early; Mermaid text never contains one.
pub fn replace_block(text: &str, block: &Block, new_body: &str) -> String {
    let old = &text[block.body.clone()];
    let crlf = text[block.range.start..block.body.start].ends_with("\r\n");
    // A closing fence line is never empty, so only an unterminated block has `body.end == range.end`.
    let terminated = block.body.end < block.range.end;
    let mut body = to_lf(new_body);
    if terminated && !body.is_empty() && !body.ends_with('\n') {
        body.push('\n');
    }
    if to_lf(old) == body {
        return text.to_owned();
    }
    if crlf {
        body = body.replace('\n', "\r\n");
    }
    if !body.is_empty() && !text[..block.body.start].ends_with('\n') {
        // The opening fence is the last line and has no terminator yet.
        body.insert_str(0, if crlf { "\r\n" } else { "\n" });
    }
    let mut out = String::with_capacity(text.len() + body.len());
    out.push_str(&text[..block.body.start]);
    out.push_str(&body);
    out.push_str(&text[block.body.end..]);
    out
}

/// Formats a diagram as a Markdown fence for Copy as Markdown and Export as Markdown. A
/// non-empty `title` becomes a `###` heading above the fence. The fence is longer than any
/// backtick run in the body, line endings are LF and the text ends with a newline.
pub fn export_block(body: &str, title: &str) -> String {
    let body = to_lf(body.strip_prefix('\u{feff}').unwrap_or(body));
    let longest = body
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or(0)
        .max(2);
    let fence = "`".repeat(longest + 1);
    let mut out = String::new();
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if !title.is_empty() {
        out.push_str(&format!("### {title}\n\n"));
    }
    out.push_str(&fence);
    out.push_str("mermaid\n");
    out.push_str(&body);
    if !body.is_empty() && !body.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&fence);
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bodies(text: &str) -> Vec<&str> {
        scan(text).iter().map(|b| &text[b.body.clone()]).collect()
    }

    #[test]
    fn backtick_and_tilde_fences() {
        let t = "# T\n\n```mermaid\nflowchart TD\n  A-->B\n```\n\n~~~mmd\nflowchart LR\n~~~\n";
        let blocks = scan(t);
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].info, "mermaid");
        assert_eq!(blocks[1].info, "mmd");
        assert_eq!(&t[blocks[0].body.clone()], "flowchart TD\n  A-->B\n");
        assert_eq!(
            &t[blocks[0].range.clone()],
            "```mermaid\nflowchart TD\n  A-->B\n```"
        );
        assert_eq!(&t[blocks[1].body.clone()], "flowchart LR\n");
    }

    #[test]
    fn other_languages_and_nested_mermaid_are_ignored() {
        let t = "```rust\nfn x() {}\n```\n\n````text\n```mermaid\nA-->B\n```\n````\n\n```mermaidish\nx\n```\n";
        assert!(scan(t).is_empty());
    }

    #[test]
    fn long_fences_and_longer_closers() {
        let t = "````mermaid\nA\n```\nstill body\n`````\nafter\n";
        assert_eq!(bodies(t), ["A\n```\nstill body\n"]);
        let t = "~~~~mermaid\nA\n~~~\n~~~~~~\n";
        assert_eq!(bodies(t), ["A\n~~~\n"]);
        // A tilde fence is not closed by backticks.
        assert_eq!(bodies("~~~mermaid\nA\n```\n~~~\n"), ["A\n```\n"]);
    }

    #[test]
    fn indentation_up_to_three_spaces() {
        let t = "   ```mermaid\nA\n  ```\n";
        assert_eq!(bodies(t), ["A\n"]);
        assert!(scan("    ```mermaid\nA\n```\n").is_empty());
        // A closer indented four spaces is body text.
        assert_eq!(bodies("```mermaid\nA\n    ```\n```\n"), ["A\n    ```\n"]);
    }

    #[test]
    fn unterminated_fence_runs_to_eof() {
        let t = "intro\n```mermaid\nA-->B\nC";
        let b = scan(t);
        assert_eq!(b.len(), 1);
        assert_eq!(&t[b[0].body.clone()], "A-->B\nC");
        assert_eq!(b[0].range.end, t.len());
        assert_eq!(bodies("```mermaid"), [""]);
    }

    #[test]
    fn info_string_variants() {
        assert_eq!(scan("```Mermaid\nA\n```").len(), 1);
        assert_eq!(scan("``` mermaid {theme: dark}\nA\n```").len(), 1);
        assert_eq!(
            scan("```mermaid title=x\nA\n```")[0].info,
            "mermaid title=x"
        );
        assert!(scan("```\nA\n```").is_empty());
        // A backtick fence's info string cannot contain a backtick (inline code).
        assert!(scan("```mermaid`x`\n").is_empty());
        // Closing fence may carry trailing spaces but no text.
        assert_eq!(bodies("```mermaid\nA\n```   \n"), ["A\n"]);
        assert_eq!(bodies("```mermaid\nA\n``` x\n```\n"), ["A\n``` x\n"]);
    }

    #[test]
    fn crlf_and_bom() {
        let t = "\u{feff}# T\r\n```mermaid\r\nA-->B\r\n```\r\nend\r\n";
        let b = scan(t);
        assert_eq!(b.len(), 1);
        assert_eq!(&t[b[0].body.clone()], "A-->B\r\n");
        assert_eq!(&t[b[0].range.clone()], "```mermaid\r\nA-->B\r\n```");
        // The fence on the very first line, after the BOM.
        let t = "\u{feff}```mermaid\nA\n```";
        assert_eq!(scan(t).len(), 1);
        assert_eq!(&t[scan(t)[0].body.clone()], "A\n");
    }

    #[test]
    fn replace_changes_only_the_body() {
        let t = "a\n```mermaid\nold\n```\nb\n~~~mmd\nx\n~~~\nc";
        let b = scan(t);
        let r = replace_block(t, &b[0], "new\nlines");
        assert_eq!(r, "a\n```mermaid\nnew\nlines\n```\nb\n~~~mmd\nx\n~~~\nc");
        let b2 = scan(&r);
        assert_eq!(b2.len(), 2);
        let r2 = replace_block(&r, &b2[1], "y\n");
        assert!(r2.ends_with("~~~mmd\ny\n~~~\nc"));
    }

    #[test]
    fn replace_keeps_crlf_and_is_idempotent() {
        let t = "\u{feff}x\r\n```mermaid\r\nold\r\n```\r\ny\r\n";
        let b = scan(t);
        let r = replace_block(t, &b[0], "A\nB\n");
        assert_eq!(r, "\u{feff}x\r\n```mermaid\r\nA\r\nB\r\n```\r\ny\r\n");
        assert_eq!(replace_block(t, &b[0], "old\n"), t);
        assert_eq!(replace_block(t, &b[0], "old"), t);
        assert_eq!(replace_block(&r, &scan(&r)[0], "A\r\nB"), r);
    }

    #[test]
    fn replace_edge_cases() {
        // Empty replacement leaves an empty fence.
        let t = "```mermaid\nold\n```\n";
        assert_eq!(replace_block(t, &scan(t)[0], ""), "```mermaid\n```\n");
        // Unterminated fence: no terminator is forced.
        let t = "```mermaid\nold";
        assert_eq!(replace_block(t, &scan(t)[0], "new"), "```mermaid\nnew");
        // Opening fence is the last line with no terminator.
        let t = "```mermaid";
        let r = replace_block(t, &scan(t)[0], "A");
        assert_eq!(r, "```mermaid\nA");
        assert_eq!(scan(&r).len(), 1);
    }

    #[test]
    fn export_wraps_and_escapes() {
        assert_eq!(export_block("A-->B", ""), "```mermaid\nA-->B\n```\n");
        assert_eq!(
            export_block("A\r\nB\n", " My  flow\n"),
            "### My flow\n\n```mermaid\nA\nB\n```\n"
        );
        let e = export_block("note ```x```\n", "");
        assert!(e.starts_with("````mermaid\n") && e.ends_with("\n````\n"));
        assert_eq!(bodies(&e), ["note ```x```\n"]);
        assert_eq!(bodies(&export_block("", "")), [""]);
    }
}
