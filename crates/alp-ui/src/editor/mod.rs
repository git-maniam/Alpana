//! The editor: glue between the [`DocumentEngine`], the infinite canvas and the palette and
//! inspector panels.
//!
//! [`Editor`] owns all of them and knows no concrete diagram type: everything goes through the
//! `DiagramKind` and `DiagramModel` traits. Each frame the app calls [`Editor::ui`]; the Code tab
//! feeds text in with [`Editor::set_source`] and reads it with [`Editor::source`].

mod actions;
pub mod composite;
mod composite_thumbs;
mod controls;
mod inspect;
pub mod source;
mod strict;
pub mod switch;
mod ui;

use alp_canvas::CanvasView;
use alp_core::{ElementId, PropKey, PropValue};
use alp_i18n::{tr, tr_args};
use alp_render::text::{ApproxMeasurer, TextMeasurer};
use alp_sync::{
    ChangeReport, DocumentEngine, EngineError, EngineSettings, RegistryResolver, SourceChange,
};
use std::ops::Range;
use std::sync::Arc;

use crate::inspector::InspectorPanel;
use crate::palette::PalettePanel;
pub use source::{EngineSource, SourceCache};
pub use switch::{PendingForeign, PendingTypeSwitch};

/// Why [`Editor::dispatch`] did nothing.
#[derive(Debug, Clone, PartialEq)]
pub enum EditorError {
    /// The engine refused (the code has errors, the model rejected the command, ...).
    Engine(EngineError),
    /// A palette item id that the current palette does not contain.
    UnknownItem(String),
    /// The action needs elements that no longer exist.
    NothingToDo,
    /// A shape or connector of another kind cannot take part in this action (ADR-0028), or the
    /// document's type has no Python for such a shape; carries the message to show.
    ForeignRefused(String),
    /// Invalid OpenTofu argument or stale target.
    Tofu(String),
}

