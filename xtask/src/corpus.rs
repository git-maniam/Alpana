//! `cargo xtask corpus`: refresh `corpus/` from the official Mermaid docs.
//!
//! Pages are fetched with `curl` from the pinned commit of the pinned tag, every fenced block tagged
//! `mermaid`, `mermaid-example`, `mermaid-nocode` (and `zenuml` on the ZenUML page) is extracted, and
//! the result is written to `corpus/<kind>/<NNN>-<slug>.mmd`. Only generated `NNN-slug.mmd` files are replaced; `_preamble/`
//! and hand-written files (any other name) are never touched. `corpus/INDEX.tsv` is rebuilt from disk.
//!
//! The docs generator treats the fence tags as follows (handled here):
//! - `mermaid-example`: source of a "code + rendered diagram" pair. Extracted.
//! - `mermaid-nocode`: rendered diagram without the code listing. Extracted.
//! - `mermaid`: rendered diagram only. Extracted (deduplicated against the others).
//! - Fences may be indented (inside lists) and may nest (four backticks wrapping a three-backtick
//!   block, used to show raw markdown). Only outermost fences are considered.
//! - `syntax/all-examples.md` is a virtual include and holds no blocks.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Mermaid release tag the corpus is pinned to.
const TAG: &str = "mermaid@12.3.0";
/// Commit the tag resolved to when the corpus was pinned (verified against the API at run time).
const COMMIT: &str = "2086904e76c692331e34a45d7cc3bc30860d040e";
const DOCS_DIR: &str = "packages/mermaid/src/docs";

/// Docs page (relative to the docs dir) to corpus kind. `None` means "not a type page" and the
/// page's diagrams go to `_common`.
const PAGES: &[(&str, &str)] = &[
    ("syntax/agentflow.md", "agentflow"),
    ("syntax/architecture.md", "architecture"),
    ("syntax/block.md", "block"),
    ("syntax/c4.md", "c4"),
    ("syntax/classDiagram.md", "class"),
    ("syntax/cynefin.md", "cynefin"),
    ("syntax/entityRelationshipDiagram.md", "er"),
    ("syntax/eventmodeling.md", "eventmodeling"),
    ("syntax/flowchart.md", "flowchart"),
    ("syntax/gantt.md", "gantt"),
    ("syntax/gitgraph.md", "gitgraph"),
    ("syntax/ishikawa.md", "ishikawa"),
    ("syntax/kanban.md", "kanban"),
    ("syntax/mindmap.md", "mindmap"),
    ("syntax/packet.md", "packet"),
    ("syntax/pie.md", "pie"),
    ("syntax/quadrantChart.md", "quadrant"),
    ("syntax/radar.md", "radar"),
    ("syntax/railroad.md", "_common"),
    ("syntax/requirementDiagram.md", "requirement"),
    ("syntax/sankey.md", "sankey"),
    ("syntax/sequenceDiagram.md", "sequence"),
    ("syntax/stateDiagram.md", "state"),
    ("syntax/swimlanes.md", "swimlane"),
    ("syntax/timeline.md", "timeline"),
    ("syntax/treeView.md", "treeview"),
    ("syntax/treemap.md", "treemap"),
    ("syntax/usecase.md", "usecase"),
    ("syntax/userJourney.md", "journey"),
    ("syntax/venn.md", "venn"),
    ("syntax/wardley.md", "wardley"),
    ("syntax/xyChart.md", "xychart"),
    ("syntax/zenuml.md", "zenuml"),
    ("config/accessibility.md", "_common"),
    ("config/configuration.md", "_common"),
    ("config/directives.md", "_common"),
    ("config/faq.md", "_common"),
    ("config/icons.md", "_common"),
    ("config/layouts.md", "_common"),
    ("config/math.md", "_common"),
    ("config/mermaidCLI.md", "_common"),
    ("config/theming.md", "_common"),
    ("config/tidy-tree.md", "_common"),
    ("config/usage.md", "_common"),
    ("intro/getting-started.md", "_common"),
    ("intro/syntax-reference.md", "_common"),
];

