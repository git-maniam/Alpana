//! Corpus loader: reads the files under the top-level `corpus/` directory.
//!
//! Layout: `corpus/<kind>/<name>.mmd`, where `<kind>` is a diagram-type file stem, `_common` (config
//! and theming examples) or `_preamble` (hand-written preamble edge cases). Everything is returned in
//! sorted order so tests are deterministic.

use std::fs;
use std::path::{Path, PathBuf};

/// Diagram kinds known to Alpana, matching the file stems in `alp-diagrams`.
pub const KNOWN_KINDS: &[&str] = &[
    "flowchart",
    "grid_layout",
    "swimlane",
    "sequence",
    "class",
    "state",
    "er",
    "journey",
    "gantt",
    "pie",
    "quadrant",
    "requirement",
    "usecase",
    "gitgraph",
    "c4",
    "mindmap",
    "timeline",
    "zenuml",
    "sankey",
    "xychart",
    "block",
    "packet",
    "kanban",
    "architecture",
    "radar",
    "eventmodeling",
    "treemap",
    "venn",
    "ishikawa",
    "wardley",
    "cynefin",
    "treeview",
    "agentflow",
];

/// Directories under `corpus/` that are not diagram kinds.
pub const SPECIAL_DIRS: &[&str] = &["_common", "_preamble"];

/// One corpus file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorpusFile {
    /// Directory name: a diagram kind, `_common` or `_preamble`.
    pub kind: String,
    /// File name, e.g. `001-pie-chart-diagrams.mmd`.
    pub name: String,
    /// Absolute path of the file.
    pub path: PathBuf,
    /// Exact file contents (BOM and CRLF preserved).
    pub text: String,
}

/// Absolute path of the `corpus/` directory at the workspace root.
pub fn corpus_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
}

/// All kind directories present on disk, sorted by name.
pub fn kinds() -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(corpus_root())
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_dir())
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// All `.mmd` files of one kind, sorted by file name. Empty if the directory does not exist.
///
/// # Panics
/// If a file cannot be read or is not valid UTF-8 (the corpus must be UTF-8).
pub fn list(kind: &str) -> Vec<CorpusFile> {
    let dir = corpus_root().join(kind);
    let Ok(rd) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "mmd"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|path| {
            let bytes =
                fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
            let text = String::from_utf8(bytes)
                .unwrap_or_else(|e| panic!("{} is not UTF-8: {e}", path.display()));
            CorpusFile {
                kind: kind.to_string(),
                name: path.file_name().unwrap().to_string_lossy().into_owned(),
                path,
                text,
            }
        })
        .collect()
}

/// Every corpus file, ordered by kind then file name.
pub fn all() -> Vec<CorpusFile> {
    kinds().iter().flat_map(|k| list(k)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corpus_dir_exists() {
        assert!(
            corpus_root().is_dir(),
            "{} missing",
            corpus_root().display()
        );
    }

    #[test]
    fn every_dir_is_a_known_kind() {
        for k in kinds() {
            assert!(
                KNOWN_KINDS.contains(&k.as_str()) || SPECIAL_DIRS.contains(&k.as_str()),
                "unknown corpus directory `{k}`"
            );
        }
    }

    #[test]
    fn kinds_are_sorted_and_deterministic() {
        let k = kinds();
        let mut s = k.clone();
        s.sort();
        assert_eq!(k, s);
        assert_eq!(all(), all());
    }

    #[test]
    fn counts_per_kind() {
        let mut missing = Vec::new();
        println!("{:<16}{:>6}", "kind", "files");
        for k in KNOWN_KINDS.iter().chain(SPECIAL_DIRS) {
            let n = list(k).len();
            println!("{k:<16}{n:>6}");
            if n == 0 {
                missing.push(*k);
            }
        }
        println!("total {:>10}", all().len());
        println!("kinds with no corpus files: {missing:?}");
        // `grid_layout` has no page in the Mermaid 12.3 docs; hand-written cases come with its module.
        for k in &missing {
            assert_eq!(*k, "grid_layout", "kind `{k}` has no corpus files");
        }
    }

    #[test]
    fn files_are_nonempty_except_preamble_edge_cases() {
        for f in all() {
            if f.kind != "_preamble" {
                assert!(!f.text.trim().is_empty(), "{} is empty", f.path.display());
            }
        }
    }

    #[test]
    fn preamble_edge_cases_keep_exact_bytes() {
        let bom = list("_preamble")
            .into_iter()
            .find(|f| f.name == "002-bom.mmd")
            .expect("bom file");
        assert!(bom.text.starts_with('\u{feff}'));
        let crlf = list("_preamble")
            .into_iter()
            .find(|f| f.name == "001-crlf.mmd")
            .expect("crlf file");
        assert!(crlf.text.contains("\r\n"));
    }
}
