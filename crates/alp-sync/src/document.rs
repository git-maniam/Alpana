//! The document engine: the single owner of text, model, geometry and undo history of one
//! document (spec §4.4, §5.5, §5.7, §10.1 to §10.4, ADR-0003, ADR-0004).
//!
//! The engine has no UI types and no threads. The app feeds it text from the editor
//! ([`DocumentEngine::replace_source`]), semantic commands from the canvas and inspector
//! ([`DocumentEngine::apply_command`]) and geometry changes from drags
//! ([`DocumentEngine::apply_layout`]). After every call it can be asked for the current text,
//! model and geometry.
//!
//! # State
//!
//! * `body`: the editable Mermaid text (preamble and diagram, no layout block).
//! * `tail`: the layout block as read from the file, kept verbatim. An unedited document saves
//!   byte-identical because its tail is written back untouched.
//! * the *last valid model*: what the canvas shows. While the code has errors the model and
//!   geometry stay as they were and [`DocumentEngine::has_errors`] is true.
//! * the *sidecar* ([`LayoutSidecar`], keyed by layout key) and the resolved [`Geometry`]
//!   (keyed by [`ElementId`]).
//!
//! # Undo
//!
//! An undo entry is the replaced text region (before and after) plus the changed sidecar entries.
//! Undo applies the inverse to the text, re-analyses it and reconciles the result with the
//! current model, so the text is restored byte for byte and the sidecar exactly. Entries carry an
//! optional key; consecutive entries with the same key merge into one step (a typing burst, a
//! drag).

use crate::pipeline::{self, Analysis};
use crate::reconcile::{match_elements, removed_ids};
use crate::sidecar::{block_from_sidecar, sidecar_from_block, BlockExtras};
use alp_core::kind::{DiagramKind, DiagramTypeId};
use alp_core::{
    DiagramModel, DraftEdge, ElementId, ElementRef, ForeignLink, ForeignShape, Geometry,
    InfraGraph, LayoutOptions, LayoutSidecar, ModelCommand, ModelError, PropKey, PropValue,
    SerializeStyle, StyleMap, TofuData, TofuSidecar, DRAFT_EDGE_TAG,
};
use alp_mermaid_common::diag::apply_edits;
use alp_mermaid_common::preamble::{
    parse_preamble, remove_frontmatter_value, set_frontmatter_value,
};
use alp_mermaid_common::{Diagnostic, Severity};
use alp_render::text::{ApproxMeasurer, TextMeasurer};
use alp_tofu::{Generated, Resolution};
use indexmap::{IndexMap, IndexSet};
use kurbo::{Point, Rect, Vec2};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

/// Number of undo steps kept (spec §5.5).
pub const UNDO_CAP: usize = 500;

/// How the engine finds diagram kinds and analyses text. The app uses [`RegistryResolver`]; tests
/// inject a single toy kind with [`FixedKind`].
pub trait KindResolver: Send + Sync {
    /// Analyse a body (preamble and diagram, no layout block).
    fn analyze(&self, body: &str) -> Analysis;
    /// The kind with this id.
    fn kind(&self, id: DiagramTypeId) -> Option<&'static dyn DiagramKind>;
}

/// The production resolver: detection and lookup through the global registry.
#[derive(Debug, Clone, Copy, Default)]
pub struct RegistryResolver;

impl KindResolver for RegistryResolver {
    fn analyze(&self, body: &str) -> Analysis {
        pipeline::analyze(body)
    }
    fn kind(&self, id: DiagramTypeId) -> Option<&'static dyn DiagramKind> {
        alp_diagrams::registry().get(id)
    }
}

/// A resolver that treats every document as one given kind (no detection).
#[derive(Clone, Copy)]
pub struct FixedKind(pub &'static dyn DiagramKind);

impl KindResolver for FixedKind {
    fn analyze(&self, body: &str) -> Analysis {
        pipeline::analyze_with(body, self.0)
    }
    fn kind(&self, id: DiagramTypeId) -> Option<&'static dyn DiagramKind> {
        (self.0.id() == id).then_some(self.0)
    }
}

/// Engine preferences.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineSettings {
    /// Write the layout block into the saved text (spec §5.7). When false the original tail is
    /// written back untouched.
    pub store_layout_in_file: bool,
    /// Gap between nodes in a rank (Mermaid `nodeSpacing`).
    pub node_spacing: f64,
    /// Gap between ranks (Mermaid `rankSpacing`).
    pub rank_spacing: f64,
}

impl Default for EngineSettings {
    fn default() -> Self {
        Self {
            store_layout_in_file: true,
            node_spacing: 50.0,
            rank_spacing: 50.0,
        }
    }
}

/// Where a text change came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceChange {
    /// Keystrokes in the code editor. Changes with the same `burst` merge into one undo step.
    Typing {
        /// Identifies the burst; the app bumps it after a pause or a cursor jump.
        burst: u64,
    },
    /// A paste, a drop or any other single large edit: always its own undo step.
    Paste,
    /// The text replaces the whole document: history, layout and model are discarded.
    Open,
    /// The file changed on disk and was reloaded: reconciled like typing, one undo step.
    External,
}

/// What a change did, for the UI.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChangeReport {
    /// The text changed.
    pub body_changed: bool,
    /// A rectangle or route changed.
    pub geometry_changed: bool,
    /// Elements that did not exist before.
    pub new_elements: Vec<ElementId>,
    /// Elements that no longer exist.
    pub removed: Vec<ElementId>,
    /// Elements to select after the change (new nodes, else new elements).
    pub selection_hint: Vec<ElementId>,
    /// The minimal-edit plan failed verification and the body was regenerated canonically.
    pub fell_back: bool,
    /// Why nothing changed: the kind's `placement_command` or `slot_command` produced a command
    /// that the model refused with `ModelError::Invalid(reason)`. The canvas shows the reason and
    /// the shapes snap back.
    pub refused: Option<String>,
}

impl ChangeReport {
    /// True when nothing at all changed.
    pub fn is_noop(&self) -> bool {
        !self.body_changed
            && !self.geometry_changed
            && self.new_elements.is_empty()
            && self.removed.is_empty()
    }
}

/// Why the engine refused or failed an operation. The document is unchanged in every case.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum EngineError {
    /// The code has errors; the canvas is read-only until they are fixed.
    #[error("the code has errors; fix them to edit on the canvas")]
    ReadOnly,
    /// The document has no semantic model (unknown or not yet supported diagram type).
    #[error("this document has no editable model")]
    NoModel,
    /// The diagram kind is not known to the resolver.
    #[error("unknown diagram kind")]
    UnknownKind,
    /// The model refused the command.
    #[error(transparent)]
    Model(#[from] ModelError),
    /// The edited text did not parse back to the expected model, even after regenerating it.
    #[error("the edit could not be verified")]
    VerificationFailed,
    /// The frontmatter cannot be edited (unterminated or unsupported YAML).
    #[error("the frontmatter cannot be edited")]
    PreambleNotEditable,
    /// The document cannot be changed to the requested diagram type (it has no parser, or the
    /// converted text did not parse as that type).
    #[error("the document cannot be changed to that diagram type")]
    CannotConvert,
    /// Format Document would drop `%%` comments, which the canonical serializer does not keep
    /// (spec §9.7 says formatting keeps them), so the text was left as it is.
    #[error("formatting would remove {lost} comment line(s); the canonical style cannot keep comments yet")]
    FormatWouldDropComments {
        /// How many `%%` comment lines the formatted text would have fewer than the source.
        lost: usize,
    },
}

/// What to do when the text produced by a minimal-edit plan does not parse back to the expected
/// model (spec §10.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VerifyPolicy {
    /// Debug builds panic (the plan is a bug); release builds fall back to canonical
    /// regeneration.
    #[default]
    Default,
    /// Always fall back to canonical regeneration.
    Fallback,
}

/// Optional parameters of a command.
#[derive(Debug, Clone, Copy, Default)]
pub struct ApplyOptions {
    /// Canvas position where new elements should appear (a drop point), centre of the first new
    /// node.
    pub at: Option<Point>,
    /// Commands with the same key merge into one undo step (typing in an inspector field).
    pub coalesce: Option<u64>,
    /// Verification failure policy.
    pub policy: VerifyPolicy,
}

// ---- undo bookkeeping ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Origin {
    Typing,
    Command,
    Layout,
}

type EntryKey = (Origin, u64);

/// One contiguous replaced region of the text.
#[derive(Debug, Clone, PartialEq)]
struct TextDelta {
    at: usize,
    removed: String,
    inserted: String,
}

impl TextDelta {
    fn diff(before: &str, after: &str) -> Option<TextDelta> {
        if before == after {
            return None;
        }
        let (b, a) = (before.as_bytes(), after.as_bytes());
        let max = b.len().min(a.len());
        let mut p = b.iter().zip(a).take_while(|(x, y)| x == y).count();
        while !(before.is_char_boundary(p) && after.is_char_boundary(p)) {
            p -= 1;
        }
        let mut s = b
            .iter()
            .rev()
            .zip(a.iter().rev())
            .take(max - p)
            .take_while(|(x, y)| x == y)
            .count();
        while s > 0
            && !(before.is_char_boundary(b.len() - s) && after.is_char_boundary(a.len() - s))
        {
            s -= 1;
        }
        Some(TextDelta {
            at: p,
            removed: before[p..b.len() - s].to_owned(),
            inserted: after[p..a.len() - s].to_owned(),
        })
    }

    fn replace(text: &str, at: usize, old: &str, new: &str) -> Option<String> {
        if text.get(at..at + old.len())? != old {
            return None;
        }
        let mut out = String::with_capacity(text.len() - old.len() + new.len());
        out.push_str(&text[..at]);
        out.push_str(new);
        out.push_str(&text[at + old.len()..]);
        Some(out)
    }

    /// The text after this change, given the text before it.
    fn forward(&self, text: &str) -> Option<String> {
        Self::replace(text, self.at, &self.removed, &self.inserted)
    }

    /// The text before this change, given the text after it.
    fn backward(&self, text: &str) -> Option<String> {
        Self::replace(text, self.at, &self.inserted, &self.removed)
    }
}

/// Bit that tells the id of a foreign connector from the id of a foreign shape.
const FOREIGN_LINK_BASE: u64 = 1 << 40;

/// The parts of a sidecar other than positions and camera.
#[derive(Debug, Clone, PartialEq, Default)]
struct SideRest {
    waypoints: IndexMap<String, Vec<Point>>,
    collapsed: IndexSet<String>,
    locked: IndexSet<String>,
    z: Vec<String>,
    preset: Option<String>,
    style: StyleMap,
    foreign: IndexMap<String, ForeignShape>,
    foreign_links: IndexMap<String, ForeignLink>,
    tofu: Option<TofuSidecar>,
}

impl SideRest {
    fn of(s: &LayoutSidecar) -> Self {
        Self {
            waypoints: s.waypoints.clone(),
            collapsed: s.collapsed.clone(),
            locked: s.locked.clone(),
            z: s.z.clone(),
            preset: s.preset.clone(),
            style: s.style.clone(),
            foreign: s.foreign.clone(),
            foreign_links: s.foreign_links.clone(),
            tofu: s.tofu.clone(),
        }
    }

    fn put(self, s: &mut LayoutSidecar) {
        s.waypoints = self.waypoints;
        s.collapsed = self.collapsed;
        s.locked = self.locked;
        s.z = self.z;
        s.preset = self.preset;
        s.style = self.style;
        s.foreign = self.foreign;
        s.foreign_links = self.foreign_links;
        s.tofu = self.tofu;
    }
}

/// The change of a sidecar between two states.
#[derive(Debug, Clone, Default, PartialEq)]
struct SidecarDelta {
    /// `(key, before, after)` of each position that changed.
    positions: Vec<(String, Option<Rect>, Option<Rect>)>,
    /// `(before, after)` when anything besides positions changed.
    rest: Option<Box<(SideRest, SideRest)>>,
}

impl SidecarDelta {
    fn is_empty(&self) -> bool {
        self.positions.is_empty() && self.rest.is_none()
    }

    fn diff(before: &LayoutSidecar, after: &LayoutSidecar) -> Self {
        let mut positions = Vec::new();
        for (k, r) in &before.positions {
            let a = after.positions.get(k).copied();
            if a != Some(*r) {
                positions.push((k.clone(), Some(*r), a));
            }
        }
        for (k, r) in &after.positions {
            if !before.positions.contains_key(k) {
                positions.push((k.clone(), None, Some(*r)));
            }
        }
        let (rb, ra) = (SideRest::of(before), SideRest::of(after));
        let rest = (rb != ra).then(|| Box::new((rb, ra)));
        Self { positions, rest }
    }