/// Leading keywords (case-insensitive) that make a block a diagram. Anything else is skipped.
const KEYWORDS: &[&str] = &[
    "graph",
    "flowchart",
    "flowchart-elk",
    "sequencediagram",
    "classdiagram",
    "classdiagram-v2",
    "statediagram",
    "statediagram-v2",
    "erdiagram",
    "journey",
    "gantt",
    "pie",
    "quadrantchart",
    "requirementdiagram",
    "gitgraph",
    "c4context",
    "c4container",
    "c4component",
    "c4dynamic",
    "c4deployment",
    "mindmap",
    "timeline",
    "zenuml",
    "sankey",
    "sankey-beta",
    "xychart",
    "xychart-beta",
    "block",
    "block-beta",
    "packet",
    "packet-beta",
    "kanban",
    "architecture",
    "architecture-beta",
    "radar",
    "radar-beta",
    "eventmodeling",
    "treemap",
    "treemap-beta",
    "venn",
    "venn-beta",
    "ishikawa",
    "ishikawa-beta",
    "wardley",
    "wardley-beta",
    "cynefin",
    "treeview",
    "treeview-beta",
    "agentflow",
    "usecase",
    "swimlane",
    "swimlanes",
    "railroad",
    "railroad-beta",
    "info",
    "requirement",
];

/// A block pulled out of a markdown page.
struct Block {
    heading: String,
    text: String,
}

/// Entry point for `cargo xtask corpus`.
pub fn run() -> Result<(), String> {
    let root = crate::root();
    let corpus = root.join("corpus");
    let tmp = std::env::temp_dir().join(format!("alp-corpus-{}", std::process::id()));
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let result = refresh(&corpus, &tmp);
    let _ = fs::remove_dir_all(&tmp);
    result
}

fn refresh(corpus: &Path, tmp: &Path) -> Result<(), String> {
    verify_pin(tmp)?;
    // Fetch every page first so a network failure leaves the corpus untouched.
    let mut pages = Vec::new();
    for (i, (page, kind)) in PAGES.iter().enumerate() {
        let url = format!(
            "https://raw.githubusercontent.com/mermaid-js/mermaid/{COMMIT}/{DOCS_DIR}/{page}"
        );
        let dest = tmp.join(format!("page{i}.md"));
        fetch(&url, &dest)?;
        let md = fs::read_to_string(&dest).map_err(|e| format!("{page}: {e}"))?;
        pages.push((*page, *kind, md));
    }

    // kind -> ordered list of (slug, text), deduplicated by content.
    let mut by_kind: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut skipped = Vec::new();
    for (page, kind, md) in &pages {
        let stem = Path::new(page)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("page");
        for b in extract(md, page.contains("zenuml")) {
            if !is_diagram(&b.text) {
                skipped.push(format!("{page}: {}", first_line(&b.text)));
                continue;
            }
            let entry = by_kind.entry((*kind).to_string()).or_default();
            if entry.iter().any(|(_, t)| *t == b.text) {
                continue;
            }
            let base = if b.heading.is_empty() {
                stem
            } else {
                &b.heading
            };
            // `_common` mixes pages, so prefix the page stem to keep names meaningful.
            let slug = if *kind == "_common" {
                slugify(&format!("{stem} {base}"))
            } else {
                slugify(base)
            };
            entry.push((slug, b.text));
        }
    }

    // Replace generated dirs: every kind we fetch, nothing else.
    let mut kinds: Vec<&str> = PAGES.iter().map(|(_, k)| *k).collect();
    kinds.sort_unstable();
    kinds.dedup();
    for k in &kinds {
        let dir = corpus.join(k);
        if dir.exists() {
            for e in fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if is_generated_name(&name) {
                    fs::remove_file(e.path()).map_err(|e| e.to_string())?;
                }
            }
        }
    }
    let mut total = 0;
    for (kind, items) in &by_kind {
        let dir = corpus.join(kind);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        for (i, (slug, text)) in items.iter().enumerate() {
            let name = format!("{:03}-{slug}.mmd", i + 1);
            fs::write(dir.join(name), text).map_err(|e| e.to_string())?;
            total += 1;
        }
        println!("{kind:<14}{:>4}", items.len());
    }
    for k in &kinds {
        if !by_kind.contains_key(*k) {
            println!("{k:<14}   0 (no examples)");
        }
    }

    fs::write(
        corpus.join("SOURCE.txt"),
        format!(
            "repository: https://github.com/mermaid-js/mermaid\ntag: {TAG}\ncommit: {COMMIT}\npath: {DOCS_DIR}\nlicense: MIT (see LICENSE-mermaid.md)\n"
        ),
    )
    .map_err(|e| e.to_string())?;
    write_index(corpus)?;
    for s in &skipped {
        eprintln!("skipped (not a diagram): {s}");
    }
    println!(
        "wrote {total} files; skipped {} non-diagram blocks",
        skipped.len()
    );
    Ok(())
}

