//! Alpana application shell: document window with a canvas tab and a code tab, native menu,
//! Finder open-file handling, preferences and the brand theme.

mod about;
mod analysis_worker;
mod brand_art;
mod diag;
#[cfg(test)]
mod doc_tests;
mod export_ext;
mod macos;
mod md_doc;
mod md_picker;
mod prefs;
mod preview;
mod shot;
mod welcome;

use alp_io::TextFile;
use alp_mermaid_common::lex::{highlight_all, LexConfig, LineComment};
use alp_mermaid_common::{apply_edits, HighlightSpan, Severity, TokenClass};
use alp_sync::pipeline::Analysis;
use alp_sync::{Debounce, SourceChange};
use alp_ui::code_editor::{CodeEditor, CodeEditorCtx};
use alp_ui::editor::composite::CompositeView;
use alp_ui::editor::Editor;
use alp_ui::gallery::{Gallery, GalleryEvent};
use alp_ui::problems::{paint_severity_icon, ProblemAction, ProblemsPanel};
use alp_ui::theme::chrome::{
    band_frame, bindu_tabs_hued, dock_frame, focus_ring, paint_band_edge, primary_button, Surface,
    BAND_H,
};
use alp_ui::theme::{font, AppearancePreference, Hue, Role, Theme, RADIUS_ROW, S4, S5, S6};
use alp_ui::toolbar::{icon_button_on, icon_only_on, icon_only_sized, paint_icon, ToolIcon};
use analysis_worker::{AnalysisWorker, Polled};
use muda::accelerator::{Accelerator, Code, Modifiers};
use muda::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};
use prefs::Prefs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Instant;

const DEFAULT_TEXT: &str = "flowchart TD\n    A[Start] --> B[End]\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExportFormat {
    Png,
    Svg,
    Mermaid,
    Pdf,
    Markdown,
    /// Diagrams (Python) code for the architecture subset of a mixed canvas.
    Python,
    /// The five OpenTofu files, written into a folder (CR-010 T6).
    OpenTofu,
}

impl ExportFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Svg => "svg",
            Self::Mermaid => "mmd",
            Self::Pdf => "pdf",
            Self::Markdown => "md",
            Self::Python => "py",
            Self::OpenTofu => "tofu",
        }
    }
}

fn export_path(mut path: PathBuf, format: ExportFormat) -> Result<PathBuf, &'static str> {
    match path.extension() {
        None => {
            path.set_extension(format.extension());
        }
        Some(ext)
            if ext
                .to_str()
                .is_some_and(|s| s.eq_ignore_ascii_case(format.extension())) => {}
        Some(_) => return Err("The filename extension does not match the selected format"),
    }
    Ok(path)
}

/// Write to a unique sibling file before replacing the target, so failures leave it intact.
fn write_export_atomic(
    path: &std::path::Path,
    write: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::other("Missing export filename"))?
        .to_string_lossy();
    let (tmp, mut file) = loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let tmp = dir.join(format!(".{name}.alpana-export-{}-{n}", std::process::id()));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        write(&mut file)?;
        file.sync_all()?;
        if let Ok(meta) = std::fs::metadata(path) {
            let _ = std::fs::set_permissions(&tmp, meta.permissions());
        }
        drop(file);
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// File-level facts the editor does not own: where it lives and how it is encoded.
struct FileInfo {
    bom: bool,
    line_ending: alp_io::LineEnding,
    path: Option<PathBuf>,
    disk_fingerprint: Option<u64>,
}

fn disk_fingerprint(path: &std::path::Path) -> Option<u64> {
    use std::hash::{Hash, Hasher};
    if std::fs::metadata(path).ok()?.len() > 10 * 1024 * 1024 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hash);
    Some(hash.finish())
}

impl FileInfo {
    fn untitled() -> Self {
        Self {
            bom: false,
            line_ending: alp_io::LineEnding::default(),
            path: None,
            disk_fingerprint: None,
        }
    }
}

fn window_title(file: &FileInfo, dirty: bool) -> String {
    let name = file
        .path
        .as_ref()
        .and_then(|p| p.file_name())
        .map_or("Untitled.mmd".into(), |n| n.to_string_lossy().into_owned());
    format!("{}{} — Alpana", if dirty { "• " } else { "" }, name)
}

struct Ids {
    new: MenuId,
    open: MenuId,
    save: MenuId,
    save_as: MenuId,
    export: MenuId,
    copy_markdown: MenuId,
    close_tab: MenuId,
    quit: MenuId,
    about: MenuId,
    welcome: MenuId,
    problems: MenuId,
    canvas: MenuId,
    code: MenuId,
    arrange: MenuId,
    format: MenuId,
    fit: MenuId,
    zoom_in: MenuId,
    zoom_out: MenuId,
    zoom_100: MenuId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Canvas,
    Code,
}

/// Dev switch `ALPANA_TAB=code|preview` (anything else leaves the canvas). `preview` is an alias
/// of `code`: the preview is a pane of the Code tab, open by default (CR-005).
fn tab_from_env() -> Option<Tab> {
    tab_from_name(std::env::var("ALPANA_TAB").ok()?.as_str())
}

fn tab_from_name(name: &str) -> Option<Tab> {
    match name {
        "code" | "preview" => Some(Tab::Code),
        _ => None,
    }
}

/// The labels of the two tabs in the band (Canvas and Code; the preview is a pane of Code).
fn band_tab_labels() -> [(Option<ToolIcon>, &'static str); 2] {
    [
        (Some(ToolIcon::Canvas), "Canvas"),
        (Some(ToolIcon::Code), "Code"),
    ]
}

/// What the preview pane of the Code tab shows (CR-005).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreviewSide {
    /// Mermaid's own drawing.
    Mermaid,
    /// Mermaid cannot draw a document with foreign shapes: the message only.
    MermaidForeign,
    /// The resources of the generated OpenTofu (CR-010).
    OpenTofu,
    /// The Render preview of the generated Python.
    Python,
    /// Python is selected but this document has no Python output.
    PythonUnavailable,
}

fn code_preview_side(has_foreign: bool, lang: CodeLang, python_available: bool) -> PreviewSide {
    match (lang, has_foreign, python_available) {
        (CodeLang::Mermaid, true, _) => PreviewSide::MermaidForeign,
        (CodeLang::Mermaid, false, _) => PreviewSide::Mermaid,
        (CodeLang::OpenTofu, _, _) => PreviewSide::OpenTofu,
        (CodeLang::Python, _, true) => PreviewSide::Python,
        (CodeLang::Python, _, false) => PreviewSide::PythonUnavailable,
    }
}

/// Narrowest Code tab (points) that still shows the preview pane beside the editor.
const PREVIEW_MIN_WIDTH: f32 = 640.0;

fn pane_fits(width: f32) -> bool {
    width >= PREVIEW_MIN_WIDTH
}

/// Whether a screenshot waits for the Mermaid preview: only when that pane is on screen.
fn hold_for_mermaid_preview(
    tab: Tab,
    lang: CodeLang,
    open: bool,
    has_foreign: bool,
    drawn: bool,
    pending: bool,
) -> bool {
    tab == Tab::Code && lang == CodeLang::Mermaid && open && !has_foreign && drawn && pending
}

/// An open `.alpdiag` canvas (`docs/DAC_SPEC.md`). It lives beside the plain editor of its tab,
/// which stays empty.
struct DiagramDoc {
    view: CompositeView,
    /// The file it was opened from, for conflict-aware saves. `None` until the first save.
    stored: Option<alp_dac::persistence::StoredDocument>,
    saved_revision: u64,
}

impl DiagramDoc {
    fn dirty(&self) -> bool {
        self.view.doc.document().revision != self.saved_revision
    }
}

/// Which code the Code tab shows (spec §7.6): the editable Mermaid, or the read-only Python
/// generated from the model (§9.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CodeLang {
    Mermaid,
    Python,
    /// Read-only; offered for the vendor diagrams that have a catalogue (CR-010).
    OpenTofu,
}

/// OpenTofu text being edited: one editor for each of the five files.
struct TofuDraft {
    parts: [String; 5],
    /// What they were made from.
    start: [String; 5],
    /// The parts ahead of a paste, put back by "Keep old code".
    previous: Option<[String; 5]>,
    /// The document revision the draft was made from.
    revision: u64,
    /// Files the user added beside the five (`terraform.tfvars`, `extra.tofu`).
    extra: Vec<alp_core::tofu::TofuFile>,
    /// What `extra` was made from.
    extra_start: Vec<alp_core::tofu::TofuFile>,
}

impl TofuDraft {
    fn new(parts: [String; 5], revision: u64) -> Self {
        Self {
            start: parts.clone(),
            parts,
            previous: None,
            revision,
            extra: Vec::new(),
            extra_start: Vec::new(),
        }
    }

    /// The draft with the files the diagram already keeps beside the five.
    fn with_files(mut self, files: Vec<alp_core::tofu::TofuFile>) -> Self {
        self.extra_start.clone_from(&files);
        self.extra = files;
        self
    }

    fn edited(&self) -> bool {
        self.parts != self.start || self.extra != self.extra_start
    }

    /// The name of file `i`: the five, then the added ones.
    fn name(&self, i: usize) -> String {
        alp_sync::SECTIONS
            .get(i)
            .map_or_else(|| self.extra[i - 5].name.clone(), |n| format!("{n}.tofu"))
    }

    /// Puts a file read from disk in the draft, as if it had been typed there: a name like one
    /// of the five replaces it, another plain name is added or replaces the added file of that
    /// name. `false` when the name cannot be a file of the draft.
    fn load_file(&mut self, name: &str, text: String) -> bool {
        let stem = name
            .strip_suffix(".tofu")
            .or_else(|| name.strip_suffix(".tf"));
        if let Some(i) = stem.and_then(|s| alp_sync::SECTIONS.iter().position(|n| *n == s)) {
            self.parts[i] = text;
        } else if alp_core::tofu::TofuFile::valid_name(name) {
            match self.extra.iter_mut().find(|f| f.name == name) {
                Some(f) => f.text = text,
                None => self.extra.push(alp_core::tofu::TofuFile {
                    name: name.to_owned(),
                    text,
                }),
            }
        } else {
            return false;
        }
        true
    }

    /// Whether file `i` differs from what the draft started with.
    fn changed(&self, i: usize) -> bool {
        if i < 5 {
            return self.parts[i] != self.start[i];
        }
        let file = &self.extra[i - 5];
        !self.extra_start.iter().any(|f| f == file)
    }

    /// Why `name` cannot be added, as a message, or `None` when it can.
    fn name_problem(&self, name: &str) -> Option<String> {
        if !alp_core::tofu::TofuFile::valid_name(name) {
            return Some(alp_i18n::tr("code-tofu-name-invalid"));
        }
        let taken = alp_sync::SECTIONS
            .iter()
            .any(|n| format!("{n}.tofu") == name)
            || self.extra.iter().any(|f| f.name == name);
        taken.then(|| alp_i18n::tr("code-tofu-name-taken"))
    }

    /// The five files as one text, with a blank line between them.
    fn text(&self) -> String {
        let parts: Vec<_> = self
            .parts
            .iter()
            .chain(
                self.extra
                    .iter()
                    .filter(|f| alp_core::tofu::TofuFile::is_declarations(&f.name))
                    .map(|f| &f.text),
            )
            .filter(|p| !p.trim().is_empty())
            .collect();
        let ended = |p: &&String| format!("{}\n", p.trim_end_matches('\n'));
        parts.iter().map(ended).collect::<Vec<_>>().join("\n")
    }

    /// The file and line that line `line` of [`Self::text`] came from.
    fn place(&self, line: usize) -> String {
        let mut left = line;
        let files = self
            .parts
            .iter()
            .enumerate()
            .map(|(i, p)| (self.name(i), p))
            .chain(
                self.extra
                    .iter()
                    .filter(|f| alp_core::tofu::TofuFile::is_declarations(&f.name))
                    .map(|f| (f.name.clone(), &f.text)),
            );
        for (name, part) in files {
            if part.trim().is_empty() {
                continue;
            }
            let lines = part.trim_end_matches('\n').split('\n').count() + 1;
            if left <= lines {
                return format!("{name}, line {left}");
            }
            left -= lines;
        }
        format!("line {line}")
    }
}

/// Why OpenTofu text cannot be read, for the dialog.
fn tofu_error(e: &alp_sync::TofuImportError, draft: &TofuDraft) -> String {
    use alp_sync::TofuImportError as E;
    match e {
        E::Parse(p) => {
            let code = if p.limit { "tofu.limit" } else { "tofu.parse" };
            format!("{code}, {}: {}", draft.place(p.line), p.message)
        }
        E::Duplicate { address, line } => {
            format!("tofu.duplicate_address, {}: {address}", draft.place(*line))
        }
        E::Cloud => alp_i18n::tr("code-tofu-conflict"),
        E::Empty => alp_i18n::tr("paste-tofu-empty"),
    }
}

/// The OpenTofu side of the Code tab, made again when the document changes.
struct TofuPane {
    /// What it was made from (model address, revision).
    key: (usize, usize),
    /// Whether the document has an OpenTofu side at all.
    offered: bool,
    /// `None` when there is no code, with `problem` saying why.
    generated: Option<alp_sync::Generated>,
    /// Why there is none: a Fluent key.
    problem: Option<&'static str>,
    /// Items Strict leaves out.
    excluded: usize,
    /// OpenTofu entries of the Problems panel.
    diagnostics: Vec<alp_mermaid_common::Diagnostic>,
}

/// Code pasted into the Code tab that waits for the answer to "Redraw the canvas?" (spec §9.9).
struct PendingPaste {
    /// The side of the toggle the paste was made on.
    side: CodeLang,
    /// The text of that side before the paste (restored by "Keep old code").
    before: String,
    /// The caret before the paste.
    caret: usize,
    /// What the paste would do.
    review: alp_ui::paste_dialog::Review,
    /// The graph read from pasted Python (`None` for Mermaid).
    graph: Option<alp_core::ImportGraph>,
    /// What applying the OpenTofu draft would do (CR-010).
    tofu: Option<Box<alp_sync::tofu_import::TofuReview>>,
}

/// The Python side of the Code tab: the program generated from the model, and the text shown.
/// They differ while the user has edited or pasted Python that is not applied yet.
struct PythonPane {
    /// What the generated text was made from (model address, revision).
    key: (usize, usize),
    /// The program generated from the last valid model.
    generated: String,
    /// The text shown and edited.
    text: String,
}

impl PythonPane {
    fn edited(&self) -> bool {
        self.text != self.generated
    }
}

/// How an answer to the redraw dialog was carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PasteOutcome {
    /// Pasted Python was drawn (one undo step).
    Redrawn,
    /// Pasted Mermaid goes to the engine like any paste.
    Applying,
    /// The old code is back.
    Kept,
    /// Redraw was asked for but nothing could be drawn; the old code is back.
    CannotDraw,
    /// The document changed after the review.
    Stale,
}

/// Whether a paste is big enough to ask about: it adds a line break or at least 40 bytes.
fn significant_paste(before: &str, after: &str) -> bool {
    after.len() >= before.len() + 40 || after.matches('\n').count() > before.matches('\n').count()
}

/// Dev switch for screenshots: `ALPANA_CODE_LANG=python|tofu` opens the Code tab on that side.
fn code_lang_from_env() -> CodeLang {
    match std::env::var("ALPANA_CODE_LANG").as_deref() {
        Ok("python") => CodeLang::Python,
        Ok("tofu") => CodeLang::OpenTofu,
        _ => CodeLang::Mermaid,
    }
}

/// One open diagram: its editor, file, Code tab text and the state that goes with them. The
/// window holds several of these as tabs; the palette, inspector and Code tab always show the
/// active one.
struct Doc {
    tab: Tab,
    /// The tab shown last frame, to spot a tab switch however it was triggered.
    shown_tab: Tab,
    /// Caret of the Code tab, `None` until it has been seen since the tab was entered.
    caret: Option<usize>,
    /// The user moved the caret since the tab was entered.
    caret_moved: bool,
    /// OpenTofu text being edited and not yet applied.
    tofu_draft: Option<TofuDraft>,
    editor: Editor,
    /// Set for an `.alpdiag` file: the canvas is drawn from this instead of `editor`.
    diagram: Option<DiagramDoc>,
    file: FileInfo,
    /// Set for a diagram opened from a Markdown file: where Save writes it back.
    md: Option<md_doc::MdSlot>,
    /// The text of the Code tab. It follows the document except while an edit is waiting for
    /// the debounce.
    buffer: String,
    /// Engine revision the buffer was last synchronised with.
    synced_revision: u64,
    /// The code buffer has user edits that have not yet reached the engine.
    code_changed: bool,
    code: CodeEditor,
    debounce: Debounce,
    /// How the pending edit reached the buffer.
    pending: SourceChange,
    burst: u64,
    /// Parses the buffer off the UI thread when the debounce fires; started on first use.
    analysis: Option<AnalysisWorker>,
    /// The side of the Mermaid / Python toggle (spec §7.6); Mermaid until the user picks Python.
    code_lang: CodeLang,
    /// The Python side's text (generated, or edited by the user).
    python: Option<PythonPane>,
    tofu: Option<TofuPane>,
    /// One highlight cache per OpenTofu file.
    tofu_layouters: Vec<alp_ui::python_highlight::PythonLayouter>,
    /// The Render preview of the Python side (spec §9.8): only ever the generated program.
    python_preview: alp_ui::python_preview::PythonPreview,
    /// Colours the Python side.
    py_layouter: alp_ui::python_highlight::PythonLayouter,
    /// Pasted code waiting for the answer to the redraw dialog.
    pending_paste: Option<PendingPaste>,
    /// The Redraw Canvas confirmation is open (CR-007).
    redraw_confirm: bool,
    /// The preview pane at the right of the Code tab is shown (CR-005). Not cleared when the
    /// window is too narrow for it.
    preview_open: bool,
    /// Press Fit in the Mermaid pane as soon as there is a drawing (dev switch
    /// `ALPANA_PREVIEW_FIT`).
    preview_fit_pending: bool,
    /// The Mermaid preview pane was drawn this frame (the screenshot waits only for a pane
    /// that exists).
    preview_drawn: bool,
}

impl Doc {
    fn new(editor: Editor, file: FileInfo, serial: u64) -> Self {
        let buffer = editor.source().to_owned();
        let synced_revision = editor.engine().revision();
        Self {
            tab: Tab::Canvas,
            shown_tab: Tab::Canvas,
            caret: None,
            caret_moved: false,
            editor,
            diagram: None,
            file,
            md: None,
            buffer,
            synced_revision,
            code_changed: false,
            code: CodeEditor::new(("code", serial)),
            debounce: Debounce::default(),
            pending: SourceChange::Typing { burst: 0 },
            burst: 0,
            analysis: None,
            code_lang: CodeLang::Mermaid,
            python: None,
            tofu: None,
            tofu_draft: None,
            tofu_layouters: Default::default(),
            python_preview: alp_ui::python_preview::PythonPreview::default(),
            py_layouter: alp_ui::python_highlight::PythonLayouter::default(),
            pending_paste: None,
            redraw_confirm: false,
            preview_open: true,
            preview_fit_pending: std::env::var_os("ALPANA_PREVIEW_FIT").is_some(),
            preview_drawn: false,
        }
    }

    /// Whether the document has unsaved changes (including text still in the debounce).
    fn dirty(&self) -> bool {
        self.editor.dirty()
            || self.buffer != self.editor.source()
            || self.diagram.as_ref().is_some_and(DiagramDoc::dirty)
    }

    /// The camera and tool state of the canvas that is shown: the `.alpdiag` canvas or the editor's.
    fn view(&mut self) -> &mut alp_canvas::CanvasView {
        match &mut self.diagram {
            Some(d) => &mut d.view.view,
            None => &mut self.editor.view,
        }
    }

    /// Auto-arrange the canvas that is shown.
    fn arrange(&mut self) {
        match &mut self.diagram {
            Some(d) => {
                d.view.arrange();
            }
            None => {
                self.editor.auto_arrange();
            }
        }
    }

    /// Whether Redraw Canvas can act: a Mermaid canvas with valid code (not a `.alpdiag`
    /// canvas, whose blocks have no single code to redraw from).
    fn can_redraw(&self) -> bool {
        self.diagram.is_none() && self.editor.can_redraw_canvas()
    }

    /// The palette and inspector visibility flags of the canvas that is shown.
    fn panels(&mut self) -> (&mut bool, &mut bool) {
        match &mut self.diagram {
            Some(d) => (&mut d.view.show_palette, &mut d.view.show_inspector),
            None => (
                &mut self.editor.show_palette,
                &mut self.editor.show_inspector,
            ),
        }
    }

    /// Carry out the answer to the redraw dialog for the waiting paste.
    fn resolve_paste(&mut self, redraw: bool) -> PasteOutcome {
        let Some(p) = self.pending_paste.take() else {
            return PasteOutcome::Kept;
        };
        let mut outcome = PasteOutcome::Kept;
        if let Some(review) = p.tofu.as_deref().filter(|_| redraw) {
            use alp_sync::tofu_import::ApplyError;
            // On any failure, and on Keep, the draft stays for another try.
            return match self.editor.redraw_from_tofu(review) {
                Ok(()) => {
                    self.tofu_draft = None;
                    self.sync_buffer();
                    PasteOutcome::Redrawn
                }
                Err(ApplyError::Stale) => PasteOutcome::Stale,
                Err(_) => PasteOutcome::CannotDraw,
            };
        }
        if redraw {
            match &p.graph {
                Some(graph) => {
                    let source = self.editor.source().to_owned();
                    let current = self.editor.engine().kind();
                    match alp_sync::convert::import_from_graph(&source, graph, current) {
                        Some((_, text)) => {
                            self.editor
                                .set_source_dropping_foreign(&text, SourceChange::Paste);
                            self.python = None;
                            self.sync_buffer();
                            return PasteOutcome::Redrawn;
                        }
                        None => outcome = PasteOutcome::CannotDraw,
                    }
                }
                None if p.side == CodeLang::Mermaid => {
                    // The pasted text is already in the buffer; apply it the way a paste is.
                    self.code_changed = true;
                    self.pending = SourceChange::Paste;
                    self.debounce.on_edit(Instant::now(), true);
                    return PasteOutcome::Applying;
                }
                None => {}
            }
        }
        match p.side {
            CodeLang::Mermaid => {
                self.buffer = p.before;
                self.code.set_cursor(p.caret);
                self.code.invalidate_highlight();
                if self.buffer != self.editor.source() {
                    self.code_changed = true;
                    self.debounce.on_edit(Instant::now(), false);
                }
            }
            CodeLang::Python => {
                if let Some(pane) = self.python.as_mut() {
                    pane.text = p.before;
                }
            }
            // The draft is not the document: keeping the old code leaves it for editing.
            CodeLang::OpenTofu => {
                if let Some(draft) = self.tofu_draft.as_mut() {
                    if let Some(previous) = draft.previous.take() {
                        draft.parts = previous;
                    }
                }
            }
        }
        outcome
    }

    fn rollback_tofu_draft(&mut self) {
        self.pending_paste = None;
        self.tofu_draft = None;
    }

