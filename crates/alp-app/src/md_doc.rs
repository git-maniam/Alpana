//! Markdown container documents in the app shell (ADR-0021): a `.md` file is opened block by
//! block. Each open diagram remembers its slot (file and block ordinal) and Save writes the
//! diagram text back through `alp_io::markdown::replace_block`, so every other byte of the file
//! stays as it was.

use alp_io::markdown::{replace_block, scan, Block};
use std::path::{Path, PathBuf};

/// Largest `.md` file opened (spec: parsers cap input at 10 MB).
const MAX_BYTES: u64 = 10 * 1024 * 1024;

/// Where an open diagram lives inside its Markdown file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MdSlot {
    pub path: PathBuf,
    /// Index of the block in `scan`'s result.
    pub ordinal: usize,
    /// How many blocks the file had when the diagram was opened.
    pub count: usize,
}

/// Why a block could not be written back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdError {
    /// The file now has a different number of Mermaid blocks, so the ordinal may point elsewhere.
    Changed,
    /// The block no longer exists.
    Gone,
    /// The new text has a line that would close the fence early.
    ClosesFence,
}

/// Whether `path` is opened as a Markdown container.
pub fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
}

/// The raw text of a Markdown file: no line-ending or BOM changes, so offsets match the disk.
pub fn read_text(path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.len() > MAX_BYTES {
        return Err("the file is larger than 10 MB".into());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    String::from_utf8(bytes).map_err(|_| "the file is not valid UTF-8".into())
}

/// A block's diagram text with LF line endings, as the editor holds it.
pub fn body_lf(text: &str, block: &Block) -> String {
    text[block.body.clone()].replace("\r\n", "\n")
}

fn trimmed_lf(s: &str) -> String {
    s.replace("\r\n", "\n").trim_end_matches('\n').to_owned()
}

/// `text` with the block of `slot` replaced by `new_body`; every other byte is unchanged.
pub fn splice(text: &str, slot: &MdSlot, new_body: &str) -> Result<String, MdError> {
    let blocks = scan(text);
    if blocks.len() != slot.count {
        return Err(MdError::Changed);
    }
    let block = blocks.get(slot.ordinal).ok_or(MdError::Gone)?;
    let out = replace_block(text, block, new_body);
    // A body line that closes the fence would split the block: the rescan then sees another one.
    let after = scan(&out);
    let intact = after.len() == slot.count
        && trimmed_lf(&out[after[slot.ordinal].body.clone()]) == trimmed_lf(new_body);
    if intact {
        Ok(out)
    } else {
        Err(MdError::ClosesFence)
    }
}

/// The first line worth showing for a block: skips blank lines and a front-matter block.
pub fn first_line(body: &str) -> String {
    let mut lines = body.lines().map(str::trim).skip_while(|l| l.is_empty());
    let mut next = lines.next();
    if next == Some("---") {
        next = lines.by_ref().skip_while(|l| *l != "---").nth(1);
        while next.is_some_and(str::is_empty) {
            next = lines.next();
        }
    }
    next.unwrap_or("").chars().take(60).collect()
}

/// A tab title: the file name, with the block number when the file holds several diagrams.
pub fn tab_name(slot: Option<&MdSlot>, name: String) -> String {
    match slot {
        Some(s) if s.count > 1 => format!("{name} \u{b7} {}", s.ordinal + 1),
        _ => name,
    }
}

/// Why [`write_back`] failed.
#[derive(Debug, PartialEq, Eq)]
pub enum SaveError {
    Io(String),
    Md(MdError),
}

/// Re-read the file, replace the slot's block with `new_body` and write the file atomically. A
/// change made to the file elsewhere since it was opened is kept as long as the block count is
/// the same; an unchanged result is not written at all.
pub fn write_back(slot: &MdSlot, new_body: &str) -> Result<(), SaveError> {
    use std::io::Write;
    let text = read_text(&slot.path).map_err(SaveError::Io)?;
    let out = splice(&text, slot, new_body).map_err(SaveError::Md)?;
    if out != text {
        crate::write_export_atomic(&slot.path, |f| f.write_all(out.as_bytes()))
            .map_err(|e| SaveError::Io(e.to_string()))?;
    }
    Ok(())
}

impl crate::App {
    /// Open a Markdown file: the one diagram directly, several through the picker sheet.
    pub fn open_markdown(&mut self, p: PathBuf) {
        let name = p
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let text = match read_text(&p) {
            Ok(t) => t,
            Err(e) => {
                self.status = format!("Cannot open {}: {e}", p.display());
                return;
            }
        };
        match scan(&text).len() {
            0 => self.status = alp_i18n::tr_args("md-no-blocks", &[("name", &name)]),
            1 => self.open_md_block(&p, &text, 0),
            _ => {
                self.gallery = None;
                self.md_picker = Some(crate::md_picker::Picker::new(p, text));
            }
        }
    }

    /// Open block `ordinal` of `text` (the file's current text) as a document of its own.
    pub fn open_md_block(&mut self, p: &Path, text: &str, ordinal: usize) {
        let blocks = scan(text);
        let Some(block) = blocks.get(ordinal) else {
            return;
        };
        let body = body_lf(text, block);
        let file = crate::FileInfo {
            bom: false,
            line_ending: alp_io::LineEnding::Lf,
            path: Some(p.to_path_buf()),
            disk_fingerprint: crate::disk_fingerprint(p),
        };
        self.load(&body, file);
        self.doc.md = Some(MdSlot {
            path: p.to_path_buf(),
            ordinal,
            count: blocks.len(),
        });
        self.prefs.add_recent(p.to_path_buf());
        self.prefs.save();
        self.refresh_recent_menu();
        let name = p
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        self.status = alp_i18n::tr_args(
            "md-opened-block",
            &[
                ("index", &(ordinal + 1).to_string()),
                ("count", &blocks.len().to_string()),
                ("name", &name),
            ],
        );
    }

    /// Show the picker sheet while it is open and act on the choice.
    pub fn md_picker_ui(&mut self, ctx: &egui::Context, theme: &alp_ui::theme::Theme) {
        use crate::md_picker::PickerEvent;
        let Some(picker) = self.md_picker.as_mut() else {
            return;
        };
        let Some(event) = picker.show(ctx, theme) else {
            return;
        };
        let Some(picker) = self.md_picker.take() else {
            return;
        };
        match event {
            PickerEvent::Cancel => {}
            PickerEvent::Open(i) => self.open_md_block(&picker.path, &picker.text, i),
            PickerEvent::All => {
                for i in 0..picker.count() {
                    self.open_md_block(&picker.path, &picker.text, i);
                }
            }
        }
    }

    /// Save the active diagram back into its Markdown file: re-read the file, replace only this
    /// block's body and write the result atomically.
    pub fn save_md(&mut self) {
        self.flush_code();
        let Some(slot) = self.doc.md.clone() else {
            return;
        };
        let name = slot
            .path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let index = (slot.ordinal + 1).to_string();
        match write_back(&slot, &self.doc.editor.save_text()) {
            Ok(()) => {}
            Err(SaveError::Md(e)) => {
                let key = match e {
                    MdError::Changed => "md-block-changed",
                    MdError::Gone => "md-block-gone",
                    MdError::ClosesFence => "md-block-closes-fence",
                };
                self.status = alp_i18n::tr_args(key, &[("name", &name), ("index", &index)]);
                return;
            }
            Err(SaveError::Io(e)) => {
                self.status = alp_i18n::tr_args("md-save-failed", &[("reason", &e)]);
                return;
            }
        }
        self.doc.file.disk_fingerprint = crate::disk_fingerprint(&slot.path);
        self.doc.editor.mark_saved();
        self.status = alp_i18n::tr_args("md-saved-block", &[("name", &name), ("index", &index)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "# Notes\r\n\r\nSome *prose*.\r\n\r\n```mermaid\r\nflowchart TD\r\n    A --> B\r\n```\r\n\r\n- list\r\n\r\n~~~mmd\r\ngraph LR\r\n    X --> Y\r\n~~~\r\n\r\nthe end";

    fn slot(ordinal: usize, count: usize) -> MdSlot {
        MdSlot {
            path: "n.md".into(),
            ordinal,
            count,
        }
    }

    #[test]
    fn splice_leaves_every_other_byte_alone() {
        let out = splice(DOC, &slot(1, 2), "graph LR\n    X --> Z\n").unwrap();
        let blocks = scan(DOC);
        let (a, b) = (blocks[1].body.clone(), blocks[1].body.end);
        assert_eq!(&out[..a.start], &DOC[..a.start]);
        assert!(out.ends_with(&DOC[b..]));
        assert!(out.contains("graph LR\r\n    X --> Z\r\n~~~"));
        // The first block, the prose and the line endings are byte-identical.
        assert_eq!(scan(&out).len(), 2);
        assert_eq!(out.matches("\r\n").count(), DOC.matches("\r\n").count());
    }

    #[test]
    fn an_unchanged_body_returns_identical_bytes() {
        let blocks = scan(DOC);
        let body = body_lf(DOC, &blocks[0]);
        assert_eq!(splice(DOC, &slot(0, 2), &body).unwrap(), DOC);
    }

    #[test]
    fn bom_and_missing_final_newline_survive() {
        let doc = "\u{feff}intro\n```mermaid\nA\n```";
        let out = splice(doc, &slot(0, 1), "B\nC\n").unwrap();
        assert_eq!(out, "\u{feff}intro\n```mermaid\nB\nC\n```");
    }

    #[test]
    fn a_changed_block_count_or_a_closing_fence_is_refused() {
        assert_eq!(splice(DOC, &slot(0, 3), "x\n"), Err(MdError::Changed));
        assert_eq!(splice("text", &slot(0, 0), "x"), Err(MdError::Gone));
        assert_eq!(
            splice(DOC, &slot(0, 2), "graph\n```\nstray\n"),
            Err(MdError::ClosesFence)
        );
    }

    #[test]
    fn body_lf_and_first_line() {
        let blocks = scan(DOC);
        assert_eq!(body_lf(DOC, &blocks[0]), "flowchart TD\n    A --> B\n");
        assert_eq!(
            first_line("\n---\ntitle: T\n---\n\nflowchart TD\nA"),
            "flowchart TD"
        );
        assert_eq!(first_line(""), "");
    }

    #[test]
    fn tab_names_number_multi_block_files() {
        assert_eq!(tab_name(Some(&slot(1, 3)), "a.md".into()), "a.md \u{b7} 2");
        assert_eq!(tab_name(Some(&slot(0, 1)), "a.md".into()), "a.md");
        assert_eq!(tab_name(None, "a.mmd".into()), "a.mmd");
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("alpana-md-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn write_back_changes_only_the_block_on_disk() {
        let dir = temp_dir("wb");
        let path = dir.join("n.md");
        std::fs::write(&path, DOC).unwrap();
        let s = MdSlot {
            path: path.clone(),
            ordinal: 0,
            count: 2,
        };
        write_back(&s, "flowchart TD\n    A --> B\n    B --> C\n").unwrap();
        let after = std::fs::read_to_string(&path).unwrap();
        let (before_blocks, after_blocks) = (scan(DOC), scan(&after));
        // Everything outside the first block's body is the same bytes, in the same order.
        let (b, a) = (&before_blocks[0].body, &after_blocks[0].body);
        assert_eq!(&after[..a.start], &DOC[..b.start]);
        assert_eq!(&after[a.end..], &DOC[b.end..]);
        assert_eq!(
            body_lf(&after, &after_blocks[0]),
            "flowchart TD\n    A --> B\n    B --> C\n"
        );
        // Saving the same text again writes nothing.
        let stamp = std::fs::metadata(&path).unwrap().modified().unwrap();
        write_back(&s, "flowchart TD\n    A --> B\n    B --> C\n").unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().modified().unwrap(), stamp);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn write_back_keeps_outside_edits_and_refuses_a_changed_block_count() {
        let dir = temp_dir("wb2");
        let path = dir.join("n.md");
        std::fs::write(&path, DOC).unwrap();
        let s = MdSlot {
            path: path.clone(),
            ordinal: 1,
            count: 2,
        };
        // Prose edited elsewhere meanwhile is kept.
        std::fs::write(&path, DOC.replace("Some *prose*", "Other prose")).unwrap();
        write_back(&s, "graph LR\n    Q --> R\n").unwrap();
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(after.contains("Other prose") && after.contains("Q --> R"));
        // A third block appears outside: refuse rather than write into the wrong block.
        std::fs::write(&path, format!("{after}\n```mermaid\nA\n```\n")).unwrap();
        assert_eq!(write_back(&s, "x\n"), Err(SaveError::Md(MdError::Changed)));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_block_round_trips_through_the_editor_untouched() {
        let ctx = egui::Context::default();
        let blocks = scan(DOC);
        let body = body_lf(DOC, &blocks[0]);
        let editor = alp_ui::editor::Editor::with_context(&ctx, &body);
        // An unedited document writes back its own text: the file does not change.
        assert_eq!(splice(DOC, &slot(0, 2), &editor.save_text()).unwrap(), DOC);
    }

    #[test]
    fn markdown_extensions_are_recognised() {
        assert!(is_markdown(Path::new("a/README.MD")));
        assert!(is_markdown(Path::new("x.markdown")));
        assert!(!is_markdown(Path::new("x.mmd")));
    }
}