/// Confirm the pinned tag still resolves to the pinned commit.
fn verify_pin(tmp: &Path) -> Result<(), String> {
    let dest = tmp.join("commit.json");
    fetch(
        &format!("https://api.github.com/repos/mermaid-js/mermaid/commits/{TAG}"),
        &dest,
    )?;
    let json = fs::read_to_string(&dest).map_err(|e| e.to_string())?;
    let sha = json
        .split("\"sha\"")
        .nth(1)
        .and_then(|s| s.split('"').nth(1))
        .ok_or("could not parse commit sha")?;
    if sha == COMMIT {
        Ok(())
    } else {
        Err(format!("tag {TAG} resolves to {sha}, expected {COMMIT}"))
    }
}

fn fetch(url: &str, dest: &Path) -> Result<(), String> {
    let st = Command::new("curl")
        .args(["-fsSL", "--max-time", "60", "-o"])
        .arg(dest)
        .arg(url)
        .status()
        .map_err(|e| format!("curl: {e}"))?;
    if st.success() {
        Ok(())
    } else {
        Err(format!("curl failed for {url}"))
    }
}

/// Extract diagram blocks from a markdown page. Only outermost fences count.
fn extract(md: &str, zenuml_page: bool) -> Vec<Block> {
    let mut out = Vec::new();
    let mut heading = String::new();
    // (fence length, indent, wanted, content lines)
    let mut open: Option<(usize, usize, bool, Vec<String>)> = None;
    for raw in md.lines() {
        let line = raw.trim_end_matches('\r');
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        let ticks = trimmed.chars().take_while(|c| *c == '`').count();
        match &mut open {
            None => {
                if ticks >= 3 {
                    let info = trimmed[ticks..].trim();
                    let tag = info.split_whitespace().next().unwrap_or("");
                    let wanted = matches!(tag, "mermaid" | "mermaid-example" | "mermaid-nocode")
                        || (zenuml_page && tag == "zenuml");
                    open = Some((ticks, indent, wanted, Vec::new()));
                } else if let Some(h) = line.strip_prefix('#') {
                    heading = h.trim_start_matches('#').trim().to_string();
                }
            }
            Some((n, ind, wanted, lines)) => {
                if ticks >= *n && trimmed[ticks..].trim().is_empty() {
                    if *wanted {
                        let mut text = lines.join("\n");
                        text.push('\n');
                        out.push(Block {
                            heading: heading.clone(),
                            text,
                        });
                    }
                    open = None;
                } else {
                    let strip = line.len() - line.trim_start_matches(' ').len();
                    lines.push(line[strip.min(*ind)..].to_string());
                }
            }
        }
    }
    out
}