    fn sync_buffer(&mut self) {
        if self.pending_paste.is_some() {
            return; // the pasted text waits for the answer
        }
        self.buffer = self.editor.source().to_owned();
        self.synced_revision = self.editor.engine().revision();
        self.code_changed = false;
        self.debounce.cancel();
        self.code.invalidate_highlight();
    }

    fn flush_code(&mut self) {
        if self.pending_paste.is_some() {
            return; // the pasted text waits for the answer
        }
        // The text is applied here and now; an analysis still running for it is not needed.
        if let Some(w) = self.analysis.as_mut() {
            w.cancel();
        }
        if self.code_changed && self.buffer != self.editor.source() {
            self.editor.set_source(&self.buffer, self.pending);
        }
        // Canvas operations can update the engine before the next UI synchronization. Never
        // write the older code buffer over those changes when saving or switching tabs.
        self.sync_buffer();
        self.burst += 1;
        self.pending = SourceChange::Typing { burst: self.burst };
    }

    /// The debounce fired: parse the buffer on the worker. The result is applied by
    /// [`Doc::take_analysis`] on a later frame.
    fn submit_analysis(&mut self, ctx: &egui::Context) {
        if !self.code_changed || self.buffer == self.editor.source() {
            self.flush_code();
            return;
        }
        let w = match self.analysis.take() {
            Some(w) => Some(w),
            None => {
                let ctx = ctx.clone();
                AnalysisWorker::new(
                    self.editor.engine().resolver(),
                    Box::new(move || ctx.request_repaint()),
                )
                .ok()
            }
        };
        let Some(mut w) = w else {
            // No thread to parse on: apply the text on this one.
            self.flush_code();
            return;
        };
        w.submit(
            self.buffer.clone(),
            self.editor.engine().revision(),
            self.pending,
        );
        self.analysis = Some(w);
        // Typing after this starts a new undo step.
        self.burst += 1;
        self.pending = SourceChange::Typing { burst: self.burst };
    }

    /// Apply a finished analysis if it still describes the buffer and the document. Returns a
    /// message when the worker failed.
    fn take_analysis(&mut self) -> Option<String> {
        let polled = self.analysis.as_mut()?.poll();
        match polled {
            Polled::Nothing => None,
            Polled::Failed(msg) => Some(msg),
            Polled::Ready(r) => {
                if self.buffer != r.text {
                    // Typed on since: the debounce is pending and will submit the newer text.
                } else if self.editor.engine().revision() != r.revision {
                    // The canvas changed the document meanwhile; apply the typing on top of it.
                    self.editor.set_source(&self.buffer, r.change);
                    self.sync_buffer();
                } else {
                    self.editor
                        .set_source_analyzed(r.text, r.analysis, r.change);
                    self.sync_buffer();
                }
                None
            }
        }
    }

    /// Whether the worker has a job that has not been applied yet.
    fn analysis_pending(&self) -> bool {
        self.analysis.as_ref().is_some_and(AnalysisWorker::pending)
    }

    /// An untouched starter document, which opening something else replaces instead of
    /// keeping beside it.
    fn pristine(&self) -> bool {
        self.file.path.is_none() && !self.dirty() && self.buffer == DEFAULT_TEXT
    }

    /// File name shown in the tab and the band: the file's name, or "Untitled.mmd".
    fn name(&self) -> String {
        md_doc::tab_name(self.md.as_ref(), self.file_name())
    }

    fn file_name(&self) -> String {
        self.file
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or_else(
                || {
                    if self.diagram.is_some() {
                        "Untitled.alpdiag".into()
                    } else {
                        "Untitled.mmd".into()
                    }
                },
                |n| n.to_string_lossy().into_owned(),
            )
    }
}

/// True when a Mermaid export would drop `tofu` data: the file has OpenTofu data that is not
/// the empty default (A26, spec §12).
fn mermaid_drops_tofu(tofu: Option<&alp_core::TofuSidecar>) -> bool {
    match tofu {
        None => false,
        Some(alp_core::TofuSidecar::V1(data)) => !data.is_default(),
        Some(alp_core::TofuSidecar::Opaque(_)) => true,
    }
}

/// What the export format sheet does with a click on Mermaid: ask first when OpenTofu data
/// would be lost, otherwise export now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MermaidExportStep {
    Export,
    Confirm,
}

fn mermaid_export_step(drops_tofu: bool) -> MermaidExportStep {
    if drops_tofu {
        MermaidExportStep::Confirm
    } else {
        MermaidExportStep::Export
    }
}

struct App {
    shot: Option<shot::Shot>,
    ctx: egui::Context,
    about: about::About,
    welcome: welcome::Welcome,
    choosing_export_format: bool,
    /// The Mermaid export waits for an answer about the OpenTofu data it would drop (A26).
    confirming_mermaid_loss: bool,
    /// The sheet that picks a diagram of a Markdown file with several.
    md_picker: Option<md_picker::Picker>,
    /// The active document.
    doc: Doc,
    /// Every open document in tab order; the active one's slot is `None` (it is in `doc`).
    tabs: Vec<Option<Doc>>,
    /// Index of the active tab in `tabs`.
    active: usize,
    /// Counter for the Code editors' ids.
    serial: u64,
    problems: ProblemsPanel,
    show_problems: bool,
    /// The Code tab preview pane's Mermaid renderer, shared by all documents.
    preview: preview::Preview,
    appearance: AppearancePreference,
    prefs: Prefs,
    status: String,
    ids: Ids,
    recent_menu: Submenu,
    recent_items: Vec<(MenuId, PathBuf)>,
    _menu: Menu,
    menu_rx: std::sync::mpsc::Receiver<MenuEvent>,
    last_title: String,
    /// The New Diagram gallery, while it is open (it replaces the central area).
    gallery: Option<Gallery>,
    /// When the Reduce Motion system setting was last read.
    motion_polled: Option<Instant>,
    /// An OpenTofu export waiting for `tofu fmt` on a worker thread (NFR-012).
    tofu_fmt: Option<PendingTofuFmt>,
}

/// The state an OpenTofu export needs to finish once its formatter run ends.
struct PendingTofuFmt {
    rx: std::sync::mpsc::Receiver<Result<[String; 5], alp_export::tofu::FormatError>>,
    cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    dir: PathBuf,
    files: [String; 5],
    added: Vec<(String, String)>,
}

fn accel(mods: Modifiers, code: Code) -> Option<Accelerator> {
    Some(Accelerator::new(mods, code))
}

fn build_menu() -> (Menu, Ids, Submenu) {
    let menu = Menu::new();
    let about = MenuItem::new(
        alp_i18n::tr_args("menu-about", &[("name", "Alpana")]),
        true,
        None,
    );
    let quit = MenuItem::new(
        alp_i18n::tr_args("menu-quit", &[("name", "Alpana")]),
        true,
        accel(Modifiers::META, Code::KeyQ),
    );
    let app = Submenu::new("Alpana", true);
    let _ = app.append_items(&[
        &about,
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::services(None),
        &PredefinedMenuItem::separator(),
        &PredefinedMenuItem::hide(None),
        &PredefinedMenuItem::hide_others(None),
        &PredefinedMenuItem::show_all(None),
        &PredefinedMenuItem::separator(),
        &quit,
    ]);
    let new = MenuItem::new(
        alp_i18n::tr("menu-new"),
        true,
        accel(Modifiers::META, Code::KeyN),
    );
    let open = MenuItem::new(
        alp_i18n::tr("menu-open"),
        true,
        accel(Modifiers::META, Code::KeyO),
    );
    let recent_menu = Submenu::new(alp_i18n::tr("menu-open-recent"), true);
    let save = MenuItem::new(
        alp_i18n::tr("menu-save"),
        true,
        accel(Modifiers::META, Code::KeyS),
    );
    let save_as = MenuItem::new(
        alp_i18n::tr("menu-save-as"),
        true,
        accel(Modifiers::META | Modifiers::SHIFT, Code::KeyS),
    );
    let close_tab = MenuItem::new(
        alp_i18n::tr("menu-close-tab"),
        true,
        accel(Modifiers::META, Code::KeyW),
    );
    let export = MenuItem::new(alp_i18n::tr("menu-export"), true, None);
    let copy_markdown = MenuItem::new(alp_i18n::tr("menu-copy-markdown"), true, None);
    let file = Submenu::new(alp_i18n::tr("menu-file"), true);
    let _ = file.append_items(&[
        &new,
        &open,
        &recent_menu,
        &PredefinedMenuItem::separator(),
        &save,
        &save_as,
        &export,
        &copy_markdown,
        &PredefinedMenuItem::separator(),
        &close_tab,
    ]);
    let canvas = MenuItem::new(
        alp_i18n::tr("menu-canvas"),
        true,
        accel(Modifiers::META, Code::Digit1),
    );
    let code = MenuItem::new(
        alp_i18n::tr("menu-code"),
        true,
        accel(Modifiers::META, Code::Digit2),
    );
    let problems = MenuItem::new(
        alp_i18n::tr("menu-problems"),
        true,
        accel(Modifiers::META | Modifiers::SHIFT, Code::KeyE),
    );
    let fit = MenuItem::new(
        alp_i18n::tr("menu-zoom-fit"),
        true,
        accel(Modifiers::META | Modifiers::SHIFT, Code::Digit1),
    );
    let zoom_in = MenuItem::new(
        alp_i18n::tr("menu-zoom-in"),
        true,
        accel(Modifiers::META, Code::Equal),
    );
    let zoom_out = MenuItem::new(
        alp_i18n::tr("menu-zoom-out"),
        true,
        accel(Modifiers::META, Code::Minus),
    );
    let zoom_100 = MenuItem::new(
        alp_i18n::tr("menu-zoom-100"),
        true,
        accel(Modifiers::META, Code::Digit0),
    );
    let arrange = MenuItem::new(
        alp_i18n::tr("menu-arrange"),
        true,
        accel(Modifiers::META | Modifiers::SHIFT, Code::KeyL),
    );
    let format = MenuItem::new(
        alp_i18n::tr("menu-format"),
        true,
        accel(Modifiers::ALT | Modifiers::SHIFT, Code::KeyF),
    );
    let code_menu = Submenu::new(alp_i18n::tr("menu-code"), true);
    let _ = code_menu.append_items(&[&format]);
    let view = Submenu::new(alp_i18n::tr("menu-view"), true);
    let _ = view.append_items(&[
        &canvas,
        &code,
        &PredefinedMenuItem::separator(),
        &zoom_in,
        &zoom_out,
        &zoom_100,
        &fit,
        &arrange,
        &PredefinedMenuItem::separator(),
        &problems,
    ]);
    // No Cut/Copy/Paste/Undo menu items: they would swallow ⌘C/⌘V/⌘Z before egui sees them.
    let window = Submenu::new(alp_i18n::tr("menu-window"), true);
    let _ = window.append_items(&[
        &PredefinedMenuItem::minimize(None),
        &PredefinedMenuItem::maximize(None),
    ]);
    let welcome = MenuItem::new(
        alp_i18n::tr_args("menu-welcome", &[("name", "Alpana")]),
        true,
        None,
    );
    let help = Submenu::new(alp_i18n::tr("menu-help"), true);
    let _ = help.append_items(&[&welcome]);
    let _ = menu.append_items(&[&app, &file, &view, &code_menu, &window, &help]);
    menu.init_for_nsapp();
    window.set_as_windows_menu_for_nsapp();
    help.set_as_help_menu_for_nsapp();
    let ids = Ids {
        new: new.id().clone(),
        open: open.id().clone(),
        save: save.id().clone(),
        save_as: save_as.id().clone(),
        export: export.id().clone(),
        copy_markdown: copy_markdown.id().clone(),
        close_tab: close_tab.id().clone(),
        quit: quit.id().clone(),
        about: about.id().clone(),
        welcome: welcome.id().clone(),
        problems: problems.id().clone(),
        canvas: canvas.id().clone(),
        code: code.id().clone(),
        arrange: arrange.id().clone(),
        format: format.id().clone(),
        fit: fit.id().clone(),
        zoom_in: zoom_in.id().clone(),
        zoom_out: zoom_out.id().clone(),
        zoom_100: zoom_100.id().clone(),
    };
    (menu, ids, recent_menu)
}

/// The lexer configuration for the detected diagram type.
fn lex_config(analysis: &Analysis) -> (Vec<&'static str>, Vec<&'static str>, LineComment) {
    let reg = alp_diagrams::registry();
    let kind = analysis.kind.and_then(|k| reg.get(k));
    let headers = kind.map_or_else(|| reg.header_keywords(), |k| k.header_keywords().to_vec());
    let keywords = kind.map_or_else(Vec::new, |k| k.keywords().to_vec());
    let comment = if analysis.kind.is_some_and(|k| k.as_str() == "zenuml") {
        LineComment::SlashSlash
    } else {
        LineComment::Percent
    };
    (keywords, headers, comment)
}

impl App {
    fn refresh_recent_menu(&mut self) {
        while self.recent_menu.remove_at(0).is_some() {}
        self.recent_items.clear();
        for path in &self.prefs.recent_files {
            let item = MenuItem::new(path.to_string_lossy(), true, None);
            if self.recent_menu.append(&item).is_ok() {
                self.recent_items.push((item.id().clone(), path.clone()));
            }
        }
        if self.recent_items.is_empty() {
            let _ = self.recent_menu.append(&MenuItem::new(
                alp_i18n::tr("menu-no-recent"),
                false,
                None,
            ));
        }
    }
    fn analysis(&self) -> &Analysis {
        self.doc.editor.engine().analysis()
    }

    /// Show the document's text in the Code tab.
    fn sync_buffer(&mut self) {
        self.doc.sync_buffer();
    }

    /// Apply the Code tab's text to the document now (debounce fired, or before saving).
    fn flush_code(&mut self) {
        self.doc.flush_code();
    }

    /// Open `text` in a new tab, or in place of the starter document when that is untouched.
    fn load(&mut self, text: &str, file: FileInfo) {
        self.gallery = None;
        // A message about another document ("Opened a.mmd") must not stay under this one.
        self.status.clear();
        if self.doc.pristine() {
            self.doc.editor.open_text(text);
            self.doc.file = file;
            self.sync_buffer();
            self.ctx.request_repaint();
            return;
        }
        self.flush_code();
        let editor = Editor::with_context(&self.ctx, text);
        let doc = Doc::new(editor, file, self.serial);
        self.serial += 1;
        self.push_tab(doc);
        self.ctx.request_repaint();
    }

    /// Make `doc` a new last tab and the active one.
    fn push_tab(&mut self, doc: Doc) {
        let old = std::mem::replace(&mut self.doc, doc);
        self.tabs[self.active] = Some(old);
        self.tabs.push(None);
        self.active = self.tabs.len() - 1;
    }

    /// Show tab `i`. The palette, inspector and Code tab follow, since they belong to the document.
    fn switch_to(&mut self, i: usize) {
        if i == self.active || i >= self.tabs.len() {
            return;
        }
        self.flush_code();
        let Some(next) = self.tabs[i].take() else {
            return;
        };
        let old = std::mem::replace(&mut self.doc, next);
        self.tabs[self.active] = Some(old);
        self.active = i;
        self.gallery = None;
        self.status.clear();
    }