impl std::fmt::Display for EditorError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EditorError::Engine(e) => write!(f, "{e}"),
            EditorError::UnknownItem(i) => {
                write!(
                    f,
                    "{}",
                    tr_args("editor-error-unknown-item", &[("item", i.as_str())])
                )
            }
            EditorError::NothingToDo => write!(f, "{}", tr("editor-error-nothing-to-do")),
            EditorError::Tofu(m) | EditorError::ForeignRefused(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for EditorError {}

impl From<EngineError> for EditorError {
    fn from(e: EngineError) -> Self {
        EditorError::Engine(e)
    }
}

/// The editor of one document. See the module docs.
pub struct Editor {
    pub(crate) engine: DocumentEngine,
    pub(crate) cache: SourceCache,
    /// Elements Strict leaves out of OpenTofu, by revision.
    pub(crate) strict_marks: Option<(u64, Vec<ElementId>)>,
    pub(crate) tofu_inspector_cache: Option<(u64, Option<ElementId>, bool, bool)>,
    /// The canvas view (camera, tool, selection, in-place label editor).
    pub view: CanvasView,
    pub(crate) palette_panel: PalettePanel,
    layers_open: bool,
    pub(crate) inspector: InspectorPanel,
    pub(crate) measurer: Arc<dyn TextMeasurer + Send + Sync>,
    pub(crate) egui_measurer: bool,
    /// Edge properties used by every new connection (from the palette's edge items).
    pub(crate) default_edge: Vec<(PropKey, PropValue)>,
    /// The OpenTofu relation the next connection gets (Strict connectors).
    pub(crate) default_relation: Option<String>,
    pub(crate) group_seq: u64,
    pub(crate) store_layout: bool,
    pub(crate) view_size: (f32, f32),
    pub(crate) reveal: Option<(ElementId, Range<usize>)>,
    /// A type switch waiting for the user's answer (ADR-0013).
    pub(crate) pending_switch: Option<PendingTypeSwitch>,
    /// A foreign shape waiting for the user's answer (ADR-0028).
    pub(crate) pending_foreign: Option<PendingForeign>,
    /// The message of the last refused action, shown in the status bar. Cleared by the next
    /// action that succeeds.
    pub last_error: Option<String>,
    /// Show the palette panel (left).
    pub show_palette: bool,
    /// Show the inspector panel (right).
    pub show_inspector: bool,
}

impl Editor {
    /// Open a document from the whole file text (body and layout block). Text is measured with
    /// the approximate measurer until [`Editor::ui`] runs; use [`Editor::with_context`] to start
    /// with the real fonts.
    pub fn new(text: &str) -> Self {
        Self::build(text, Arc::new(ApproxMeasurer), false)
    }

    /// [`Editor::new`] measuring text with the fonts of `ctx`, so the first auto-layout already
    /// matches what the canvas paints.
    pub fn with_context(ctx: &egui::Context, text: &str) -> Self {
        Self::build(text, Arc::new(alp_canvas::EguiMeasurer::new(ctx)), true)
    }

    fn build(
        text: &str,
        measurer: Arc<dyn TextMeasurer + Send + Sync>,
        egui_measurer: bool,
    ) -> Self {
        let engine = DocumentEngine::with_measurer(
            Arc::new(RegistryResolver),
            text,
            EngineSettings::default(),
            measurer.clone(),
        );
        let mut view = CanvasView::default();
        view.request_fit_all();
        Self {
            engine,
            cache: SourceCache::new(),
            tofu_inspector_cache: None,
            strict_marks: None,
            view,
            palette_panel: PalettePanel::new(),
            layers_open: false,
            inspector: InspectorPanel::new(),
            measurer,
            egui_measurer,
            default_edge: Vec::new(),
            default_relation: None,
            group_seq: 0,
            store_layout: true,
            view_size: (800.0, 600.0),
            reveal: None,
            pending_switch: None,
            pending_foreign: None,
            last_error: None,
            show_palette: true,
            show_inspector: true,
        }
    }

    /// Replace the whole document (File > Open): history, layout and selection are discarded.
    pub fn open_text(&mut self, text: &str) {
        let settings = self.engine_settings();
        self.engine = DocumentEngine::with_measurer(
            Arc::new(RegistryResolver),
            text,
            settings,
            self.measurer.clone(),
        );
        self.cache.invalidate();
        self.tofu_inspector_cache = None;
        self.inspector.reset_tofu();
        self.default_edge.clear();
        self.default_relation = None;
        self.group_seq = 0;
        self.view.forget_last_item();
        self.view.selection.clear();
        // Dev switch for screenshots: `ALPANA_SELECT_FIRST=1` selects the first element, so the
        // inspector's Element tab can be captured (CLAUDE.md "Screenshots").
        if std::env::var_os("ALPANA_SELECT_FIRST").is_some() {
            if let Some(first) = self.engine.elements().first().map(|e| e.id) {
                self.select(vec![first]);
            }
        }
        self.view.editing_label = None;
        self.view.armed = None;
        self.view.arm_edge(None);
        self.reveal = None;
        self.pending_switch = None;
        self.pending_foreign = None;
        self.last_error = None;
        self.view.request_fit_all();
    }

    fn engine_settings(&self) -> EngineSettings {
        // The engine exposes no getter; the only setting the app changes is the file preference,
        // which `set_store_layout_in_file` keeps in sync through `set_settings`.
        EngineSettings {
            store_layout_in_file: self.store_layout,
            ..EngineSettings::default()
        }
    }

    /// The engine, read-only.
    pub fn engine(&self) -> &DocumentEngine {
        &self.engine
    }

    // ---- text -------------------------------------------------------------------------------

    /// The editable text (preamble and diagram, without the layout block).
    pub fn source(&self) -> &str {
        self.engine.body()
    }

    /// The code changed in the Code tab. The canvas follows (reconciled); errors make it
    /// read-only. Selected elements that no longer exist are dropped.
    pub fn set_source(&mut self, text: &str, change: SourceChange) -> ChangeReport {
        if text == self.engine.body() {
            return ChangeReport::default();
        }
        let report = self.engine.replace_source(text.to_owned(), change);
        if change == SourceChange::Open {
            self.view.selection.clear();
        }
        self.after_change(&report, false);
        report
    }

    /// [`Editor::set_source`] for code that redraws the whole diagram: shapes of other kinds are
    /// dropped in the same undo step (ADR-0028).
    pub fn set_source_dropping_foreign(
        &mut self,
        text: &str,
        change: SourceChange,
    ) -> ChangeReport {
        let report = self
            .engine
            .replace_source_dropping_foreign(text.to_owned(), change);
        self.after_change(&report, false);
        report
    }

    /// Re-run the automatic layout on the current selection (or every element when nothing is
    /// selected; Arrange > Auto-arrange, one undo step).
    pub fn auto_arrange(&mut self) -> ChangeReport {
        // A Grid Layout diagram has no free positions: Arrange renumbers its rows and columns
        // compactly ("Normalise grid", one undo step).
        if self
            .engine
            .model()
            .is_some_and(|m| m.kind_id().0 == "grid_layout")
        {
            let cmd = alp_core::model::ModelCommand::SetDiagramProperty {
                key: "normalise_grid".to_owned(),
                value: alp_core::model::PropValue::Bool(true),
            };
            return self.run(cmd, None, None).unwrap_or_default();
        }
        let sel = self.view.selection.clone();
        let report = self.engine.auto_arrange_selection(&sel, &*self.measurer);
        self.view.bend_editing = None;
        self.after_change(&report, false);
        if sel.is_empty() {
            self.view.request_fit_all();
        }
        report
    }

    /// Redraws the diagram from reviewed OpenTofu text (CR-010), as one undo step.
    ///
    /// # Errors
    /// The document is unchanged: see [`alp_sync::tofu_import::ApplyError`].
    pub fn redraw_from_tofu(
        &mut self,
        review: &alp_sync::tofu_import::TofuReview,
    ) -> Result<(), alp_sync::tofu_import::ApplyError> {
        let measurer = self.measurer.clone();
        alp_sync::tofu_import::apply(&mut self.engine, review, &*measurer)?;
        self.view.bend_editing = None;
        self.after_change(&ChangeReport::default(), false);
        self.view.request_fit_all();
        Ok(())
    }

    /// Redraw Canvas (CR-007): parse the code again and lay everything out from scratch; one undo
    /// step. Does nothing while the code has errors or draws no Mermaid model.
    pub fn redraw_canvas(&mut self) -> ChangeReport {
        let report = self.engine.redraw_canvas(&*self.measurer);
        self.view.bend_editing = None;
        self.after_change(&report, false);
        self.view.request_fit_all();
        report
    }

    /// Whether Redraw Canvas has anything to do: a valid Mermaid model is drawn.
    pub fn can_redraw_canvas(&self) -> bool {
        self.engine.model().is_some() && !self.engine.has_errors()
    }

    /// The diagram as SVG, drawn from the same scene as the canvas (no brand decoration, spec
    /// F.11). `None` when there is nothing to draw.
    pub fn export_svg(&mut self) -> Option<String> {
        use alp_canvas::CanvasSource;
        let src = self.cache.source(&self.engine, &*self.measurer);
        let ids: Vec<ElementId> = src.elements().iter().map(|e| e.id).collect();
        let elem_bounds = src.bounds();
        let scene = src.scene(
            &ids,
            &std::collections::HashMap::new(),
            alp_render::Lod::Full,
        );
        let scene_bounds = alp_canvas::scene_extent(&scene);
        let bounds = match (elem_bounds, scene_bounds) {
            (Some(a), Some(b)) => a.union(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => return None,
        }
        .inflate(16.0, 16.0);
        Some(alp_render::svg::to_svg(&scene, bounds))
    }

    /// Rasterizes the diagram as a 2× RGBA8 buffer on a white background for PNG export.
    pub fn export_rgba(&mut self, ctx: &egui::Context, scale: f32) -> Option<(u32, u32, Vec<u8>)> {
        use alp_canvas::CanvasSource;
        let src = self.cache.source(&self.engine, &*self.measurer);
        let ids: Vec<ElementId> = src.elements().iter().map(|e| e.id).collect();
        let elem_bounds = src.bounds();
        let scene = src.scene(
            &ids,
            &std::collections::HashMap::new(),
            alp_render::Lod::Full,
        );
        let scene_bounds = alp_canvas::scene_extent(&scene);
        let bounds = match (elem_bounds, scene_bounds) {
            (Some(a), Some(b)) => a.union(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => return None,
        }
        .inflate(16.0, 16.0);
        alp_canvas::render_scene_rgba(ctx, &scene, bounds, scale)
    }

    /// True while the code has errors (the canvas is read-only).
    pub fn has_errors(&self) -> bool {
        self.engine.has_errors()
    }

    /// The text to write to disk (body followed by the layout block).
    pub fn save_text(&self) -> String {
        self.engine.save_text()
    }

    /// Record that [`Editor::save_text`] reached the disk.
    pub fn mark_saved(&mut self) {
        self.engine.mark_saved();
    }

    /// Unsaved changes in text or layout.
    pub fn dirty(&self) -> bool {
        self.engine.dirty()
    }

    /// The document title: the frontmatter title, else the diagram type's name, else "Untitled".
    pub fn title(&self) -> String {
        let pre = alp_mermaid_common::preamble::parse_preamble(self.engine.body());
        pre.frontmatter
            .and_then(|f| f.title)
            .filter(|t| !t.trim().is_empty())
            .or_else(|| self.engine.analysis().kind_name.map(str::to_owned))
            .unwrap_or_else(|| tr("editor-untitled"))
    }

    /// Whether the layout block is written into saved files.
    pub fn store_layout_in_file(&self) -> bool {
        self.store_layout
    }

    /// Set the "store layout in file" preference.
    pub fn set_store_layout_in_file(&mut self, on: bool) {
        self.store_layout = on;
        self.engine.set_settings(self.engine_settings());
    }

    // ---- selection and reveal -----------------------------------------------------------------

    /// The selected elements.
    pub fn selection(&self) -> &[ElementId] {
        &self.view.selection
    }

    /// Select `ids` (unknown ids are dropped).
    pub fn select(&mut self, ids: Vec<ElementId>) {
        let ids = ids
            .into_iter()
            .filter(|i| self.engine.element(*i).is_some())
            .collect();
        self.view.set_selection(ids);
    }

    /// The statement to show in the Code tab after a "Reveal in Code" request: the element and
    /// its byte range in [`Editor::source`]. Returns it once.
    pub fn take_reveal(&mut self) -> Option<(ElementId, Range<usize>)> {
        self.reveal.take()
    }

    /// The Code tab selection for the primary selected element, as bytes of [`Editor::source`]:
    /// an empty range at the start of its statement when it sits on one line, else the range
    /// covering all its lines. `None` without a selection, a span map or while the code has errors.
    pub fn code_focus(&self) -> Option<Range<usize>> {
        if self.engine.has_errors() {
            return None;
        }
        let id = *self.view.selection.first()?;
        let span = self.engine.model()?.source_spans().spans.get(&id)?.clone();
        let text = self.engine.body();
        let start = span.start.min(text.len());
        let end = span.end.clamp(start, text.len());
        let last = start + text.get(start..end)?.trim_end().len();
        let multi = text[start..last].contains('\n');
        Some(if multi { start..last } else { start..start })
    }

    /// The innermost element whose statement contains `byte` of [`Editor::source`]. `None` while
    /// the code has errors or the kind has no span map.
    pub fn element_at_source(&self, byte: usize) -> Option<ElementId> {
        if self.engine.has_errors() {
            return None;
        }
        let spans = &self.engine.model()?.source_spans().spans;
        spans
            .iter()
            .filter(|(_, s)| s.start <= byte && byte <= s.end)
            .min_by_key(|(id, s)| (s.end - s.start, id.0))
            .map(|(id, _)| *id)
    }

    /// Undo and redo availability, for menu items.
    pub fn can_undo(&self) -> bool {
        self.engine.can_undo() && !self.engine.has_errors()
    }

    /// See [`Editor::can_undo`].
    pub fn can_redo(&self) -> bool {
        self.engine.can_redo() && !self.engine.has_errors()
    }
}