/// True for names this command writes (`NNN-slug.mmd`); hand-written files never match.
fn is_generated_name(name: &str) -> bool {
    let b = name.as_bytes();
    name.ends_with(".mmd") && b.len() > 4 && b[..3].iter().all(u8::is_ascii_digit) && b[3] == b'-'
}

/// First meaningful line: skips frontmatter, `%%` comments and `%%{...}%%` directives.
fn header_line(text: &str) -> &str {
    let mut lines = text.lines();
    let mut in_front = false;
    let mut in_directive = false;
    let mut first = true;
    for l in lines.by_ref() {
        let t = l.trim();
        if in_directive {
            in_directive = !t.contains("}%%");
            continue;
        }
        if first && t == "---" {
            in_front = true;
            first = false;
            continue;
        }
        first = false;
        if in_front {
            if t == "---" {
                in_front = false;
            }
            continue;
        }
        if t.starts_with("%%{") && !t.contains("}%%") {
            in_directive = true;
            continue;
        }
        if t.is_empty() || t.starts_with("%%") {
            continue;
        }
        return t;
    }
    ""
}

fn is_diagram(text: &str) -> bool {
    let h = header_line(text);
    let token: String = h
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect::<String>()
        .to_ascii_lowercase();
    // `swimlane-beta`, `usecase-beta`, `railroad-ebnf-beta`: compare the part before the first `-`
    // as well as the whole token.
    let base = token.split('-').next().unwrap_or("");
    KEYWORDS.contains(&token.as_str()) || KEYWORDS.contains(&base)
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or("")
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-');
    let out: String = out.chars().take(48).collect();
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "example".into()
    } else {
        out
    }
}

/// Rebuild `corpus/INDEX.tsv` from every `.mmd` file on disk (generated and hand-written).
fn write_index(corpus: &Path) -> Result<(), String> {
    let mut rows: Vec<(String, String, String, String)> = Vec::new();
    let mut dirs: Vec<PathBuf> = fs::read_dir(corpus)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    for d in dirs {
        let kind = d.file_name().unwrap().to_string_lossy().into_owned();
        let mut files: Vec<PathBuf> = fs::read_dir(&d)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "mmd"))
            .collect();
        files.sort();
        for f in files {
            let bytes = fs::read(&f).map_err(|e| e.to_string())?;
            let text = String::from_utf8_lossy(&bytes);
            let header =
                header_line(text.trim_start_matches('\u{feff}')).replace(['\t', '\r'], " ");
            rows.push((
                kind.clone(),
                f.file_name().unwrap().to_string_lossy().into_owned(),
                header,
                hex(&sha256(&bytes)),
            ));
        }
    }
    let mut s = String::from("kind\tfile\tfirst_line\tsha256\n");
    for (k, f, h, d) in rows {
        let _ = writeln!(s, "{k}\t{f}\t{h}\t{d}");
    }
    fs::write(corpus.join("INDEX.tsv"), s).map_err(|e| e.to_string())
}

fn hex(b: &[u8]) -> String {
    b.iter().fold(String::new(), |mut s, x| {
        let _ = write!(s, "{x:02x}");
        s
    })
}

/// Minimal SHA-256 (FIPS 180-4), to keep xtask dependency-free.
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for (i, c) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    let mut out = [0u8; 32];
    for (i, x) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn extract_handles_nesting_and_indent() {
        let md = "# Title\n````md\n```mermaid\nflowchart TD\n```\n````\n- item\n  ```mermaid-example\n  pie\n    \"a\": 1\n  ```\n";
        let b = extract(md, false);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].text, "pie\n  \"a\": 1\n");
        assert_eq!(b[0].heading, "Title");
    }

    #[test]
    fn diagram_detection() {
        assert!(is_diagram(
            "---\ntitle: x\n---\n%%{init: {}}%%\nflowchart TD\n"
        ));
        assert!(!is_diagram("# not a diagram\n"));
    }
}