    /// Close tab `i`, asking first when it has unsaved changes. Closing the last tab leaves a
    /// fresh starter document and the New Diagram gallery.
    fn close_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        self.switch_to(i);
        self.flush_code();
        if !self.discard_tofu_draft() {
            return;
        }
        if self.doc.dirty() {
            let answer = rfd::MessageDialog::new()
                .set_title("Close tab")
                .set_description(format!(
                    "Save changes to {} before closing?",
                    self.doc.name()
                ))
                .set_buttons(rfd::MessageButtons::YesNoCancel)
                .show();
            match answer {
                rfd::MessageDialogResult::Yes => {
                    self.save(false);
                    if self.doc.dirty() {
                        return;
                    }
                }
                rfd::MessageDialogResult::No => {}
                _ => return,
            }
        }
        if self.tabs.len() == 1 {
            let editor = Editor::with_context(&self.ctx, DEFAULT_TEXT);
            self.doc = Doc::new(editor, FileInfo::untitled(), self.serial);
            self.serial += 1;
            self.status.clear();
            self.open_gallery();
            return;
        }
        let at = self.active;
        self.tabs.remove(at);
        let next = at.saturating_sub(1);
        if let Some(doc) = self.tabs[next].take() {
            self.doc = doc;
        }
        self.active = next;
        self.status.clear();
    }

    /// Asks before an edited OpenTofu draft is lost; `false` means stay.
    fn discard_tofu_draft(&mut self) -> bool {
        if !self.doc.tofu_draft.as_ref().is_some_and(TofuDraft::edited) {
            return true;
        }
        let answer = rfd::MessageDialog::new()
            .set_title(self.doc.name())
            .set_description(alp_i18n::tr("paste-tofu-unapplied"))
            .set_buttons(rfd::MessageButtons::YesNo)
            .show();
        let discard = answer == rfd::MessageDialogResult::Yes;
        if discard {
            self.doc.tofu_draft = None;
        }
        discard
    }

    /// Ask about each dirty document before allowing the window to close.
    fn confirm_window_close(&mut self) -> bool {
        for i in 0..self.tabs.len() {
            let doc = self.tabs[i].as_ref().unwrap_or(&self.doc);
            let dirty = doc.dirty();
            if doc.tofu_draft.as_ref().is_some_and(TofuDraft::edited) {
                self.switch_to(i);
                if !self.discard_tofu_draft() {
                    return false;
                }
            }
            if !dirty {
                continue;
            }
            self.switch_to(i);
            self.flush_code();
            match rfd::MessageDialog::new()
                .set_title("Quit Alpana")
                .set_description(format!(
                    "Save changes to {} before closing?",
                    self.doc.name()
                ))
                .set_buttons(rfd::MessageButtons::YesNoCancel)
                .show()
            {
                rfd::MessageDialogResult::Yes => {
                    self.save(false);
                    if self.doc.dirty() {
                        return false;
                    }
                }
                rfd::MessageDialogResult::No => {}
                _ => return false,
            }
        }
        true
    }

    /// `(name, edited)` of every tab, in order.
    fn tab_labels(&self) -> Vec<(String, bool)> {
        self.tabs
            .iter()
            .map(|t| t.as_ref().unwrap_or(&self.doc))
            .map(|d| (d.name(), d.dirty()))
            .collect()
    }

    fn open_path(&mut self, p: PathBuf) {
        // A file that is already open is shown, not opened again.
        let same = |d: &Doc| {
            d.file.path.as_ref().is_some_and(|q| {
                q == &p || matches!((q.canonicalize(), p.canonicalize()), (Ok(x), Ok(y)) if x == y)
            })
        };
        let open = self
            .tabs
            .iter()
            .position(|t| t.as_ref().map_or_else(|| same(&self.doc), same));
        if let Some(i) = open {
            self.gallery = None;
            self.switch_to(i);
            return;
        }
        if p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("alpdiag"))
        {
            self.open_diagram(p);
            return;
        }
        if md_doc::is_markdown(&p) {
            self.open_markdown(p);
            return;
        }
        match alp_io::load(&p) {
            Ok(f) => {
                self.load(
                    &f.text,
                    FileInfo {
                        bom: f.bom,
                        line_ending: f.line_ending,
                        path: Some(p.clone()),
                        disk_fingerprint: disk_fingerprint(&p),
                    },
                );
                self.prefs.add_recent(p.clone());
                self.prefs.save();
                self.refresh_recent_menu();
                self.status = format!("Opened {}", p.display());
            }
            Err(e) => {
                self.status = format!("Cannot open {}: {e}", p.display());
                tracing::warn!("{}", self.status);
            }
        }
    }

    /// Open an `.alpdiag` file as a new tab.
    fn open_diagram(&mut self, p: PathBuf) {
        let stored = match alp_dac::persistence::open(&p) {
            Ok(s) => s,
            Err(e) => {
                self.status = format!("Cannot open {}: {e}", p.display());
                tracing::warn!("{}", self.status);
                return;
            }
        };
        let alp_dac::OpenDocument::Editable(document) = stored.document() else {
            self.status = format!(
                "{} was made by a newer version of Alpana and is read-only; it is not opened.",
                p.display()
            );
            return;
        };
        let view = CompositeView::new(&self.ctx, document.clone());
        let saved_revision = document.revision;
        self.gallery = None;
        let was_pristine = self.doc.pristine();
        self.flush_code();
        let mut doc = Doc::new(
            Editor::with_context(&self.ctx, ""),
            FileInfo {
                bom: false,
                line_ending: alp_io::LineEnding::Lf,
                path: Some(p.clone()),
                disk_fingerprint: disk_fingerprint(&p),
            },
            self.serial,
        );
        doc.diagram = Some(DiagramDoc {
            view,
            stored: Some(stored),
            saved_revision,
        });
        if let Some(tab) = tab_from_env() {
            doc.tab = tab; // dev switch for screenshots
        }
        doc.code_lang = code_lang_from_env();
        self.serial += 1;
        if was_pristine {
            self.doc = doc;
        } else {
            self.push_tab(doc);
        }
        self.prefs.add_recent(p.clone());
        self.prefs.save();
        self.refresh_recent_menu();
        self.status = format!("Opened {}", p.display());
        self.ctx.request_repaint();
    }

    /// The gallery's Free Hand Canvas card: an empty `.alpdiag` in a new tab.
    fn new_canvas(&mut self) {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let document = alp_dac::Document {
            magic: alp_dac::MAGIC.into(),
            schema_version: alp_dac::SCHEMA_VERSION,
            id: format!("canvas-{nanos}"),
            revision: 0,
            items: Vec::new(),
            links: Vec::new(),
        };
        self.gallery = None;
        let was_pristine = self.doc.pristine();
        self.flush_code();
        let mut doc = Doc::new(
            Editor::with_context(&self.ctx, ""),
            FileInfo::untitled(),
            self.serial,
        );
        doc.diagram = Some(DiagramDoc {
            view: CompositeView::new(&self.ctx, document),
            stored: None,
            saved_revision: 0,
        });
        self.serial += 1;
        if was_pristine {
            self.doc = doc;
        } else {
            self.push_tab(doc);
        }
        self.ctx.request_repaint();
    }

    /// Save the open `.alpdiag` (`as_new` asks for a new file).
    fn save_diagram(&mut self, as_new: bool) {
        let Some(d) = self.doc.diagram.as_mut() else {
            return;
        };
        let document = d.view.doc.document().clone();
        let result = match (&mut d.stored, as_new) {
            (Some(stored), false) => stored.save(&document),
            _ => {
                let stem = self
                    .doc
                    .file
                    .path
                    .as_ref()
                    .and_then(|p| p.file_stem())
                    .map_or("Untitled".into(), |s| s.to_string_lossy().into_owned());
                let dialog = rfd::FileDialog::new()
                    .add_filter("Alpana canvas", &["alpdiag"])
                    .set_file_name(format!("{stem}.alpdiag"));
                let Some(path) = dialog.save_file() else {
                    return;
                };
                alp_dac::persistence::save_new(&path, &document).map(|s| {
                    self.doc.file.path = Some(path);
                    d.stored = Some(s);
                })
            }
        };
        match result {
            Ok(()) => {
                d.saved_revision = document.revision;
                self.status = "Saved".into();
            }
            Err(e) => self.status = format!("Cannot save: {e}"),
        }
    }

    /// Show the New Diagram gallery (File > New Diagram, ⌘N, launch).
    fn open_gallery(&mut self) {
        self.status.clear();
        let mut gallery = Gallery::new(alp_diagrams::registry().all());
        gallery.set_recent(self.prefs.recent_files.clone());
        self.gallery = Some(gallery);
    }

    /// Open the clipboard's text as a new untitled document (the gallery's Paste from Clipboard).
    /// The text is untrusted Mermaid: it is only parsed, and a size over 10 MB is refused.
    fn paste_clipboard_document(&mut self) {
        let text = arboard::Clipboard::new().and_then(|mut c| c.get_text());
        match paste_decision(text.ok()) {
            Paste::Open(t) => self.load(&t, FileInfo::untitled()),
            Paste::Empty => self.status = alp_i18n::tr("gallery-paste-empty"),
            Paste::TooBig => self.status = alp_i18n::tr("gallery-paste-too-big"),
        }
    }

    fn gallery_event(&mut self, ev: GalleryEvent) {
        match ev {
            GalleryEvent::Create { text, .. } => self.load(&text, FileInfo::untitled()),
            GalleryEvent::CreateCanvas => self.new_canvas(),
            GalleryEvent::OpenFile => self.open_dialog(),
            GalleryEvent::PasteClipboard => self.paste_clipboard_document(),
            GalleryEvent::OpenRecent(path) => self.open_path(path),
            GalleryEvent::Cancel => self.gallery = None,
        }
    }

    fn file_dialog(&self) -> rfd::FileDialog {
        let dialog = rfd::FileDialog::new();
        match dialog_start_dir(
            self.doc.file.path.as_deref(),
            &self.prefs.recent_files,
            dirs::document_dir().as_deref(),
            dirs::home_dir().as_deref(),
        ) {
            Some(dir) => dialog.set_directory(dir),
            None => dialog,
        }
    }

    fn suggested_file_stem(&self, fallback: &str) -> String {
        let title = self
            .doc
            .editor
            .engine()
            .model()
            .and_then(|model| model.diagram_property("title"))
            .and_then(|value| value.as_str().map(str::to_owned));
        document_file_stem(self.doc.file.path.as_deref(), title.as_deref(), fallback)
    }

    fn open_dialog(&mut self) {
        let dialog = self.file_dialog();
        // Unknown file type registrations can make .mmd files unselectable on macOS.
        #[cfg(not(target_os = "macos"))]
        let dialog = dialog.add_filter("Mermaid", &["mmd", "mermaid", "md", "alpdiag"]);
        if let Some(p) = dialog.pick_file() {
            self.open_path(p);
        }
    }

    fn save(&mut self, as_new: bool) {
        if self.doc.diagram.is_some() {
            self.save_diagram(as_new);
            return;
        }
        if !as_new && self.doc.md.is_some() {
            self.save_md();
            return;
        }
        self.flush_code();
        let path = match (&self.doc.file.path, as_new) {
            (Some(p), false) => p.clone(),
            _ => match self
                .file_dialog()
                .add_filter("Mermaid", &["mmd"])
                .set_file_name(format!("{}.mmd", self.suggested_file_stem("Untitled")))
                .save_file()
            {
                Some(p) => p,
                None => return,
            },
        };
        let file = TextFile {
            text: self.doc.editor.save_text(),
            bom: self.doc.file.bom,
            line_ending: self.doc.file.line_ending,
        };
        if self.doc.file.path.as_ref() == Some(&path)
            && self.doc.file.disk_fingerprint.is_some()
            && disk_fingerprint(&path) != self.doc.file.disk_fingerprint
        {
            let answer = rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Warning)
                .set_title("File changed on disk")
                .set_description("This file has changed or was removed since it was opened. Overwrite it with your current changes?")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show();
            if answer != rfd::MessageDialogResult::Yes {
                self.status = "Save canceled: file changed on disk".into();
                return;
            }
        }
        match alp_io::save_atomic(&path, &file) {
            Ok(()) => {
                self.doc.file.path = Some(path.clone());
                self.doc.md = None;
                self.doc.file.disk_fingerprint = disk_fingerprint(&path);
                self.doc.editor.mark_saved();
                self.prefs.add_recent(path.clone());
                self.prefs.save();
                self.refresh_recent_menu();
                self.status = format!("Saved {}", path.display());
                if self.doc.tofu_draft.as_ref().is_some_and(TofuDraft::edited) {
                    self.status = format!(
                        "{}. {}",
                        self.status,
                        alp_i18n::tr("code-tofu-unsaved-draft")
                    );
                }
            }
            Err(e) => self.status = format!("Save failed: {e}"),
        }
    }

    fn export_diagram(&mut self) {
        self.flush_code();
        let empty = match &self.doc.diagram {
            Some(d) => d.view.doc.item_count() == 0,
            None => self.doc.editor.engine().elements().is_empty(),
        };
        if empty {
            self.status = "Nothing to export".into();
            return;
        }
        self.choosing_export_format = true;
    }

    fn choose_export_format(&mut self, ctx: &egui::Context) {
        if !self.choosing_export_format {
            return;
        }
        let mut selected = None;
        let draft_edited = self.doc.tofu_draft.as_ref().is_some_and(TofuDraft::edited);
        let tofu_ready = self
            .doc
            .tofu
            .as_ref()
            .is_some_and(|p| p.generated.is_some());
        let mut cancel = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        egui::Modal::new(egui::Id::unique("export_format")).show(ctx, |ui| {
            ui.heading(alp_i18n::tr("export-title"));
            if draft_edited {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    alp_i18n::tr("export-tofu-draft"),
                );
            }
            ui.label(alp_i18n::tr("export-choose"));
            if ui.button("PNG image").clicked() {
                selected = Some(ExportFormat::Png);
            }
            if ui.button("SVG image").clicked() {
                selected = Some(ExportFormat::Svg);
            }
            // Shapes of other types are not Mermaid (ADR-0028): Mermaid and Markdown export wait
            // until they are gone.
            let foreign = self.doc.diagram.is_none() && self.doc.editor.engine().has_foreign();
            let hint = alp_i18n::tr("export-foreign-hint");
            if ui
                .add_enabled(!foreign, egui::Button::new("Mermaid + icon packs"))
                .on_disabled_hover_text(&hint)
                .clicked()
            {
                selected = Some(ExportFormat::Mermaid);
            }
            if ui.button(alp_i18n::tr("export-pdf")).clicked() {
                selected = Some(ExportFormat::Pdf);
            }
            if self.doc.diagram.is_none()
                && ui
                    .add_enabled(!foreign, egui::Button::new(alp_i18n::tr("export-markdown")))
                    .on_disabled_hover_text(&hint)
                    .clicked()
            {
                selected = Some(ExportFormat::Markdown);
            }
            let python = match (&self.doc.diagram, self.doc.editor.engine().kind()) {
                (Some(_), _) => Some(alp_i18n::tr("export-python-diagrams")),
                (None, Some(k)) => match k.python_target() {
                    alp_core::PythonTarget::Unavailable => None,
                    alp_core::PythonTarget::Graphviz => {
                        Some(alp_i18n::tr("export-python-graphviz"))
                    }
                    alp_core::PythonTarget::Diagrams => {
                        Some(alp_i18n::tr("export-python-diagrams"))
                    }
                },
                (None, None) => None,
            };
            if python.is_some_and(|label| ui.button(label).clicked()) {
                selected = Some(ExportFormat::Python);
            }
            if tofu_ready && ui.button(alp_i18n::tr("export-tofu")).clicked() {
                selected = Some(ExportFormat::OpenTofu);
            }
            if ui.button(alp_i18n::tr("export-cancel")).clicked() {
                cancel = true;
            }
        });
        if cancel {
            self.choosing_export_format = false;
        }
        if let Some(format) = selected {
            self.choosing_export_format = false;
            let drops = self.doc.diagram.is_none()
                && format == ExportFormat::Mermaid
                && mermaid_drops_tofu(self.doc.editor.engine().tofu());
            if mermaid_export_step(drops) == MermaidExportStep::Confirm {
                self.confirming_mermaid_loss = true;
            } else {
                self.export_selected(ctx, format);
            }
        }
    }

    /// A26: exporting Mermaid drops the layout block, and with it every `tofu` property and kept
    /// block. Name that, and write nothing unless the answer is yes.
    fn confirm_mermaid_loss(&mut self, ctx: &egui::Context) {
        if !self.confirming_mermaid_loss {
            return;
        }
        let mut accept = false;
        let mut cancel = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        egui::Modal::new(egui::Id::unique("export_mermaid_loss")).show(ctx, |ui| {
            ui.heading(alp_i18n::tr("export-tofu-loss-title"));
            ui.label(alp_i18n::tr("export-tofu-loss"));
            ui.horizontal(|ui| {
                if ui.button(alp_i18n::tr("export-tofu-loss-accept")).clicked() {
                    accept = true;
                }
                if ui.button(alp_i18n::tr("export-cancel")).clicked() {
                    cancel = true;
                }
            });
        });
        if accept || cancel {
            self.confirming_mermaid_loss = false;
        }
        if accept {
            self.export_selected(ctx, ExportFormat::Mermaid);
        }
    }

    /// T6: write the five OpenTofu files into a chosen folder, after the confirmations of §13.
    fn export_tofu(&mut self) {
        let Some(files) = self
            .doc
            .tofu
            .as_ref()
            .and_then(|p| p.generated.as_ref())
            .map(|g| g.files.clone())
        else {
            self.status = alp_i18n::tr_args(
                "export-failed",
                &[("reason", &alp_i18n::tr("export-tofu-none"))],
            );
            return;
        };
        let Some(dir) = self.file_dialog().pick_folder() else {
            return;
        };
        let added: Vec<(String, String)> = match self.doc.editor.engine().tofu() {
            Some(alp_core::TofuSidecar::V1(data)) => data
                .files
                .iter()
                .map(|f| (f.name.clone(), f.text.clone()))
                .collect(),
            _ => Vec::new(),
        };
        let mut plan = match alp_export::tofu::plan(&dir, &files) {
            Ok(plan) => plan,
            Err(e) => {
                self.status = alp_i18n::tr_args("export-failed", &[("reason", &e.to_string())]);
                return;
            }
        };
        match alp_export::tofu::plan_added(&dir, &added) {
            Ok(existing) => plan.overwrite.extend(existing),
            Err(e) => {
                self.status = alp_i18n::tr_args("export-failed", &[("reason", &e.to_string())]);
                return;
            }
        }
        if plan.needs_confirmation() || !plan.overwrite.is_empty() {
            let mut lines: Vec<String> = Vec::new();
            lines.extend(
                plan.overwrite
                    .iter()
                    .map(|p| format!("Replace {}", p.display())),
            );
            lines.extend(
                plan.shadows
                    .iter()
                    .map(|s| format!("{} may shadow {}", s.target, s.existing)),
            );
            lines.extend(plan.overrides.iter().map(|p| format!("Override file {p}")));
            if lines.is_empty() {
                lines.push(format!("{} already holds OpenTofu files.", dir.display()));
            }
            let go = rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Warning)
                .set_title(alp_i18n::tr("export-tofu-confirm-title"))
                .set_description(lines.join("\n"))
                .set_buttons(rfd::MessageButtons::OkCancel)
                .show();
            if go != rfd::MessageDialogResult::Ok {
                return;
            }
        }
        // Optional: format with `tofu fmt -` on a worker; any failure or cancel keeps the text
        // as generated (NFR-012).
        if self.tofu_fmt.is_some() {
            return;
        }
        if let Some(tofu) = alp_export::tofu::locate_tofu() {
            let ask = rfd::MessageDialog::new()
                .set_title(alp_i18n::tr("export-tofu-fmt-title"))
                .set_description(alp_i18n::tr("export-tofu-fmt"))
                .set_buttons(rfd::MessageButtons::YesNo)
                .show();
            if ask == rfd::MessageDialogResult::Yes {
                let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                let (tx, rx) = std::sync::mpsc::channel();
                let (flag, input, ctx) = (cancel.clone(), files.clone(), self.ctx.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(alp_export::tofu::format_cancellable(
                        &input,
                        Some(&tofu),
                        &flag,
                    ));
                    ctx.request_repaint();
                });
                self.tofu_fmt = Some(PendingTofuFmt {
                    rx,
                    cancel,
                    dir,
                    files,
                    added,
                });
                self.status = alp_i18n::tr("export-tofu-formatting");
                return;
            }
        }
        self.finish_tofu_export(&dir, &files, &added);
    }

    /// Writes the five files (and the added ones) and reports the outcome.
    fn finish_tofu_export(&mut self, dir: &Path, files: &[String; 5], added: &[(String, String)]) {
        let written = alp_export::tofu::write(dir, files)
            .and_then(|()| alp_export::tofu::write_added(dir, added));
        if let Err(e) = &written {
            tracing::warn!("OpenTofu export failed: {e}");
        }
        self.status = match written {
            Ok(()) => alp_i18n::tr_args("export-done", &[("path", &dir.display().to_string())]),
            Err(e) => alp_i18n::tr_args("export-failed", &[("reason", &e.to_string())]),
        };
    }

    /// Per frame: shows the Formatting window and finishes the export when the worker ends.
    /// A failure or a cancel writes the files as generated.
    fn tofu_fmt_poll(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.tofu_fmt.as_ref() else {
            return;
        };
        match pending.rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                let mut cancel = false;
                egui::Window::new(alp_i18n::tr("export-tofu-fmt-title"))
                    .collapsible(false)
                    .resizable(false)
                    .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                    .show(ctx, |ui| {
                        ui.label(alp_i18n::tr("export-tofu-formatting"));
                        cancel = ui.button(alp_i18n::tr("export-tofu-fmt-cancel")).clicked();
                    });
                if cancel {
                    pending
                        .cancel
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
            result => {
                let Some(done) = self.tofu_fmt.take() else {
                    return;
                };
                let files = match result {
                    Ok(Ok(formatted)) => formatted,
                    Ok(Err(e)) => {
                        tracing::warn!("tofu fmt: {e}; writing the files as generated");
                        done.files
                    }
                    Err(_) => done.files,
                };
                self.finish_tofu_export(&done.dir, &files, &done.added);
            }
        }
    }

    fn export_selected(&mut self, ctx: &egui::Context, format: ExportFormat) {
        if format == ExportFormat::OpenTofu {
            self.export_tofu();
            return;
        }
        let extension = format.extension();
        let stem = self.suggested_file_stem("diagram");
        let Some(p) = self
            .file_dialog()
            .add_filter(extension.to_ascii_uppercase(), &[extension])
            .set_file_name(format!("{stem}.{extension}"))
            .save_file()
        else {
            return;
        };
        let selected_path = p.clone();
        let p = match export_path(p, format) {
            Ok(value) => value,
            Err(message) => {
                self.status = format!("Export failed: {message}");
                return;
            }
        };
        if p != selected_path
            && p.exists()
            && rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Warning)
                .set_title("Replace exported file?")
                .set_description(format!("{} already exists. Replace it?", p.display()))
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                != rfd::MessageDialogResult::Yes
        {
            return;
        }
        if format == ExportFormat::Python && self.doc.diagram.is_none() {
            let engine = self.doc.editor.engine();
            let (Some(_), Some(_)) = (engine.kind(), engine.model()) else {
                self.status = alp_i18n::tr_args(
                    "export-failed",
                    &[("reason", &alp_i18n::tr("code-python-no-model"))],
                );
                return;
            };
            let code = alp_sync::python::for_document(engine);
            self.status = match write_export_atomic(&p, |file| file.write_all(code.as_bytes())) {
                Ok(()) => alp_i18n::tr_args("export-done", &[("path", &p.display().to_string())]),
                Err(e) => alp_i18n::tr_args("export-failed", &[("reason", &e.to_string())]),
            };
            return;
        }
        if format == ExportFormat::Python {
            let Some(d) = &self.doc.diagram else {
                return;
            };
            let generated = match alp_dac::python::generate(d.view.doc.document()) {
                Ok(g) => g,
                Err(e) => {
                    self.status = format!("Export failed: {e}");
                    return;
                }
            };
            let skipped = generated.skipped.len();
            self.status =
                match write_export_atomic(&p, |file| file.write_all(generated.code.as_bytes())) {
                    Ok(()) if skipped == 0 => format!("Exported {}", p.display()),
                    Ok(()) => format!(
                        "Exported {} ({skipped} item(s) are not part of the Diagrams subset)",
                        p.display()
                    ),
                    Err(e) => format!("Export failed: {e}"),
                };
            return;
        }
        if format == ExportFormat::Mermaid && self.doc.diagram.is_some() {
            self.export_blocks(&p);
            return;
        }
        if format == ExportFormat::Mermaid {
            self.export_mermaid_with_packs(&p);
            return;
        }
        if format == ExportFormat::Markdown {
            let Some(text) = self.markdown_export() else {
                self.status = alp_i18n::tr("export-markdown-unavailable");
                return;
            };
            self.status = match write_export_atomic(&p, |file| file.write_all(text.as_bytes())) {
                Ok(()) => alp_i18n::tr_args("export-done", &[("path", &p.display().to_string())]),
                Err(e) => alp_i18n::tr_args("export-failed", &[("reason", &e.to_string())]),
            };
            return;
        }
        if format == ExportFormat::Svg || format == ExportFormat::Pdf {
            let svg = match &self.doc.diagram {
                Some(d) => d.view.export_svg(),
                None => self.doc.editor.export_svg(),
            };
            let Some(svg) = svg else {
                self.status = "Nothing to export".into();
                return;
            };
            let bytes = if format == ExportFormat::Pdf {
                match export_ext::pdf_from_svg(&svg) {
                    Ok(pdf) => pdf,
                    Err(e) => {
                        self.status = alp_i18n::tr_args("export-failed", &[("reason", &e)]);
                        return;
                    }
                }
            } else {
                svg.into_bytes()
            };
            self.status = match write_export_atomic(&p, |file| file.write_all(&bytes)) {
                Ok(()) => format!("Exported {}", p.display()),
                Err(e) => format!("Export failed: {e}"),
            };
        } else {
            let image = match &self.doc.diagram {
                Some(d) => d.view.export_rgba(ctx, 2.0),
                None => self.doc.editor.export_rgba(ctx, 2.0),
            };
            let Some((w, h, rgba)) = image else {
                self.status = "Nothing to export".into();
                return;
            };
            let res = write_export_atomic(&p, |file| {
                let mut encoder = png::Encoder::new(file, w, h);
                encoder.set_color(png::ColorType::Rgba);
                encoder.set_depth(png::BitDepth::Eight);
                let mut png_writer = encoder.write_header().map_err(std::io::Error::other)?;
                png_writer
                    .write_image_data(&rgba)
                    .map_err(std::io::Error::other)?;
                png_writer.finish().map_err(std::io::Error::other)
            });
            self.status = match res {
                Ok(()) => format!("Exported {}", p.display()),
                Err(e) => format!("Export failed: {e}"),
            };
        }
    }

    /// Export a mixed canvas to Mermaid: one `<name>-<block id>.mmd` file per block, next to `p`.
    fn export_blocks(&mut self, p: &Path) {
        let Some(d) = &self.doc.diagram else {
            return;
        };
        let mut files: Vec<(String, String)> = d
            .view
            .doc
            .block_files()
            .into_iter()
            .map(|(id, _, text)| (id, text))
            .collect();
        // The free shapes, groups and links go into one flowchart of their own.
        let (shapes, left_out) = match alp_dac::mermaid::flowchart(d.view.doc.document()) {
            Ok(f) => (
                f.text,
                f.left_out
                    .iter()
                    .filter(|l| !l.contains("exported as its own file"))
                    .count(),
            ),
            Err(e) => {
                self.status = format!("Export failed: {e}");
                return;
            }
        };
        if let Some(text) = shapes {
            files.push(("shapes".into(), text));
        }
        if files.is_empty() {
            self.status = "Nothing to export".into();
            return;
        }
        let dir = p.parent().unwrap_or(Path::new("."));
        let stem = p
            .file_stem()
            .map_or("diagram".into(), |s| s.to_string_lossy().into_owned());
        let safe = |s: &str| {
            s.chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect::<String>()
        };
        let paths: Vec<PathBuf> = files
            .iter()
            .map(|(id, _)| dir.join(format!("{stem}-{}.mmd", safe(id))))
            .collect();
        if let Some(existing) = paths.iter().find(|q| q.exists()) {
            self.status = format!("Export cancelled: {} already exists", existing.display());
            return;
        }
        for ((_, text), path) in files.into_iter().zip(&paths) {
            let file = TextFile {
                text,
                bom: false,
                line_ending: alp_io::LineEnding::Lf,
            };
            if let Err(e) = alp_io::save_atomic(path, &file) {
                self.status = format!("Export failed: {e}");
                return;
            }
        }
        let note = if left_out > 0 {
            format!(" ({left_out} item(s) such as links into blocks cannot be written as Mermaid)")
        } else {
            String::new()
        };
        self.status = format!(
            "Exported {} Mermaid files to {}{note}",
            paths.len(),
            dir.display()
        );
    }

    /// File ▸ Export ▸ Mermaid + icon packs: the Mermaid text, the icon packs it uses and a
    /// README next to it (spec `docs/ENTERPRISE_HLD_SPEC.md` §11.2). Canvas-only styles are not
    /// Mermaid, so they are dropped after a confirmation (§5.3).
    fn export_mermaid_with_packs(&mut self, path: &std::path::Path) {
        if !self.doc.editor.engine().styles().is_empty() {
            let go = rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Warning)
                .set_title("Export Mermaid")
                .set_description(
                    "Dotted lines, colours and other canvas-only styles are not part of Mermaid. \
                     They stay in your Alpana file but are left out of this export.",
                )
                .set_buttons(rfd::MessageButtons::OkCancel)
                .show();
            if go != rfd::MessageDialogResult::Ok {
                return;
            }
        }
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("diagram")
            .to_owned();
        let engine = self.doc.editor.engine();
        let codes: Vec<String> = engine
            .model()
            .map(|m| {
                engine
                    .elements()
                    .iter()
                    .filter_map(|e| m.property(e.id, "icon")?.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let files = alp_export::mermaid_with_icon_packs(&name, self.doc.editor.source(), &codes);
        let dir = path.parent().unwrap_or_else(|| std::path::Path::new("."));
        // The native save dialog asks about the chosen file, but not the generated icon files.
        // It may also differ from the actual output if the export stem was sanitized.
        let conflicts = files.iter().any(|f| {
            let target = dir.join(&f.path);
            target != path && target.exists()
        });
        if conflicts
            && rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Warning)
                .set_title("Replace exported files?")
                .set_description("Some generated export files already exist. Replace them?")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                != rfd::MessageDialogResult::Yes
        {
            return;
        }
        let res = (|| -> std::io::Result<()> {
            for f in &files {
                let target = dir.join(&f.path);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                write_export_atomic(&target, |file| file.write_all(f.text.as_bytes()))?;
            }
            Ok(())
        })();
        self.status = match res {
            Ok(()) => format!(
                "Exported {} ({} files)",
                dir.join(&files[0].path).display(),
                files.len()
            ),
            Err(e) => format!("Export failed: {e}"),
        };
    }

    /// Debounce Code tab edits (150 ms, spec §9.5) and pick up changes made on the canvas.
    fn drive_sync(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        if self.doc.debounce.poll(now).is_some() {
            self.doc.submit_analysis(ctx);
            self.doc.code.invalidate_highlight();
        }
        if let Some(msg) = self.doc.take_analysis() {
            self.status = format!("Code analysis failed: {msg}");
        }
        if let Some(deadline) = self.doc.debounce.deadline() {
            ctx.request_repaint_after(deadline.saturating_duration_since(now));
        } else if self.doc.analysis_pending() {
            // The worker repaints when its result is ready; keep the buffer until then.
        } else if self.doc.editor.engine().revision() != self.doc.synced_revision {
            // A canvas edit, undo or inspector change rewrote the text.
            self.sync_buffer();
        }
    }

    /// Code > Format Document (⇧⌥F, spec §9.7): the canonical style, one undo step. The reason
    /// goes to the status bar when it cannot, for example because it would drop comments.
    fn format_document(&mut self) {
        if self.doc.diagram.is_some() {
            return;
        }
        self.flush_code();
        if self.doc.editor.has_errors() {
            self.status = "Cannot format: the code has errors".into();
            return;
        }
        self.status = match self.doc.editor.format_document() {
            Ok(r) if r.is_noop() => "Already formatted".into(),
            Ok(_) => {
                self.sync_buffer();
                "Formatted document".into()
            }
            Err(e) => format!("Cannot format: {e}"),
        };
    }

    /// ⌘Z / ⇧⌘Z in the Code tab: typing still in the debounce joins the document history first,
    /// then the document steps back or forward, so the code and the canvas share one undo stack.
    fn code_history(&mut self, undo: bool) {
        self.flush_code();
        match self.doc.editor.step_code_history(undo) {
            Ok(_) => self.sync_buffer(),
            Err(_) => {
                self.status = if undo {
                    "Nothing to undo".into()
                } else {
                    "Nothing to redo".into()
                };
            }
        }
    }

    fn apply_fix(&mut self, diag: usize, fix: usize) {
        if self.doc.buffer != self.doc.editor.source() {
            self.status = "Wait a moment: the code changed since this problem was found".into();
            return;
        }
        let Some(edits) = self
            .analysis()
            .diagnostics
            .get(diag)
            .and_then(|d| d.fixes.get(fix))
            .map(|f| f.edits.clone())
        else {
            return;
        };
        if let Some(new_body) = apply_edits(&self.doc.buffer, &edits) {
            self.doc
                .editor
                .set_source(&new_body, SourceChange::External);
            self.sync_buffer();
        }
    }
}

