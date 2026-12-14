//! Markdown container documents: scan, replace and export over handwritten files and random
//! documents.

use alp_io::markdown::{export_block, replace_block, scan};
use proptest::prelude::*;
use std::fs;
use std::path::Path;

fn data(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name);
    String::from_utf8(fs::read(p).unwrap()).unwrap()
}

#[test]
fn readme_has_two_blocks() {
    let t = data("readme.md");
    let b = scan(&t);
    assert_eq!(b.len(), 2);
    assert!(t[b[0].body.clone()].starts_with("flowchart TD\n"));
    assert!(t[b[1].body.clone()].starts_with("sequenceDiagram\n"));
}

#[test]
fn windows_file_with_bom_and_long_fence() {
    let t = data("windows_bom.md");
    let b = scan(&t);
    assert_eq!(b.len(), 2);
    assert!(t[b[0].body.clone()].starts_with("stateDiagram-v2\r\n"));
    assert!(t[b[1].body.clone()].ends_with("still body\r\n"));
    let r = replace_block(&t, &b[0], "flowchart TD\n    X --> Y");
    assert!(r.contains("```mermaid\r\nflowchart TD\r\n    X --> Y\r\n```\r\n"));
    assert!(r.starts_with('\u{feff}'));
    assert_eq!(scan(&r).len(), 2);
}

#[test]
fn quoted_fences_skipped_unterminated_found() {
    let t = data("quoted_and_unterminated.md");
    let b = scan(&t);
    assert_eq!(b.len(), 2, "{b:#?}");
    assert!(t[b[0].body.clone()].contains("not a block"));
    assert!(t[b[1].body.clone()].starts_with("pie title Pets"));
    assert_eq!(b[1].range.end, t.len());
}

#[test]
fn every_file_round_trips_through_replace() {
    for name in ["readme.md", "windows_bom.md", "quoted_and_unterminated.md"] {
        let t = data(name);
        let blocks = scan(&t);
        for (i, b) in blocks.iter().enumerate() {
            // Replacing a block with its own body changes nothing.
            assert_eq!(replace_block(&t, b, &t[b.body.clone()]), t, "{name} #{i}");
        }
    }
}

#[test]
fn export_then_scan_recovers_the_diagram() {
    let src = "flowchart TD\n    A --> B\n";
    let md = export_block(src, "Title");
    let b = scan(&md);
    assert_eq!(b.len(), 1);
    assert_eq!(&md[b[0].body.clone()], src);
}

#[derive(Debug, Clone)]
struct Seg {
    mermaid: bool,
    ch: char,
    len: usize,
    indent: usize,
    closer_extra: usize,
    body: Vec<String>,
}

fn seg() -> impl Strategy<Value = Seg> {
    (
        any::<bool>(),
        prop_oneof![Just('`'), Just('~')],
        3usize..6,
        0usize..4,
        0usize..3,
        prop::collection::vec("[a-zA-Z0-9 >\\[\\]:-]{0,12}", 0..4),
    )
        .prop_map(|(mermaid, ch, len, indent, closer_extra, body)| Seg {
            mermaid,
            ch,
            len,
            indent,
            closer_extra,
            body,
        })
}

/// Builds a document from segments separated by prose; the last segment may be unterminated.
fn build(segs: &[Seg], eol: &str, bom: bool, unterminated: bool) -> String {
    let mut s = String::new();
    if bom {
        s.push('\u{feff}');
    }
    for (i, g) in segs.iter().enumerate() {
        s.push_str(&format!("prose {i}{eol}{eol}"));
        let fence = g.ch.to_string().repeat(g.len);
        let pad = " ".repeat(g.indent);
        let info = if g.mermaid { "mermaid" } else { "text" };
        s.push_str(&format!("{pad}{fence}{info}{eol}"));
        for l in &g.body {
            s.push_str(&format!("{l}{eol}"));
        }
        if !(unterminated && i + 1 == segs.len()) {
            let close = g.ch.to_string().repeat(g.len + g.closer_extra);
            s.push_str(&format!("{pad}{close}{eol}"));
        }
    }
    s.push_str("tail\n");
    s
}

proptest! {
    #[test]
    fn replace_touches_only_the_body(
        segs in prop::collection::vec(seg(), 1..5),
        crlf in any::<bool>(),
        bom in any::<bool>(),
        unterminated in any::<bool>(),
        new_body in "[a-zA-Z0-9 >\\n\\[\\]:-]{0,40}",
        pick in any::<prop::sample::Index>(),
    ) {
        let eol = if crlf { "\r\n" } else { "\n" };
        let text = build(&segs, eol, bom, unterminated);
        let blocks = scan(&text);
        let expected = segs.iter().filter(|g| g.mermaid).count();
        prop_assert_eq!(blocks.len(), expected);
        if blocks.is_empty() {
            return Ok(());
        }
        let b = &blocks[pick.index(blocks.len())];
        let out = replace_block(&text, b, &new_body);
        prop_assert_eq!(&out[..b.body.start], &text[..b.body.start]);
        let tail_len = text.len() - b.body.end;
        prop_assert_eq!(&out[out.len() - tail_len..], &text[b.body.end..]);
        let after = scan(&out);
        prop_assert_eq!(after.len(), blocks.len());
        // The other blocks keep their bodies.
        let idx = blocks.iter().position(|x| x == b).unwrap();
        for (i, (x, y)) in blocks.iter().zip(&after).enumerate() {
            if i != idx {
                prop_assert_eq!(&text[x.body.clone()], &out[y.body.clone()]);
            }
        }
        // The new body reads back (modulo line endings and the added final terminator).
        let got = out[after[idx].body.clone()].replace("\r\n", "\n");
        let want = new_body.replace("\r\n", "\n");
        prop_assert_eq!(got.trim_end_matches('\n'), want.trim_end_matches('\n'));
    }
}