    fn apply(&self, s: &mut LayoutSidecar, forward: bool) {
        for (k, before, after) in &self.positions {
            let target = if forward { after } else { before };
            match target {
                Some(r) => {
                    s.positions.insert(k.clone(), *r);
                }
                None => {
                    s.positions.shift_remove(k);
                }
            }
        }
        if let Some(rest) = &self.rest {
            let r = if forward { &rest.1 } else { &rest.0 };
            r.clone().put(s);
        }
    }

    /// The change `self` followed by `next`.
    fn then(mut self, next: SidecarDelta) -> Self {
        let mut index: HashMap<String, usize> = self
            .positions
            .iter()
            .enumerate()
            .map(|(i, (k, _, _))| (k.clone(), i))
            .collect();
        for (k, before, after) in next.positions {
            match index.get(&k) {
                Some(&i) => self.positions[i].2 = after,
                None => {
                    index.insert(k.clone(), self.positions.len());
                    self.positions.push((k, before, after));
                }
            }
        }
        self.positions.retain(|(_, b, a)| b != a);
        self.rest = match (self.rest.take(), next.rest) {
            (None, r) | (r, None) => r,
            (Some(a), Some(b)) => {
                let (before, after) = (a.0, b.1);
                (before != after).then(|| Box::new((before, after)))
            }
        };
        self
    }
}

#[derive(Debug, Clone)]
struct Entry {
    key: Option<EntryKey>,
    text: Option<TextDelta>,
    side: SidecarDelta,
    drafts: Option<(Vec<DraftEdge>, Vec<DraftEdge>)>,
}

/// What the saved file looked like when it was loaded or last saved.
#[derive(Debug, Clone, Default)]
struct Baseline {
    body: String,
    sidecar: LayoutSidecar,
    had_block: bool,
}

/// Sidecars compare equal ignoring the camera, which is view state.
fn same_content(a: &LayoutSidecar, b: &LayoutSidecar) -> bool {
    a.positions == b.positions
        && a.waypoints == b.waypoints
        && a.collapsed == b.collapsed
        && a.locked == b.locked
        && a.z == b.z
        && a.preset == b.preset
        && a.style == b.style
        && a.foreign == b.foreign
        && a.foreign_links == b.foreign_links
        && a.tofu == b.tofu
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AdoptMode {
    /// New text: carry geometry over by reconciliation.
    Reconcile,
    /// Undo or redo: the sidecar is already right, only ids need reconciling.
    Restore,
}

struct Adopted {
    new_ids: Vec<ElementId>,
    removed: Vec<ElementId>,
    geometry_changed: bool,
}

/// The engine of one document. See the module documentation.
pub struct DocumentEngine {
    resolver: Arc<dyn KindResolver>,
    settings: EngineSettings,
    measurer: Arc<dyn TextMeasurer + Send + Sync>,
    body: String,
    tail: String,
    analysis: Analysis,
    model: Option<Arc<dyn DiagramModel>>,
    model_kind: Option<DiagramTypeId>,
    elements: Vec<ElementRef>,
    index: HashMap<ElementId, usize>,
    sidecar: LayoutSidecar,
    extras: BlockExtras,
    geometry: Geometry,
    draft_edges: Vec<DraftEdge>,
    draft_seq: u64,
    drop_foreign: bool,
    next_id: u64,
    revision: u64,
    /// Set while a command (not typed or pasted code) is committed: a relabeled node may grow.
    grow_relabeled: bool,
    /// Elements the command being applied deletes. They take no part in matching, so a survivor
    /// that reads the same (a parallel edge) cannot take over a deleted element's entries.
    removing: Vec<ElementId>,
    /// True while a canvas command's text is being adopted.
    in_command: bool,
    /// The cloud this document was first seen to have (CR-010). Later icons never change it.
    /// Session state: it is stored only with the first OpenTofu write, and undo leaves it alone.
    cloud_lock: Option<String>,
    undo: VecDeque<Entry>,
    redo: Vec<Entry>,
    seal: bool,
    baseline: Baseline,
}

impl std::fmt::Debug for DocumentEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DocumentEngine")
            .field("revision", &self.revision)
            .field("kind", &self.model_kind)
            .field("elements", &self.elements.len())
            .field("has_errors", &self.analysis.has_errors())
            .finish()
    }
}

impl DocumentEngine {
    /// Open a document from the whole file text (LF line endings; a leading BOM and CRLF are the
    /// caller's business). The layout block, if any, is split off, decoded and used: a corrupt
    /// block is ignored, a block whose hash no longer matches the code (edited outside the app)
    /// still supplies positions by element key. Elements without a position are placed by the
    /// kind's auto-layout.
    pub fn new(resolver: Arc<dyn KindResolver>, text: &str, settings: EngineSettings) -> Self {
        Self::with_measurer(resolver, text, settings, Arc::new(ApproxMeasurer))
    }

    /// [`DocumentEngine::new`] with the production resolver (the registry).
    pub fn from_registry(text: &str, settings: EngineSettings) -> Self {
        Self::new(Arc::new(RegistryResolver), text, settings)
    }

    /// [`DocumentEngine::new`] with a text measurer for layout.
    pub fn with_measurer(
        resolver: Arc<dyn KindResolver>,
        text: &str,
        settings: EngineSettings,
        measurer: Arc<dyn TextMeasurer + Send + Sync>,
    ) -> Self {
        let read = alp_io::layout_block::read_layout(text);
        let (body, tail) = pipeline::split_tail(text);
        let (sidecar, extras) = match &read.block {
            Some(b) => sidecar_from_block(b),
            None => (LayoutSidecar::default(), BlockExtras::default()),
        };
        let analysis = resolver.analyze(body);
        let mut e = Self {
            resolver,
            settings,
            measurer: measurer.clone(),
            body: body.to_owned(),
            tail: tail.to_owned(),
            analysis: empty_analysis(),
            model: None,
            model_kind: None,
            elements: Vec::new(),
            index: HashMap::new(),
            sidecar,
            extras,
            geometry: Geometry::default(),
            draft_edges: Vec::new(),
            draft_seq: 0,
            drop_foreign: false,
            next_id: 0,
            revision: 0,
            grow_relabeled: false,
            removing: Vec::new(),
            in_command: false,
            cloud_lock: None,
            undo: VecDeque::new(),
            redo: Vec::new(),
            seal: false,
            baseline: Baseline::default(),
        };
        e.adopt(analysis, AdoptMode::Reconcile, None, &*measurer);
        e.baseline = Baseline {
            body: e.body.clone(),
            sidecar: e.sidecar.clone(),
            had_block: !tail.is_empty(),
        };
        e
    }

    /// Replace the text measurer used by layout when the caller passes none.
    pub fn set_measurer(&mut self, measurer: Arc<dyn TextMeasurer + Send + Sync>) {
        self.measurer = measurer;
    }

    /// The resolver, so a worker can analyse text without touching the engine.
    pub fn resolver(&self) -> Arc<dyn KindResolver> {
        self.resolver.clone()
    }

    /// Change the preferences (takes effect at the next layout and save).
    pub fn set_settings(&mut self, settings: EngineSettings) {
        self.settings = settings;
    }

    // ---- accessors --------------------------------------------------------------------------

    /// The editable text: preamble and diagram, without the layout block.
    pub fn body(&self) -> &str {
        &self.body
    }

    /// The layout block as read or last saved, verbatim (empty when there is none).
    pub fn tail(&self) -> &str {
        &self.tail
    }

    /// Analysis of the current text (diagnostics, kind, highlight spans).
    pub fn analysis(&self) -> &Analysis {
        &self.analysis
    }

    /// The last valid model, the one the canvas shows. `None` for a document without an editable
    /// model.
    pub fn model(&self) -> Option<&Arc<dyn DiagramModel>> {
        self.model.as_ref()
    }