/// Status bar height including its top separator.
const STATUS_H: f32 = 28.0;
/// Height of the validity chip in the status bar.
const CHIP_H: f32 = 18.0;
/// Width of the longest left margin the band keeps for the traffic lights.
const BAND_LEFT: f32 = 78.0;
/// Right margin of the band (see `band_frame`).
const BAND_RIGHT: f32 = 12.0;

/// The validity chip's text: a diagram that holds shapes that are not Mermaid is not Mermaid.
fn validity_text(has_foreign: bool) -> &'static str {
    if has_foreign {
        "Not Mermaid: Python only"
    } else {
        "Valid Mermaid"
    }
}

/// The glyph in front of a status bar chip.
#[derive(Clone, Copy)]
enum ChipGlyph {
    Check,
    Severity(Severity),
}

/// A clickable status indicator. Only warnings and errors need a tinted background.
fn status_chip(
    ui: &mut egui::Ui,
    theme: &Theme,
    glyph: ChipGlyph,
    text: &str,
    tooltip: &str,
) -> egui::Response {
    const GLYPH: f32 = 12.0;
    const GAP: f32 = 4.0;
    const PAD: f32 = 8.0;
    let (bg, color) = match glyph {
        ChipGlyph::Check => (theme.panel_bg(), theme.success()),
        ChipGlyph::Severity(Severity::Error) => (theme.error_soft(), theme.text_primary()),
        ChipGlyph::Severity(_) => (
            theme.hue_soft(Hue::Turmeric.index()),
            theme.hue_ink(Hue::Turmeric.index()),
        ),
    };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font(ui.ctx(), Role::Label), color);
    let size = egui::vec2(PAD * 2.0 + GLYPH + GAP + galley.size().x, CHIP_H);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let deepen = if theme.appearance.is_dark() {
            egui::Color32::from_white_alpha(14)
        } else {
            egui::Color32::from_black_alpha(14)
        };
        let fill = if resp.is_pointer_button_down_on() {
            bg.blend(deepen).blend(deepen)
        } else if resp.hovered() {
            bg.blend(deepen)
        } else {
            bg
        };
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same((rect.height() / 2.0) as u8),
            fill,
        );
        let g = egui::Rect::from_center_size(
            egui::pos2(rect.left() + PAD + GLYPH / 2.0, rect.center().y),
            egui::vec2(GLYPH, GLYPH),
        );
        match glyph {
            ChipGlyph::Check => {
                let stroke = egui::Stroke::new(1.5, theme.success());
                paint_icon(ui.painter(), ToolIcon::Check, g, stroke);
            }
            ChipGlyph::Severity(s) => paint_severity_icon(ui.painter(), g, s, ui.visuals()),
        }
        let pos = egui::pos2(g.right() + GAP, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(pos, galley, color);
        if resp.has_focus() {
            focus_ring(ui.painter(), rect, theme);
        }
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), text));
    resp.on_hover_text(tooltip)
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// One row of a menu: 24 pt high, `RADIUS_ROW` hover wash, a check column in front of the text.
fn menu_item(ui: &mut egui::Ui, theme: &Theme, text: &str, checked: bool) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        font(ui.ctx(), Role::Body),
        theme.text_primary(),
    );
    let w = (S4 + 14.0 + S4 + galley.size().x + S5).max(ui.available_width());
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 24.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.painter().rect_filled(
                rect,
                egui::CornerRadius::same(RADIUS_ROW),
                theme.control_hover(),
            );
        }
        if checked {
            let c = egui::Rect::from_center_size(
                egui::pos2(rect.left() + S4 + 7.0, rect.center().y),
                egui::vec2(12.0, 12.0),
            );
            let stroke = egui::Stroke::new(1.5, theme.text_primary());
            paint_icon(ui.painter(), ToolIcon::Check, c, stroke);
        }
        let pos = egui::pos2(
            rect.left() + S4 + 14.0 + S4,
            rect.center().y - galley.size().y / 2.0,
        );
        ui.painter().galley(pos, galley, theme.text_primary());
    }
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), checked, text)
    });
    resp
}

impl App {
    /// File name shown in the band: the document's file name, or "Untitled.mmd".
    fn document_name(&self) -> String {
        self.doc
            .file
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or("Untitled.mmd".into(), |n| n.to_string_lossy().into_owned())
    }

    /// The 40 pt threshold band that doubles as the title bar: document name, the Canvas and
    /// Code tabs, and (Canvas tab) tool, zoom, arrange/export and panel controls. Dragging empty
    /// band moves the window; double-clicking it maximizes.
    fn band(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let ctx = ui.ctx().clone();
        let name = self.document_name();
        let dirty = self.doc.dirty();
        let out = egui::Panel::top("band")
            .frame(band_frame(theme))
            .show_separator_line(false)
            .exact_size(BAND_H)
            .show(ui, |ui| {
                let inner = ui.max_rect();
                let full = egui::Rect::from_min_max(
                    egui::pos2(inner.left() - BAND_LEFT, inner.top()),
                    egui::pos2(inner.right() + BAND_RIGHT, inner.bottom()),
                );
                // Registered first, so every control added later sits above it.
                let drag = ui.interact(
                    full,
                    ui.scope_id().with("drag"),
                    egui::Sense::click_and_drag(),
                );
                if drag.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if drag.double_clicked() {
                    let maximized = ctx.input(|i| i.viewport().maximized).unwrap_or(false);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                }
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let canvas = self.doc.tab == Tab::Canvas;
                    if canvas {
                        let flag = self.doc.panels().0;
                        if icon_only_on(ui, Surface::Band, ToolIcon::SidebarLeft, "Palette", *flag)
                            .clicked()
                        {
                            *flag = !*flag;
                        }
                        ui.add_space(8.0);
                    }
                    let compact = full.width() < 1080.0;
                    let max_title_w = if compact { 155.0 } else { 220.0 };
                    self.band_left(ui, theme, &name, dirty, max_title_w);
                    if self.doc.tab == Tab::Canvas {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.band_right(ui, theme, compact);
                        });
                    }
                });
            });

        paint_band_edge(
            ui.painter(),
            out.response.rect.translate(egui::vec2(0.0, -0.5)),
            theme,
        );
    }

    /// Document name, the edited dot and the Canvas / Code tabs.
    fn band_left(
        &mut self,
        ui: &mut egui::Ui,
        theme: &Theme,
        name: &str,
        dirty: bool,
        max_title_w: f32,
    ) {
        let ctx = ui.ctx().clone();
        ui.scope(|ui| {
            ui.set_max_width(max_title_w);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(name)
                        .font(font(&ctx, Role::Title))
                        .color(theme.band_text()),
                )
                .truncate()
                .selectable(false),
            );
        });
        if dirty {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
            ui.painter()
                .circle_filled(rect.center(), 3.0, theme.band_text_muted());
            resp.on_hover_text("Edited");
        }
        // Leave room for document actions to the right of the view switch.
        let centre = ctx.content_rect().center().x;
        ui.add_space((centre - 94.0 - ui.cursor().left()).max(12.0));
        let before = self.doc.tab;
        let tabs = band_tab_labels();
        let selected = match self.doc.tab {
            Tab::Canvas => 0,
            Tab::Code => 1,
        };
        let hues = [theme.accent(), theme.accent()];
        match bindu_tabs_hued(
            ui,
            theme,
            Surface::Band,
            "tabs",
            &tabs,
            selected,
            false,
            &hues,
        ) {
            Some(0) => self.doc.tab = Tab::Canvas,
            Some(_) => self.doc.tab = Tab::Code,
            None => {}
        }
        if before == Tab::Code && self.doc.tab != Tab::Code {
            self.flush_code();
        }
    }

    /// Document actions, laid out from the inspector toggle towards the centre.
    fn band_right(&mut self, ui: &mut egui::Ui, theme: &Theme, compact: bool) {
        ui.spacing_mut().item_spacing.x = 5.0;
        let band = Surface::Band;
        if icon_only_on(
            ui,
            band,
            ToolIcon::SidebarRight,
            "Inspector",
            *self.doc.panels().1,
        )
        .clicked()
        {
            let flag = self.doc.panels().1;
            *flag = !*flag;
        }
        if primary_button(ui, theme, "Export")
            .on_hover_text("Export PNG / SVG / Mermaid + icon packs\u{2026}")
            .clicked()
        {
            self.export_diagram();
        }
        let action = |ui: &mut egui::Ui, icon, label: &str| {
            if compact {
                icon_only_on(ui, band, icon, label, false)
            } else {
                icon_button_on(ui, band, icon, label, false)
            }
        };
        if action(ui, ToolIcon::Arrange, &alp_i18n::tr("toolbar-auto-adjust")).clicked() {
            self.flush_code();
            self.doc.arrange();
        }
        let redraw = ui
            .add_enabled_ui(self.doc.can_redraw(), |ui| {
                icon_only_on(
                    ui,
                    band,
                    ToolIcon::Redraw,
                    &alp_i18n::tr("toolbar-redraw-canvas"),
                    false,
                )
            })
            .inner;
        if redraw.clicked() {
            self.flush_code();
            self.doc.redraw_confirm = true;
        }
        ui.add_space(6.0);
        for (undo, icon, label) in [
            (false, ToolIcon::Redo, "Redo (⇧⌘Z)"),
            (true, ToolIcon::Undo, "Undo (⌘Z)"),
        ] {
            let available = match &self.doc.diagram {
                Some(d) => {
                    if undo {
                        d.view.doc.can_undo()
                    } else {
                        d.view.doc.can_redo()
                    }
                }
                None => {
                    if undo {
                        self.doc.editor.can_undo()
                    } else {
                        self.doc.editor.can_redo()
                    }
                }
            };
            if ui
                .add_enabled_ui(available, |ui| icon_only_on(ui, band, icon, label, false))
                .inner
                .clicked()
            {
                let action = if undo {
                    alp_canvas::CanvasAction::Undo
                } else {
                    alp_canvas::CanvasAction::Redo
                };
                if let Some(d) = &mut self.doc.diagram {
                    d.view.doc.apply(&[action]);
                } else {
                    let _ = self.doc.editor.dispatch(action);
                }
            }
        }
    }
}

impl App {
    /// A 11 pt status label that never takes part in text selection and truncates if cramped.
    fn fact(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
        let font = font(ui.ctx(), Role::Label);
        ui.add(
            egui::Label::new(egui::RichText::new(text).font(font).color(color))
                .truncate()
                .selectable(false),
        );
    }

    /// The 24 pt status bar: diagram facts and status text on the left; validity chip and the
    /// snap, minimap and appearance controls on the right. Always rendered (including on Gallery)
    /// and never lets long left-side status strings push right-side controls off-screen.
    fn status_bar(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let in_gallery = self.gallery.is_some();
        let a = self.analysis();
        let canvas_items = self.doc.diagram.as_ref().map(|d| d.view.doc.item_count());
        let draft_errors = self.doc.editor.engine().draft_edges().len();
        let (errors, warnings) = if canvas_items.is_some() {
            (0, 0)
        } else {
            (a.errors() + draft_errors, a.warnings())
        };
        let kind = if canvas_items.is_some() {
            "Mixed canvas".to_owned()
        } else {
            a.kind_name.unwrap_or("Unknown diagram type").to_owned()
        };
        let direction = a
            .model
            .as_ref()
            .and_then(|m| m.diagram_property("direction"))
            .and_then(|v| v.as_str().map(str::to_owned));
        let count = match canvas_items {
            Some(n) => plural(n, "item", "items"),
            None => plural(
                self.doc.editor.engine().elements().len(),
                "element",
                "elements",
            ),
        };
        let preset = preset_name(self.doc.editor.engine());
        let offered = self.refresh_tofu();
        let pane = self.doc.tofu.as_ref().filter(|_| offered);
        let excluded = pane.map_or(0, |p| p.excluded);
        let tofu_count = |severity| {
            pane.map_or(0, |p| {
                p.diagnostics
                    .iter()
                    .filter(|d| d.severity == severity)
                    .count()
            })
        };
        let (tofu_errors, tofu_warnings) =
            (tofu_count(Severity::Error), tofu_count(Severity::Warning));
        let errors = errors + tofu_errors;
        // Excluded items have their own chip.
        let warnings = warnings + tofu_warnings.saturating_sub(excluded);
        let error_text = self.doc.editor.last_error.clone();
        let status = self.status.clone();
        let mut toggle = false;
        let frame = egui::Frame::new()
            .fill(theme.panel_bg())
            .inner_margin(egui::Margin::symmetric(S5 as i8, 0));
        egui::Panel::bottom("status")
            .frame(frame)
            .show_separator_line(true)
            .exact_size(STATUS_H)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    egui::Sides::new().show(
                        ui,
                        |ui| {
                            ui.spacing_mut().item_spacing.x = S6;
                            if in_gallery {
                                Self::fact(ui, "New Diagram", theme.text_primary());
                                if !status.is_empty() {
                                    Self::fact(ui, &status, theme.text_secondary());
                                }
                            } else {
                                Self::fact(ui, &kind, theme.text_primary());
                                if let Some(d) = &direction {
                                    Self::fact(ui, d, theme.text_secondary());
                                }
                                Self::fact(ui, &count, theme.text_secondary());
                                if let Some(name) = &preset {
                                    Self::fact(ui, name, theme.text_secondary());
                                }
                                if let Some(e) = &error_text {
                                    Self::fact(ui, e, theme.error());
                                } else if !status.is_empty() {
                                    Self::fact(ui, &status, theme.text_secondary());
                                }
                            }
                        },
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            self.appearance_menu(ui, theme);
                            if !in_gallery && self.doc.tab == Tab::Canvas {
                                self.status_toggles(ui, theme);
                            }
                            if !in_gallery && canvas_items.is_none() {
                                ui.add_space(S5 - 2.0);
                                let tip = "Toggle Problems (\u{21e7}\u{2318}E)";
                                // Right to left: Sides::show right closure runs right-to-left.
                                if errors == 0 && warnings == 0 {
                                    let foreign = self.doc.editor.engine().has_foreign();
                                    let glyph = if foreign {
                                        ChipGlyph::Severity(Severity::Warning)
                                    } else {
                                        ChipGlyph::Check
                                    };
                                    let chip =
                                        status_chip(ui, theme, glyph, validity_text(foreign), tip);
                                    toggle |= chip.clicked();
                                }
                                if warnings > 0 {
                                    let text = plural(warnings, "warning", "warnings");
                                    let glyph = ChipGlyph::Severity(Severity::Warning);
                                    toggle |= status_chip(ui, theme, glyph, &text, tip).clicked();
                                }
                                if excluded > 0 {
                                    let count = excluded.to_string();
                                    let text = alp_i18n::tr_args(
                                        "status-tofu-excluded",
                                        &[("count", &count)],
                                    );
                                    let glyph = ChipGlyph::Severity(Severity::Warning);
                                    toggle |= status_chip(ui, theme, glyph, &text, tip).clicked();
                                }
                                if errors > 0 {
                                    let text = plural(errors, "error", "errors");
                                    let glyph = ChipGlyph::Severity(Severity::Error);
                                    toggle |= status_chip(ui, theme, glyph, &text, tip).clicked();
                                }
                            }
                        },
                    );
                });
            });
        if toggle {
            self.show_problems = !self.show_problems;
        }
    }

    /// A 24 x 20 status bar toggle: full strength when on, `text_secondary` at 60 % when off.
    fn status_toggle(ui: &mut egui::Ui, icon: ToolIcon, tooltip: &str, on: bool) -> egui::Response {
        ui.scope(|ui| {
            if !on {
                ui.set_opacity(0.6);
            }
            let hit = egui::vec2(24.0, 20.0);
            icon_only_sized(ui, Surface::Panel, icon, tooltip, on, hit, 14.0)
        })
        .inner
    }

    /// Snap to grid and Minimap (Canvas tab). Right to left: Minimap ends up right of Snap.
    fn status_toggles(&mut self, ui: &mut egui::Ui, _theme: &Theme) {
        let view = self.doc.view();
        if Self::status_toggle(ui, ToolIcon::Minimap, "Minimap", view.show_minimap).clicked() {
            view.show_minimap = !view.show_minimap;
        }
        if Self::status_toggle(ui, ToolIcon::Grid, "Snap to grid", view.snap_grid).clicked() {
            view.snap_grid = !view.snap_grid;
        }
    }

    /// The appearance button (current Auto, Sun or Moon glyph) and its menu; persists the choice.
    fn appearance_menu(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let icon = match self.appearance {
            AppearancePreference::System => ToolIcon::Auto,
            AppearancePreference::Light => ToolIcon::Sun,
            AppearancePreference::Dark => ToolIcon::Moon,
        };
        let hit = egui::vec2(24.0, 20.0);
        let button = icon_only_sized(ui, Surface::Panel, icon, "Appearance", false, hit, 14.0);
        let items = [
            (AppearancePreference::System, "Auto (match system)"),
            (AppearancePreference::Light, "Light"),
            (AppearancePreference::Dark, "Dark"),
        ];
        let mut chosen = None;
        egui::Popup::menu(&button)
            .align(egui::RectAlign::TOP_END)
            .align_alternatives(&[egui::RectAlign::BOTTOM_END])
            .gap(4.0)
            .show(|ui| {
                ui.set_min_width(168.0);
                for (pref, label) in items {
                    if menu_item(ui, theme, label, pref == self.appearance).clicked() {
                        chosen = Some(pref);
                        ui.close();
                    }
                }
            });
        if let Some(choice) = chosen.filter(|c| *c != self.appearance) {
            self.appearance = choice;
            self.appearance.apply(ui.ctx());
            self.prefs.appearance = self.appearance.as_str().to_owned();
            self.prefs.save();
        }
    }
}

impl App {
    /// The resizable Problems dock above the status bar: stone, flush, separator on top.
    fn problems_dock(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        // The callback captures this frame's theme, so the colour follows appearance changes.
        let t = *theme;
        self.problems =
            std::mem::take(&mut self.problems).ok_color(move || t.hue(Hue::Leaf.index()));
        egui::Panel::bottom("problems")
            .frame(dock_frame(theme))
            .show_separator_line(true)
            .resizable(true)
            .default_size(176.0)
            .show(ui, |ui| {
                let mut diags = self.doc.editor.engine().analysis().diagnostics.clone();
                diags.extend(self.doc.editor.engine().draft_diagnostics());
                diags.extend(self.doc.editor.engine().foreign_diagnostics());
                if self.refresh_tofu() {
                    if let Some(pane) = &self.doc.tofu {
                        diags.extend(pane.diagnostics.iter().cloned());
                    }
                }
                let (action, close) =
                    self.problems
                        .show_with_header(ui, &diags, self.doc.editor.source());
                if close {
                    self.show_problems = false;
                }
                match action {
                    Some(ProblemAction::Goto(span)) => {
                        self.doc.tab = Tab::Code;
                        self.doc.code.set_cursor(span.start);
                        self.doc.code.scroll_to(span.start);
                    }
                    Some(ProblemAction::ApplyFix {
                        diag_index,
                        fix_index,
                    }) => self.apply_fix(diag_index, fix_index),
                    None => {}
                }
            });
    }

    /// The Code tab: the editor runs edge to edge under the band, on the editor background.
    /// Canvas -> Code puts the caret on the primary selected element's line (all its lines when
    /// the statement spans several), unless a Problems click or "Reveal in Code" already placed
    /// it. Code -> Canvas selects the element under a caret the user moved. Whatever opened the
    /// tab (button, shortcut, menu) goes through here.
    fn on_tab_switch(&mut self, ctx: &egui::Context) {
        let from = std::mem::replace(&mut self.doc.shown_tab, self.doc.tab);
        if from == self.doc.tab {
            return;
        }
        match self.doc.tab {
            Tab::Code => {
                self.doc.caret = None;
                self.doc.caret_moved = false;
                if !self.doc.code.has_pending_selection()
                    && self.doc.buffer == self.doc.editor.source()
                {
                    if let Some(r) = self.doc.editor.code_focus() {
                        self.doc.code.set_selection(r);
                    }
                }
                ctx.request_repaint();
            }
            Tab::Canvas => {
                let moved = std::mem::take(&mut self.doc.caret_moved);
                if let (true, Some(caret)) = (moved, self.doc.caret) {
                    self.flush_code();
                    if let Some(id) = self.doc.editor.element_at_source(caret) {
                        self.doc.editor.select(vec![id]);
                    }
                }
            }
        }
    }

    /// The Mermaid / Python toggle at the top of the Code tab. `fixed` greys it out on Python
    /// (the Free Hand Canvas has no other code view).
    fn code_lang_toggle(
        &mut self,
        ui: &mut egui::Ui,
        fixed: bool,
        mermaid_blocked: bool,
        tofu: bool,
        theme: &Theme,
    ) {
        let mut apply = false;
        let mut discard = false;
        if fixed || (mermaid_blocked && self.doc.code_lang == CodeLang::Mermaid) {
            self.doc.code_lang = CodeLang::Python;
        }
        let width = ui.available_width();
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // With a shape that is not Mermaid on the canvas only Python holds everything
                    // (ADR-0028): the Mermaid option is off and says why.
                    ui.add_enabled_ui(!fixed && !mermaid_blocked, |ui| {
                        ui.selectable_value(
                            &mut self.doc.code_lang,
                            CodeLang::Mermaid,
                            alp_i18n::tr("code-toggle-mermaid"),
                        )
                        .on_disabled_hover_text(alp_i18n::tr("code-toggle-mermaid-foreign-hint"));
                    });
                    ui.add_enabled_ui(!fixed, |ui| {
                        ui.selectable_value(
                            &mut self.doc.code_lang,
                            CodeLang::Python,
                            alp_i18n::tr("code-toggle-python"),
                        );
                    })
                    .response
                    .on_disabled_hover_text(alp_i18n::tr("code-toggle-fixed-hint"));
                    if tofu {
                        ui.selectable_value(
                            &mut self.doc.code_lang,
                            CodeLang::OpenTofu,
                            alp_i18n::tr("code-toggle-opentofu"),
                        );
                    }
                    if !fixed {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self.doc.code_lang == CodeLang::OpenTofu {
                                if let Some(draft) = self.doc.tofu_draft.as_ref() {
                                    let edited = draft.edited();
                                    let can_apply = edited
                                        && self.doc.editor.store_layout_in_file()
                                        && !self.doc.editor.engine().has_errors();
                                    apply = ui
                                        .add_enabled_ui(can_apply, |ui| {
                                            alp_ui::theme::chrome::primary_button(
                                                ui,
                                                theme,
                                                &alp_i18n::tr("code-tofu-apply"),
                                            )
                                        })
                                        .inner
                                        .clicked();
                                    discard = ui
                                        .add_enabled_ui(edited, |ui| {
                                            alp_ui::theme::chrome::secondary_button(
                                                ui,
                                                theme,
                                                &alp_i18n::tr("code-tofu-discard"),
                                            )
                                        })
                                        .inner
                                        .clicked();
                                    let label = if edited {
                                        alp_i18n::tr("code-tofu-unsaved")
                                    } else {
                                        alp_i18n::tr("code-tofu-draft-label")
                                    };
                                    let color = if edited {
                                        theme.warning_text()
                                    } else {
                                        theme.text_secondary()
                                    };
                                    alp_ui::theme::chrome::pill(
                                        ui,
                                        theme,
                                        &label,
                                        color,
                                        theme.control_fill(),
                                    );
                                }
                            }
                            let fits = pane_fits(width);
                            let r = ui.selectable_label(
                                self.doc.preview_open,
                                alp_i18n::tr("code-preview-toggle"),
                            );
                            if r.clicked() {
                                self.doc.preview_open = !self.doc.preview_open;
                            }
                            if !fits && self.doc.preview_open {
                                r.on_hover_text(alp_i18n::tr("code-preview-show-hint"));
                            }
                        });
                    }
                });
            });
        if discard {
            self.doc.tofu_draft = None;
        }
        if apply {
            self.begin_tofu_review(false);
        }
    }

    /// Start a Render preview of the program generated from the document (ADR-0027); it draws
    /// what the model generates, never the text in the editor.
    fn start_python_render(&mut self) {
        let engine = self.doc.editor.engine();
        let revision = engine.revision();
        if let Some(program) = alp_sync::python::program_for_document(engine) {
            self.doc.python_preview.start(revision, move || {
                let runtime = alp_dac::render::find_runtime()?;
                alp_dac::render::render_generated_python(
                    &program,
                    &runtime,
                    alp_dac::render::TIMEOUT,
                )
            });
        }
    }

    /// Whether the document has a Python program the preview can draw.
    fn python_available(&self) -> bool {
        let engine = self.doc.editor.engine();
        engine
            .kind()
            .is_some_and(|k| k.python_target().is_available())
            && engine.model().is_some()
    }

    /// The Python side of the Code tab: the program generated from the last valid model, which
    /// can be edited or pasted over. Pasted or applied Python goes through the redraw dialog.
    fn python_view(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let engine = self.doc.editor.engine();
        let key = (
            engine.model().map_or(0, |m| {
                std::ptr::from_ref::<dyn alp_core::DiagramModel>(&**m).cast::<()>() as usize
            }),
            engine.revision() as usize,
        );
        let mut pane = self.doc.python.take();
        if pane.as_ref().is_none_or(|p| p.key != key && !p.edited()) {
            let generated = match (engine.kind(), engine.model()) {
                (Some(_), Some(_)) => {
                    let code = alp_sync::python::for_document(engine);
                    if engine.has_errors() {
                        format!("{}\n{code}", alp_i18n::tr("code-python-last-valid"))
                    } else {
                        code
                    }
                }
                _ => alp_i18n::tr("code-python-no-model"),
            };
            pane = Some(PythonPane {
                key,
                text: generated.clone(),
                generated,
            });
        }
        let Some(mut pane) = pane else { return };
        let mut apply = false;
        let mut discard = false;
        let mut paste: Option<String> = None;
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(12, 0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.strong("diagram.py");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        alp_ui::python_highlight::font_size_controls(ui);
                        ui.label(
                            egui::RichText::new("Python \u{B7} UTF-8")
                                .color(theme.text_secondary()),
                        );
                    });
                });
                ui.separator();
                if pane.edited() {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(alp_i18n::tr("python-edited-banner"))
                                .color(theme.warning_text()),
                        );
                        apply = ui.button(alp_i18n::tr("python-apply")).clicked();
                        discard = ui.button(alp_i18n::tr("python-discard")).clicked();
                    });
                } else {
                    ui.label(
                        egui::RichText::new(alp_i18n::tr("code-python-readonly"))
                            .color(theme.text_secondary()),
                    );
                }
                let pasted = ui
                    .ctx()
                    .input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))));
                let before = pasted.then(|| pane.text.clone());
                let body = (ui.available_height() - 48.0).max(80.0);
                egui::ScrollArea::vertical()
                    .max_height(body)
                    .show(ui, |ui| {
                        let r = alp_ui::python_highlight::text_edit(
                            ui,
                            &mut pane.text,
                            &mut self.doc.py_layouter,
                            theme,
                        );
                        if r.changed() {
                            if let Some(prev) = before {
                                if significant_paste(&prev, &pane.text) {
                                    paste = Some(prev);
                                }
                            }
                        }
                    });
                alp_ui::python_highlight::footer(ui, theme);
            });
        if discard {
            pane.text.clone_from(&pane.generated);
        }
        if apply {
            paste = Some(pane.generated.clone());
        }
        let text = pane.text.clone();
        self.doc.python = Some(pane);
        if let Some(prev) = paste {
            self.begin_paste(CodeLang::Python, prev, 0, &text);
        }
    }

    /// Work out what `text` (just pasted, or applied from the Python side) would do and ask.
    fn begin_paste(&mut self, side: CodeLang, before: String, caret: usize, text: &str) {
        use alp_ui::paste_dialog::Review;
        let (review, graph) =
            if side == CodeLang::Python || alp_sync::python_parse::looks_like_python(text) {
                match alp_sync::python_parse::parse(text) {
                    Ok(p) => {
                        // The type the redrawn document will be: the current one when it can
                        // write this graph, else a Flowchart.
                        let current = self.doc.editor.engine().kind();
                        let becomes_flowchart = alp_sync::convert::import_from_graph(
                            self.doc.editor.source(),
                            &p.graph,
                            current,
                        )
                        .is_some_and(|(id, _)| Some(id) != current.map(|k| k.id()));
                        (
                            Review::Python {
                                nodes: p.graph.nodes.len(),
                                groups: p.graph.groups.len(),
                                edges: p.graph.edges.len(),
                                ignored: p.ignored.iter().take(50).cloned().collect(),
                                ignored_total: p.ignored_total,
                                becomes_flowchart,
                                drops_foreign: self.doc.editor.engine().foreign().len(),
                            },
                            Some(p.graph),
                        )
                    }
                    Err(e) => (
                        Review::Error(match e {
                            alp_sync::python_parse::ParseError::TooLarge => {
                                alp_i18n::tr("paste-error-too-large")
                            }
                            alp_sync::python_parse::ParseError::NoGraph => {
                                alp_i18n::tr("paste-error-no-graph")
                            }
                        }),
                        None,
                    ),
                }
            } else {
                let a = alp_sync::pipeline::analyze(text);
                (
                    Review::Mermaid {
                        kind: a.kind_name.unwrap_or("Mermaid").to_owned(),
                        elements: a.model.as_ref().map_or(0, |m| m.elements().len()),
                        errors: a.errors(),
                    },
                    None,
                )
            };
        self.doc.pending_paste = Some(PendingPaste {
            side,
            before,
            caret,
            review,
            graph,
            tofu: None,
        });
    }

    /// Work out what applying the OpenTofu draft would do and ask. It is always read as HCL.
    /// `pasted` when a paste asked for it, so "Keep old code" can put the draft back.
    fn begin_tofu_review(&mut self, pasted: bool) {
        if let Some(draft) = self.doc.tofu_draft.as_mut().filter(|_| !pasted) {
            draft.previous = None;
        }
        use alp_ui::paste_dialog::Review;
        let Some(draft) = self.doc.tofu_draft.as_ref() else {
            return;
        };
        let text = draft.text();
        let outdated = draft.revision != self.doc.editor.engine().revision();
        let (review, tofu) =
            match alp_sync::tofu_import::review_with(self.doc.editor.engine(), &text, &draft.extra)
            {
                Ok(r) => (
                    Review::OpenTofu {
                        additions: r.additions.clone(),
                        removals: r.removals.clone(),
                        updates: r.updates,
                        resources: r.imported.nodes.iter().filter(|n| !n.module).count(),
                        becoming_kept: r.becoming_kept.clone(),
                        links_added: r.links_added.clone(),
                        links_removed: r.links_removed.clone(),
                        outdated,
                        pasted,
                        modules: r.imported.nodes.iter().filter(|n| n.module).count(),
                        kept: r.imported.kept.clone(),
                        replaced_secrets: r.imported.replaced_secrets.clone(),
                        unsafe_kept: r.imported.unsafe_kept.clone(),
                    },
                    Some(Box::new(r)),
                ),
                Err(e) => (Review::Error(tofu_error(&e, draft)), None),
            };
        self.doc.pending_paste = Some(PendingPaste {
            side: CodeLang::OpenTofu,
            before: String::new(),
            caret: 0,
            review,
            graph: None,
            tofu,
        });
    }

    /// The redraw dialog for pasted code: Redraw applies it as one undo step, Keep puts the old
    /// code back.
    fn paste_dialog(&mut self, ctx: &egui::Context) {
        use alp_ui::paste_dialog::Answer;
        let Some(pending) = self.doc.pending_paste.as_ref() else {
            return;
        };
        let Some(answer) = alp_ui::paste_dialog::show(ctx, &pending.review) else {
            return;
        };
        if answer == Answer::Rollback && pending.side == CodeLang::OpenTofu {
            self.doc.rollback_tofu_draft();
            return;
        }
        let outcome = self.doc.resolve_paste(answer == Answer::Redraw);
        match outcome {
            PasteOutcome::Redrawn => self.status = alp_i18n::tr("paste-redrawn"),
            PasteOutcome::CannotDraw => self.status = alp_i18n::tr("paste-cannot-draw"),
            PasteOutcome::Stale => self.status = alp_i18n::tr("paste-tofu-stale"),
            PasteOutcome::Applying | PasteOutcome::Kept => {}
        }
    }

    /// The Redraw Canvas confirmation (CR-007): Yes redraws from the code as one undo step.
    fn redraw_dialog(&mut self, ctx: &egui::Context) {
        use alp_ui::redraw_dialog::Answer;
        if !self.doc.redraw_confirm {
            return;
        }
        let Some(answer) = alp_ui::redraw_dialog::show(ctx) else {
            return;
        };
        self.doc.redraw_confirm = false;
        if answer == Answer::Yes && self.doc.can_redraw() {
            self.doc.editor.redraw_canvas();
        }
    }

    /// The ✕ in a preview pane's header; `true` when pressed.
    fn pane_close_button(ui: &mut egui::Ui) -> bool {
        // A cross drawn with lines: the font has no glyph for it on every system.
        let size = egui::vec2(18.0, 18.0);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let color = if response.hovered() {
            ui.visuals().strong_text_color()
        } else {
            ui.visuals().text_color()
        };
        let stroke = egui::Stroke::new(1.5, color);
        let c = rect.center();
        let d = 4.0;
        let painter = ui.painter();
        painter.line_segment([c + egui::vec2(-d, -d), c + egui::vec2(d, d)], stroke);
        painter.line_segment([c + egui::vec2(-d, d), c + egui::vec2(d, -d)], stroke);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                ui.is_enabled(),
                alp_i18n::tr("code-preview-close"),
            )
        });
        response
            .on_hover_text(alp_i18n::tr("code-preview-close"))
            .clicked()
    }

    /// The preview pane at the right of the Code tab (CR-005): resizable, hidden for good only
    /// by the toggle or its ✕ (a narrow window hides it without closing it).
    fn preview_panel(&mut self, ui: &mut egui::Ui, theme: &Theme, side: PreviewSide) {
        let avail = ui.available_width();
        let python_side = matches!(side, PreviewSide::Python | PreviewSide::PythonUnavailable);
        let id = if python_side {
            "code_preview_pane_python"
        } else {
            "code_preview_pane_mermaid"
        };
        let mut close = false;
        egui::Panel::right(id)
            .resizable(true)
            .default_size((avail * 0.4).clamp(280.0, 520.0))
            .size_range(240.0..=(avail * 0.7).max(240.0))
            .frame(
                egui::Frame::new()
                    .fill(theme.panel_bg())
                    .inner_margin(egui::Margin::symmetric(10, 6)),
            )
            .show(ui, |ui| {
                close = match side {
                    PreviewSide::Mermaid | PreviewSide::MermaidForeign => {
                        self.mermaid_preview_pane(ui, theme)
                    }
                    PreviewSide::OpenTofu => self.tofu_summary_pane(ui, theme),
                    PreviewSide::Python | PreviewSide::PythonUnavailable => {
                        self.python_preview_pane(ui, theme)
                    }
                };
            });
        if close {
            self.doc.preview_open = false;
        }
    }

    /// The Mermaid side of the preview pane: Mermaid's own drawing of the applied text,
    /// scrollable, with a zoom bar. A document with shapes that are not Mermaid cannot be drawn,
    /// so it gets the message only. Returns `true` when ✕ was pressed.
    fn mermaid_preview_pane(&mut self, ui: &mut egui::Ui, theme: &Theme) -> bool {
        let mut close = false;
        let foreign = self.doc.editor.engine().has_foreign();
        ui.horizontal(|ui| {
            if !foreign {
                ui.label(egui::RichText::new("\u{24D8}").color(theme.text_secondary()))
                    .on_hover_text(alp_i18n::tr("preview-tab-caption"));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = Self::pane_close_button(ui);
            });
        });
        if foreign {
            ui.colored_label(theme.accent(), alp_i18n::tr("code-preview-mermaid-foreign"));
            return close;
        }
        self.doc.preview_drawn = true;
        // The applied source, not the buffer: the pane follows the document, not half-typed text.
        let text = self.doc.editor.source().to_owned();
        self.preview.set_source(&text, theme.appearance.is_dark());
        self.preview.tick(ui.ctx());
        let mut fit = false;
        ui.horizontal_wrapped(|ui| {
            if ui.small_button("\u{2212}").clicked() {
                self.preview.zoom = (self.preview.zoom / 1.25).max(preview::MIN_ZOOM);
            }
            ui.label(format!("{:.0}%", self.preview.zoom * 100.0));
            if ui.small_button("+").clicked() {
                self.preview.zoom = (self.preview.zoom * 1.25).min(preview::MAX_ZOOM);
            }
            if ui.small_button("1:1").clicked() {
                self.preview.zoom = 1.0;
            }
            fit = ui.small_button(alp_i18n::tr("preview-tab-fit")).clicked();
        });
        if let Some(n) = &self.preview.notice {
            let msg = match n {
                preview::Notice::Error(e) => alp_i18n::tr_args(n.key(), &[("error", e)]),
                _ => alp_i18n::tr(n.key()),
            };
            ui.colored_label(theme.accent(), msg);
        }
        // Dev switch `ALPANA_PREVIEW_FIT=1`: press Fit once, as soon as there is a drawing.
        if self.preview.drawing_size().is_some()
            && std::mem::take(&mut self.doc.preview_fit_pending)
        {
            fit = true;
        }
        if fit {
            if let Some(size) = self.preview.drawing_size() {
                // Leave room for the scroll bars so the picture really fits.
                let avail = ui.available_size() - egui::vec2(16.0, 16.0);
                self.preview.zoom = preview::fit_zoom(size, [avail.x, avail.y]);
            }
        }
        let ctx = ui.ctx().clone();
        egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            if let Some((tex, size)) = self.preview.texture(&ctx) {
                ui.image((tex.id(), size));
            }
        });
        close
    }

    /// The Python side of the preview pane: the Render preview of the generated program, with
    /// the note that Mermaid cannot draw the document when it has foreign shapes. Returns `true`
    /// when ✕ was pressed.
    fn python_preview_pane(&mut self, ui: &mut egui::Ui, theme: &Theme) -> bool {
        let mut close = false;
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = Self::pane_close_button(ui);
            });
        });
        if self.doc.editor.engine().has_foreign() {
            ui.colored_label(theme.accent(), alp_i18n::tr("code-preview-mermaid-foreign"));
        }
        if !self.python_available() {
            ui.label(
                egui::RichText::new(alp_i18n::tr("code-preview-python-unavailable"))
                    .color(theme.text_secondary()),
            );
            return close;
        }
        let revision = self.doc.editor.engine().revision();
        let start = self.doc.python_preview.controls(ui, revision);
        if self.doc.python.as_ref().is_some_and(PythonPane::edited) {
            ui.label(
                egui::RichText::new(alp_i18n::tr("code-preview-edited-note"))
                    .color(theme.text_secondary()),
            );
        }
        self.doc.python_preview.image(ui);
        if start {
            self.start_python_render();
        }
        close
    }

    /// Makes the OpenTofu pane again if the document changed. Returns whether the document
    /// offers that side at all.
    fn refresh_tofu(&mut self) -> bool {
        let engine = self.doc.editor.engine();
        let key = (
            engine.model().map_or(0, |m| {
                std::ptr::from_ref::<dyn alp_core::DiagramModel>(&**m).cast::<()>() as usize
            }),
            engine.revision() as usize,
        );
        if let Some(pane) = self.doc.tofu.as_ref().filter(|p| p.key == key) {
            return pane.offered;
        }
        let Some(resolution) = engine.tofu_resolution().filter(|r| {
            r.cloud
                .as_deref()
                .and_then(alp_sync::catalogue_for)
                .is_some()
        }) else {
            self.doc.tofu = Some(TofuPane {
                key,
                offered: false,
                excluded: 0,
                diagnostics: Vec::new(),
                generated: None,
                problem: None,
            });
            return false;
        };
        let problem = resolution.problems.iter().find_map(|p| match p.code {
            alp_sync::Code::Conflict => Some("code-tofu-conflict"),
            alp_sync::Code::FutureVersion => Some("code-tofu-future"),
            _ => None,
        });
        self.doc.tofu = Some(TofuPane {
            key,
            offered: true,
            excluded: resolution.excluded.len(),
            diagnostics: engine.tofu_diagnostics(),
            generated: engine.tofu_generate(),
            problem,
        });
        true
    }

    /// Loads OpenTofu files from disk into the draft, as if each had been typed there: a file
    /// named like one of the five replaces it, any other plain `.tofu`, `.tf`, `.tfvars` or
    /// `.tfvars.json` name is added (or replaces the added file of that name).
    fn load_tofu_files(&mut self, paths: &[std::path::PathBuf]) {
        const MAX: u64 = 10 * 1024 * 1024;
        let Some(draft) = self.doc.tofu_draft.as_mut() else {
            return;
        };
        let (mut loaded, mut skipped) = (0, Vec::new());
        for path in paths {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_owned();
            let text = std::fs::metadata(path)
                .ok()
                .filter(|m| m.is_file() && m.len() <= MAX)
                .and_then(|_| std::fs::read_to_string(path).ok());
            let Some(text) = text else {
                skipped.push(name);
                continue;
            };
            if draft.load_file(&name, text) {
                loaded += 1;
            } else {
                skipped.push(name);
            }
        }
        self.status = if skipped.is_empty() {
            alp_i18n::tr_args("code-tofu-opened", &[("count", &loaded.to_string())])
        } else {
            alp_i18n::tr_args(
                "code-tofu-opened-skipped",
                &[
                    ("count", &loaded.to_string()),
                    ("skipped", &skipped.join(", ")),
                ],
            )
        };
    }

    /// A shared draft with one selected OpenTofu file at a time.
    fn tofu_view(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let errors = self.doc.editor.engine().has_errors();
        let storable = self.doc.editor.store_layout_in_file();
        let revision = self.doc.editor.engine().revision();
        let refresh_draft = self
            .doc
            .tofu_draft
            .as_ref()
            .is_none_or(|draft| !draft.edited() && draft.revision != revision);
        if refresh_draft {
            let files = match self.doc.editor.engine().tofu() {
                Some(alp_core::TofuSidecar::V1(data)) => data.files.clone(),
                _ => Vec::new(),
            };
            self.doc.tofu_draft = self
                .doc
                .tofu
                .as_ref()
                .and_then(|pane| pane.generated.as_ref())
                .map(|generated| {
                    TofuDraft::new(generated.files.clone(), revision).with_files(files)
                });
        }
        let selection_id = ui.make_persistent_id("tofu_selected_file");
        let extras = self.doc.tofu_draft.as_ref().map_or(0, |d| d.extra.len());
        let mut selected = ui
            .data(|d| d.get_temp::<usize>(selection_id))
            .unwrap_or(0)
            .min(4 + extras);
        self.doc
            .tofu_layouters
            .resize_with(5 + extras, Default::default);
        let add_id = ui.make_persistent_id("tofu_new_file");
        let mut remove: Option<usize> = None;
        let mut open_files = false;
        let mut add: Option<String> = None;
        let Doc {
            tofu,
            tofu_layouters,
            tofu_draft,
            ..
        } = &mut self.doc;
        let Some(pane) = tofu else { return };
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                let Some(generated) = &pane.generated else {
                    if let Some(problem) = pane.problem {
                        ui.colored_label(theme.warning_text(), alp_i18n::tr(problem));
                    }
                    return;
                };
                if let Some(draft) = tofu_draft.as_ref() {
                    let edited = draft.edited();
                    if edited {
                        egui::Frame::new()
                            .fill(theme.accent_soft())
                            .corner_radius(5)
                            .inner_margin(egui::Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(
                                    egui::RichText::new(alp_i18n::tr("code-tofu-draft"))
                                        .color(theme.text_primary()),
                                );
                            });
                    }
                    if !storable {
                        ui.colored_label(
                            theme.warning_text(),
                            alp_i18n::tr("code-tofu-needs-storage"),
                        );
                    }
                }
                if errors {
                    ui.colored_label(theme.warning_text(), alp_i18n::tr("code-tofu-last-valid"));
                }
                if generated.kept > 0 {
                    ui.colored_label(theme.warning_text(), alp_i18n::tr("code-tofu-kept"));
                }
                ui.add_space(8.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(190.0);
                        ui.set_max_width(190.0);
                        ui.horizontal(|ui| {
                            ui.strong(alp_i18n::tr("code-tofu-files"));
                            ui.weak((5 + extras).to_string());
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let menu = ui.menu_button("\u{2026}", |ui| {
                                        if ui.button(alp_i18n::tr("code-tofu-open-file")).clicked()
                                        {
                                            open_files = true;
                                            ui.close();
                                        }
                                    });
                                    menu.response.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::Role::Button,
                                            true,
                                            alp_i18n::tr("code-tofu-file-menu"),
                                        )
                                    });
                                },
                            );
                        });
                        ui.add_space(4.0);
                        for i in 0..5 + extras {
                            let (name, changed) = tofu_draft.as_ref().map_or_else(
                                || (format!("{}.tofu", alp_sync::SECTIONS[i.min(4)]), false),
                                |d| (d.name(i), d.changed(i)),
                            );
                            let name = name.as_str();
                            let label = (
                                egui::RichText::new("\u{25A4}  ").color(theme.text_secondary()),
                                egui::RichText::new(name).color(theme.text_primary()),
                            );
                            // A dot marks a file the draft has changed.
                            let marker = egui::RichText::new(if changed { "\u{25CF}" } else { "" })
                                .color(theme.warning_text());
                            let removable = i >= 5;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                let width = if removable { 160.0 } else { 190.0 };
                                let response = ui.add(
                                    egui::Button::selectable(
                                        selected == i,
                                        (label.0, label.1, egui::Atom::grow(), marker),
                                    )
                                    .min_size(egui::vec2(width, 28.0)),
                                );
                                let spoken = if changed {
                                    format!("{name}, {}", alp_i18n::tr("code-tofu-edited"))
                                } else {
                                    name.to_owned()
                                };
                                response.widget_info(|| {
                                    egui::WidgetInfo::selected(
                                        egui::Role::Button,
                                        true,
                                        selected == i,
                                        spoken.clone(),
                                    )
                                });
                                let response = if changed {
                                    response.on_hover_text(alp_i18n::tr("code-tofu-edited"))
                                } else {
                                    response
                                };
                                if response.clicked() {
                                    selected = i;
                                }
                                if removable {
                                    let x = ui
                                        .add(
                                            egui::Button::new("\u{2715}")
                                                .min_size(egui::vec2(28.0, 28.0)),
                                        )
                                        .on_hover_text(alp_i18n::tr("code-tofu-remove-file"));
                                    x.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::Role::Button,
                                            true,
                                            format!(
                                                "{} {name}",
                                                alp_i18n::tr("code-tofu-remove-file")
                                            ),
                                        )
                                    });
                                    if x.clicked() {
                                        remove = Some(i - 5);
                                    }
                                }
                            });
                        }
                        if let Some(draft) = tofu_draft.as_ref() {
                            ui.add_space(6.0);
                            let mut name: String =
                                ui.data(|d| d.get_temp(add_id)).unwrap_or_default();
                            // The box needs a visible edge: the pane's plain fill hides it.
                            let field = ui
                                .scope(|ui| {
                                    let edge = theme.text_secondary();
                                    let v = ui.visuals_mut();
                                    v.widgets.inactive.bg_stroke =
                                        egui::Stroke::new(1.0, edge.gamma_multiply(0.45));
                                    v.widgets.hovered.bg_stroke =
                                        egui::Stroke::new(1.0, edge.gamma_multiply(0.75));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut name)
                                            .hint_text(alp_i18n::tr("code-tofu-add-hint"))
                                            .desired_width(190.0),
                                    )
                                })
                                .inner;
                            field.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::Role::TextInput,
                                    true,
                                    alp_i18n::tr("code-tofu-add-file"),
                                )
                            });
                            let trimmed = name.trim().to_owned();
                            let problem = (!trimmed.is_empty())
                                .then(|| draft.name_problem(&trimmed))
                                .flatten();
                            let enter =
                                field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            let clicked = ui
                                .add_enabled(
                                    !trimmed.is_empty() && problem.is_none(),
                                    egui::Button::new(alp_i18n::tr("code-tofu-add-file")),
                                )
                                .clicked();
                            if let Some(problem) = &problem {
                                ui.label(
                                    egui::RichText::new(problem)
                                        .small()
                                        .color(theme.warning_text()),
                                );
                            }
                            if (enter || clicked) && problem.is_none() && !trimmed.is_empty() {
                                add = Some(trimmed);
                                name.clear();
                            }
                            ui.data_mut(|d| d.insert_temp(add_id, name));
                        }
                        ui.add_space(16.0);
                        ui.label(
                            egui::RichText::new(alp_i18n::tr("code-tofu-file-hint"))
                                .small()
                                .color(theme.text_secondary()),
                        );
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.strong(tofu_draft.as_ref().map_or_else(
                                || format!("{}.tofu", alp_sync::SECTIONS[selected.min(4)]),
                                |d| d.name(selected),
                            ));
                            let changed = tofu_draft.as_ref().is_some_and(|d| d.changed(selected));
                            ui.label(
                                egui::RichText::new(if changed {
                                    alp_i18n::tr("code-tofu-edited")
                                } else if selected >= 5 {
                                    alp_i18n::tr("code-tofu-added")
                                } else {
                                    alp_i18n::tr("code-tofu-generated")
                                })
                                .color(if changed {
                                    theme.warning_text()
                                } else {
                                    theme.text_secondary()
                                }),
                            );
                            let roomy = ui.available_width() > 330.0;
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    alp_ui::python_highlight::font_size_controls(ui);
                                    ui.label(
                                        egui::RichText::new(if roomy {
                                            "HCL \u{B7} UTF-8"
                                        } else {
                                            "HCL"
                                        })
                                        .color(theme.text_secondary()),
                                    );
                                },
                            );
                        });
                        ui.separator();
                        let body = (ui.available_height() - 48.0).max(80.0);
                        egui::ScrollArea::vertical()
                            .auto_shrink(false)
                            .max_height(body)
                            .show(ui, |ui| {
                                if let Some(draft) = tofu_draft.as_mut() {
                                    let text = if selected < 5 {
                                        &mut draft.parts[selected]
                                    } else {
                                        &mut draft.extra[selected - 5].text
                                    };
                                    alp_ui::hcl_highlight::text_edit(
                                        ui,
                                        text,
                                        &mut tofu_layouters[selected],
                                        theme,
                                    );
                                } else {
                                    alp_ui::hcl_highlight::view(
                                        ui,
                                        &generated.files[selected.min(4)],
                                        &mut tofu_layouters[selected],
                                        theme,
                                    );
                                }
                            });
                        alp_ui::python_highlight::footer(ui, theme);
                    });
                });
            });
        if open_files {
            if let Some(paths) = self.file_dialog().pick_files() {
                self.load_tofu_files(&paths);
            }
        }
        if let Some(draft) = self.doc.tofu_draft.as_mut() {
            if let Some(k) = remove.filter(|k| *k < draft.extra.len()) {
                draft.extra.remove(k);
                selected = match selected.cmp(&(5 + k)) {
                    std::cmp::Ordering::Less => selected,
                    std::cmp::Ordering::Equal => 0,
                    std::cmp::Ordering::Greater => selected - 1,
                };
            }
            if let Some(name) = add {
                draft.extra.push(alp_core::tofu::TofuFile {
                    name,
                    text: String::new(),
                });
                selected = 4 + draft.extra.len();
            }
        }
        ui.data_mut(|d| d.insert_temp(selection_id, selected));
    }

    /// The preview pane of the OpenTofu side: what each resource still needs. Returns `true`
    /// when ✕ was pressed.
    fn tofu_summary_pane(&mut self, ui: &mut egui::Ui, theme: &Theme) -> bool {
        let mut close = false;
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = Self::pane_close_button(ui);
            });
        });
        let Some(generated) = self.doc.tofu.as_ref().and_then(|p| p.generated.as_ref()) else {
            return close;
        };
        // Resources the diagram shows whose declaration stays as written.
        let kept: Vec<String> = match self.doc.editor.engine().tofu() {
            Some(alp_core::tofu::TofuSidecar::V1(data)) => data
                .kept
                .iter()
                .filter(|k| k.group.is_some())
                .filter_map(|k| k.address.clone())
                .filter(|a| !a.starts_with("module."))
                .collect(),
            _ => Vec::new(),
        };
        let count = (generated.summary.len() + kept.len()).to_string();
        ui.label(
            egui::RichText::new(alp_i18n::tr_args(
                "tofu-summary-title",
                &[("count", &count)],
            ))
            .strong(),
        );
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                let line = |ui: &mut egui::Ui, key, names: &[String], color| {
                    if !names.is_empty() {
                        let text = alp_i18n::tr_args(key, &[("names", &names.join(", "))]);
                        ui.label(egui::RichText::new(text).small().color(color));
                    }
                };
                line(
                    ui,
                    "tofu-summary-provider",
                    &generated.provider_missing,
                    theme.warning_text(),
                );
                line(
                    ui,
                    "tofu-summary-ignored",
                    &generated.provider_ignored,
                    theme.warning_text(),
                );
                line(
                    ui,
                    "tofu-summary-cycle",
                    &generated.cycles,
                    theme.warning_text(),
                );
                for r in &generated.summary {
                    ui.add_space(8.0);
                    egui::Frame::new()
                        .fill(theme.panel_bg())
                        .stroke(egui::Stroke::new(1.0, theme.border()))
                        .corner_radius(6)
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(egui::RichText::new(&r.address).strong());
                            line(ui, "tofu-summary-missing", &r.missing, theme.warning_text());
                            line(
                                ui,
                                "tofu-summary-literal-secret",
                                &r.literal_secrets,
                                theme.warning_text(),
                            );
                            line(
                                ui,
                                "tofu-summary-conflict",
                                &r.conflicting,
                                theme.warning_text(),
                            );
                            line(
                                ui,
                                "tofu-summary-to-fill",
                                &r.to_fill,
                                theme.text_secondary(),
                            );
                            line(ui, "tofu-summary-ignored", &r.ignored, theme.warning_text());
                        });
                }
                for address in &kept {
                    ui.add_space(8.0);
                    egui::Frame::new()
                        .fill(theme.panel_bg())
                        .stroke(egui::Stroke::new(1.0, theme.border()))
                        .corner_radius(6)
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(egui::RichText::new(address).strong());
                            ui.label(
                                egui::RichText::new(alp_i18n::tr("tofu-summary-kept-resource"))
                                    .small()
                                    .color(theme.text_secondary()),
                            );
                        });
                }
            });
        close
    }

    fn code_tab(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        if self.doc.diagram.is_some() {
            // Free Hand Canvas: fixed on Python. A selected Mermaid block gets its own editor
            // (and no toggle), since its code can be edited nowhere else.
            let block_selected = self
                .doc
                .diagram
                .as_ref()
                .is_some_and(|d| d.view.has_selected_block());
            if !block_selected {
                self.code_lang_toggle(ui, true, false, false, theme);
            }
            if let Some(d) = self.doc.diagram.as_mut() {
                d.view.code_ui(ui, theme);
            }
            return;
        }
        let blocked = self.doc.editor.engine().has_foreign();
        self.doc.preview_drawn = false;
        let tofu = self.refresh_tofu();
        if !tofu && self.doc.code_lang == CodeLang::OpenTofu {
            self.doc.code_lang = CodeLang::Mermaid;
        }
        self.code_lang_toggle(ui, false, blocked, tofu, theme);
        if self.doc.preview_open && pane_fits(ui.available_width()) {
            let side = code_preview_side(blocked, self.doc.code_lang, self.python_available());
            self.preview_panel(ui, theme, side);
        }
        if self.doc.code_lang == CodeLang::Python {
            self.python_view(ui, theme);
            return;
        }
        if self.doc.code_lang == CodeLang::OpenTofu {
            self.tofu_view(ui, theme);
            return;
        }
        let draft_errors = self.doc.editor.engine().draft_edges().len();
        if draft_errors > 0 {
            let msg = format!(
                "{} on canvas \u{2014} snap both ends to shapes (or remove) to produce valid Mermaid.",
                plural(
                    draft_errors,
                    "unconnected connector",
                    "unconnected connectors"
                )
            );
            egui::Frame::new()
                .fill(theme.panel_bg())
                .stroke(egui::Stroke::new(1.0, theme.error()))
                .inner_margin(egui::Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(msg).small().color(theme.error()));
                        if ui.small_button("Go to Canvas").clicked() {
                            self.doc.tab = Tab::Canvas;
                        }
                    });
                });
        }
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.strong("diagram.mmd");
            ui.label(egui::RichText::new("Mermaid \u{B7} UTF-8").color(theme.text_secondary()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(12.0);
                alp_ui::python_highlight::font_size_controls(ui);
            });
        });
        ui.separator();
        let ctx = ui.ctx().clone();
        let (keywords, headers, comment) = lex_config(self.analysis());
        let word_keywords = keywords.clone();
        let highlight = move |t: &str| -> Vec<HighlightSpan> {
            highlight_all(
                t,
                &LexConfig {
                    keywords: &keywords,
                    header_keywords: &headers,
                    line_comment: comment,
                },
            )
        };
        let color = |c: TokenClass| theme.syntax_color(c);
        let tail = self.doc.editor.engine().tail().to_owned();
        let tail = (!tail.is_empty()).then_some(tail.as_str());
        let diagnostics = self.doc.editor.engine().analysis().diagnostics.clone();
        // The diagram type answers completion and hover (icon codes for Architecture).
        let kind = self.doc.editor.engine().kind();
        let complete = |t: &str, at: usize| kind.and_then(|k| k.complete(t, at));
        let hover = |t: &str, at: usize| kind.and_then(|k| k.hover(t, at));
        let cx = CodeEditorCtx::new(&highlight, &color)
            .diagnostics(&diagnostics)
            .folded_tail(tail)
            .keywords(&word_keywords)
            .assist(Some(&complete), Some(&hover));
        let pasted = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))));
        let before = (pasted && self.doc.pending_paste.is_none())
            .then(|| (self.doc.buffer.clone(), self.doc.caret.unwrap_or(0)));
        let body = ui.available_size() - egui::vec2(0.0, 48.0);
        let out = ui
            .allocate_ui(body.max(egui::vec2(80.0, 80.0)), |ui| {
                self.doc.code.show(ui, &mut self.doc.buffer, &cx)
            })
            .inner;
        alp_ui::python_highlight::set_caret(&ctx, &self.doc.buffer, out.cursor_byte);
        alp_ui::python_highlight::footer(ui, theme);
        if let Some((diag, fix)) = out.fix_chosen {
            self.apply_fix(diag, fix);
        }
        self.doc.caret_moved |= self.doc.caret.is_some_and(|c| c != out.cursor_byte);
        self.doc.caret = Some(out.cursor_byte);
        if let Some((prev, caret)) =
            before.filter(|(prev, _)| out.changed && significant_paste(prev, &self.doc.buffer))
        {
            // Ask before the pasted code reaches the canvas; the old text waits in `prev`.
            let text = self.doc.buffer.clone();
            self.begin_paste(CodeLang::Mermaid, prev, caret, &text);
            return;
        }
        if out.changed {
            self.doc.code_changed = true;
            self.doc.pending = if pasted {
                SourceChange::Paste
            } else {
                SourceChange::Typing {
                    burst: self.doc.burst,
                }
            };
            self.doc.debounce.on_edit(Instant::now(), pasted);
        }
        if out.undo_requested {
            self.code_history(true);
        } else if out.redo_requested {
            self.code_history(false);
        }
    }
}