    /// The kind of the model.
    pub fn kind(&self) -> Option<&'static dyn DiagramKind> {
        self.resolver.kind(self.model_kind?)
    }

    /// Resolved geometry of the model: rectangles and routes by element id.
    pub fn geometry(&self) -> &Geometry {
        &self.geometry
    }

    /// Where a command made at `at` would land in a structured kind: the line the canvas draws
    /// while something is dragged (`moving`) or a palette item or connector is held (`None`).
    /// `None` for kinds without a [`DiagramKind::slot_indicator`].
    pub fn slot_indicator(&self, moving: Option<ElementId>, at: Point) -> Option<(Point, Point)> {
        let kind = self.kind().filter(|k| k.derived_geometry())?;
        kind.slot_indicator(&**self.model.as_ref()?, &self.geometry, moving, at)
    }

    /// The elements of the last valid model in source order.
    pub fn elements(&self) -> &[ElementRef] {
        &self.elements
    }

    /// One element by id.
    pub fn element(&self, id: ElementId) -> Option<&ElementRef> {
        self.elements.get(*self.index.get(&id)?)
    }

    /// The saved geometry, keyed by layout key.
    pub fn sidecar(&self) -> &LayoutSidecar {
        &self.sidecar
    }

    /// Counts up on every change of text, sidecar or geometry (not on camera moves).
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// True while the current text has errors (the canvas is read-only).
    pub fn has_errors(&self) -> bool {
        self.analysis.has_errors()
    }

    /// True if text, layout or unfinished canvas connectors differ from the last load or save.
    pub fn dirty(&self) -> bool {
        self.body != self.baseline.body
            || !same_content(&self.sidecar, &self.baseline.sidecar)
            || !self.draft_edges.is_empty()
    }

    /// Temporary unconnected canvas connectors waiting for both ends to snap onto shapes.
    pub fn draft_edges(&self) -> &[DraftEdge] {
        &self.draft_edges
    }

    /// Error diagnostics for unconnected canvas connectors (so the status bar and Problems dock
    /// reflect incomplete Mermaid while keeping the canvas editable).
    pub fn draft_diagnostics(&self) -> Vec<Diagnostic> {
        self.draft_edges
            .iter()
            .map(|d| Diagnostic {
                severity: Severity::Error,
                span: 0..0,
                message: format!(
                    "Unconnected connector ({}) on canvas: snap both ends to shapes or delete it for valid Mermaid.",
                    d.label
                ),
                code: "unconnected-connector",
                fixes: Vec::new(),
            })
            .collect()
    }

    /// Whether there is a step to undo.
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Whether there is a step to redo.
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Remember the camera (view state: no revision bump, no undo, no dirty flag). It is written
    /// with the next layout block.
    pub fn set_camera(&mut self, origin: Point, zoom: f64) {
        self.sidecar.camera = Some((origin, zoom));
    }

    // ---- code to canvas ---------------------------------------------------------------------

    /// The text changed in the code editor (spec §10.4). The text is analysed here; use
    /// [`DocumentEngine::replace_source_with`] to pass an analysis computed on a worker.
    pub fn replace_source(&mut self, new_body: String, change: SourceChange) -> ChangeReport {
        let analysis = self.resolver.analyze(&new_body);
        self.replace_source_with(new_body, analysis, change)
    }

    /// Like [`DocumentEngine::replace_source`] with an analysis of `new_body` computed elsewhere
    /// (by `engine.resolver().analyze(..)` on the worker). Passing the analysis of another text
    /// is a logic error.
    ///
    /// If the code parsed, the new model is reconciled with the old one: elements keep their id
    /// and geometry, new ones are laid out incrementally (all of them if more than half are
    /// new), removed ones disappear. If the code has errors the last valid model and geometry
    /// stay and [`DocumentEngine::has_errors`] turns true.
    pub fn replace_source_with(
        &mut self,
        new_body: String,
        analysis: Analysis,
        change: SourceChange,
    ) -> ChangeReport {
        let m = self.measurer.clone();
        if change == SourceChange::Open {
            return self.open(new_body, analysis, &*m);
        }
        if new_body == self.body {
            return ChangeReport::default();
        }
        let key = match change {
            SourceChange::Typing { burst } => Some((Origin::Typing, burst)),
            _ => None,
        };
        self.commit_text(new_body, analysis, key, None, &*m, false, None)
    }

    /// [`DocumentEngine::replace_source`] for code that draws the whole diagram, such as Python
    /// applied through the redraw dialog (ADR-0026): the shapes of other kinds become nodes of
    /// the new text, so they are dropped from the layout block in the same undo step (ADR-0028).
    pub fn replace_source_dropping_foreign(
        &mut self,
        new_body: String,
        change: SourceChange,
    ) -> ChangeReport {
        self.drop_foreign = true;
        let report = self.replace_source(new_body, change);
        self.drop_foreign = false;
        if self.has_foreign() {
            // The text did not change, so no commit ran: clear them as a step of their own.
            let before = self.sidecar.clone();
            self.sidecar.foreign.clear();
            self.sidecar.foreign_links.clear();
            self.push_sidecar_change(&before, None);
        }
        report
    }

    fn open(
        &mut self,
        new_body: String,
        analysis: Analysis,
        measurer: &dyn TextMeasurer,
    ) -> ChangeReport {
        let old_ids: Vec<ElementId> = self.elements.iter().map(|e| e.id).collect();
        self.model = None;
        self.model_kind = None;
        self.elements.clear();
        self.index.clear();
        self.geometry = Geometry::default();
        self.sidecar = LayoutSidecar::default();
        self.extras = BlockExtras::default();
        self.tail.clear();
        self.undo.clear();
        self.redo.clear();
        self.cloud_lock = None;
        self.body = new_body;
        let adopted = self.adopt(analysis, AdoptMode::Reconcile, None, measurer);
        self.baseline = Baseline {
            body: self.body.clone(),
            sidecar: self.sidecar.clone(),
            had_block: false,
        };
        self.revision += 1;
        let mut report = self.report(true, adopted, false);
        report.removed = old_ids;
        report
    }

    // ---- canvas to code ---------------------------------------------------------------------

    /// Apply a semantic command (spec §10.3): the kind plans minimal text edits, the edited text
    /// is re-analysed and verified against the model the command should produce.
    pub fn apply_command(
        &mut self,
        cmd: ModelCommand,
        measurer: &dyn TextMeasurer,
    ) -> Result<ChangeReport, EngineError> {
        self.apply_command_opts(cmd, measurer, ApplyOptions::default())
    }

    /// [`DocumentEngine::apply_command`] placing new elements at `at` (a drop point).
    pub fn apply_command_at(
        &mut self,
        cmd: ModelCommand,
        at: Option<Point>,
        measurer: &dyn TextMeasurer,
    ) -> Result<ChangeReport, EngineError> {
        self.apply_command_opts(
            cmd,
            measurer,
            ApplyOptions {
                at,
                ..ApplyOptions::default()
            },
        )
    }

    /// [`DocumentEngine::apply_command`] with all options.
    ///
    /// Errors leave the document unchanged. A plan whose result does not verify panics in debug
    /// builds ([`VerifyPolicy::Default`]) and falls back to regenerating the body canonically
    /// in release builds, keeping the preamble; the report then has `fell_back` set.
    pub fn apply_command_opts(
        &mut self,
        cmd: ModelCommand,
        measurer: &dyn TextMeasurer,
        opts: ApplyOptions,
    ) -> Result<ChangeReport, EngineError> {
        let key = opts.coalesce.map(|k| (Origin::Command, k));
        self.apply_command_core(cmd, measurer, opts, key, None)
    }

    /// The body of [`DocumentEngine::apply_command_opts`]. `key` is the undo merge key.
    /// `before_side` is the sidecar from before a geometry change made in the same step (a
    /// placement command): the sidecar difference then lands in the same undo entry as the text.
    fn apply_command_core(
        &mut self,
        cmd: ModelCommand,
        measurer: &dyn TextMeasurer,
        opts: ApplyOptions,
        key: Option<EntryKey>,
        before_side: Option<LayoutSidecar>,
    ) -> Result<ChangeReport, EngineError> {
        if self.analysis.has_errors() {
            return Err(EngineError::ReadOnly);
        }
        let model = self.model.clone().ok_or(EngineError::NoModel)?;
        let kind = self.kind().ok_or(EngineError::UnknownKind)?;
        let style = SerializeStyle::default();

        // A structured kind turns a command made at a canvas point into the slot under it.
        let mut cmd = cmd;
        let mut slotted = false;
        if let Some(at) = opts.at.filter(|_| kind.derived_geometry()) {
            if let Some(c) = kind.slot_command(&*model, &self.geometry, &cmd, at, measurer) {
                cmd = c;
                slotted = true;
            }
        }
        let mut expected = model.clone_box();
        match expected.apply(&cmd) {
            Ok(()) => {}
            Err(ModelError::Invalid(reason)) if slotted => {
                return Ok(ChangeReport {
                    refused: Some(reason),
                    ..ChangeReport::default()
                });
            }
            Err(e) => return Err(e.into()),
        }
        let expected_text = expected.serialize(&style);

        let planned = self
            .analysis
            .cst
            .as_ref()
            .filter(|cst| cst.text == self.body)
            .and_then(|cst| kind.plan_edits(&*model, cst, &cmd))
            .and_then(|edits| apply_edits(&self.body, &edits));
        let had_plan = planned.is_some();
        let verified = planned.and_then(|text| {
            let a = self.resolver.analyze(&text);
            verifies(&a, &expected_text, &style).then_some((text, a))
        });

        let (new_body, analysis, fell_back) = match verified {
            Some((text, a)) => (text, a, false),
            None => {
                if had_plan && opts.policy == VerifyPolicy::Default && cfg!(debug_assertions) {
                    panic!(
                        "plan_edits of `{}` produced text that does not parse back to the \
                         expected model for {cmd:?}",
                        kind.id()
                    );
                }
                tracing::warn!(
                    kind = %kind.id(),
                    planned = had_plan,
                    "minimal edit unavailable or failed verification; regenerating the body"
                );
                let text = self.canonical_body(&expected_text);
                let a = self.resolver.analyze(&text);
                if !verifies(&a, &expected_text, &style) {
                    return Err(EngineError::VerificationFailed);
                }
                (text, a, true)
            }
        };

        self.grow_relabeled = true;
        self.in_command = true;
        if let ModelCommand::RemoveElements { ids, .. } = &cmd {
            self.removing = ids.clone();
        }
        let report = self.commit_text(
            new_body,
            analysis,
            key,
            opts.at,
            measurer,
            fell_back,
            before_side,
        );
        self.grow_relabeled = false;
        self.removing.clear();
        self.in_command = false;
        Ok(report)
    }

    /// Several commands as one text change: each applies to the model in turn, the canonical text
    /// is written and checked once, and one undo entry (merged under `coalesce`) is recorded.
    /// A bulk import uses it instead of one parse per element (§9 of the OpenTofu spec).
    ///
    /// Only for a document whose text is already the canonical text of its model: the body is
    /// regenerated, so anything else (comments, hand layout of the text) would be lost. Every
    /// other case, a refused command or a result that does not verify returns an error and
    /// leaves the document unchanged; the caller then applies the commands one by one.
    ///
    /// # Errors
    /// [`EngineError::ReadOnly`], [`EngineError::NoModel`], a model refusal, or
    /// [`EngineError::VerificationFailed`] when the text is not canonical or does not verify.
    pub fn apply_commands_bulk(
        &mut self,
        cmds: &[ModelCommand],
        measurer: &dyn TextMeasurer,
        coalesce: u64,
    ) -> Result<ChangeReport, EngineError> {
        if self.analysis.has_errors() {
            return Err(EngineError::ReadOnly);
        }
        let model = self.model.clone().ok_or(EngineError::NoModel)?;
        let style = SerializeStyle::default();
        if self.canonical_body(&model.serialize(&style)) != self.body {
            return Err(EngineError::VerificationFailed);
        }
        let mut expected = model.clone_box();
        for cmd in cmds {
            expected.apply(cmd)?;
        }
        let expected_text = expected.serialize(&style);
        let text = self.canonical_body(&expected_text);
        let analysis = self.resolver.analyze(&text);
        if !verifies(&analysis, &expected_text, &style) {
            return Err(EngineError::VerificationFailed);
        }
        self.grow_relabeled = true;
        self.in_command = true;
        let report = self.commit_text(
            text,
            analysis,
            Some((Origin::Command, coalesce)),
            None,
            measurer,
            false,
            None,
        );
        self.grow_relabeled = false;
        self.in_command = false;
        Ok(report)
    }

    /// Format Document (spec §9.7): rewrite the diagram in the canonical style of its
    /// serializer, keeping the preamble. One undo step; an already canonical document is a
    /// no-op.
    ///
    /// The canonical serializers do not write `%%` comments. To keep the promise that
    /// formatting keeps comments, this refuses with
    /// [`EngineError::FormatWouldDropComments`] when the result would have fewer comment lines
    /// than the source; the document is unchanged.
    ///
    /// # Errors
    /// [`EngineError::ReadOnly`] while the code has errors, [`EngineError::NoModel`] without an
    /// editable model, the comment refusal above, or [`EngineError::VerificationFailed`] when
    /// the canonical text does not parse back to the same model.
    pub fn format_document(&mut self) -> Result<ChangeReport, EngineError> {
        if self.analysis.has_errors() {
            return Err(EngineError::ReadOnly);
        }
        let model = self.model.clone().ok_or(EngineError::NoModel)?;
        let style = SerializeStyle::default();
        let canonical = model.serialize(&style);
        let text = self.canonical_body(&canonical);
        if text == self.body {
            return Ok(ChangeReport::default());
        }
        let (before, after) = (comment_lines(&self.body), comment_lines(&text));
        if after < before {
            return Err(EngineError::FormatWouldDropComments {
                lost: before - after,
            });
        }
        let analysis = self.resolver.analyze(&text);
        if !verifies(&analysis, &canonical, &style) {
            return Err(EngineError::VerificationFailed);
        }
        let m = self.measurer.clone();
        Ok(self.commit_text(text, analysis, None, None, &*m, false, None))
    }

    /// The preamble of the current text followed by the canonical body.
    fn canonical_body(&self, canonical: &str) -> String {
        let pre = parse_preamble(&self.body);
        let head = self.body.get(..pre.body_start).unwrap_or("");
        let mut s = String::with_capacity(head.len() + canonical.len() + 2);
        s.push_str(head);
        if !s.is_empty() && !s.ends_with('\n') {
            s.push('\n');
        }
        s.push_str(canonical);
        if !s.ends_with('\n') {
            s.push('\n');
        }
        s
    }

    /// Change a frontmatter setting (`["title"]`, `["config", "theme"]`, ...). `None` removes
    /// it. Only that YAML node changes in the text. One undo step.
    pub fn edit_preamble(
        &mut self,
        path: &[&str],
        value: Option<serde_json::Value>,
    ) -> Result<ChangeReport, EngineError> {
        let edits = match value {
            Some(v) => set_frontmatter_value(&self.body, path, v),
            None => remove_frontmatter_value(&self.body, path),
        }
        .ok_or(EngineError::PreambleNotEditable)?;
        let new_body = apply_edits(&self.body, &edits).ok_or(EngineError::PreambleNotEditable)?;
        let analysis = self.resolver.analyze(&new_body);
        let m = self.measurer.clone();
        Ok(self.commit_text(new_body, analysis, None, None, &*m, false, None))
    }

    /// Several frontmatter edits as one undo step. Each entry is `(path, value)` like
    /// [`Self::edit_preamble`]; they apply in order to the running text. If any cannot be
    /// applied the document is left unchanged.
    pub fn edit_preamble_many(
        &mut self,
        entries: &[(Vec<String>, Option<serde_json::Value>)],
    ) -> Result<ChangeReport, EngineError> {
        let mut text = self.body.clone();
        for (path, value) in entries {
            let path: Vec<&str> = path.iter().map(String::as_str).collect();
            let edits = match value {
                Some(v) => set_frontmatter_value(&text, &path, v.clone()),
                None => remove_frontmatter_value(&text, &path),
            }
            .ok_or(EngineError::PreambleNotEditable)?;
            text = apply_edits(&text, &edits).ok_or(EngineError::PreambleNotEditable)?;
        }
        let analysis = self.resolver.analyze(&text);
        let m = self.measurer.clone();
        Ok(self.commit_text(text, analysis, None, None, &*m, false, None))
    }

    /// The type-switch command (ADR-0013): turn the document into a document of `target` with
    /// [`crate::convert::convert_source`] (new header, preamble kept where `target` accepts it,
    /// old body kept as `%%` comments). One undo step; commands applied next with the same
    /// `coalesce` key (the shape that caused the switch) join it. Errors leave the document
    /// unchanged.
    pub fn change_kind(
        &mut self,
        target: &dyn DiagramKind,
        coalesce: Option<u64>,
    ) -> Result<ChangeReport, EngineError> {
        let new_body =
            crate::convert::convert_source(&self.body, target).ok_or(EngineError::CannotConvert)?;
        let analysis = self.resolver.analyze(&new_body);
        if analysis.kind != Some(target.id()) || analysis.model.is_none() || analysis.has_errors() {
            return Err(EngineError::CannotConvert);
        }
        let key = coalesce.map(|k| (Origin::Command, k));
        let m = self.measurer.clone();
        Ok(self.commit_text(new_body, analysis, key, None, &*m, false, None))
    }

    /// Set the text, reconcile, record the undo step. `before_side` replaces the sidecar snapshot
    /// the entry's sidecar delta is measured from.
    #[allow(clippy::too_many_arguments)]
    fn commit_text(
        &mut self,
        new_body: String,
        analysis: Analysis,
        key: Option<EntryKey>,
        at: Option<Point>,
        measurer: &dyn TextMeasurer,
        fell_back: bool,
        before_side: Option<LayoutSidecar>,
    ) -> ChangeReport {
        let before_body = std::mem::replace(&mut self.body, new_body);
        let before_side = before_side.unwrap_or_else(|| self.sidecar.clone());
        let adopted = self.adopt(analysis, AdoptMode::Reconcile, at, measurer);
        let text = TextDelta::diff(&before_body, &self.body);
        let side = SidecarDelta::diff(&before_side, &self.sidecar);
        let body_changed = text.is_some();
        if body_changed || !side.is_empty() || adopted.geometry_changed {
            self.revision += 1;
        }
        self.push_entry(text, side, key, &before_body);
        self.report(body_changed, adopted, fell_back)
    }

    fn report(&self, body_changed: bool, a: Adopted, fell_back: bool) -> ChangeReport {
        let new_nodes: Vec<ElementId> = a
            .new_ids
            .iter()
            .copied()
            .filter(|id| self.element(*id).is_some_and(|e| e.ends.is_none()))
            .collect();
        let selection_hint = if new_nodes.is_empty() {
            a.new_ids.clone()
        } else {
            new_nodes
        };
        ChangeReport {
            body_changed,
            geometry_changed: a.geometry_changed,
            new_elements: a.new_ids,
            removed: a.removed,
            selection_hint,
            fell_back,
            refused: None,
        }
    }

    fn push_entry(
        &mut self,
        text: Option<TextDelta>,
        side: SidecarDelta,
        key: Option<EntryKey>,
        before_body: &str,
    ) {
        self.push_entry_with_drafts(text, side, None, key, before_body);
    }

    fn push_entry_with_drafts(
        &mut self,
        text: Option<TextDelta>,
        side: SidecarDelta,
        drafts: Option<(Vec<DraftEdge>, Vec<DraftEdge>)>,
        key: Option<EntryKey>,
        before_body: &str,
    ) {
        let drafts = drafts.filter(|(b, a)| b != a);
        if text.is_none() && side.is_empty() && drafts.is_none() {
            return;
        }
        self.redo.clear();
        let sealed = std::mem::take(&mut self.seal);
        if let (Some(k), false) = (key, sealed) {
            if let Some(top) = self.undo.back_mut() {
                if top.key == Some(k) {
                    let merged = match (&top.text, &text) {
                        (None, t) | (t, None) => Some(t.clone()),
                        (Some(first), Some(_)) => first
                            .backward(before_body)
                            .map(|text0| TextDelta::diff(&text0, &self.body)),
                    };
                    if let Some(merged) = merged {
                        top.text = merged;
                        top.side = std::mem::take(&mut top.side).then(side);
                        if let Some((b_new, a_new)) = drafts {
                            top.drafts = Some(match top.drafts.take() {
                                Some((b_old, _)) => (b_old, a_new),
                                None => (b_new, a_new),
                            });
                        }
                        if top.drafts.as_ref().is_some_and(|(b, a)| b == a) {
                            top.drafts = None;
                        }
                        if top.text.is_none() && top.side.is_empty() && top.drafts.is_none() {
                            self.undo.pop_back();
                        }
                        return;
                    }
                }
            }
        }
        self.undo.push_back(Entry {
            key,
            text,
            side,
            drafts,
        });
        if self.undo.len() > UNDO_CAP {
            self.undo.pop_front();
        }
    }

    // ---- geometry commands ------------------------------------------------------------------

    /// Move or resize elements: the sidecar changes, the text does not. Edge routes are
    /// recomputed. Consecutive calls with the same `coalesce` key (one drag) are one undo step.
    /// Unknown ids and non-finite rectangles are ignored.
    ///
    /// A kind with a [`DiagramKind::placement_command`] (Grid Layout cells, Block columns, lane
    /// order) also gets its model change applied, in the same undo step as the rectangles. For a
    /// kind with [`DiagramKind::derived_geometry`] no rectangle is stored: the command (if any)
    /// is applied and the diagram is laid out again, so the shapes snap back to the computed
    /// geometry.
    pub fn apply_layout(
        &mut self,
        changes: Vec<(ElementId, Rect)>,
        coalesce: Option<u64>,
    ) -> ChangeReport {
        let Some(model) = self.model.clone() else {
            return ChangeReport::default();
        };
        let kind = self.kind();
        let m = self.measurer.clone();
        let derived = kind.is_some_and(|k| k.derived_geometry());
        let before_side = self.sidecar.clone();
        let mut delta = SidecarDelta::default();
        let mut moved: Vec<(ElementId, Rect)> = Vec::new();
        for (id, rect) in changes {
            if ![rect.x0, rect.y0, rect.x1, rect.y1]
                .iter()
                .all(|v| v.is_finite())
            {
                continue;
            }
            let rect = rect.abs();
            let Some(&i) = self.index.get(&id) else {
                continue;
            };
            if derived {
                if self.geometry.rects.get(&id) != Some(&rect) {
                    moved.push((id, rect));
                }
                continue;
            }
            let key = &self.elements[i].layout_key;
            let old = self.sidecar.positions.get(key).copied();
            if old == Some(rect) {
                continue;
            }
            delta.positions.push((key.clone(), old, Some(rect)));
            self.sidecar.positions.insert(key.clone(), rect);
            self.geometry.rects.insert(id, rect);
            moved.push((id, rect));
        }
        if moved.is_empty() {
            return ChangeReport::default();
        }
        let cmd = kind.and_then(|k| k.placement_command(&*model, &self.geometry, &moved, &*m));
        let mut refused: Option<String> = None;
        if derived {
            let key = coalesce.map(|c| (Origin::Layout, c));
            if let Some(cmd) = cmd {
                match self.apply_command_core(cmd, &*m, ApplyOptions::default(), key, None) {
                    Ok(report) => return report,
                    Err(EngineError::Model(ModelError::Invalid(r))) => refused = Some(r),
                    Err(_) => {}
                }
            }
            // No command, or it was refused: the shapes snap back.
            let old = self.geometry.clone();
            self.resolve_geometry(&[], &[], None, &*m);
            return ChangeReport {
                geometry_changed: old != self.geometry,
                refused,
                ..ChangeReport::default()
            };
        }
        let key = coalesce.map(|c| (Origin::Layout, c));
        if let Some(cmd) = cmd {
            // Rectangles and model change are one undo entry; a refused command leaves the
            // rectangles alone as a geometry-only step.
            match self.apply_command_core(cmd, &*m, ApplyOptions::default(), key, Some(before_side))
            {
                Ok(mut report) => {
                    report.geometry_changed = true;
                    return report;
                }
                Err(EngineError::Model(ModelError::Invalid(r))) => refused = Some(r),
                Err(_) => {}
            }
        }
        if let Some(kind) = kind {
            kind.reroute(&*model, &mut self.geometry, &*m);
            apply_manual_waypoints(&self.elements, &self.sidecar.waypoints, &mut self.geometry);
        }
        let before_drafts = self.draft_edges.clone();
        sync_draft_edges(&mut self.draft_edges, &self.index, &self.geometry);
        let drafts =
            (before_drafts != self.draft_edges).then(|| (before_drafts, self.draft_edges.clone()));
        self.push_entry_with_drafts(None, delta, drafts, key, "");
        self.revision += 1;
        ChangeReport {
            geometry_changed: true,
            refused,
            ..ChangeReport::default()
        }
    }

    /// Store or reset manual bend waypoints for an edge (`route.len() < 2` clears manual bends and
    /// restores automatic routing). Undoable and persisted in `@alpana` `edge_routes`.
    pub fn set_edge_waypoints(
        &mut self,
        id: ElementId,
        route: Vec<Point>,
        coalesce: Option<u64>,
    ) -> ChangeReport {
        if self.kind().is_some_and(|k| k.derived_geometry()) {
            return ChangeReport::default();
        }
        let Some(&idx) = self.index.get(&id) else {
            return ChangeReport::default();
        };
        let elem = &self.elements[idx];
        if elem.ends.is_none() {
            return ChangeReport::default();
        }
        let key = elem.layout_key.clone();
        let before = self.sidecar.clone();
        let old_route = self.geometry.routes.get(&id).cloned();
        if route.len() < 2 {
            self.sidecar.waypoints.shift_remove(&key);
            if let (Some(kind), Some(model)) = (self.kind(), self.model.clone()) {
                let m = self.measurer.clone();
                kind.reroute(&*model, &mut self.geometry, &*m);
            }
        } else {
            self.sidecar.waypoints.insert(key, route);
        }
        apply_manual_waypoints(&self.elements, &self.sidecar.waypoints, &mut self.geometry);
        let side = SidecarDelta::diff(&before, &self.sidecar);
        let changed = self.geometry.routes.get(&id) != old_route.as_ref();
        if side.is_empty() && !changed {
            return ChangeReport::default();
        }
        self.push_entry(None, side, coalesce.map(|c| (Origin::Layout, c)), "");
        self.revision += 1;
        ChangeReport {
            geometry_changed: changed,
            ..ChangeReport::default()
        }
    }

    /// Add a temporary unconnected connector on the canvas (CR-002). Undoable.
    pub fn add_draft_edge(
        &mut self,
        from: Option<ElementId>,
        to: Option<ElementId>,
        points: Vec<Point>,
        style_item: String,
        label: String,
        props: Vec<(PropKey, PropValue)>,
    ) -> Option<ElementId> {
        if points.len() < 2 {
            return None;
        }
        let before = self.draft_edges.clone();
        self.draft_seq = self.draft_seq.wrapping_add(1);
        let id = ElementId(DRAFT_EDGE_TAG | self.draft_seq);
        self.draft_edges.push(DraftEdge {
            id,
            from,
            to,
            points,
            style_item,
            label,
            props,
        });
        sync_draft_edges(&mut self.draft_edges, &self.index, &self.geometry);
        let after = self.draft_edges.clone();
        self.push_entry_with_drafts(
            None,
            SidecarDelta::default(),
            Some((before, after)),
            None,
            "",
        );
        self.revision += 1;
        Some(id)
    }

    /// Update endpoints or bend points of a temporary draft connector (CR-001 / CR-002). Undoable.
    pub fn update_draft_edge(
        &mut self,
        id: ElementId,
        from: Option<ElementId>,
        to: Option<ElementId>,
        points: Vec<Point>,
        coalesce: Option<u64>,
    ) -> bool {
        if points.len() < 2 {
            return false;
        }
        let before = self.draft_edges.clone();
        let Some(d) = self.draft_edges.iter_mut().find(|d| d.id == id) else {
            return false;
        };
        d.from = from;
        d.to = to;
        d.points = points;
        sync_draft_edges(&mut self.draft_edges, &self.index, &self.geometry);
        if before == self.draft_edges {
            return false;
        }
        let after = self.draft_edges.clone();
        self.push_entry_with_drafts(
            None,
            SidecarDelta::default(),
            Some((before, after)),
            coalesce.map(|c| (Origin::Layout, c)),
            "",
        );
        self.revision += 1;
        true
    }

    /// Delete one or more temporary draft connectors. Undoable.
    pub fn remove_draft_edges(&mut self, ids: &[ElementId]) -> bool {
        let before = self.draft_edges.clone();
        self.draft_edges.retain(|d| !ids.contains(&d.id));
        if before == self.draft_edges {
            return false;
        }
        let after = self.draft_edges.clone();
        self.push_entry_with_drafts(
            None,
            SidecarDelta::default(),
            Some((before, after)),
            None,
            "",
        );
        self.revision += 1;
        true
    }

    /// Promote a temporary draft connector whose ends both attached to shapes into a real Mermaid
    /// `Connect` command in one atomic undoable step (preserving manual bends).
    pub fn promote_draft_edge(
        &mut self,
        id: ElementId,
        from: ElementId,
        to: ElementId,
        at: Point,
        route: Option<Vec<Point>>,
        measurer: &dyn TextMeasurer,
    ) -> Result<ChangeReport, EngineError> {
        let before_drafts = self.draft_edges.clone();
        let Some(pos) = self.draft_edges.iter().position(|d| d.id == id) else {
            return Err(EngineError::Model(ModelError::UnknownElement));
        };
        let draft = self.draft_edges.remove(pos);
        let before_side = self.sidecar.clone();
        let before_undo_len = self.undo.len();
        let cmd = ModelCommand::Connect {
            from,
            to,
            props: draft.props.clone(),
        };
        let res = self.apply_command_opts(
            cmd,
            measurer,
            ApplyOptions {
                at: Some(at),
                ..ApplyOptions::default()
            },
        );
        let mut report = match res {
            Ok(r) => r,
            Err(e) => {
                self.draft_edges = before_drafts;
                return Err(e);
            }
        };
        if let Some(r) = route.filter(|r| r.len() > 2) {
            if let Some(&new_id) = report.new_elements.first() {
                if let Some(&idx) = self.index.get(&new_id) {
                    let key = self.elements[idx].layout_key.clone();
                    self.sidecar.waypoints.insert(key, r);
                    apply_manual_waypoints(
                        &self.elements,
                        &self.sidecar.waypoints,
                        &mut self.geometry,
                    );
                    report.geometry_changed = true;
                }
            }
        }
        let after_drafts = self.draft_edges.clone();
        if self.undo.len() > before_undo_len {
            if let Some(top) = self.undo.back_mut() {
                top.side = SidecarDelta::diff(&before_side, &self.sidecar);
                if before_drafts != after_drafts {
                    top.drafts = Some((before_drafts, after_drafts));
                }
            }
        }
        Ok(report)
    }

    /// Canvas-only styles by layout key (never part of the Mermaid text).
    pub fn styles(&self) -> &StyleMap {
        &self.sidecar.style
    }

    /// One canvas-only style property of element `id` (`None` when unset or the element is gone).
    pub fn style_of(&self, id: ElementId, prop: &str) -> Option<&str> {
        let i = *self.index.get(&id)?;
        self.sidecar
            .style
            .get(&self.elements[i].layout_key)?
            .get(prop)
            .map(String::as_str)
    }

    /// Set one canvas-only style property of an element, or clear it with `None`. Touches only
    /// the layout block, so the Mermaid text stays byte-identical. Undoable; `coalesce` merges
    /// steps of one gesture (a colour picker drag). Unknown elements are ignored.
    pub fn set_style(
        &mut self,
        id: ElementId,
        prop: &str,
        value: Option<&str>,
        coalesce: Option<u64>,
    ) -> ChangeReport {
        let Some(&i) = self.index.get(&id) else {
            return ChangeReport::default();
        };
        let key = self.elements[i].layout_key.clone();
        let before = self.sidecar.clone();
        {
            let entry = self.sidecar.style.entry(key.clone()).or_default();
            match value {
                Some(v) => {
                    entry.insert(prop.to_owned(), v.to_owned());
                }
                None => {
                    entry.shift_remove(prop);
                }
            }
            if entry.is_empty() {
                self.sidecar.style.shift_remove(&key);
            }
        }
        self.push_sidecar_change(&before, coalesce)
    }

    /// Set the document preset (a vendor look such as `aws`), or clear it. Undoable.
    pub fn set_preset(&mut self, preset: Option<&str>) -> ChangeReport {
        let before = self.sidecar.clone();
        self.sidecar.preset = preset.map(str::to_owned);
        self.push_sidecar_change(&before, None)
    }

    /// Replace the OpenTofu data (CR-010). Undoable. Data this build cannot read is left alone,
    /// and data that is all defaults is removed.
    pub fn set_tofu(&mut self, mut data: TofuData) -> ChangeReport {
        if matches!(self.sidecar.tofu, Some(TofuSidecar::Opaque(_))) {
            return ChangeReport::default();
        }
        if data.cloud.is_none() {
            data.cloud = self
                .sidecar
                .preset
                .clone()
                .or_else(|| self.cloud_lock.clone());
        }
        let before = self.sidecar.clone();
        self.sidecar.tofu = data.into_sidecar();
        self.push_sidecar_change(&before, None)
    }

    /// [`Self::set_tofu`] joined to the commands of an open group (a redraw from OpenTofu).
    pub(crate) fn set_tofu_in_group(&mut self, data: TofuData, group: u64) -> bool {
        let before = self.sidecar.clone();
        self.sidecar.tofu = data.into_sidecar();
        let delta = SidecarDelta::diff(&before, &self.sidecar);
        if delta.is_empty() {
            return false;
        }
        self.push_entry(None, delta, Some((Origin::Command, group)), "");
        self.revision += 1;
        true
    }

    /// What the diagram means in OpenTofu (CR-010), or `None` for a type that cannot describe
    /// infrastructure. Read-only: asking never changes the document.
    pub fn tofu_resolution(&self) -> Option<Resolution> {
        let graph = self.infra_graph()?;
        Some(alp_tofu::resolve(
            &graph,
            self.sidecar.tofu.as_ref(),
            self.sidecar.preset.as_deref(),
            self.cloud_lock.as_deref(),
        ))
    }

    /// OpenTofu entries for the Problems panel (CR-010). Empty until the diagram has OpenTofu
    /// data, so opening a vendor diagram warns about nothing.
    pub fn tofu_diagnostics(&self) -> Vec<Diagnostic> {
        if !matches!(self.sidecar.tofu, Some(TofuSidecar::V1(_))) {
            return Vec::new();
        }
        let Some(resolution) = self.tofu_resolution() else {
            return Vec::new();
        };
        let name = |key: &str| {
            self.elements
                .iter()
                .find(|e| e.layout_key == key)
                .map(|e| e.label.as_str())
                .filter(|l| !l.is_empty())
                .unwrap_or(key)
                .to_owned()
        };
        let entry = |severity, code: &'static str, message| Diagnostic {
            severity,
            span: 0..0,
            message,
            code,
            fixes: Vec::new(),
        };
        let mut out: Vec<Diagnostic> = resolution
            .excluded
            .iter()
            .map(|(key, code)| {
                let why = match code {
                    alp_tofu::Code::TypeNeeded => "choose a resource type",
                    alp_tofu::Code::TypeMismatch => "its stored type does not fit its icon",
                    alp_tofu::Code::UnmappedEdge => "the connection has no relation",
                    _ => "no resource for this icon",
                };
                entry(
                    Severity::Warning,
                    code.as_str(),
                    format!("{} is not in OpenTofu: {why}.", name(key)),
                )
            })
            .collect();
        let Some(generated) = self.tofu_generate() else {
            return out;
        };
        for r in &generated.summary {
            let (address, list) = (&r.address, |v: &[String]| v.join(", "));
            if !r.missing.is_empty() {
                out.push(entry(
                    Severity::Warning,
                    "tofu.missing_argument",
                    format!("{address} still needs {}.", list(&r.missing)),
                ));
            }
            if !r.conflicting.is_empty() {
                out.push(entry(
                    Severity::Error,
                    "tofu.conflict",
                    format!("{address}: only one allowed: {}.", list(&r.conflicting)),
                ));
            }
            if !r.literal_secrets.is_empty() {
                out.push(entry(
                    Severity::Error,
                    "tofu.secret",
                    format!(
                        "{address}: {} typed as text is not written; use a secret variable.",
                        list(&r.literal_secrets)
                    ),
                ));
            }
        }
        if let Some(TofuSidecar::V1(data)) = &self.sidecar.tofu {
            for kept in data
                .kept
                .iter()
                .filter(|k| alp_tofu::import::is_unsafe_kept(&k.text))
            {
                out.push(entry(
                    Severity::Warning,
                    "tofu.unsafe_kept",
                    format!(
                        "{} is kept as written: it runs code or holds a likely secret.",
                        kept.address.as_deref().unwrap_or("A declaration")
                    ),
                ));
            }
        }
        for cycle in &generated.cycles {
            out.push(entry(
                Severity::Error,
                "tofu.cycle",
                format!("Dependency cycle, not written: {cycle}."),
            ));
        }
        out
    }

    /// The OpenTofu files of the diagram (CR-010), or `None` when it has none to offer.
    pub fn tofu_generate(&self) -> Option<Generated> {
        let graph = self.infra_graph()?;
        let resolution = self.tofu_resolution()?;
        let catalogue = alp_tofu::catalogue_for(resolution.cloud.as_deref()?)?;
        alp_tofu::generate(&graph, &resolution, self.sidecar.tofu.as_ref(), catalogue)
    }

    fn infra_graph(&self) -> Option<InfraGraph> {
        let model = self.model.as_deref()?;
        self.kind()?
            .infra_graph(model, self.sidecar.preset.as_deref())
    }

    /// The OpenTofu data, if any.
    pub fn tofu(&self) -> Option<&TofuSidecar> {
        self.sidecar.tofu.as_ref()
    }

    /// True when OpenTofu data changed but will not be written, because storing the layout in
    /// the file is off (`tofu.not_persisted`).
    pub fn tofu_not_persisted(&self) -> bool {
        !self.settings.store_layout_in_file && self.sidecar.tofu != self.baseline.sidecar.tofu
    }

    /// The document preset.
    pub fn preset(&self) -> Option<&str> {
        self.sidecar.preset.as_deref()
    }

    // ---- foreign shapes (ADR-0028) ------------------------------------------------------------

    /// The key a foreign shape or link has in the layout block (`fx3`), from its element id.
    fn foreign_key_of(id: ElementId) -> String {
        format!("fx{}", id.0 & !alp_core::FOREIGN_TAG)
    }

    /// The layout key an end of a foreign link has: a foreign key or a model element's key.
    fn link_end_key(&self, id: ElementId) -> Option<String> {
        if alp_core::is_foreign_id(id) {
            let k = Self::foreign_key_of(id);
            self.sidecar.foreign.contains_key(&k).then_some(k)
        } else {
            self.element(id).map(|e| e.layout_key.clone())
        }
    }

    /// Shapes of other diagram kinds on this diagram, in the order they were added.
    pub fn foreign(&self) -> Vec<(ElementId, &ForeignShape)> {
        self.sidecar
            .foreign
            .iter()
            .filter_map(|(k, f)| {
                let n: u64 = k.strip_prefix("fx")?.parse().ok()?;
                Some((alp_core::foreign_id(n), f))
            })
            .collect()
    }

    /// True while the diagram carries a shape of another kind: its Mermaid is then not the whole
    /// drawing (ADR-0028).
    pub fn has_foreign(&self) -> bool {
        !self.sidecar.foreign.is_empty()
    }

    /// True when `id` is a foreign shape or foreign connector of this document.
    pub fn foreign_exists(&self, id: ElementId) -> bool {
        self.foreign_shape(id).is_some()
            || (alp_core::is_foreign_id(id)
                && self.sidecar.foreign_links.contains_key(&format!(
                    "fl{}",
                    (id.0 & !alp_core::FOREIGN_TAG) & !FOREIGN_LINK_BASE
                )))
    }

    /// One foreign connector with its style.
    pub fn foreign_link(&self, id: ElementId) -> Option<&ForeignLink> {
        if !alp_core::is_foreign_id(id) {
            return None;
        }
        self.sidecar.foreign_links.get(&format!(
            "fl{}",
            (id.0 & !alp_core::FOREIGN_TAG) & !FOREIGN_LINK_BASE
        ))
    }

    /// One foreign shape.
    pub fn foreign_shape(&self, id: ElementId) -> Option<&ForeignShape> {
        // A model id must not match the foreign shape that has the same number (QA-027).
        if !alp_core::is_foreign_id(id) {
            return None;
        }
        self.sidecar.foreign.get(&Self::foreign_key_of(id))
    }

    /// Connectors that touch a foreign shape: `(id, from, to, label)` with ends as element ids.
    pub fn foreign_links(&self) -> Vec<(ElementId, ElementId, ElementId, Option<&str>)> {
        let by_key: HashMap<&str, ElementId> = self
            .elements
            .iter()
            .map(|e| (e.layout_key.as_str(), e.id))
            .collect();
        let end = |k: &str| -> Option<ElementId> {
            match k.strip_prefix("fx").and_then(|n| n.parse::<u64>().ok()) {
                Some(n) if self.sidecar.foreign.contains_key(k) => Some(alp_core::foreign_id(n)),
                _ => by_key.get(k).copied(),
            }
        };
        self.sidecar
            .foreign_links
            .iter()
            .filter_map(|(k, l)| {
                let n: u64 = k.strip_prefix("fl")?.parse().ok()?;
                Some((
                    alp_core::foreign_id(FOREIGN_LINK_BASE | n),
                    end(&l.from)?,
                    end(&l.to)?,
                    l.label.as_deref(),
                ))
            })
            .collect()
    }

    /// Place a shape of another diagram kind on the canvas. The Mermaid text and every other
    /// element stay as they are. Fails when the kind or item is unknown or the limit is reached.
    pub fn add_foreign(
        &mut self,
        kind: &str,
        item: &str,
        label: &str,
        rect: Rect,
    ) -> Result<ElementId, String> {
        let k = crate::convert::kind_named(kind).ok_or_else(|| format!("unknown kind {kind}"))?;
        let palette = k.palette();
        let name = palette
            .sections
            .iter()
            .flat_map(|s| &s.items)
            .find(|i| i.id == item)
            .map(|i| i.name.clone())
            .ok_or_else(|| format!("unknown item {item}"))?;
        if self.sidecar.foreign.len() >= crate::sidecar::MAX_FOREIGN {
            return Err("too many shapes of other types".to_owned());
        }
        if !(rect.x0.is_finite()
            && rect.y0.is_finite()
            && rect.x1.is_finite()
            && rect.y1.is_finite())
        {
            return Err("the position is not a number".to_owned());
        }
        let n = self
            .sidecar
            .foreign
            .keys()
            .filter_map(|k| k.strip_prefix("fx")?.parse::<u64>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        let before = self.sidecar.clone();
        self.sidecar.foreign.insert(
            format!("fx{n}"),
            ForeignShape {
                kind: kind.to_owned(),
                item: item.to_owned(),
                name,
                label: label.chars().take(4096).collect(),
                rect: rect.abs(),
            },
        );
        self.push_sidecar_change(&before, None);
        Ok(alp_core::foreign_id(n))
    }

    /// Remove a foreign shape and the connectors that end on it. Undoable as one step.
    pub fn remove_foreign(&mut self, id: ElementId) -> ChangeReport {
        let key = Self::foreign_key_of(id);
        if !self.sidecar.foreign.contains_key(&key) {
            return ChangeReport::default();
        }
        let before = self.sidecar.clone();
        self.sidecar.foreign.shift_remove(&key);
        self.sidecar
            .foreign_links
            .retain(|_, l| l.from != key && l.to != key);
        self.push_sidecar_change(&before, None)
    }

    /// Move or resize foreign shapes. `coalesce` merges the steps of one drag.
    pub fn set_foreign_rects(
        &mut self,
        rects: &[(ElementId, Rect)],
        coalesce: Option<u64>,
    ) -> ChangeReport {
        let before = self.sidecar.clone();
        for (id, r) in rects {
            let ok = [r.x0, r.y0, r.x1, r.y1].iter().all(|n| n.is_finite());
            if let (true, Some(f)) = (ok, self.sidecar.foreign.get_mut(&Self::foreign_key_of(*id)))
            {
                f.rect = r.abs();
            }
        }
        self.push_sidecar_change(&before, coalesce)
    }

    /// Change the text of a foreign shape.
    pub fn set_foreign_label(&mut self, id: ElementId, label: &str) -> ChangeReport {
        let before = self.sidecar.clone();
        if let Some(f) = self.sidecar.foreign.get_mut(&Self::foreign_key_of(id)) {
            f.label = label.chars().take(4096).collect();
        }
        self.push_sidecar_change(&before, None)
    }

    /// Connect two shapes, at least one of them foreign. Returns the id of the connector, or
    /// `None` when an end is unknown or neither end is foreign.
    pub fn add_foreign_link(
        &mut self,
        from: ElementId,
        to: ElementId,
        label: Option<&str>,
        style: &[(PropKey, PropValue)],
    ) -> Option<ElementId> {
        if !alp_core::is_foreign_id(from) && !alp_core::is_foreign_id(to) {
            return None;
        }
        let (a, b) = (self.link_end_key(from)?, self.link_end_key(to)?);
        let n = self
            .sidecar
            .foreign_links
            .keys()
            .filter_map(|k| k.strip_prefix("fl")?.parse::<u64>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        let before = self.sidecar.clone();
        self.sidecar.foreign_links.insert(
            format!("fl{n}"),
            ForeignLink::new(a, b, label.map(str::to_owned)).with_style_props(
                // No style chosen: an arrow to the target, as a plain Connect draws.
                Some(("end_marker", "arrow")).into_iter().chain(
                    style
                        .iter()
                        .filter_map(|(k, v)| Some((k.as_str(), v.as_str()?))),
                ),
            ),
        );
        self.push_sidecar_change(&before, None);
        Some(alp_core::foreign_id(FOREIGN_LINK_BASE | n))
    }

    /// Remove one foreign connector.
    pub fn remove_foreign_link(&mut self, id: ElementId) -> ChangeReport {
        let key = format!("fl{}", (id.0 & !alp_core::FOREIGN_TAG) & !FOREIGN_LINK_BASE);
        let before = self.sidecar.clone();
        self.sidecar.foreign_links.shift_remove(&key);
        self.push_sidecar_change(&before, None)
    }

    /// One warning per foreign shape, for the Problems panel.
    pub fn foreign_diagnostics(&self) -> Vec<Diagnostic> {
        self.sidecar
            .foreign
            .values()
            .map(|f| {
                let kind = crate::convert::kind_named(&f.kind)
                    .map_or(f.kind.as_str(), |k| k.display_name());
                Diagnostic {
                    severity: Severity::Warning,
                    span: 0..0,
                    message: format!(
                        "{} ({kind}) is not Mermaid; only Python includes it.",
                        f.name
                    ),
                    code: "foreign-shape",
                    fixes: Vec::new(),
                }
            })
            .collect()
    }

    fn push_sidecar_change(
        &mut self,
        before: &LayoutSidecar,
        coalesce: Option<u64>,
    ) -> ChangeReport {
        let delta = SidecarDelta::diff(before, &self.sidecar);
        if delta.is_empty() {
            return ChangeReport::default();
        }
        self.push_entry(None, delta, coalesce.map(|c| (Origin::Layout, c)), "");
        self.revision += 1;
        ChangeReport::default()
    }

    /// Lay out everything again from scratch, discarding manual positions and waypoints.
    /// Undoable.
    pub fn auto_arrange(&mut self, measurer: &dyn TextMeasurer) -> ChangeReport {
        if self.model.is_none() {
            return ChangeReport::default();
        }
        let before = self.sidecar.clone();
        let old_geometry = self.geometry.clone();
        self.sidecar.positions.clear();
        self.sidecar.waypoints.clear();
        self.resolve_geometry(&[], &[], None, measurer);
        let side = SidecarDelta::diff(&before, &self.sidecar);
        let changed = old_geometry != self.geometry;
        if side.is_empty() && !changed {
            return ChangeReport::default();
        }
        self.push_entry(None, side, None, "");
        self.revision += 1;
        ChangeReport {
            geometry_changed: changed,
            ..ChangeReport::default()
        }
    }

    /// [`Self::auto_arrange`] as part of the undo step `group` (a redraw that made most of the
    /// diagram new). Returns whether anything moved.
    pub(crate) fn auto_arrange_in_group(
        &mut self,
        measurer: &dyn TextMeasurer,
        group: u64,
    ) -> bool {
        if self.model.is_none() {
            return false;
        }
        let before = self.sidecar.clone();
        let old_geometry = self.geometry.clone();
        self.sidecar.positions.clear();
        self.sidecar.waypoints.clear();
        self.resolve_geometry(&[], &[], None, measurer);
        let side = SidecarDelta::diff(&before, &self.sidecar);
        if side.is_empty() && old_geometry == self.geometry {
            return false;
        }
        self.push_entry(None, side, Some((Origin::Command, group)), "");
        self.revision += 1;
        true
    }

    /// Redraw Canvas (CR-007): parse the code again and lay everything out from scratch, as if
    /// the text had just been pasted. Stored positions and bends of the Mermaid elements are
    /// discarded; foreign shapes and their links keep their rects. One undo step.
    pub fn redraw_canvas(&mut self, measurer: &dyn TextMeasurer) -> ChangeReport {
        if self.model.is_none() || self.has_errors() {
            return ChangeReport::default();
        }
        let before = self.sidecar.clone();
        let old_geometry = self.geometry.clone();
        self.sidecar.positions.clear();
        self.sidecar.waypoints.clear();
        let analysis = self.resolver.analyze(&self.body);
        let adopted = self.adopt(analysis, AdoptMode::Reconcile, None, measurer);
        let side = SidecarDelta::diff(&before, &self.sidecar);
        let changed = old_geometry != self.geometry;
        if side.is_empty() && !changed {
            return ChangeReport::default();
        }
        self.push_entry(None, side, None, "");
        self.revision += 1;
        let mut report = self.report(false, adopted, false);
        report.geometry_changed = changed;
        report
    }

    /// Re-run layout for `selection` only (or the whole diagram when `selection` is empty):
    /// - Selected edges (and draft edges): reset manual bends and re-route only those edges.
    /// - Selected shapes: re-layout only those shapes while keeping unselected shapes fixed.
    pub fn auto_arrange_selection(
        &mut self,
        selection: &[ElementId],
        measurer: &dyn TextMeasurer,
    ) -> ChangeReport {
        if selection.is_empty() {
            return self.auto_arrange(measurer);
        }
        let Some(model) = self.model.clone() else {
            return ChangeReport::default();
        };
        let before_side = self.sidecar.clone();
        let before_drafts = self.draft_edges.clone();
        let old_geometry = self.geometry.clone();

        let sel_set: HashSet<ElementId> = selection.iter().copied().collect();
        // Expand selected containers to include descendant shapes cleanly.
        let mut shape_ids: Vec<ElementId> = Vec::new();
        let mut shape_set: HashSet<ElementId> = HashSet::new();
        let mut edge_ids: HashSet<ElementId> = HashSet::new();
        for &id in selection {
            if let Some(&idx) = self.index.get(&id) {
                let e = &self.elements[idx];
                if e.ends.is_some() {
                    edge_ids.insert(id);
                } else if shape_set.insert(id) {
                    shape_ids.push(id);
                }
            }
        }
        // Pull descendants of any selected containers into `shape_ids`.
        let mut added = true;
        while added {
            added = false;
            for e in &self.elements {
                if e.ends.is_none()
                    && e.parent.is_some_and(|p| shape_set.contains(&p))
                    && shape_set.insert(e.id)
                {
                    shape_ids.push(e.id);
                    added = true;
                }
            }
        }

        // Straighten any selected temporary draft connectors.
        for d in &mut self.draft_edges {
            if sel_set.contains(&d.id) && d.points.len() > 2 {
                d.points = vec![d.points[0], d.points[d.points.len() - 1]];
            }
        }

        // Reset manual bends on explicitly selected edges, plus edges connected to moved shapes.
        for e in &self.elements {
            let Some((a, b)) = e.ends else { continue };
            if edge_ids.contains(&e.id) || shape_set.contains(&a) || shape_set.contains(&b) {
                self.sidecar.waypoints.shift_remove(&e.layout_key);
            }
        }

        if let Some(kind) = self.kind() {
            if !shape_ids.is_empty() && !kind.derived_geometry() {
                let mut fixed = self.geometry.clone();
                for &id in &shape_ids {
                    fixed.rects.remove(&id);
                    if let Some(&i) = self.index.get(&id) {
                        self.sidecar
                            .positions
                            .shift_remove(&self.elements[i].layout_key);
                    }
                }
                let opts = LayoutOptions {
                    measurer,
                    node_spacing: self.settings.node_spacing,
                    rank_spacing: self.settings.rank_spacing,
                    fixed: &fixed,
                    place: &shape_ids,
                };
                let laid = kind.auto_layout(&*model, &opts);
                for &id in &shape_ids {
                    if let Some(r) = laid.rects.get(&id).map(|r| sane(*r)) {
                        self.geometry.rects.insert(id, r);
                        if let Some(&i) = self.index.get(&id) {
                            self.sidecar
                                .positions
                                .insert(self.elements[i].layout_key.clone(), r);
                        }
                    }
                }
            }
            kind.reroute(&*model, &mut self.geometry, measurer);
            apply_manual_waypoints(&self.elements, &self.sidecar.waypoints, &mut self.geometry);
        }
        sync_draft_edges(&mut self.draft_edges, &self.index, &self.geometry);

        let side = SidecarDelta::diff(&before_side, &self.sidecar);
        let drafts_changed = before_drafts != self.draft_edges;
        let changed = old_geometry != self.geometry || drafts_changed;
        if side.is_empty() && !changed {
            return ChangeReport::default();
        }
        self.push_entry_with_drafts(
            None,
            side,
            drafts_changed.then(|| (before_drafts, self.draft_edges.clone())),
            None,
            "",
        );
        self.revision += 1;
        ChangeReport {
            geometry_changed: changed,
            ..ChangeReport::default()
        }
    }

    // ---- undo and redo ----------------------------------------------------------------------

    /// Undo the last step. The text is restored byte for byte, the sidecar exactly.
    pub fn undo(&mut self) -> Option<ChangeReport> {
        let entry = self.undo.pop_back()?;
        let report = self.step(&entry, false);
        if report.is_some() {
            self.redo.push(entry);
        }
        report
    }

    /// Redo the last undone step.
    pub fn redo(&mut self) -> Option<ChangeReport> {
        let entry = self.redo.pop()?;
        let report = self.step(&entry, true);
        if report.is_some() {
            self.undo.push_back(entry);
        }
        report
    }

    fn step(&mut self, entry: &Entry, forward: bool) -> Option<ChangeReport> {
        let new_body = match &entry.text {
            Some(t) => {
                let r = if forward {
                    t.forward(&self.body)
                } else {
                    t.backward(&self.body)
                };
                match r {
                    Some(b) => b,
                    None => {
                        // The history no longer matches the text; drop it rather than corrupt.
                        tracing::error!("undo history out of sync with the text; cleared");
                        debug_assert!(false, "undo history out of sync");
                        self.undo.clear();
                        self.redo.clear();
                        return None;
                    }
                }
            }
            None => self.body.clone(),
        };
        entry.side.apply(&mut self.sidecar, forward);
        if let Some((before, after)) = &entry.drafts {
            self.draft_edges = if forward {
                after.clone()
            } else {
                before.clone()
            };
        }
        let analysis = self.resolver.analyze(&new_body);
        let body_changed = new_body != self.body;
        self.body = new_body;
        let m = self.measurer.clone();
        let adopted = self.adopt(analysis, AdoptMode::Restore, None, &*m);
        sync_draft_edges(&mut self.draft_edges, &self.index, &self.geometry);
        self.seal = true;
        self.revision += 1;
        Some(self.report(body_changed, adopted, false))
    }

    // ---- saving -----------------------------------------------------------------------------

    /// The text to write to disk: the body followed by the layout block.
    ///
    /// An unedited document (same text, same layout) is written back byte-identical, including a
    /// block the app did not write itself. Otherwise, with `store_layout_in_file`, a fresh block
    /// is written (stamped with the hash of the body, entries of elements that no longer exist
    /// dropped). A document that never had a block does not get one from a code-only edit.
    pub fn save_text(&self) -> String {
        format!("{}{}", self.body, self.render_tail())
    }

    /// Record that [`DocumentEngine::save_text`] was written to disk: [`DocumentEngine::dirty`]
    /// turns false and the written block becomes the verbatim tail.
    pub fn mark_saved(&mut self) {
        let tail = self.render_tail();
        self.baseline = Baseline {
            body: self.body.clone(),
            sidecar: self.sidecar.clone(),
            had_block: !tail.is_empty(),
        };
        self.tail = tail;
    }

    /// Whether the layout block that would be saved can be loaded again.
    pub(crate) fn layout_loads(&self) -> bool {
        let tail = self.render_tail();
        tail.trim().is_empty()
            || !matches!(
                alp_io::layout_block::decode_block_text(&tail),
                Err(alp_io::layout_block::LayoutError::TooLarge)
            )
    }

    /// Undoes the last step and forgets it: it was never accepted.
    pub(crate) fn abandon_step(&mut self) {
        if self.undo().is_some() {
            self.redo.pop();
        }
    }

    fn render_tail(&self) -> String {
        if !self.settings.store_layout_in_file {
            return self.tail.clone();
        }
        let layout_same = same_content(&self.sidecar, &self.baseline.sidecar);
        if layout_same && (self.body == self.baseline.body || !self.baseline.had_block) {
            return self.tail.clone();
        }
        if !self.baseline.had_block
            && self.sidecar.positions.is_empty()
            && self.sidecar.waypoints.is_empty()
            && self.sidecar.style.is_empty()
            && self.sidecar.preset.is_none()
            && self.sidecar.foreign.is_empty()
            && self.sidecar.tofu.is_none()
        {
            return self.tail.clone();
        }
        let keys: Option<Vec<String>> = self
            .model
            .as_ref()
            .map(|_| self.elements.iter().map(|e| e.layout_key.clone()).collect());
        let kind = self.model_kind.map_or("", |k| k.as_str());
        let block = block_from_sidecar(
            &self.sidecar,
            &self.extras,
            kind,
            &self.body,
            keys.as_deref(),
        );
        let full = alp_io::layout_block::join(&self.body, &block);
        full.get(self.body.len()..).unwrap_or_default().to_owned()
    }

    // ---- adoption of a new analysis ----------------------------------------------------------

    /// Make `analysis` (of `self.body`) the current state.
    fn adopt(
        &mut self,
        mut analysis: Analysis,
        mode: AdoptMode,
        at: Option<Point>,
        measurer: &dyn TextMeasurer,
    ) -> Adopted {
        let errors = analysis.has_errors();
        let parsed = analysis.model.take();
        let Some(mut arc) = parsed.filter(|_| !errors) else {
            let mut removed = Vec::new();
            if !errors && self.model.is_some() {
                // Valid text without a model (another, unsupported kind): the canvas empties.
                removed = self.elements.iter().map(|e| e.id).collect();
                self.model = None;
                self.model_kind = None;
                self.elements.clear();
                self.index.clear();
                self.geometry = Geometry::default();
            }
            self.analysis = analysis;
            let mut geometry_changed = !removed.is_empty();
            if self.model.is_some() {
                // The canvas keeps showing the last valid model; an undo may have moved things.
                geometry_changed |= self.refresh_rects(measurer);
            }
            return Adopted {
                new_ids: Vec::new(),
                geometry_changed,
                removed,
            };
        };

        let kind_id = analysis.kind;
        let fresh = arc.elements();
        let same_kind = self.model.is_some() && self.model_kind == kind_id;
        let old_elements = std::mem::take(&mut self.elements);
        let old_for_match: &[ElementRef] = if same_kind { &old_elements } else { &[] };

        let candidates: Vec<ElementRef>;
        let matches = if self.removing.is_empty() {
            match_elements(old_for_match, &fresh)
        } else {
            candidates = old_for_match
                .iter()
                .filter(|e| !self.removing.contains(&e.id))
                .cloned()
                .collect();
            match_elements(&candidates, &fresh)
        };
        let removed: Vec<ElementId> = if same_kind {
            removed_ids(&old_elements, &matches)
        } else {
            old_elements.iter().map(|e| e.id).collect()
        };

        let mut next = self.next_id;
        let mut map: HashMap<ElementId, ElementId> = HashMap::with_capacity(fresh.len());
        let mut new_ids = Vec::new();
        for ((_, old), f) in matches.iter().zip(&fresh) {
            let id = match old {
                Some(o) => *o,
                None => {
                    next += 1;
                    new_ids.push(ElementId(next));
                    ElementId(next)
                }
            };
            map.insert(f.id, id);
        }
        if Arc::get_mut(&mut arc).is_none() {
            arc = Arc::from(arc.clone_box());
        }
        if let Some(m) = Arc::get_mut(&mut arc) {
            m.remap_ids(&mut |r| {
                map.get(&r.id).copied().unwrap_or_else(|| {
                    next += 1;
                    ElementId(next)
                })
            });
        }
        self.next_id = next;
        let elements = arc.elements();

        // Nodes of the same document whose label changed: their box may now be too small.
        let relabeled: Vec<ElementId> = if same_kind && self.grow_relabeled {
            let old_label: HashMap<ElementId, &str> = old_elements
                .iter()
                .map(|e| (e.id, e.label.as_str()))
                .collect();
            elements
                .iter()
                .filter(|e| e.ends.is_none())
                .filter(|e| old_label.get(&e.id).is_some_and(|l| *l != e.label))
                .map(|e| e.id)
                .collect()
        } else {
            Vec::new()
        };

        let old_geometry = std::mem::take(&mut self.geometry);
        if mode == AdoptMode::Reconcile {
            let old_sidecar = if self.model.is_some() && !same_kind {
                LayoutSidecar {
                    camera: self.sidecar.camera,
                    foreign: self.sidecar.foreign.clone(),
                    foreign_links: self.sidecar.foreign_links.clone(),
                    ..LayoutSidecar::default()
                }
            } else {
                std::mem::take(&mut self.sidecar)
            };
            self.sidecar = rebuild_sidecar(&old_sidecar, old_for_match, &elements);
            // A canvas delete says which edge went, so nothing is ambiguous then.
            if self.removing.is_empty() {
                park_ambiguous_links(
                    &old_sidecar,
                    old_for_match,
                    &elements,
                    self.in_command,
                    &mut self.sidecar,
                );
            }
            if self.drop_foreign {
                self.sidecar.foreign.clear();
                self.sidecar.foreign_links.clear();
            }
        }

        self.index = elements
            .iter()
            .enumerate()
            .map(|(i, e)| (e.id, i))
            .collect();
        self.elements = elements;
        self.model = Some(arc.clone());
        self.model_kind = kind_id;
        analysis.model = Some(arc);
        self.analysis = analysis;
        // A diagram with no vendor icons has no cloud to remember.
        match self.infra_graph().and_then(|g| g.cloud) {
            None => self.cloud_lock = None,
            Some(cloud) => {
                self.cloud_lock.get_or_insert(cloud);
            }
        }

        self.resolve_geometry(&new_ids, &relabeled, at, measurer);
        Adopted {
            geometry_changed: old_geometry != self.geometry,
            new_ids,
            removed,
        }
    }

    /// While the code has errors: re-read the rectangles of the last valid model from the
    /// sidecar (an undo may have moved things) without laying anything out or touching the
    /// sidecar. Elements the sidecar no longer knows keep their rectangle. True if it changed.
    fn refresh_rects(&mut self, measurer: &dyn TextMeasurer) -> bool {
        let Some(model) = self.model.clone() else {
            return false;
        };
        let mut geom = Geometry::default();
        for e in self.elements.iter().filter(|e| e.ends.is_none()) {
            let r = self
                .sidecar
                .positions
                .get(&e.layout_key)
                .or_else(|| self.geometry.rects.get(&e.id));
            if let Some(r) = r {
                geom.rects.insert(e.id, *r);
            }
        }
        if let Some(kind) = self.kind() {
            kind.reroute(&*model, &mut geom, measurer);
            apply_manual_waypoints(&self.elements, &self.sidecar.waypoints, &mut geom);
        }
        let changed = geom != self.geometry;
        self.geometry = geom;
        sync_draft_edges(&mut self.draft_edges, &self.index, &self.geometry);
        changed
    }

    /// Build `self.geometry` from the sidecar; elements without a position are laid out by the
    /// kind (incrementally, or completely when more than half of them are missing), their
    /// positions are written into the sidecar, then edges are routed.
    fn resolve_geometry(
        &mut self,
        new_ids: &[ElementId],
        relabeled: &[ElementId],
        at: Option<Point>,
        measurer: &dyn TextMeasurer,
    ) {
        let Some(model) = self.model.clone() else {
            self.geometry = Geometry::default();
            return;
        };
        let kind = self.kind();
        if let Some(kind) = kind.filter(|k| k.derived_geometry()) {
            // Everything is computed from the model; the sidecar plays no part.
            let empty = Geometry::default();
            let opts = LayoutOptions {
                measurer,
                node_spacing: self.settings.node_spacing,
                rank_spacing: self.settings.rank_spacing,
                fixed: &empty,
                place: &[],
            };
            let mut geom = kind.auto_layout(&*model, &opts);
            for r in geom.rects.values_mut() {
                *r = sane(*r);
            }
            kind.reroute(&*model, &mut geom, measurer);
            self.geometry = geom;
            return;
        }
        let mut geom = Geometry::default();
        let mut placeable = 0usize;
        let mut missing: Vec<ElementId> = Vec::new();
        for e in self.elements.iter().filter(|e| e.ends.is_none()) {
            placeable += 1;
            match self.sidecar.positions.get(&e.layout_key) {
                Some(r) => {
                    geom.rects.insert(e.id, *r);
                }
                None => missing.push(e.id),
            }
        }
        if let (false, Some(kind)) = (missing.is_empty(), kind) {
            let full = geom.rects.is_empty() || missing.len() * 2 > placeable;
            let empty = Geometry::default();
            let opts = LayoutOptions {
                measurer,
                node_spacing: self.settings.node_spacing,
                rank_spacing: self.settings.rank_spacing,
                fixed: if full { &empty } else { &geom },
                place: if full { &[] } else { &missing },
            };
            let laid = kind.auto_layout(&*model, &opts);
            let mut placed: Vec<(ElementId, Rect)> = Vec::new();
            if full {
                geom.rects.clear();
                for e in self.elements.iter().filter(|e| e.ends.is_none()) {
                    if let Some(r) = laid.rects.get(&e.id) {
                        placed.push((e.id, sane(*r)));
                    }
                }
            } else {
                for id in &missing {
                    if let Some(r) = laid.rects.get(id) {
                        placed.push((*id, sane(*r)));
                    } else if let Some(at) = at.filter(|_| new_ids.contains(id)) {
                        // An empty container has no members to enclose, so the layout gives it
                        // no rectangle: draw a default box at the drop point.
                        placed.push((*id, sane(Rect::from_center_size(at, (200.0, 120.0)))));
                    }
                }
                if let Some(at) = at {
                    // Centre the first new node on the drop point, the rest keep their offset.
                    let first = placed.iter().find(|(id, _)| new_ids.contains(id));
                    if let Some((_, r)) = first {
                        let d: Vec2 = at - r.center();
                        if d.hypot().is_finite() {
                            for (id, r) in &mut placed {
                                if new_ids.contains(id) {
                                    *r = *r + d;
                                }
                            }
                        }
                    }
                }
            }
            for (id, r) in placed {
                geom.rects.insert(id, r);
                if let Some(&i) = self.index.get(&id) {
                    self.sidecar
                        .positions
                        .insert(self.elements[i].layout_key.clone(), r);
                }
            }
        }
        // A longer label must not run out of its box: grow a relabeled node to the size the kind
        // gives its text, about its centre. A box the user made larger keeps its size.
        if let Some(kind) = kind {
            for id in relabeled {
                let Some(&cur) = geom.rects.get(id) else {
                    continue;
                };
                let mut fixed = geom.clone();
                fixed.rects.remove(id);
                let opts = LayoutOptions {
                    measurer,
                    node_spacing: self.settings.node_spacing,
                    rank_spacing: self.settings.rank_spacing,
                    fixed: &fixed,
                    place: std::slice::from_ref(id),
                };
                let laid = kind.auto_layout(&*model, &opts);
                let Some(natural) = laid.rects.get(id).map(|r| sane(*r)) else {
                    continue;
                };
                let (w, h) = (
                    cur.width().max(natural.width()),
                    cur.height().max(natural.height()),
                );
                if w > cur.width() + 0.5 || h > cur.height() + 0.5 {
                    let grown = sane(Rect::from_center_size(cur.center(), (w, h)));
                    geom.rects.insert(*id, grown);
                    if let Some(&i) = self.index.get(id) {
                        self.sidecar
                            .positions
                            .insert(self.elements[i].layout_key.clone(), grown);
                    }
                }
            }
            kind.reroute(&*model, &mut geom, measurer);
            apply_manual_waypoints(&self.elements, &self.sidecar.waypoints, &mut geom);
        }
        self.geometry = geom;
        sync_draft_edges(&mut self.draft_edges, &self.index, &self.geometry);
    }
}

/// Overlay manual `sidecar.waypoints` onto `geom.routes`, re-anchoring endpoints to connected
/// node rectangle perimeters when nodes exist/move.
fn apply_manual_waypoints(
    elements: &[ElementRef],
    waypoints: &IndexMap<String, Vec<Point>>,
    geom: &mut Geometry,
) {
    if waypoints.is_empty() {
        return;
    }
    for e in elements {
        let Some((from, to)) = e.ends else { continue };
        let Some(saved) = waypoints.get(&e.layout_key) else {
            continue;
        };
        if saved.len() < 2 {
            continue;
        }
        let mut route = saved.clone();
        let n = route.len();
        if let Some(&r_from) = geom.rects.get(&from) {
            route[0] = rect_boundary_anchor(r_from, route[1]);
        }
        if let Some(&r_to) = geom.rects.get(&to) {
            route[n - 1] = rect_boundary_anchor(r_to, route[n - 2]);
        }
        geom.routes.insert(e.id, route);
    }
}

/// Re-anchor attached endpoints of temporary draft connectors onto current node rectangles, and
/// release endpoints whose target element was removed.
fn sync_draft_edges(drafts: &mut [DraftEdge], index: &HashMap<ElementId, usize>, geom: &Geometry) {
    for d in drafts {
        if d.points.len() < 2 {
            continue;
        }
        if let Some(from) = d.from {
            if !index.contains_key(&from) {
                d.from = None;
            } else if let Some(&r) = geom.rects.get(&from) {
                d.points[0] = rect_boundary_anchor(r, d.points[1]);
            }
        }
        let last = d.points.len() - 1;
        if let Some(to) = d.to {
            if !index.contains_key(&to) {
                d.to = None;
            } else if let Some(&r) = geom.rects.get(&to) {
                d.points[last] = rect_boundary_anchor(r, d.points[last - 1]);
            }
        }
    }
}

/// Point on rectangle `r`'s outline along the ray from `r.center()` toward `toward`.
fn rect_boundary_anchor(r: Rect, toward: Point) -> Point {
    let r = r.abs();
    let c = r.center();
    let dx = toward.x - c.x;
    let dy = toward.y - c.y;
    if dx.abs() < 1e-6 && dy.abs() < 1e-6 {
        return Point::new(r.x1, c.y);
    }
    let hw = (r.width() / 2.0).max(1.0);
    let hh = (r.height() / 2.0).max(1.0);
    let s = (dx.abs() / hw).max(dy.abs() / hh).max(1e-6);
    Point::new(c.x + dx / s, c.y + dy / s)
}

/// Keep rectangles finite so they can be saved.
fn sane(r: Rect) -> Rect {
    if [r.x0, r.y0, r.x1, r.y1].iter().all(|v| v.is_finite()) {
        r.abs()
    } else {
        Rect::new(0.0, 0.0, 100.0, 40.0)
    }
}

/// OpenTofu relations of edges that read the same (same ends and label) cannot be told apart
/// after a text edit changed how many there are. If they differ, park them all as unresolved
/// rather than give one edge another's permissions (`docs/OPENTOFU.md` §7).
fn park_ambiguous_links(
    old: &LayoutSidecar,
    old_elements: &[ElementRef],
    elements: &[ElementRef],
    in_command: bool,
    out: &mut LayoutSidecar,
) {
    let (Some(TofuSidecar::V1(before)), Some(TofuSidecar::V1(after))) = (&old.tofu, &mut out.tofu)
    else {
        return;
    };
    let signature = |e: &ElementRef| e.ends.map(|ends| format!("{ends:?}|{}", e.label));
    let mut groups: IndexMap<String, (Vec<&str>, Vec<&str>)> = IndexMap::new();
    for e in old_elements {
        if let Some(s) = signature(e) {
            groups.entry(s).or_default().0.push(e.layout_key.as_str());
        }
    }
    for e in elements {
        if let Some(s) = signature(e) {
            groups.entry(s).or_default().1.push(e.layout_key.as_str());
        }
    }
    for (old_keys, new_keys) in groups.values() {
        let unclear = if in_command {
            new_keys.len() < old_keys.len()
        } else {
            new_keys.len() != old_keys.len()
        };
        if old_keys.len() < 2 || !unclear {
            continue;
        }
        let mut links = old_keys.iter().map(|k| before.links.get(*k));
        let first = links.next().flatten();
        if links.all(|l| l == first) {
            continue;
        }
        for k in new_keys {
            after.links.shift_remove(*k);
        }
        after.unresolved_links.extend(
            old_keys
                .iter()
                .filter_map(|k| before.links.get(*k))
                .cloned(),
        );
    }
}

/// Whether `new` is recognisably `old`, not merely matched by position: the same Mermaid id or
/// label for a node; for an edge the same ends, with the same label or no parallel edge to
/// confuse it with.
fn same_identity(
    old: &ElementRef,
    new: &ElementRef,
    old_elements: &[ElementRef],
    elements: &[ElementRef],
) -> bool {
    if old.ends.is_some() || new.ends.is_some() {
        let alone = |all: &[ElementRef]| all.iter().filter(|e| e.ends == new.ends).count() == 1;
        return old.ends == new.ends
            && (old.label == new.label || (alone(old_elements) && alone(elements)));
    }
    (old.mermaid_id.is_some() && old.mermaid_id == new.mermaid_id)
        || (!old.label.is_empty() && old.label == new.label)
}

/// The sidecar for `elements`, carried over from `old` (the sidecar of the previous model whose
/// elements were `old_elements`). Matched elements bring their entries along under their new
/// layout key; entries of removed elements are dropped.
fn rebuild_sidecar(
    old: &LayoutSidecar,
    old_elements: &[ElementRef],
    elements: &[ElementRef],
) -> LayoutSidecar {
    let old_key: HashMap<ElementId, &str> = old_elements
        .iter()
        .map(|e| (e.id, e.layout_key.as_str()))
        .collect();
    let claimed: HashSet<&str> = elements
        .iter()
        .filter_map(|e| old_key.get(&e.id).copied())
        .collect();
    let mut out = LayoutSidecar {
        camera: old.camera,
        preset: old.preset.clone(),
        foreign: old.foreign.clone(),
        ..LayoutSidecar::default()
    };
    let mut key_map: HashMap<&str, &str> = HashMap::new();
    let mut by_identity: HashMap<&str, &str> = HashMap::new();
    let old_by_id: HashMap<ElementId, &ElementRef> =
        old_elements.iter().map(|e| (e.id, e)).collect();
    for e in elements {
        let src: &str = match old_key.get(&e.id) {
            Some(k) => k,
            None if !claimed.contains(e.layout_key.as_str()) => e.layout_key.as_str(),
            None => continue,
        };
        key_map.insert(src, e.layout_key.as_str());
        if old_by_id
            .get(&e.id)
            .is_some_and(|o| same_identity(o, e, old_elements, elements))
        {
            by_identity.insert(src, e.layout_key.as_str());
        }
        if let Some(r) = old.positions.get(src) {
            out.positions.insert(e.layout_key.clone(), *r);
        }
        if let Some(w) = old.waypoints.get(src) {
            out.waypoints.insert(e.layout_key.clone(), w.clone());
        }
        if old.collapsed.contains(src) {
            out.collapsed.insert(e.layout_key.clone());
        }
        if old.locked.contains(src) {
            out.locked.insert(e.layout_key.clone());
        }
        if let Some(st) = old.style.get(src) {
            out.style.insert(e.layout_key.clone(), st.clone());
        }
    }
    // Links of foreign shapes follow the keys of the model elements they end on (ADR-0028).
    for (k, l) in &old.foreign_links {
        let map = |end: &str| -> Option<String> {
            if old.foreign.contains_key(end) {
                Some(end.to_owned())
            } else {
                key_map.get(end).map(|k| (*k).to_owned())
            }
        };
        if let (Some(from), Some(to)) = (map(&l.from), map(&l.to)) {
            out.foreign_links.insert(
                k.clone(),
                ForeignLink {
                    from,
                    to,
                    ..l.clone()
                },
            );
        }
    }
    let mut seen = HashSet::new();
    // OpenTofu data (ADR-0029). With no previous model (a file just loaded) keys match as they
    // are. Otherwise it follows only an element that is recognisably the same one, never an
    // ordinal match, so nothing inherits another element's properties or permissions.
    out.tofu = old.tofu.as_ref().and_then(|t| {
        t.remapped(|k| {
            if old_elements.is_empty() {
                Some(k.to_owned())
            } else {
                by_identity.get(k).map(|k| (*k).to_owned())
            }
        })
    });
    out.z = old
        .z
        .iter()
        .filter_map(|k| key_map.get(k.as_str()))
        .filter(|k| seen.insert(**k))
        .map(|k| (*k).to_owned())
        .collect();
    out
}

/// Lines of `text` that are `%%` comments (directives `%%{...}%%` are not comments).
fn comment_lines(text: &str) -> usize {
    text.lines()
        .map(str::trim_start)
        .filter(|l| l.starts_with("%%") && !l.starts_with("%%{"))
        .count()
}

fn verifies(a: &Analysis, expected: &str, style: &SerializeStyle) -> bool {
    !a.has_errors()
        && a.model
            .as_ref()
            .is_some_and(|m| m.serialize(style) == expected)
}

fn empty_analysis() -> Analysis {
    pipeline::analyze("")
}