/// Height of the document tab strip under the band.
const TAB_STRIP_H: f32 = 32.0;

impl App {
    /// The strip of open documents under the band: one tab per diagram, a close button on each
    /// and a "+" that opens the New Diagram gallery. Choosing a tab swaps the whole document, so
    /// the palette and inspector change with it.
    fn doc_tabs(&mut self, ui: &mut egui::Ui, theme: &Theme) {
        let labels = self.tab_labels();
        let active = self.active;
        let mut switch = None;
        let mut close = None;
        let mut new = false;
        let ctx = ui.ctx().clone();
        let scroll_id = egui::Id::unique("doc_tabs_last_active");
        let reveal_active = ctx.data_mut(|d| {
            let changed = d.get_temp::<usize>(scroll_id) != Some(active);
            d.insert_temp(scroll_id, active);
            changed
        });
        egui::Panel::top("doc_tabs")
            .frame(
                egui::Frame::new()
                    .fill(theme.panel_bg())
                    .inner_margin(egui::Margin::symmetric(8, 2)),
            )
            .show_separator_line(true)
            .exact_size(TAB_STRIP_H + 12.0)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let tab_width = (ui.available_width() - 36.0).max(0.0);
                    egui::ScrollArea::horizontal()
                        .id_salt("doc_tabs_scroll")
                        .max_width(tab_width)
                        .scroll_bar_visibility(
                            egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                        )
                        .show(ui, |ui| {
                            ui.horizontal_centered(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                let room = (ui.available_width() - TAB_STRIP_H).max(96.0);
                                let w = (room / labels.len() as f32).clamp(112.0, 190.0);
                                for (i, (name, edited)) in labels.iter().enumerate() {
                                    let (rect, resp) = ui.allocate_exact_size(
                                        egui::vec2(w, TAB_STRIP_H - 4.0),
                                        egui::Sense::click(),
                                    );
                                    let on = i == active;
                                    if on && reveal_active {
                                        resp.scroll_to_me(None);
                                    }
                                    let p = ui.painter();
                                    if on {
                                        p.rect_filled(rect, 3.0, theme.canvas_bg());
                                        p.line_segment(
                                            [rect.left_bottom(), rect.right_bottom()],
                                            egui::Stroke::new(1.5, theme.accent()),
                                        );
                                    } else if resp.hovered() {
                                        p.rect_filled(rect, 3.0, theme.control_hover());
                                    }
                                    let close_r = egui::Rect::from_center_size(
                                        egui::pos2(rect.right() - 14.0, rect.center().y),
                                        egui::vec2(16.0, 16.0),
                                    );
                                    let close_resp = ui.interact(
                                        close_r,
                                        ui.scope_id().with(("doc_tab_close", i)),
                                        egui::Sense::click(),
                                    );
                                    let color = if on {
                                        theme.text_primary()
                                    } else {
                                        theme.text_secondary()
                                    };
                                    let room = (rect.width() - 44.0).max(20.0);
                                    let mut job = egui::text::LayoutJob::simple(
                                        name.clone(),
                                        font(&ctx, Role::Body),
                                        color,
                                        room,
                                    );
                                    job.wrap.max_rows = 1;
                                    let galley = ui.painter().layout_job(job);
                                    let text_pos = egui::pos2(
                                        rect.left() + 12.0,
                                        rect.center().y - galley.size().y / 2.0,
                                    );
                                    ui.painter().galley(text_pos, galley, color);
                                    if resp.hovered() || on {
                                        let hot = close_resp.hovered();
                                        if hot {
                                            ui.painter().rect_filled(
                                                close_r,
                                                4.0,
                                                theme.control_fill(),
                                            );
                                        }
                                        paint_icon(
                                            ui.painter(),
                                            ToolIcon::Close,
                                            close_r.shrink(4.0),
                                            egui::Stroke::new(1.3, theme.text_secondary()),
                                        );
                                    } else if *edited {
                                        ui.painter().circle_filled(
                                            close_r.center(),
                                            3.0,
                                            theme.text_secondary(),
                                        );
                                    }
                                    if *edited && (resp.hovered() || on) {
                                        ui.painter().circle_filled(
                                            egui::pos2(close_r.left() - 6.0, close_r.center().y),
                                            3.0,
                                            theme.text_secondary(),
                                        );
                                    }
                                    resp.clone().on_hover_text(name);
                                    if close_resp.clicked() || resp.middle_clicked() {
                                        close = Some(i);
                                    } else if resp.clicked() {
                                        switch = Some(i);
                                    }
                                }
                            });
                        });
                    let plus = icon_only_sized(
                        ui,
                        Surface::Panel,
                        ToolIcon::Plus,
                        "New Diagram (⌘N)",
                        false,
                        egui::vec2(28.0, 24.0),
                        14.0,
                    );
                    new = plus.clicked();
                });
            });
        if let Some(i) = close {
            self.close_tab(i);
        } else if let Some(i) = switch {
            self.switch_to(i);
        }
        if new {
            self.open_gallery();
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.confirm_window_close() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if let Some(shot) = &mut self.shot {
            let hold = self.gallery.as_ref().is_some_and(|g| g.previews_pending())
                || self
                    .md_picker
                    .as_ref()
                    .is_some_and(|p| p.previews_pending())
                || self
                    .doc
                    .diagram
                    .as_ref()
                    .is_some_and(|d| d.view.preview_pending())
                || self.doc.python_preview.pending()
                || hold_for_mermaid_preview(
                    self.doc.tab,
                    self.doc.code_lang,
                    self.doc.preview_open,
                    self.doc.editor.engine().has_foreign(),
                    self.doc.preview_drawn,
                    self.preview.pending(),
                );
            shot.tick(ctx, hold);
        }
        while let Ok(ev) = self.menu_rx.try_recv() {
            if let Some(path) = self
                .recent_items
                .iter()
                .find(|(id, _)| *id == ev.id)
                .map(|(_, path)| path.clone())
            {
                self.open_path(path);
            } else if ev.id == self.ids.new {
                self.open_gallery();
            } else if ev.id == self.ids.open {
                self.open_dialog();
            } else if ev.id == self.ids.save {
                self.save(false);
            } else if ev.id == self.ids.save_as {
                self.save(true);
            } else if ev.id == self.ids.export {
                self.export_diagram();
            } else if ev.id == self.ids.copy_markdown {
                self.copy_as_markdown(ctx);
            } else if ev.id == self.ids.about {
                self.about.open();
            } else if ev.id == self.ids.welcome {
                self.welcome.open();
            } else if ev.id == self.ids.close_tab {
                self.close_tab(self.active);
            } else if ev.id == self.ids.quit {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if ev.id == self.ids.problems {
                self.show_problems = !self.show_problems;
            } else if ev.id == self.ids.canvas {
                self.doc.tab = Tab::Canvas;
            } else if ev.id == self.ids.code {
                self.doc.tab = Tab::Code;
            } else if ev.id == self.ids.fit {
                self.doc.view().request_fit_all();
            } else if ev.id == self.ids.zoom_in {
                self.doc.view().request_zoom_in();
            } else if ev.id == self.ids.zoom_out {
                self.doc.view().request_zoom_out();
            } else if ev.id == self.ids.zoom_100 {
                self.doc.view().request_zoom_100();
            } else if ev.id == self.ids.format {
                self.format_document();
            } else if ev.id == self.ids.arrange {
                self.flush_code();
                self.doc.arrange();
            }
        }
        for p in macos::take_pending_files() {
            self.open_path(p);
        }
        // Smart zoom (two-finger double-tap): fit all, or 100 % at the pointer.
        macos::install_smart_zoom();
        if macos::take_smart_zoom() && self.doc.tab == Tab::Canvas {
            let at = ctx.input(|i| i.pointer.hover_pos());
            self.doc.view().request_smart_zoom(at);
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            self.open_path(file.path().to_owned());
        }
        self.drive_sync(ctx);
        // Reduce Motion is a system setting that can change while the app runs: poll it once a
        // second (it also covers the first frame).
        if self
            .motion_polled
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(1))
        {
            alp_canvas::set_reduce_motion(macos::reduce_motion_enabled());
            self.motion_polled = Some(Instant::now());
        }
        let title = window_title(&self.doc.file, self.doc.dirty());
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let theme = Theme::new(self.appearance.resolve(&ctx));
        // AppKit puts the traffic lights for a 28 pt title bar; level them with the 40 pt band.
        let moved = macos::centre_traffic_lights(f64::from(BAND_H));
        if moved > 0.0 {
            tracing::debug!(moved, "traffic lights moved to the band centre");
        }
        self.about.show(&ctx, &theme);
        self.choose_export_format(&ctx);
        self.confirm_mermaid_loss(&ctx);
        self.paste_dialog(&ctx);
        self.redraw_dialog(&ctx);
        self.tofu_fmt_poll(&ctx);
        self.md_picker_ui(&ctx, &theme);
        self.status_bar(ui, &theme);
        if self.welcome_ui(ui, &theme) {
            return;
        }
        if let Some(gallery) = self.gallery.as_mut() {
            // The gallery owns the rest of the window, keeping the bottom status bar (Appearance).
            let ev = egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| gallery.show(ui, &theme))
                .inner;
            if let Some(ev) = ev {
                self.gallery_event(ev);
            }
            return;
        }

        self.band(ui, &theme);
        self.doc_tabs(ui, &theme);
        if self.show_problems {
            self.problems_dock(ui, &theme);
        }

        // The canvas paints its own background edge to edge; the code editor runs edge to edge on
        // the editor background.
        let central = match self.doc.tab {
            Tab::Canvas => egui::Frame::NONE,
            Tab::Code => egui::Frame::new().fill(theme.editor_bg()),
        };
        egui::CentralPanel::default()
            .frame(central)
            .show(ui, |ui| match self.doc.tab {
                Tab::Canvas if self.doc.diagram.is_some() => {
                    if let Some(d) = self.doc.diagram.as_mut() {
                        d.view.ui(ui, &theme);
                    }
                }
                Tab::Canvas => {
                    self.doc.editor.ui_with_theme(ui, &theme);
                    if let Some((_, span)) = self.doc.editor.take_reveal() {
                        self.doc.tab = Tab::Code;
                        self.doc.code.set_cursor(span.start);
                        self.doc.code.scroll_to(span.start);
                    }
                }
                Tab::Code => self.code_tab(ui, &theme),
            });
        self.on_tab_switch(&ctx);
    }
}

/// Hand-written macOS fonts for the `handDrawn` look, in order of preference.
const HAND_FONTS: &[&str] = &[
    "/System/Library/Fonts/Supplemental/Chalkboard.ttc",
    "/System/Library/Fonts/Supplemental/Comic Sans MS.ttf",
    "/System/Library/Fonts/Supplemental/Bradley Hand Bold.ttf",
    "/System/Library/Fonts/Noteworthy.ttc",
    "/System/Library/Fonts/Supplemental/Noteworthy.ttc",
];

/// System fonts are loaded at runtime from /System/Library/Fonts, never bundled; egui's built-in
/// fonts remain as fallback for glyphs they lack.
///
/// - Chrome body: SF Pro (variable `SFNS.ttf`), else Helvetica Neue.
/// - `ui-semibold`: the same SF Pro file at wght 590; `ui-rounded`: SF Rounded at wght 600
///   (real weights through `FontTweak.coords`). Without the files `theme::font` falls back to
///   the proportional family.
/// - Diagram text: Trebuchet MS, in its own family (spec F.7).
/// - Code: SF Mono, then Menlo, ahead of egui's monospace font.
fn load_fonts(ctx: &egui::Context) {
    use alp_ui::theme::{FONT_ROUNDED, FONT_SEMIBOLD};
    use egui::{FontData, FontFamily};
    use std::sync::Arc;

    let mut fonts = egui::FontDefinitions::default();
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    // Reads a font file into shared bytes, so a face can be registered twice without copying.
    let read = |path: &str| -> Option<Arc<Vec<u8>>> { std::fs::read(path).ok().map(Arc::new) };
    let register = |fonts: &mut egui::FontDefinitions, name: &str, data: FontData| {
        fonts.font_data.insert(name.into(), Arc::new(data));
    };
    // Variable font axes: `opsz` 17 is SF's text cut (looser spacing; the default is the 28 pt
    // display cut), `wght` the weight.
    let tuned = |bytes: &Arc<Vec<u8>>, axes: &[(&[u8; 4], f32)]| {
        FontData::from_blob(bytes.clone(), 0).tweak(egui::FontTweak {
            coords: egui::epaint::text::VariationCoords::new(axes.iter().copied()),
            ..Default::default()
        })
    };

    // The chrome uses the system UI font (spec F.7): the variable SF font, else Helvetica Neue.
    let sf = read("/System/Library/Fonts/SFNS.ttf");
    let ui_font = if let Some(bytes) = &sf {
        register(&mut fonts, "SF UI", tuned(bytes, &[(b"opsz", 17.0)]));
        register(
            &mut fonts,
            "SF UI Semibold",
            tuned(bytes, &[(b"wght", 590.0), (b"opsz", 17.0)]),
        );
        Some("SF UI")
    } else if let Some(bytes) = read("/System/Library/Fonts/HelveticaNeue.ttc") {
        register(&mut fonts, "Helvetica Neue", FontData::from_blob(bytes, 0));
        Some("Helvetica Neue")
    } else {
        None
    };
    if let Some(name) = ui_font {
        if let Some(f) = fonts.families.get_mut(&FontFamily::Proportional) {
            f.insert(0, name.into());
        }
    }
    if sf.is_some() {
        let mut stack = vec!["SF UI Semibold".to_owned(), "SF UI".to_owned()];
        stack.extend(fallback.iter().cloned());
        fonts
            .families
            .insert(FontFamily::Name(FONT_SEMIBOLD.into()), stack);
    }
    if let Some(bytes) = read("/System/Library/Fonts/SFNSRounded.ttf") {
        register(&mut fonts, "SF Rounded", tuned(&bytes, &[(b"wght", 600.0)]));
        let mut stack = vec!["SF Rounded".to_owned()];
        if sf.is_some() {
            stack.push("SF UI".to_owned());
        }
        stack.extend(fallback.iter().cloned());
        fonts
            .families
            .insert(FontFamily::Name(FONT_ROUNDED.into()), stack);
    }
    // Diagram text keeps Trebuchet MS, in its own family, with egui's default fonts as fallback.
    if let Some(bytes) = read("/System/Library/Fonts/Supplemental/Trebuchet MS.ttf") {
        register(&mut fonts, "Trebuchet MS", FontData::from_blob(bytes, 0));
        let mut stack = vec!["Trebuchet MS".to_owned()];
        stack.extend(fallback.iter().cloned());
        fonts
            .families
            .insert(FontFamily::Name(alp_canvas::DIAGRAM_FONT.into()), stack);
    }
    // The `handDrawn` look uses the first hand-written system font found; none means the normal
    // diagram font stays in use.
    for path in HAND_FONTS {
        if let Some(bytes) = read(path) {
            register(&mut fonts, "Hand", FontData::from_blob(bytes, 0));
            let mut stack = vec!["Hand".to_owned()];
            stack.extend(fallback.iter().cloned());
            fonts.families.insert(
                FontFamily::Name(alp_canvas::DIAGRAM_FONT_HAND.into()),
                stack,
            );
            break;
        }
    }
    if let Some(bytes) = read("/System/Library/Fonts/Supplemental/Trebuchet MS Bold.ttf") {
        register(
            &mut fonts,
            "Trebuchet MS Bold",
            FontData::from_blob(bytes, 0),
        );
        let mut stack = vec!["Trebuchet MS Bold".to_owned()];
        stack.extend(fallback.iter().cloned());
        fonts.families.insert(
            FontFamily::Name(alp_canvas::DIAGRAM_FONT_BOLD.into()),
            stack,
        );
    }
    // Code: SF Mono first, Menlo next (inserted in reverse so the order is SF Mono, Menlo).
    if let Some(bytes) = read("/System/Library/Fonts/Menlo.ttc") {
        register(&mut fonts, "Menlo", FontData::from_blob(bytes, 0));
        if let Some(f) = fonts.families.get_mut(&FontFamily::Monospace) {
            f.insert(0, "Menlo".into());
        }
    }
    if let Some(bytes) = read("/System/Library/Fonts/SFNSMono.ttf") {
        register(&mut fonts, "SF Mono", FontData::from_blob(bytes, 0));
        if let Some(f) = fonts.families.get_mut(&FontFamily::Monospace) {
            f.insert(0, "SF Mono".into());
        }
    }
    // Bengali, for the native-script name in the origin line (spec F.1): a fallback behind the
    // Latin faces, from the system's Bangla fonts when present.
    for path in [
        "/System/Library/Fonts/KohinoorBangla.ttc",
        "/System/Library/Fonts/Supplemental/Bangla Sangam MN.ttc",
    ] {
        if let Some(bytes) = read(path) {
            register(&mut fonts, "Bengali", FontData::from_blob(bytes, 0));
            if let Some(f) = fonts.families.get_mut(&FontFamily::Proportional) {
                f.push("Bengali".into());
            }
            break;
        }
    }
    ctx.set_fonts(fonts);
}

/// Dev switch: render the first file with the off-screen web view, write the SVG, exit.
fn preview_svg_headless(out: &std::ffi::OsStr, files: &[PathBuf]) -> eframe::Result<()> {
    let exe = std::env::current_exe().ok();
    let scripts = preview::find_assets(exe.as_deref())
        .and_then(|d| preview::read_scripts(&d).ok())
        .unwrap_or_default();
    let text = files
        .first()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    match macos::webview::render_blocking(&scripts, &text, 20.0) {
        macos::webview::RenderResult::Svg(svg) => {
            let _ = std::fs::write(out, svg);
        }
        macos::webview::RenderResult::Error(e) => {
            eprintln!("preview render failed: {e}");
            std::process::exit(1);
        }
    }
    Ok(())
}

fn main() -> eframe::Result<()> {
    diag::init();
    // Every file named on the command line opens in its own tab.
    let initial: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    macos::install_open_files_early();
    if let Some(out) = std::env::var_os("ALPANA_PREVIEW_SVG") {
        return preview_svg_headless(&out, &initial);
    }
    let shot = shot::Shot::from_env();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Alpana")
        .with_inner_size([1100.0, 760.0])
        // Below this the palette and inspector leave no canvas and the toolbar overlaps itself.
        .with_min_inner_size([980.0, 620.0])
        // The threshold band is the title bar: content runs under it, the traffic lights stay.
        .with_fullsize_content_view(true)
        .with_title_shown(false)
        .with_titlebar_shown(false);
    if let Some(icon) = about::app_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    if shot.is_some() {
        viewport = shot::Shot::viewport(viewport);
    }
    let opts = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Alpana",
        opts,
        Box::new(move |cc| {
            macos::set_repaint_context(cc.egui_ctx.clone());
            load_fonts(&cc.egui_ctx);
            let prefs = Prefs::load();
            let appearance = std::env::var("ALPANA_APPEARANCE")
                .ok()
                .and_then(|v| AppearancePreference::parse(&v))
                .or_else(|| AppearancePreference::parse(&prefs.appearance))
                .unwrap_or(AppearancePreference::System);
            appearance.apply(&cc.egui_ctx);
            let (tx, menu_rx) = std::sync::mpsc::channel();
            let ctx = cc.egui_ctx.clone();
            MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
                let _ = tx.send(e);
                ctx.request_repaint();
            })));
            let (menu, ids, recent_menu) = build_menu();
            let editor = Editor::with_context(&cc.egui_ctx, DEFAULT_TEXT);
            let mut doc = Doc::new(editor, FileInfo::untitled(), 0);
            if let Some(tab) = tab_from_env() {
                doc.tab = tab;
            }
            doc.code_lang = code_lang_from_env();
            let mut app = App {
                shot,
                ctx: cc.egui_ctx.clone(),
                about: about::About::default(),
                welcome: welcome::Welcome::default(),
                choosing_export_format: false,
                confirming_mermaid_loss: false,
                md_picker: None,
                doc,
                tabs: vec![None],
                active: 0,
                serial: 1,
                problems: ProblemsPanel::new(),
                // Dev switch next to ALPANA_TAB: open the Problems dock (for screenshots).
                show_problems: std::env::var_os("ALPANA_PROBLEMS").is_some(),
                preview: preview::Preview::default(),
                appearance,
                prefs,
                status: String::new(),
                ids,
                recent_menu,
                recent_items: Vec::new(),
                _menu: menu,
                menu_rx,
                last_title: String::new(),
                gallery: None,
                motion_polled: None,
                tofu_fmt: None,
            };
            app.refresh_recent_menu();
            // Dev switch for screenshots: open the About window.
            if std::env::var_os("ALPANA_ABOUT").is_some() {
                app.about.open();
            }
            app.start_welcome(!initial.is_empty());
            if !initial.is_empty() {
                for p in initial {
                    app.open_path(p);
                }
            } else if std::env::var_os("ALPANA_TAB").is_some() {
                // Dev switch for screenshots: `ALPANA_SELECT_FIRST` also applies to the default text.
                if std::env::var_os("ALPANA_SELECT_FIRST").is_some() {
                    if let Some(first) = app.doc.editor.engine().elements().first().map(|e| e.id) {
                        app.doc.editor.select(vec![first]);
                    }
                }
            } else {
                // Launch window: the gallery. `ALPANA_TAB` is a dev switch that skips it.
                app.open_gallery();
                // Dev switches for screenshots: `ALPANA_GALLERY_CATEGORY=<n>` shows one category
                // (0 = first), `ALPANA_GALLERY_SELECT=<n>:<template>` selects a tile.
                if let Some(g) = app.gallery.as_mut() {
                    let var = |k: &str| std::env::var(k).ok();
                    if let Some(c) =
                        var("ALPANA_GALLERY_CATEGORY").and_then(|v| v.parse::<usize>().ok())
                    {
                        if let Some(c) = alp_core::GalleryCategory::ALL.get(c) {
                            g.set_filter(alp_ui::gallery::Filter::Category(*c));
                        }
                    }
                    if let Some(v) = var("ALPANA_GALLERY_SELECT") {
                        let mut it = v.split(':').map(|n| n.parse::<usize>().unwrap_or(0));
                        g.select(it.next());
                        g.set_template(it.next().unwrap_or(0));
                    }
                }
            }
            // Dev switch for screenshots: `ALPANA_PASTE=<file>` pastes the file into the Code tab
            // and shows the redraw dialog (use with `ALPANA_TAB=code`).
            if let Some(text) =
                std::env::var_os("ALPANA_PASTE").and_then(|f| std::fs::read_to_string(f).ok())
            {
                let before = app.doc.buffer.clone();
                let side = if alp_sync::python_parse::looks_like_python(&text)
                    && app.doc.code_lang == CodeLang::Python
                {
                    CodeLang::Python
                } else {
                    CodeLang::Mermaid
                };
                if app.doc.code_lang == CodeLang::OpenTofu {
                    let revision = app.doc.editor.engine().revision();
                    let mut draft = TofuDraft::new(Default::default(), revision);
                    draft.parts[3] = text;
                    // Not an edit of the user's: quitting after a screenshot must not ask.
                    draft.start = draft.parts.clone();
                    app.doc.tofu_draft = Some(draft);
                    app.begin_tofu_review(false);
                } else {
                    app.doc.buffer.clone_from(&text);
                    app.begin_paste(side, before, 0, &text);
                }
            }
            Ok(Box::new(app))
        }),
    )
}

/// The vendor preset of the open document: the one stored in the layout block, else the vendor
/// whose icons are used most (spec `docs/ENTERPRISE_HLD_SPEC.md` §5.1). `None` for documents that
/// use no vendor icons.
fn preset_name(engine: &alp_sync::DocumentEngine) -> Option<String> {
    let presets = alp_icons::presets();
    if let Some(p) = engine
        .preset()
        .and_then(|id| presets.iter().find(|p| p.id == id))
    {
        return Some(p.name.clone());
    }
    let model = engine.model()?;
    let mut counts = vec![0usize; presets.len()];
    for e in engine.elements() {
        let Some(icon) = model.property(e.id, "icon") else {
            continue;
        };
        let Some(icon) = icon.as_str() else { continue };
        let Some((prefix, _)) = icon.split_once(':') else {
            continue;
        };
        if let Some(i) = presets.iter().position(|p| p.prefix == prefix) {
            counts[i] += 1;
        }
    }
    let (best, n) = counts
        .iter()
        .enumerate()
        .max_by_key(|(i, n)| (**n, std::cmp::Reverse(*i)))?;
    (*n > 0).then(|| presets[best].name.clone())
}

/// Choose the safest existing directory for native Open/Save/Export panels instead of falling back
/// to `/` on macOS.
fn dialog_start_dir(
    doc_path: Option<&Path>,
    recent: &[PathBuf],
    docs_dir: Option<&Path>,
    home_dir: Option<&Path>,
) -> Option<PathBuf> {
    let valid_dir = |dir: &Path| !dir.as_os_str().is_empty() && dir.is_dir();
    if let Some(parent) = doc_path.and_then(Path::parent).filter(|d| valid_dir(d)) {
        return Some(parent.to_path_buf());
    }
    if let Some(parent) = recent
        .iter()
        .filter_map(|p| Path::parent(p))
        .find(|d| valid_dir(d))
    {
        return Some(parent.to_path_buf());
    }
    if let Some(docs) = docs_dir.filter(|d| valid_dir(d)) {
        return Some(docs.to_path_buf());
    }
    home_dir.filter(|d| valid_dir(d)).map(Path::to_path_buf)
}

/// Pick a filesystem-safe default filename stem from the saved file, diagram title, or fallback.
fn document_file_stem(doc_path: Option<&Path>, title: Option<&str>, fallback: &str) -> String {
    if let Some(stem) = doc_path
        .and_then(Path::file_stem)
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return stem.to_owned();
    }
    if let Some(raw_title) = title {
        let cleaned = raw_title
            .chars()
            .map(|c| {
                if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
                    || c.is_control()
                {
                    ' '
                } else {
                    c
                }
            })
            .collect::<String>();
        let normalized = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
        let trimmed = normalized.trim_matches('.').trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    fallback.to_owned()
}

/// What Paste from Clipboard does with the clipboard's text (`None`: no text could be read).
#[derive(Debug, PartialEq, Eq)]
enum Paste {
    Open(String),
    Empty,
    TooBig,
}

const PASTE_MAX_BYTES: usize = 10 * 1024 * 1024;

fn paste_decision(text: Option<String>) -> Paste {
    match text {
        Some(t) if t.len() > PASTE_MAX_BYTES => Paste::TooBig,
        Some(t) if !t.trim().is_empty() => Paste::Open(t),
        _ => Paste::Empty,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn paste_opens_text_and_refuses_empty_or_oversized_clipboards() {
        use super::{paste_decision as d, Paste, PASTE_MAX_BYTES};
        assert_eq!(
            d(Some("flowchart TD\n A-->B".into())),
            Paste::Open("flowchart TD\n A-->B".into())
        );
        assert_eq!(d(None), Paste::Empty);
        assert_eq!(d(Some(String::new())), Paste::Empty);
        assert_eq!(d(Some(" \n\t".into())), Paste::Empty);
        assert_eq!(
            d(Some("x".repeat(PASTE_MAX_BYTES))),
            Paste::Open("x".repeat(PASTE_MAX_BYTES))
        );
        assert_eq!(d(Some("x".repeat(PASTE_MAX_BYTES + 1))), Paste::TooBig);
    }

    #[test]
    fn the_preview_is_a_code_tab_pane_not_a_tab() {
        use super::*;
        assert_eq!(band_tab_labels().len(), 2);
        assert_eq!(tab_from_name("preview"), Some(Tab::Code));
        assert_eq!(tab_from_name("code"), Some(Tab::Code));
        assert_eq!(tab_from_name("canvas"), None);
    }

    #[test]
    fn the_pane_follows_the_side_and_foreign_shapes() {
        use super::{code_preview_side as side, CodeLang as L, PreviewSide as P};
        assert_eq!(side(false, L::Mermaid, true), P::Mermaid);
        assert_eq!(side(true, L::Mermaid, true), P::MermaidForeign);
        assert_eq!(side(true, L::Python, true), P::Python);
        assert_eq!(side(false, L::Python, false), P::PythonUnavailable);
        assert!(super::pane_fits(640.0) && !super::pane_fits(639.0));
    }

    #[test]
    fn the_screenshot_waits_only_for_a_mermaid_pane_that_is_on_screen() {
        use super::{
            hold_for_mermaid_preview as hold,
            CodeLang::{Mermaid, Python},
            Tab,
        };
        assert!(hold(Tab::Code, Mermaid, true, false, true, true));
        assert!(!hold(Tab::Canvas, Mermaid, true, false, true, true));
        assert!(!hold(Tab::Code, Python, true, false, true, true));
        assert!(!hold(Tab::Code, Mermaid, false, false, true, true));
        assert!(!hold(Tab::Code, Mermaid, true, true, true, true));
        assert!(!hold(Tab::Code, Mermaid, true, false, false, true));
        assert!(!hold(Tab::Code, Mermaid, true, false, true, false));
    }

    #[test]
    fn the_foreign_message_replaces_the_mermaid_notes() {
        let msg = alp_i18n::tr("code-preview-mermaid-foreign");
        assert!(msg.contains("Mermaid cannot draw"), "{msg}");
        assert!(!msg.contains("Drawn by Mermaid"));
        assert!(!msg.contains("not in this preview"));
    }

    #[test]
    fn export_extensions_are_explicit_and_unknown_formats_are_rejected() {
        use super::{export_path, ExportFormat};
        for (format, ext) in [
            (ExportFormat::Png, "png"),
            (ExportFormat::Svg, "svg"),
            (ExportFormat::Mermaid, "mmd"),
            (ExportFormat::Python, "py"),
            (ExportFormat::Pdf, "pdf"),
            (ExportFormat::Markdown, "md"),
            (ExportFormat::OpenTofu, "tofu"),
        ] {
            assert_eq!(
                export_path("diagram".into(), format).unwrap(),
                std::path::PathBuf::from(format!("diagram.{ext}"))
            );
            assert!(export_path(
                format!("diagram.{}", ext.to_ascii_uppercase()).into(),
                format
            )
            .is_ok());
            assert!(export_path("diagram.jpg".into(), format).is_err());
        }
        assert!(export_path("diagram.png".into(), ExportFormat::Svg).is_err());
    }

    #[test]
    fn mermaid_export_asks_only_when_opentofu_data_would_be_lost() {
        use super::{mermaid_drops_tofu, mermaid_export_step, MermaidExportStep};
        use alp_core::{TofuData, TofuSidecar};
        assert!(!mermaid_drops_tofu(None));
        assert!(!mermaid_drops_tofu(Some(&TofuSidecar::V1(Box::default()))));
        let data = TofuData {
            strict: true,
            ..TofuData::default()
        };
        assert!(mermaid_drops_tofu(Some(&TofuSidecar::V1(Box::new(data)))));
        assert!(mermaid_drops_tofu(Some(&TofuSidecar::Opaque(
            serde_json::json!({"v": 9})
        ))));
        assert_eq!(mermaid_export_step(false), MermaidExportStep::Export);
        assert_eq!(mermaid_export_step(true), MermaidExportStep::Confirm);
    }

    #[test]
    fn failed_atomic_export_preserves_existing_file() {
        let dir = std::env::temp_dir().join(format!("alpana-export-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("diagram.svg");
        std::fs::write(&path, b"original").unwrap();
        let result = super::write_export_atomic(&path, |file| {
            use std::io::Write;
            file.write_all(b"incomplete")?;
            Err(std::io::Error::other("test failure"))
        });
        assert!(result.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"original");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
    use super::*;
    use alp_ui::gallery::Filter;

    fn editor(src: &str) -> alp_ui::editor::Editor {
        alp_ui::editor::Editor::new(src)
    }

    #[test]
    fn the_starter_document_is_pristine_until_it_is_touched_or_saved() {
        let mut d = Doc::new(editor(DEFAULT_TEXT), FileInfo::untitled(), 0);
        assert!(d.pristine(), "opening something replaces it, not a new tab");
        assert_eq!(d.name(), "Untitled.mmd");
        d.buffer.push_str("    C --> D\n");
        assert!(d.dirty() && !d.pristine(), "typed text keeps the tab");
        let other = Doc::new(
            editor("sequenceDiagram\n    A->>B: hi\n"),
            FileInfo::untitled(),
            1,
        );
        assert!(
            !other.pristine(),
            "a diagram that is not the starter is kept"
        );
    }

    #[test]
    fn disk_fingerprint_detects_external_edits_and_removal() {
        let path = std::env::temp_dir().join(format!("alpana-conflict-{}.mmd", std::process::id()));
        std::fs::write(&path, b"first").unwrap();
        let original = disk_fingerprint(&path).unwrap();
        std::fs::write(&path, b"other").unwrap();
        assert_ne!(disk_fingerprint(&path), Some(original));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(disk_fingerprint(&path), None);
    }

    #[test]
    fn canvas_changes_survive_save_and_reopen_before_and_after_code_sync() {
        use alp_canvas::CanvasAction;
        for (source, item) in [
            ("flowchart TD\n", "shape:rect"),
            ("block\n", "block:plain"),
            ("eventmodeling\n", "frame:ui"),
        ] {
            for show_code in [false, true] {
                let mut doc = Doc::new(editor(source), FileInfo::untitled(), 0);
                let first = doc
                    .editor
                    .dispatch(CanvasAction::AddFromPalette {
                        item: item.into(),
                        at: Default::default(),
                        parent: None,
                    })
                    .expect("add a canvas object")
                    .new_elements[0];
                if source.starts_with("flowchart") {
                    doc.editor
                        .dispatch(CanvasAction::ConnectToNew {
                            from: first,
                            item: item.into(),
                            at: Default::default(),
                        })
                        .expect("connect a second object");
                }
                let edited = doc.editor.source().to_owned();
                assert_ne!(edited, doc.buffer, "canvas edit is newer than the buffer");
                if show_code {
                    doc.sync_buffer();
                    assert_eq!(doc.buffer, edited);
                }
                // Save immediately, including the case where the next UI sync has not run.
                doc.flush_code();
                assert_eq!(doc.editor.source(), edited);
                let path = std::env::temp_dir().join(format!(
                    "alpana-save-{}-{item}-{show_code}.mmd",
                    std::process::id()
                ));
                let file = TextFile {
                    text: doc.editor.save_text(),
                    ..Default::default()
                };
                alp_io::save_atomic(&path, &file).unwrap();
                let loaded = alp_io::load(&path).unwrap();
                std::fs::remove_file(path).unwrap();
                let reopened = editor(&loaded.text);
                assert_eq!(reopened.source(), edited);
                assert_eq!(
                    reopened.engine().elements().len(),
                    doc.editor.engine().elements().len()
                );
            }
        }
    }

    #[test]
    fn flush_keeps_pending_code_edits() {
        let mut doc = Doc::new(editor("flowchart TD\n"), FileInfo::untitled(), 0);
        doc.buffer.push_str("    A --> B\n");
        doc.code_changed = true;
        doc.flush_code();
        assert_eq!(doc.editor.source(), "flowchart TD\n    A --> B\n");
        assert!(!doc.code_changed);
    }

    #[test]
    fn preset_chip_follows_the_commonest_vendor() {
        let none = editor("architecture-beta\n    service a(server)[A]\n");
        assert_eq!(preset_name(none.engine()), None);
        let ed = editor("architecture-beta\n    service a(aws:arch-amazon-ec2)[A]\n    service b(aws:arch-aws-lambda)[B]\n    service c(gcp:cloud-run)[C]\n");
        assert_eq!(
            preset_name(ed.engine()).as_deref(),
            Some("Amazon Web Services")
        );
    }

    fn gallery() -> Gallery {
        Gallery::new(alp_diagrams::registry().all())
    }

    fn pick(g: &mut Gallery, name: &str) -> GalleryEvent {
        let i = g
            .entries()
            .iter()
            .position(|e| e.name() == name)
            .unwrap_or_else(|| panic!("{name} in the registry"));
        g.select(Some(i));
        g.create_event().expect("an entry is selected")
    }

    #[test]
    fn gallery_lists_every_registered_kind_in_categories() {
        let g = gallery();
        let kinds = alp_diagrams::registry().all();
        // One card per type plus the gallery variants (ADR-0016) and the Free Hand Canvas card.
        let all = 1
            + kinds.len()
            + kinds
                .iter()
                .map(|k| k.gallery_variants().len())
                .sum::<usize>();
        assert_eq!(g.entries().len(), all);
        let shown: usize = g.groups().iter().map(|(_, ids)| ids.len()).sum();
        assert_eq!(shown, all, "every card is in exactly one category group");
        let hld: Vec<_> = g
            .groups()
            .into_iter()
            .filter(|(c, _)| *c == alp_core::GalleryCategory::Architecture)
            .flat_map(|(_, ids)| ids)
            .map(|i| g.entries()[i].name())
            .collect();
        for vendor in ["Amazon Web Services", "Microsoft Azure", "Google Cloud"] {
            assert!(
                hld.contains(&vendor),
                "{vendor} is listed under Architecture"
            );
        }
    }

    #[test]
    fn a_vendor_card_creates_an_architecture_document_with_its_own_starter() {
        let mut g = gallery();
        let GalleryEvent::Create { kind, text } = pick(&mut g, "Microsoft Azure") else {
            panic!("a create event");
        };
        assert_eq!(kind.as_str(), "architecture");
        assert!(text.contains("azure:"), "{text}");
        g.set_template(1);
        let GalleryEvent::Create { text: second, .. } = g.create_event().unwrap() else {
            panic!("a create event");
        };
        assert_ne!(second, text);
    }

    #[test]
    fn every_kind_with_a_parser_has_a_rendered_preview_and_the_rest_fall_back_to_text() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        let mut g = gallery();
        let start = std::time::Instant::now();
        for dark in [false, true] {
            g.preload_previews(&ctx, dark);
        }
        let took = start.elapsed();
        assert!(
            took < std::time::Duration::from_secs(5),
            "building every preview took {took:?}"
        );
        let mut drawn = 0;
        for e in g.entries().iter().filter(|e| !e.is_canvas()) {
            for dark in [false, true] {
                let key = e.preview_key(0, dark);
                if e.is_code_only() {
                    assert!(
                        g.previews().preview(&key).is_none(),
                        "{} is code only",
                        e.name()
                    );
                } else {
                    let p = g.previews().preview(&key);
                    let p = p.unwrap_or_else(|| panic!("{} has a preview", e.name()));
                    assert!(!p.scene().is_empty(), "{} preview is empty", e.name());
                    drawn += 1;
                }
            }
        }
        assert!(drawn >= 38, "only {drawn} previews");
        assert!(!g.previews_pending());
    }

    fn doc(text: &str) -> Doc {
        Doc::new(Editor::new(text), FileInfo::untitled(), 0)
    }

    fn paste_python(doc: &mut Doc, python: &str) -> String {
        let before = doc.buffer.clone();
        doc.python = Some(PythonPane {
            key: (0, 0),
            generated: before.clone(),
            text: python.to_owned(),
        });
        doc.code_lang = CodeLang::Python;
        let mut app_doc =
            std::mem::replace(doc, Doc::new(Editor::new(""), FileInfo::untitled(), 1));
        let parsed = alp_sync::python_parse::parse(python).expect("python");
        app_doc.pending_paste = Some(PendingPaste {
            side: CodeLang::Python,
            before: before.clone(),
            caret: 0,
            review: alp_ui::paste_dialog::Review::Error(String::new()),
            graph: Some(parsed.graph),
            tofu: None,
        });
        *doc = app_doc;
        before
    }

    #[test]
    fn validity_text_reports_foreign_shapes() {
        assert_eq!(validity_text(false), "Valid Mermaid");
        assert_eq!(validity_text(true), "Not Mermaid: Python only");
    }

    /// A draft with `main` as its main.tofu, reviewed and waiting for an answer.
    #[test]
    fn a_file_from_disk_replaces_one_of_the_five_or_is_added() {
        let mut draft = TofuDraft::new(Default::default(), 1);
        assert!(draft.load_file("main.tofu", "a\n".into()));
        assert!(draft.load_file("variables.tf", "b\n".into()), "a .tf twin");
        assert_eq!(
            (draft.parts[3].as_str(), draft.parts[2].as_str()),
            ("a\n", "b\n")
        );
        assert!(draft.load_file("terraform.tfvars", "x = 1".into()));
        assert!(
            draft.load_file("terraform.tfvars", "x = 2".into()),
            "again replaces"
        );
        assert_eq!(draft.extra.len(), 1);
        assert_eq!(draft.extra[0].text, "x = 2");
        assert!(!draft.load_file("notes.txt", "no".into()));
        assert!(!draft.load_file("a b.tf", "no".into()));
        assert!(draft.edited());
    }

    #[test]
    fn a_tofu_draft_adds_and_removes_files_and_reads_their_errors() {
        let mut draft = TofuDraft::new(Default::default(), 1);
        assert!(!draft.edited());
        assert!(draft.name_problem("terraform.tfvars").is_none());
        assert!(draft.name_problem("a/b.tf").is_some());
        assert!(draft.name_problem("main.tofu").is_some(), "one of the five");
        draft.extra.push(alp_core::tofu::TofuFile {
            name: "extra.tofu".into(),
            text: "resource \"x\" \"y\" {}\n".into(),
        });
        draft.extra.push(alp_core::tofu::TofuFile {
            name: "terraform.tfvars".into(),
            text: "a = 1\n".into(),
        });
        assert!(draft.edited());
        assert!(draft.name_problem("extra.tofu").is_some(), "taken");
        assert_eq!(draft.name(5), "extra.tofu");
        assert!(draft.changed(5));
        // Declarations join the text; values do not.
        assert!(draft.text().contains("resource \"x\""));
        assert!(!draft.text().contains("a = 1"));
        assert_eq!(draft.place(1), "extra.tofu, line 1");
        draft.extra.clear();
        assert!(!draft.edited());
    }

    fn review_tofu_draft(d: &mut Doc, main: Option<&str>, pasted: bool) {
        let engine = d.editor.engine();
        let generated = engine.tofu_generate().expect("generation");
        let mut draft = TofuDraft::new(generated.files, engine.revision());
        if pasted {
            draft.previous = Some(draft.parts.clone());
        }
        if let Some(main) = main {
            draft.parts[3] = main.to_owned();
        }
        let review = alp_sync::tofu_import::review(engine, &draft.text()).expect("review");
        d.tofu_draft = Some(draft);
        d.pending_paste = Some(PendingPaste {
            side: CodeLang::OpenTofu,
            before: String::new(),
            caret: 0,
            review: alp_ui::paste_dialog::Review::Error(String::new()),
            graph: None,
            tofu: Some(Box::new(review)),
        });
    }

    #[test]
    fn rollback_discards_all_files_without_changing_the_document() {
        let mut d = doc("architecture-beta\n    group v(aws:virtual-private-cloud-vpc)[v]\n");
        let revision = d.editor.engine().revision();
        review_tofu_draft(&mut d, None, false);
        let draft = d.tofu_draft.as_mut().unwrap();
        draft.parts[0].push_str("\n# changed versions\n");
        draft.parts[3].push_str("\n# changed main\n");
        assert!(draft.edited());
        d.rollback_tofu_draft();
        assert!(d.tofu_draft.is_none());
        assert!(d.pending_paste.is_none());
        assert_eq!(d.editor.engine().revision(), revision);
    }

    #[test]
    fn a_tofu_draft_applies_once_restores_a_paste_and_survives_a_stale_review() {
        let mut d = doc("architecture-beta\n    group v(aws:virtual-private-cloud-vpc)[v]\n");
        let revision = d.editor.engine().revision();
        review_tofu_draft(&mut d, None, false);
        assert_eq!(d.resolve_paste(true), PasteOutcome::Redrawn);
        assert_eq!(d.editor.engine().revision(), revision, "no-op");

        let changed = "resource \"aws_vpc\" \"v\" {\n  cidr_block = \"10.0.0.0/16\"\n}\n";
        review_tofu_draft(&mut d, Some(changed), true);
        assert_eq!(d.resolve_paste(false), PasteOutcome::Kept);
        let draft = d.tofu_draft.as_ref().expect("kept");
        assert_ne!(draft.parts[3], changed, "the paste is taken back");

        review_tofu_draft(&mut d, Some(changed), false);
        let pending = d.pending_paste.as_mut().and_then(|p| p.tofu.as_mut());
        pending.expect("review").revision += 1;
        assert_eq!(d.resolve_paste(true), PasteOutcome::Stale);
        assert_eq!(d.tofu_draft.as_ref().expect("kept").parts[3], changed);
        assert_eq!(d.editor.engine().revision(), revision);

        review_tofu_draft(&mut d, Some(changed), false);
        assert_eq!(d.resolve_paste(true), PasteOutcome::Redrawn);
        assert!(d.tofu_draft.is_none());
        assert!(d.editor.engine().revision() > revision);
    }

    #[test]
    fn redrawing_from_python_drops_foreign_shapes_in_the_same_undo_step() {
        let mut d = doc("flowchart TD\n    a --> b\n");
        d.editor
            .dispatch(alp_canvas::CanvasAction::AddFromPalette {
                item: alp_ui::palette::foreign_item_id("sequence", "part:actor"),
                at: kurbo::Point::new(50.0, 50.0),
                parent: None,
            })
            .expect("asks");
        d.editor.confirm_foreign().expect("added");
        assert!(d.editor.engine().has_foreign());
        paste_python(
            &mut d,
            "from graphviz import Digraph\ng = Digraph('d')\ng.node('x', label='X')\ng.node('y', label='Y')\ng.edge('x', 'y')\n",
        );
        assert_eq!(d.resolve_paste(true), PasteOutcome::Redrawn);
        assert!(!d.editor.engine().has_foreign());
        d.editor.step_code_history(true).expect("undo");
        assert!(d.editor.engine().has_foreign(), "one step brings both back");
        assert!(d.editor.source().contains("a --> b"));
    }

    #[test]
    fn redrawing_from_pasted_python_is_one_undo_step() {
        let mut d = doc("flowchart TD\n    a --> b\n");
        let old = d.editor.source().to_owned();
        paste_python(
            &mut d,
            "from graphviz import Digraph\ng = Digraph('d')\ng.node('x', label='X')\ng.node('y', label='Y')\ng.edge('x', 'y')\ng.edge('y', 'x')\n",
        );
        assert_eq!(d.resolve_paste(true), PasteOutcome::Redrawn);
        assert!(d.editor.source().contains("\"X\""), "{}", d.editor.source());
        assert_eq!(d.buffer, d.editor.source());
        d.editor.step_code_history(true).expect("one undo step");
        assert_eq!(d.editor.source(), old);
    }

    #[test]
    fn pasted_python_is_drawn_as_the_type_of_the_document() {
        let py = "from graphviz import Digraph\ng = Digraph('d')\ng.node('a', label='A')\ng.node('b', label='B')\ng.edge('a', 'b', label='uses')\n";
        for (src, kind) in [
            ("classDiagram\n    class X\n", "class"),
            ("stateDiagram-v2\n    [*] --> X\n", "state"),
            ("erDiagram\n    X ||--o{ Y : has\n", "er"),
            ("mindmap\n  root((X))\n", "mindmap"),
            ("flowchart TD\n    x --> y\n", "flowchart"),
            ("sequenceDiagram\n    A->>B: hi\n", "flowchart"),
        ] {
            let mut d = doc(src);
            paste_python(&mut d, py);
            assert_eq!(d.resolve_paste(true), PasteOutcome::Redrawn, "{kind}");
            let got = d.editor.engine().kind().map(|k| k.id().as_str());
            assert_eq!(got, Some(kind), "{src:?} became:\n{}", d.editor.source());
        }
    }

    #[test]
    fn keeping_the_old_code_restores_the_buffer_and_leaves_the_document_alone() {
        let mut d = doc("flowchart TD\n    a --> b\n");
        let old = d.buffer.clone();
        let revision = d.editor.engine().revision();
        d.buffer = "from graphviz import Digraph\n".to_owned();
        d.pending_paste = Some(PendingPaste {
            side: CodeLang::Mermaid,
            before: old.clone(),
            caret: 3,
            review: alp_ui::paste_dialog::Review::Error(String::new()),
            graph: None,
            tofu: None,
        });
        // While the question is open nothing reaches the document.
        d.flush_code();
        assert_eq!(d.editor.engine().revision(), revision);
        assert_eq!(d.resolve_paste(false), PasteOutcome::Kept);
        assert_eq!(d.buffer, old);
        assert_eq!(d.editor.engine().revision(), revision);
        assert!(d.pending_paste.is_none());
    }

    #[test]
    fn a_pasted_mermaid_text_is_applied_when_the_user_says_redraw() {
        let mut d = doc("flowchart TD\n    a --> b\n");
        d.buffer = "flowchart TD\n    a --> b\n    b --> c\n".to_owned();
        d.pending_paste = Some(PendingPaste {
            side: CodeLang::Mermaid,
            before: "flowchart TD\n    a --> b\n".to_owned(),
            caret: 0,
            review: alp_ui::paste_dialog::Review::Error(String::new()),
            graph: None,
            tofu: None,
        });
        assert_eq!(d.resolve_paste(true), PasteOutcome::Applying);
        d.flush_code();
        assert!(d.editor.source().contains("b --> c"));
    }

    #[test]
    fn small_pastes_do_not_ask() {
        assert!(!significant_paste("flowchart TD", "flowchart TDx"));
        assert!(significant_paste("a", "a\nb"));
        assert!(significant_paste("a", &format!("a{}", "x".repeat(40))));
    }

    #[test]
    fn a_new_document_starts_on_the_mermaid_side_of_the_code_toggle() {
        let doc = Doc::new(Editor::new(DEFAULT_TEXT), FileInfo::untitled(), 0);
        assert_eq!(doc.code_lang, CodeLang::Mermaid);
    }

    #[test]
    fn gallery_search_finds_class_by_synonym_and_filters_by_category() {
        let mut g = gallery();
        g.set_query("uml");
        let names: Vec<&str> = g
            .groups()
            .iter()
            .flat_map(|(_, ids)| ids.iter().map(|i| g.entries()[*i].name()))
            .collect();
        assert!(names.contains(&"Class"), "{names:?}");
        g.set_query("");
        g.set_filter(Filter::Category(alp_core::GalleryCategory::Planning));
        assert_eq!(g.groups().len(), 1);
    }

    #[test]
    fn creating_a_card_yields_text_that_the_pipeline_detects_as_that_type() {
        let mut g = gallery();
        for i in 0..g.entries().len() {
            g.select(Some(i));
            if g.entries()[i].is_canvas() {
                assert_eq!(g.create_event(), Some(GalleryEvent::CreateCanvas));
                continue;
            }
            let Some(GalleryEvent::Create { kind, text }) = g.create_event() else {
                panic!("create event");
            };
            let a = alp_sync::pipeline::analyze(&text);
            assert!(
                a.kind == Some(kind) || kind.as_str() == "grid_layout",
                "{kind}: detected as {:?} from {text:?}",
                a.kind
            );
        }
    }

    #[test]
    fn picking_swimlanes_opens_a_swimlane_document() {
        let mut g = gallery();
        let GalleryEvent::Create { text, .. } = pick(&mut g, "Swimlanes") else {
            panic!("create event");
        };
        assert!(text.starts_with("swimlane-beta"), "{text:?}");
    }

    #[test]
    fn dialog_start_dir_prefers_document_parent_then_recent_then_documents_then_home() {
        let root = std::env::temp_dir().join(format!("alpana-dir-test-{}", std::process::id()));
        let doc_dir = root.join("doc");
        let recent_dir = root.join("recent");
        let docs_dir = root.join("documents");
        let home_dir = root.join("home");
        for dir in [&doc_dir, &recent_dir, &docs_dir, &home_dir] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let doc_file = doc_dir.join("arch.mmd");
        let recent_file = recent_dir.join("flow.mmd");
        let missing_file = root.join("missing").join("gone.mmd");

        assert_eq!(
            dialog_start_dir(
                Some(&doc_file),
                std::slice::from_ref(&recent_file),
                Some(&docs_dir),
                Some(&home_dir)
            ),
            Some(doc_dir.clone())
        );
        assert_eq!(
            dialog_start_dir(
                Some(&missing_file),
                std::slice::from_ref(&recent_file),
                Some(&docs_dir),
                Some(&home_dir)
            ),
            Some(recent_dir.clone())
        );
        assert_eq!(
            dialog_start_dir(None, &[missing_file], Some(&docs_dir), Some(&home_dir)),
            Some(docs_dir.clone())
        );
        assert_eq!(
            dialog_start_dir(None, &[], Some(&root.join("no-docs")), Some(&home_dir)),
            Some(home_dir.clone())
        );

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn document_file_stem_derives_from_path_then_sanitized_title_then_fallback() {
        assert_eq!(
            document_file_stem(
                Some(Path::new("/Users/test/Architecture Overview.mmd")),
                Some("Ignored Title"),
                "diagram"
            ),
            "Architecture Overview"
        );
        assert_eq!(
            document_file_stem(None, Some("API / Auth: v2?"), "diagram"),
            "API Auth v2"
        );
        assert_eq!(
            document_file_stem(None, Some("   ...///...  "), "Untitled"),
            "Untitled"
        );
        assert_eq!(document_file_stem(None, None, "diagram"), "diagram");
    }
}
