//! Grid Layout: header none (selected by `layout: grid`, see the registry).
//!
//! Official docs: none at the pinned tag (<https://mermaid.js.org/syntax/grid-layout.html> is
//! the planned page). Mermaid 12.3.0 accepts the syntax but lays it out with dagre; the grid
//! renderer comes after 12.3.0 (M4 plan §1 item 2). The behaviour here follows spec §12.2, and
//! the corpus (`corpus/grid_layout/x-*.mmd`) is hand-written.
//!
//! Grid Layout is a wrapper kind (M4 plan §0). The document starts with the header of a base
//! kind (`ParseInput::base`); that kind parses it and every model call is delegated to it. This
//! file adds the placement of elements in rows and columns, the orthogonal routing and the track
//! guides.
//!
//! Supported:
//! - any grid-capable base kind: parsing, serializing, editing and the scene are the base kind's;
//! - `placements` in `config.grid` (an object per id, or an array for a repeated id) and the
//!   inline `@{ row, column, horizontalAlign, verticalAlign }` of Flowchart and Agentflow nodes
//!   and subgraphs; inline values win over the map;
//! - the placement rules of §12.2: explicit cells, row-only (first free column), column-only
//!   (first free row), neither (row-major scan with `grid.columns`, else `ceil(sqrt(n))`),
//!   stacking in a shared cell, sparse coordinates collapsed, zero and negative coordinates,
//!   coordinates local to the parent container, the direction never rotating the grid;
//! - the config keys `columns`, `rowGap`, `columnGap`, `cellGap`, `containerPadding`,
//!   `titleGap`, `horizontalAlign`, `verticalAlign` and `edgeCornerRadius`;
//! - a drag on the canvas: the target cell is written inline (`row` and `column`, one line) when
//!   the base kind supports inline metadata; other bases get it in `config.grid.placements`
//!   (the one map entry changes; an id with an array of placements refuses).
//!
//! Diagnostics: `GRID_INVALID_COORDINATE` (a warning: mmdc 12.3.0 accepts it),
//! `GRID_CELL_ALIGNMENT_CONFLICT` and `GRID_MAP_KEY_RESERVED` (warnings).
//!
//! Arrange (the toolbar's Auto-Adjust) is "Normalise grid": rows and columns are renumbered
//! compactly per container, one undo step (`SetDiagramProperty normalise_grid`).
//! Unsupported: line hops
//! (`lineHops`), `curve`, `GRID_ROUTE_NOT_FOUND`, and a palette and inspector that follow the
//! base kind (the trait has no base parameter, so they are the Flowchart ones).
use alp_core::kind::Template;
use alp_core::model::{
    DiagramModel, ElementRef, ModelCommand, ModelError, PropValue, SerializeStyle,
    SpanMap,
};
use alp_core::schema::{Field, FieldType, InspectorSchema, Palette, PaletteSection};
use alp_core::{
    DiagramKind, DiagramTypeId, EditingParadigm, ElementId, GalleryCategory, Geometry,
    LayoutOptions, ParseInput, ParseOutcome, ParseOutput, SceneContext, Since, SyntaxStatus,
    TextMeasurerRef,
};
use alp_graphlike::palette::{
    animation_fields, choices, container_fields, container_item, diagram_section, direction_field,
    edge_fields, edge_items, field, icon_fields, node_fields, section, shape_sections,
};
use alp_layout as lay;
use alp_mermaid_common::config::EffectiveConfig;
use alp_mermaid_common::cst::Cst;
use alp_mermaid_common::{Diagnostic, KindDefaults, Severity, TextEdit};
use alp_render::text::TextMeasurer;
use alp_render::{Color, Prim, Scene, Stroke};
use kurbo::{BezPath, Point, Rect, Size};
use serde_json::Value;
use std::any::Any;
use std::collections::{BTreeSet, HashMap, HashSet};

/// The largest integer Mermaid (JavaScript) represents exactly.
const SAFE_MAX: i64 = 9_007_199_254_740_991;
/// Font size used to measure container titles (the graph-like scene's).
const TITLE_FONT: f64 = 14.0;
/// Font size used to measure edge labels (the graph-like scene's).
const EDGE_FONT: f64 = 14.0;
/// Size given to an element the base layout did not size.
const FALLBACK_SIZE: Size = Size::new(120.0, 40.0);
/// Nominal size of the empty track drawn on each side of a grid.
const GUIDE_TRACK: f64 = 100.0;
/// Cap on the `columns` setting.
const MAX_COLUMNS: u64 = 1000;

/// Horizontal alignment of a cell's content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HAlign {
    Left,
    Center,
    Right,
}

/// Vertical alignment of a cell's content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VAlign {
    Top,
    Center,
    Bottom,
}

impl HAlign {
    fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "left" => Some(Self::Left),
            "center" => Some(Self::Center),
            "right" => Some(Self::Right),
            _ => None,
        }
    }
    /// Share of the free width that goes before the content.
    fn factor(self) -> f64 {
        match self {
            Self::Left => 0.0,
            Self::Center => 0.5,
            Self::Right => 1.0,
        }
    }
}

impl VAlign {
    fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "top" => Some(Self::Top),
            "center" => Some(Self::Center),
            "bottom" => Some(Self::Bottom),
            _ => None,
        }
    }
    /// Share of the free height that goes above the content.
    fn factor(self) -> f64 {
        match self {
            Self::Top => 0.0,
            Self::Center => 0.5,
            Self::Bottom => 1.0,
        }
    }
}

/// The `grid` settings of a document (spec §12.2).
#[derive(Debug, Clone, PartialEq)]
struct GridCfg {
    /// `columns`: 0 means `ceil(sqrt(n))`.
    columns: usize,
    row_gap: f64,
    column_gap: f64,
    cell_gap: f64,
    padding: f64,
    title_gap: f64,
    h_align: HAlign,
    v_align: VAlign,
    corner_radius: f64,
}

impl GridCfg {
    fn read(config: &EffectiveConfig) -> Self {
        let num = |key: &str, default: f64| {
            config
                .get_scoped(&[key])
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0e6)
                .unwrap_or(default)
        };
        let text = |key: &str| config.get_scoped(&[key]).and_then(Value::as_str);
        GridCfg {
            columns: config
                .get_scoped(&["columns"])
                .and_then(Value::as_u64)
                .map_or(0, |c| c.min(MAX_COLUMNS) as usize),
            row_gap: num("rowGap", 50.0),
            column_gap: num("columnGap", 50.0),
            cell_gap: num("cellGap", 20.0),
            padding: num("containerPadding", 20.0),
            title_gap: num("titleGap", 8.0),
            h_align: text("horizontalAlign")
                .and_then(HAlign::parse)
                .unwrap_or(HAlign::Center),
            v_align: text("verticalAlign")
                .and_then(VAlign::parse)
                .unwrap_or(VAlign::Center),
            corner_radius: num("edgeCornerRadius", 5.0),
        }
    }
}

/// A placement coordinate as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Coord {
    /// Not given.
    Unset,
    /// A safe integer.
    Valid(i64),
    /// Given but not a safe integer (`"x"`, `1.5`, `null`).
    Invalid,
}

impl Coord {
    fn from_prop(v: &PropValue) -> Coord {
        match v {
            PropValue::Int(i) if i.unsigned_abs() <= SAFE_MAX.unsigned_abs() => Coord::Valid(*i),
            PropValue::Num(f) if f.fract() == 0.0 && f.abs() <= SAFE_MAX as f64 => {
                Coord::Valid(*f as i64)
            }
            PropValue::None => Coord::Unset,
            _ => Coord::Invalid,
        }
    }

    fn from_json(v: &Value) -> Coord {
        match v.as_i64() {
            Some(i) if i.unsigned_abs() <= SAFE_MAX.unsigned_abs() => Coord::Valid(i),
            _ => Coord::Invalid,
        }
    }

    fn value(self) -> Option<i64> {
        match self {
            Coord::Valid(i) => Some(i),
            _ => None,
        }
    }
}

/// One element's cell request, as input to [`place`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Request {
    row: Option<i64>,
    col: Option<i64>,
}

/// The cell of every request, in the order given (spec §12.2).
///
/// Explicit cells come first; then, each in declaration order, row-only requests (first free
/// column of that row, from 1), column-only requests (first free row, from 1) and finally
/// requests with neither, which scan the cells row-major over `columns` columns (`ceil(sqrt(n))`
/// when `columns` is 0) and take the first free one. Two explicit requests for one cell share it.
fn place(requests: &[Request], columns: usize) -> Vec<(i64, i64)> {
    let n = requests.len();
    let per_row = if columns > 0 {
        columns
    } else {
        (1..=n).find(|k| k * k >= n).unwrap_or(1)
    }
    .max(1);
    let mut out = vec![(0, 0); n];
    let mut taken: HashSet<(i64, i64)> = HashSet::new();
    for (i, r) in requests.iter().enumerate() {
        if let (Some(row), Some(col)) = (r.row, r.col) {
            out[i] = (row, col);
            taken.insert((row, col));
        }
    }
    for (i, r) in requests.iter().enumerate() {
        if let (Some(row), None) = (r.row, r.col) {
            let mut col = 1i64;
            while taken.contains(&(row, col)) {
                col = col.saturating_add(1);
            }
            out[i] = (row, col);
            taken.insert((row, col));
        }
    }
    for (i, r) in requests.iter().enumerate() {
        if let (None, Some(col)) = (r.row, r.col) {
            let mut row = 1i64;
            while taken.contains(&(row, col)) {
                row = row.saturating_add(1);
            }
            out[i] = (row, col);
            taken.insert((row, col));
        }
    }
    let mut k = 0usize;
    for (i, r) in requests.iter().enumerate() {
        if r.row.is_none() && r.col.is_none() {
            loop {
                let cell = ((k / per_row) as i64 + 1, (k % per_row) as i64 + 1);
                k += 1;
                if taken.insert(cell) {
                    out[i] = cell;
                    break;
                }
            }
        }
    }
    out
}

/// The model: the base kind's model, the placement map and the grid settings.
#[derive(Clone)]
struct GridModel {
    base_kind: &'static dyn DiagramKind,
    base: Box<dyn DiagramModel>,
    /// `config.grid.placements`, when it is an object.
    map: Option<Value>,
    cfg: GridCfg,
    /// Where diagnostics without a span of their own point.
    body_start: usize,
}

/// A cell of one container: `(container, row, column)`.
type CellKey = (Option<ElementId>, i64, i64);

/// The placement keys, in inspector order.
const PLACEMENT_KEYS: &[&str] = &["row", "column", "horizontalAlign", "verticalAlign"];

impl GridModel {
    /// For each element, how many earlier non-edge elements share its Mermaid id (the index into
    /// an array of placements for a repeated id).
    fn occurrences(els: &[ElementRef]) -> Vec<usize> {
        let mut seen: HashMap<&str, usize> = HashMap::new();
        els.iter()
            .map(|e| match (&e.mermaid_id, e.ends) {
                (Some(m), None) => {
                    let n = seen.entry(m.as_str()).or_insert(0);
                    *n += 1;
                    *n - 1
                }
                _ => 0,
            })
            .collect()
    }

    /// The map entry of an element: an object, or the `occ`-th object of an array.
    fn map_entry(&self, e: &ElementRef, occ: usize) -> Option<&serde_json::Map<String, Value>> {
        let mid = e.mermaid_id.as_deref()?;
        match self.map.as_ref()?.get(mid)? {
            Value::Array(a) => a.get(occ)?.as_object(),
            other => other.as_object(),
        }
    }

    /// A coordinate: the inline value, then the map's.
    fn coord(&self, e: &ElementRef, occ: usize, key: &str) -> Coord {
        if let Some(v) = self.base.property(e.id, key) {
            match Coord::from_prop(&v) {
                Coord::Unset => {}
                c => return c,
            }
        }
        match self.map_entry(e, occ).and_then(|m| m.get(key)) {
            Some(v) => Coord::from_json(v),
            None => Coord::Unset,
        }
    }

    /// An alignment word: the inline value, then the map's.
    fn align_word(&self, e: &ElementRef, occ: usize, key: &str) -> Option<String> {
        if let Some(PropValue::Str(s)) = self.base.property(e.id, key) {
            return Some(s);
        }
        self.map_entry(e, occ)?
            .get(key)?
            .as_str()
            .map(str::to_owned)
    }

    fn alignment(&self, e: &ElementRef, occ: usize) -> (HAlign, VAlign) {
        let h = self
            .align_word(e, occ, "horizontalAlign")
            .and_then(|s| HAlign::parse(&s))
            .unwrap_or(self.cfg.h_align);
        let v = self
            .align_word(e, occ, "verticalAlign")
            .and_then(|s| VAlign::parse(&s))
            .unwrap_or(self.cfg.v_align);
        (h, v)
    }

    /// True when the base kind can store a placement inline (probed on a copy).
    /// The cell coordinates `cmd` sets when the base kind cannot hold them inline: they go to
    /// `config.grid.placements` instead. `None` for any other command.
    fn map_changes(&self, cmd: &ModelCommand) -> Option<Vec<(ElementId, &'static str, i64)>> {
        let key = |k: &str| PLACEMENT_KEYS[..2].iter().copied().find(|p| *p == k);
        let mut out = Vec::new();
        let mut one = |c: &ModelCommand| -> Option<()> {
            let ModelCommand::SetProperty { ids, key: k, value: PropValue::Int(v) } = c else {
                return None;
            };
            let k = key(k)?;
            out.extend(ids.iter().map(|id| (*id, k, *v)));
            Some(())
        };
        match cmd {
            ModelCommand::Batch(cmds) if !cmds.is_empty() => cmds.iter().try_for_each(&mut one)?,
            c => one(c)?,
        }
        (!self.inline_capable(&self.base.elements())).then_some(out)
    }

    /// "Normalise grid": the batch that renumbers the rows and the columns of every container
    /// compactly (1…n, keeping their order). `None` when nothing changes.
    fn normalise_command(&self) -> Option<ModelCommand> {
        let els = self.base.elements();
        let occs = Self::occurrences(&els);
        let mut cells: Vec<(usize, &'static str, Option<ElementId>, i64)> = Vec::new();
        for (i, e) in els.iter().enumerate().filter(|(_, e)| e.ends.is_none()) {
            for key in ["row", "column"] {
                if let Some(v) = self.coord(e, occs[i], key).value() {
                    cells.push((i, key, e.parent, v));
                }
            }
        }
        let mut cmds = Vec::new();
        for key in ["row", "column"] {
            let mut by_parent: HashMap<Option<ElementId>, Vec<i64>> = HashMap::new();
            for (_, k, p, v) in cells.iter().filter(|c| c.1 == key) {
                let _ = k;
                by_parent.entry(*p).or_default().push(*v);
            }
            for vals in by_parent.values_mut() {
                vals.sort_unstable();
                vals.dedup();
            }
            for (i, _, p, v) in cells.iter().filter(|c| c.1 == key) {
                let rank = by_parent[p].binary_search(v).ok()? as i64 + 1;
                if rank != *v {
                    cmds.push(ModelCommand::SetProperty {
                        ids: vec![els[*i].id],
                        key: key.to_owned(),
                        value: PropValue::Int(rank),
                    });
                }
            }
        }
        match cmds.len() {
            0 => None,
            1 => cmds.pop(),
            _ => Some(ModelCommand::Batch(cmds)),
        }
    }

    /// `SetDiagramProperty normalise_grid` becomes the renumbering batch (or no change).
    fn expand(&self, cmd: &ModelCommand) -> Option<Option<ModelCommand>> {
        matches!(cmd, ModelCommand::SetDiagramProperty { key, .. } if key == "normalise_grid")
            .then(|| self.normalise_command())
    }

    /// Put the coordinates in the map (an object per id).
    fn write_map(&mut self, changes: &[(ElementId, &'static str, i64)]) -> Result<(), ModelError> {
        let els = self.base.elements();
        let mut map = match self.map.take() {
            Some(Value::Object(m)) => m,
            _ => serde_json::Map::new(),
        };
        let mut res = Ok(());
        for (id, key, v) in changes {
            let Some(mid) = els.iter().find(|e| e.id == *id && e.ends.is_none()).and_then(|e| e.mermaid_id.clone()) else {
                res = Err(ModelError::UnknownElement);
                break;
            };
            let entry = map.entry(mid).or_insert_with(|| Value::Object(serde_json::Map::new()));
            let Some(obj) = entry.as_object_mut() else {
                res = Err(ModelError::Invalid("This id has several placements; edit them in Code.".to_owned()));
                break;
            };
            obj.insert((*key).to_owned(), Value::from(*v));
        }
        self.map = Some(Value::Object(map));
        res
    }

    /// The edits that write `changes` into the frontmatter: one scalar per coordinate, so the
    /// rest of the entry (and its flow style) stays.
    fn map_edits(&self, cst: &Cst, changes: &[(ElementId, &'static str, i64)]) -> Option<Vec<TextEdit>> {
        use alp_mermaid_common::preamble::set_frontmatter_value;
        let els = self.base.elements();
        let mut edits: Vec<TextEdit> = Vec::new();
        let mut done: Vec<ElementId> = Vec::new();
        for (id, _, _) in changes {
            // One edit per element: the entry with all its changes, so two coordinates never
            // rewrite the same flow mapping twice.
            if done.contains(id) {
                continue;
            }
            done.push(*id);
            let mid = els.iter().find(|e| e.id == *id && e.ends.is_none())?.mermaid_id.clone()?;
            let mut o = match self.map.as_ref().and_then(|m| m.get(&mid)) {
                Some(Value::Array(_)) => return None,
                Some(Value::Object(m)) => m.clone(),
                _ => serde_json::Map::new(),
            };
            for (_, k2, v2) in changes.iter().filter(|c| c.0 == *id) {
                o.insert((*k2).to_owned(), Value::from(*v2));
            }
            let path = ["config", "grid", "placements", mid.as_str()];
            edits.extend(set_frontmatter_value(&cst.text, &path, Value::Object(o))?);
        }
        edits.sort_by_key(|e| (e.range.start, e.range.end));
        edits.dedup();
        edits.windows(2).all(|w| w[0].range.end <= w[1].range.start).then_some(edits)
    }

    fn inline_capable(&self, els: &[ElementRef]) -> bool {
        let Some(e) = els.iter().find(|e| e.ends.is_none()) else {
            return false;
        };
        let cmd = ModelCommand::SetProperty {
            ids: vec![e.id],
            key: "row".to_owned(),
            value: PropValue::Int(1),
        };
        self.base.clone_box().apply(&cmd).is_ok()
    }
}

impl DiagramModel for GridModel {
    fn kind_id(&self) -> DiagramTypeId {
        DiagramTypeId("grid_layout")
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        self.base.serialize(style)
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        if let Some(expanded) = self.expand(cmd) {
            return expanded.map_or(Ok(()), |c| self.apply(&c));
        }
        match self.map_changes(cmd) {
            Some(changes) => self.write_map(&changes),
            None => self.base.apply(cmd),
        }
    }

    fn elements(&self) -> Vec<ElementRef> {
        self.base.elements()
    }

    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        if !PLACEMENT_KEYS.contains(&key) {
            return self.base.property(id, key);
        }
        if let Some(v) = self.base.property(id, key) {
            return Some(v);
        }
        let els = self.base.elements();
        let occs = Self::occurrences(&els);
        let (i, e) = els.iter().enumerate().find(|(_, e)| e.id == id)?;
        match key {
            "row" | "column" => self.coord(e, occs[i], key).value().map(PropValue::Int),
            _ => self.align_word(e, occs[i], key).map(PropValue::Str),
        }
    }

    fn diagram_property(&self, key: &str) -> Option<PropValue> {
        self.base.diagram_property(key)
    }

    fn validate(&self) -> Vec<Diagnostic> {
        let mut out = self.base.validate();
        let els = self.base.elements();
        let occs = GridModel::occurrences(&els);
        let spans = self.base.source_spans();
        let here = self.body_start..self.body_start;
        if let Some(Value::Object(m)) = &self.map {
            for key in m.keys().filter(|k| k.starts_with("__")) {
                out.push(Diagnostic::new(
                    Severity::Warning,
                    here.clone(),
                    "GRID_MAP_KEY_RESERVED",
                    format!("Mermaid strips placement keys that start with `__` (`{key}`); place this element inline instead."),
                ));
            }
        }
        for (i, e) in els.iter().enumerate().filter(|(_, e)| e.ends.is_none()) {
            for key in ["row", "column"] {
                if self.coord(e, occs[i], key) == Coord::Invalid {
                    out.push(Diagnostic::new(
                        Severity::Warning,
                        spans.spans.get(&e.id).cloned().unwrap_or_else(|| here.clone()),
                        "GRID_INVALID_COORDINATE",
                        format!("`{key}` must be an integer (safe range, zero and negative allowed); the placement is ignored."),
                    ));
                }
            }
        }
        out.extend(self.alignment_conflicts(&els, &occs, spans, &here));
        out
    }

    fn source_spans(&self) -> &SpanMap {
        self.base.source_spans()
    }

    fn remap_ids(&mut self, choose: &mut dyn FnMut(&ElementRef) -> ElementId) {
        self.base.remap_ids(choose);
    }

    fn clone_box(&self) -> Box<dyn DiagramModel> {
        Box::new(self.clone())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl GridModel {
    /// Siblings that share one explicit cell must agree on `verticalAlign`.
    fn alignment_conflicts(
        &self,
        els: &[ElementRef],
        occs: &[usize],
        spans: &SpanMap,
        here: &std::ops::Range<usize>,
    ) -> Vec<Diagnostic> {
        let mut by_cell: HashMap<CellKey, Vec<(usize, VAlign)>> = HashMap::new();
        for (i, e) in els.iter().enumerate().filter(|(_, e)| e.ends.is_none()) {
            let (Some(r), Some(c)) = (
                self.coord(e, occs[i], "row").value(),
                self.coord(e, occs[i], "column").value(),
            ) else {
                continue;
            };
            let v = self.alignment(e, occs[i]).1;
            by_cell.entry((e.parent, r, c)).or_default().push((i, v));
        }
        let mut found: Vec<(usize, Diagnostic)> = Vec::new();
        for ((_, r, c), members) in &by_cell {
            let first = members[0].1;
            if let Some((i, _)) = members.iter().skip(1).find(|(_, v)| *v != first) {
                let span = spans
                    .spans
                    .get(&els[*i].id)
                    .cloned()
                    .unwrap_or_else(|| here.clone());
                found.push((
                    *i,
                    Diagnostic::new(
                        Severity::Warning,
                        span,
                        "GRID_CELL_ALIGNMENT_CONFLICT",
                        format!("Elements stacked in row {r}, column {c} must use the same `verticalAlign`."),
                    ),
                ));
            }
        }
        found.sort_by_key(|(i, _)| *i);
        found.into_iter().map(|(_, d)| d).collect()
    }
}

// ---- layout -----------------------------------------------------------------------------------

/// A track of one axis: its coordinate and its absolute extent.
type Track = (i64, f64, f64);

/// The tracks of one container (the root is `None`).
#[derive(Debug, Clone, Default)]
struct ContainerGrid {
    rows: Vec<Track>,
    cols: Vec<Track>,
}

/// The result of placing every element.
#[derive(Debug, Default)]
struct Computed {
    rects: HashMap<ElementId, Rect>,
    grids: HashMap<Option<ElementId>, ContainerGrid>,
    /// The effective `(row, column)` of every placed element.
    cells: HashMap<ElementId, (i64, i64)>,
}

/// The cells of one container, sized and ready to position.
struct Block {
    rows: Vec<i64>,
    cols: Vec<i64>,
    row_h: Vec<f64>,
    col_w: Vec<f64>,
    /// `(element index, row index, column index)` in declaration order.
    items: Vec<(usize, usize, usize)>,
    /// Space above the cells: padding, title and title gap.
    top: f64,
    content: Size,
}

fn finite(s: Size) -> Size {
    let ok = |v: f64| if v.is_finite() { v.max(0.0) } else { 0.0 };
    Size::new(ok(s.width), ok(s.height))
}

/// Places every non-edge element of `els`. `size_of` gives the size of a leaf; a container with
/// children is sized from them.
fn compute(
    g: &GridModel,
    els: &[ElementRef],
    size_of: &dyn Fn(&ElementRef) -> Size,
    m: &dyn TextMeasurer,
) -> Computed {
    let cfg = &g.cfg;
    let occs = GridModel::occurrences(els);
    let index: HashMap<ElementId, usize> = els.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
    let mut children: HashMap<Option<ElementId>, Vec<usize>> = HashMap::new();
    for (i, e) in els.iter().enumerate().filter(|(_, e)| e.ends.is_none()) {
        let parent = e
            .parent
            .filter(|p| index.get(p).is_some_and(|j| els[*j].ends.is_none()));
        children.entry(parent).or_default().push(i);
    }
    // Containers by depth, so children are sized before their parent (no recursion).
    let depth_of = |mut i: usize| {
        let mut d = 0usize;
        while let Some(p) = els[i].parent.and_then(|p| index.get(&p)) {
            d += 1;
            i = *p;
            if d > els.len() {
                break;
            }
        }
        d
    };
    let mut order: Vec<(usize, Option<ElementId>)> = children
        .keys()
        .map(|k| (k.and_then(|id| index.get(&id)).map_or(0, |i| depth_of(*i) + 1), *k))
        .collect();
    order.sort_by_key(|(d, k)| (std::cmp::Reverse(*d), k.map(|e| e.0)));
    let mut sizes: HashMap<usize, Size> = els
        .iter()
        .enumerate()
        .filter(|(_, e)| e.ends.is_none())
        .map(|(i, e)| (i, finite(size_of(e))))
        .collect();
    let mut blocks: HashMap<Option<ElementId>, Block> = HashMap::new();
    let mut cells: HashMap<ElementId, (i64, i64)> = HashMap::new();
    for (_, key) in &order {
        let list = &children[key];
        let requests: Vec<Request> = list
            .iter()
            .map(|&i| Request {
                row: g.coord(&els[i], occs[i], "row").value(),
                col: g.coord(&els[i], occs[i], "column").value(),
            })
            .collect();
        let placed = place(&requests, cfg.columns);
        let rows: Vec<i64> = placed.iter().map(|c| c.0).collect::<BTreeSet<_>>().into_iter().collect();
        let cols: Vec<i64> = placed.iter().map(|c| c.1).collect::<BTreeSet<_>>().into_iter().collect();
        let mut row_h = vec![0.0f64; rows.len()];
        let mut col_w = vec![0.0f64; cols.len()];
        let mut stacks: HashMap<(usize, usize), (f64, usize)> = HashMap::new();
        let mut items = Vec::new();
        for (&i, cell) in list.iter().zip(&placed) {
            cells.insert(els[i].id, *cell);
            let (Ok(ri), Ok(ci)) = (rows.binary_search(&cell.0), cols.binary_search(&cell.1)) else {
                continue;
            };
            let s = sizes[&i];
            let st = stacks.entry((ri, ci)).or_insert((0.0, 0));
            st.0 += s.height + if st.1 > 0 { cfg.cell_gap } else { 0.0 };
            st.1 += 1;
            col_w[ci] = col_w[ci].max(s.width);
            items.push((i, ri, ci));
        }
        for ((ri, _), (h, _)) in &stacks {
            row_h[*ri] = row_h[*ri].max(*h);
        }
        let span = |v: &[f64], gap: f64| v.iter().sum::<f64>() + gap * v.len().saturating_sub(1) as f64;
        let content = Size::new(span(&col_w, cfg.column_gap), span(&row_h, cfg.row_gap));
        let (top, own) = match key.and_then(|id| index.get(&id).copied()) {
            Some(ci) => {
                let label = &els[ci].label;
                let title = if label.is_empty() {
                    Size::ZERO
                } else {
                    finite(m.measure(label, TITLE_FONT, true))
                };
                let head = if title.height > 0.0 { title.height + cfg.title_gap } else { 0.0 };
                let w = content.width.max(title.width) + 2.0 * cfg.padding;
                let h = head + content.height + 2.0 * cfg.padding;
                (cfg.padding + head, Some((ci, Size::new(w, h))))
            }
            None => (0.0, None),
        };
        if let Some((ci, s)) = own {
            sizes.insert(ci, s);
        }
        blocks.insert(*key, Block { rows, cols, row_h, col_w, items, top, content });
    }
    // Positions, parents before children.
    let mut rects: HashMap<ElementId, Rect> = HashMap::new();
    let mut grids: HashMap<Option<ElementId>, ContainerGrid> = HashMap::new();
    for (_, key) in order.iter().rev() {
        let b = &blocks[key];
        let origin = match key.and_then(|id| rects.get(&id)) {
            Some(r) => Point::new(r.x0 + (r.width() - b.content.width).max(0.0) / 2.0, r.y0 + b.top),
            None if key.is_some() => continue,
            None => Point::ZERO,
        };
        let xs = starts(origin.x, &b.col_w, cfg.column_gap);
        let ys = starts(origin.y, &b.row_h, cfg.row_gap);
        let mut stacks: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for &(i, ri, ci) in &b.items {
            stacks.entry((ri, ci)).or_default().push(i);
        }
        for ((ri, ci), members) in stacks {
            let total: f64 = members.iter().map(|i| sizes[i].height).sum::<f64>()
                + cfg.cell_gap * members.len().saturating_sub(1) as f64;
            let v = g.alignment(&els[members[0]], occs[members[0]]).1;
            let mut y = ys[ri] + (b.row_h[ri] - total) * v.factor();
            for i in members {
                let s = sizes[&i];
                let h = g.alignment(&els[i], occs[i]).0;
                let x = xs[ci] + (b.col_w[ci] - s.width) * h.factor();
                rects.insert(els[i].id, Rect::new(x, y, x + s.width, y + s.height));
                y += s.height + cfg.cell_gap;
            }
        }
        let track = |coords: &[i64], at: &[f64], len: &[f64]| -> Vec<Track> {
            coords.iter().zip(at).zip(len).map(|((c, a), l)| (*c, *a, *a + *l)).collect()
        };
        grids.insert(
            *key,
            ContainerGrid {
                rows: track(&b.rows, &ys, &b.row_h),
                cols: track(&b.cols, &xs, &b.col_w),
            },
        );
    }
    Computed { rects, grids, cells }
}

/// Start of every track: `origin`, then each size and the gap.
fn starts(origin: f64, sizes: &[f64], gap: f64) -> Vec<f64> {
    let mut at = origin;
    sizes
        .iter()
        .map(|s| {
            let start = at;
            at += s + gap;
            start
        })
        .collect()
}

/// The coordinate of the track `v` falls in: the nearest one, or a new one beyond either end.
fn locate(tracks: &[Track], v: f64) -> Option<i64> {
    let (first, last) = (tracks.first()?, tracks.last()?);
    if v < first.1 {
        return Some(first.0.saturating_sub(1));
    }
    if v > last.2 {
        return Some(last.0.saturating_add(1));
    }
    let dist = |t: &Track| {
        if v < t.1 {
            t.1 - v
        } else if v > t.2 {
            v - t.2
        } else {
            0.0
        }
    };
    tracks
        .iter()
        .min_by(|a, b| dist(a).total_cmp(&dist(b)))
        .map(|t| t.0)
}

// ---- routing and guides ---------------------------------------------------------------------

/// Routes every edge orthogonally between the rectangles in `geo` and places the labels.
fn route(g: &GridModel, els: &[ElementRef], geo: &mut Geometry, m: &dyn TextMeasurer) {
    geo.routes.clear();
    geo.label_pos.clear();
    let edges: Vec<&ElementRef> = els.iter().filter(|e| e.ends.is_some()).collect();
    let pairs: Vec<(u64, u64)> = edges
        .iter()
        .filter_map(|e| e.ends.map(|(a, b)| (a.0, b.0)))
        .collect();
    let rects: HashMap<u64, Rect> = els
        .iter()
        .filter(|e| e.ends.is_none())
        .filter_map(|e| geo.rects.get(&e.id).map(|r| (e.id.0, *r)))
        .collect();
    let obstacles: Vec<Rect> = els
        .iter()
        .filter(|e| e.ends.is_none() && !e.is_container)
        .filter_map(|e| geo.rects.get(&e.id).copied())
        .collect();
    let opts = lay::Options {
        edge_corner_radius: g.cfg.corner_radius,
        ..lay::Options::default()
    };
    let routes = lay::route_orthogonal(&pairs, &rects, &obstacles, &opts);
    let sizes: Vec<Option<Size>> = edges
        .iter()
        .map(|e| match g.base.property(e.id, "label") {
            Some(PropValue::Str(s)) if !s.is_empty() => {
                let t = finite(m.measure(&s, EDGE_FONT, false));
                Some(Size::new(t.width + 8.0, t.height + 4.0))
            }
            _ => None,
        })
        .collect();
    let node_rects: Vec<Rect> = obstacles;
    let labels = lay::place_labels(&routes, &sizes, &node_rects);
    for (i, e) in edges.iter().enumerate() {
        match routes.get(i) {
            Some(r) if r.len() >= 2 => {
                geo.routes.insert(e.id, r.clone());
            }
            _ => continue,
        }
        if let Some(Some(p)) = labels.get(i) {
            geo.label_pos.insert(e.id, *p);
        }
    }
}

/// The grid lines: every track boundary of every container, plus one empty track on each side.
fn guides(g: &GridModel, geo: &Geometry, cx: &SceneContext<'_>) -> Vec<Prim> {
    let els = g.base.elements();
    let comp = compute(
        g,
        &els,
        &|e| geo.rects.get(&e.id).map_or(FALLBACK_SIZE, Rect::size),
        cx.measurer,
    );
    let theme = cx.theme();
    let c = theme.cluster_stroke;
    let stroke = Stroke {
        color: Color(c.0, c.1, c.2, c.3 / 3),
        width: 1.0,
        dash: Some((4.0, 4.0)),
    };
    let mut keys: Vec<&Option<ElementId>> = comp.grids.keys().collect();
    keys.sort_by_key(|k| k.map(|e| e.0));
    let mut out = Vec::new();
    for key in keys {
        let grid = &comp.grids[key];
        let (Some(c0), Some(c1), Some(r0), Some(r1)) = (
            grid.cols.first(),
            grid.cols.last(),
            grid.rows.first(),
            grid.rows.last(),
        ) else {
            continue;
        };
        let (gx, gy) = (g.cfg.column_gap, g.cfg.row_gap);
        let bounds = |lo: &Track, hi: &Track, gap: f64| (lo.1 - gap - GUIDE_TRACK, hi.2 + gap + GUIDE_TRACK);
        let (x_lo, x_hi) = bounds(c0, c1, gx);
        let (y_lo, y_hi) = bounds(r0, r1, gy);
        let lines = |tracks: &[Track], gap: f64| -> Vec<f64> {
            let mut v: Vec<f64> = tracks.iter().flat_map(|t| [t.1, t.2]).collect();
            if let (Some(a), Some(b)) = (tracks.first(), tracks.last()) {
                v.extend([a.1 - gap, a.1 - gap - GUIDE_TRACK, b.2 + gap, b.2 + gap + GUIDE_TRACK]);
            }
            v.sort_by(f64::total_cmp);
            v.dedup_by(|a, b| (*a - *b).abs() < 0.5);
            v
        };
        let mut path = BezPath::new();
        for x in lines(&grid.cols, gx) {
            path.move_to(Point::new(x, y_lo));
            path.line_to(Point::new(x, y_hi));
        }
        for y in lines(&grid.rows, gy) {
            path.move_to(Point::new(x_lo, y));
            path.line_to(Point::new(x_hi, y));
        }
        out.push(Prim::Path {
            path,
            fill: None,
            stroke: Some(stroke),
        });
    }
    out
}

// ---- the kind -------------------------------------------------------------------------------

const TEMPLATES: &[Template] = &[
    Template {
        name: "Flowchart grid",
        source: "---\nconfig:\n  layout: grid\n  grid:\n    columnGap: 40\n---\nflowchart TB\n    A[\"Alpha\"]@{ row: 1, column: 1 } --> B[\"Beta\"]@{ row: 1, column: 2 }\n    B --> C[\"Gamma\"]@{ row: 2, column: 2, horizontalAlign: right }\n",
    },
    Template {
        name: "Agentflow grid",
        source: "---\nconfig:\n  layout: grid\n---\nagentflow-beta TB\n    ask[\"User request\"]@{ shape: input, row: 1, column: 1 }\n    plan[\"Plan\"]@{ shape: task, row: 1, column: 2 }\n    search[\"search_docs\"]@{ shape: tool, row: 2, column: 2 }\n    reply[\"Reply\"]@{ shape: action, row: 2, column: 3 }\n    ask --> plan --> search --> reply\n",
    },
];

/// Statement keywords of the graph-like bases, for highlighting.
const KEYWORDS: &[&str] = &[
    "subgraph", "end", "direction", "classDef", "class", "style", "linkStyle", "click", "flow",
    "connector",
];

fn cell_section() -> alp_core::InspectorSection {
    let int = FieldType::Int {
        min: -SAFE_MAX,
        max: SAFE_MAX,
    };
    let fields: Vec<Field> = vec![
        field("row", "Row", int.clone()),
        field("column", "Column", int),
        field(
            "horizontalAlign",
            "Horizontal align",
            choices(&[("left", "Left"), ("center", "Center"), ("right", "Right")]),
        ),
        field(
            "verticalAlign",
            "Vertical align",
            choices(&[("top", "Top"), ("center", "Center"), ("bottom", "Bottom")]),
        ),
    ];
    section("Grid cell", &["node", "subgraph"], fields)
}

/// The Grid Layout diagram type.
struct GridLayout;

impl DiagramKind for GridLayout {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("grid_layout")
    }
    fn display_name(&self) -> &'static str {
        "Grid Layout"
    }
    fn python_target(&self) -> alp_core::PythonTarget {
        alp_core::PythonTarget::Graphviz
    }
    fn category(&self) -> GalleryCategory {
        GalleryCategory::FlowAndProcess
    }
    fn status(&self) -> SyntaxStatus {
        SyntaxStatus::Stable
    }
    fn paradigm(&self) -> EditingParadigm {
        EditingParadigm::FreeGraph
    }
    fn header_keywords(&self) -> &'static [&'static str] {
        &[]
    }
    fn keywords(&self) -> &'static [&'static str] {
        KEYWORDS
    }
    fn synonyms(&self) -> &'static [&'static str] {
        &["grid", "rows", "columns"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "grid",
            theme: "redux-color",
            look: "neo",
            layout: "grid",
        }
    }
    fn since(&self) -> Since {
        Since::new(12, 3, 0)
    }
    fn docs_url(&self) -> &'static str {
        "https://mermaid.js.org/syntax/grid-layout.html"
    }
    fn derived_geometry(&self) -> bool {
        true
    }

    fn parse(&self, input: &ParseInput<'_>) -> ParseOutcome {
        let Some(base) = input.base else {
            return ParseOutcome::Parsed(ParseOutput {
                model: None,
                cst: None,
                diagnostics: vec![Diagnostic::new(
                    Severity::Error,
                    input.body_start..input.body_start,
                    "grid-no-base",
                    "A grid layout needs a base diagram type: start the diagram with a header such as `flowchart TD`.",
                )],
                passthrough: Vec::new(),
            });
        };
        match base.parse(input) {
            ParseOutcome::NotYetImplemented => ParseOutcome::NotYetImplemented,
            ParseOutcome::Parsed(mut out) => {
                let map = input
                    .config
                    .get_scoped(&["placements"])
                    .filter(|v| v.is_object())
                    .cloned();
                out.model = out.model.map(|base_model| {
                    Box::new(GridModel {
                        base_kind: base,
                        base: base_model,
                        map,
                        cfg: GridCfg::read(input.config),
                        body_start: input.body_start,
                    }) as Box<dyn DiagramModel>
                });
                ParseOutcome::Parsed(out)
            }
        }
    }

    fn templates(&self) -> &'static [Template] {
        TEMPLATES
    }

    fn plan_edits(
        &self,
        before: &dyn DiagramModel,
        cst: &Cst,
        cmd: &ModelCommand,
    ) -> Option<Vec<TextEdit>> {
        let g = before.as_any().downcast_ref::<GridModel>()?;
        if let Some(expanded) = g.expand(cmd) {
            return match expanded {
                Some(c) => self.plan_edits(before, cst, &c),
                None => Some(Vec::new()),
            };
        }
        if let Some(changes) = g.map_changes(cmd) {
            return g.map_edits(cst, &changes);
        }
        g.base_kind.plan_edits(&*g.base, cst, cmd)
    }

    fn palette(&self) -> Palette {
        let containers = PaletteSection {
            title: "Containers".to_string(),
            items: vec![container_item(
                "subgraph",
                "Subgraph",
                &["group", "container"],
                "subgraph … end",
                "subgraph",
                vec![("title".to_string(), PropValue::Str("Subgraph".to_string()))],
            )],
        };
        let edges = PaletteSection {
            title: "Edges".to_string(),
            items: edge_items(&[]),
        };
        let mut sections = shape_sections(&[]);
        sections.push(containers);
        sections.push(edges);
        Palette { sections }
    }

    fn icon_scene(&self, icon_shape: &str) -> Option<Scene> {
        alp_graphlike::icon_scene(icon_shape)
    }

    fn inspector_schema(&self) -> InspectorSchema {
        InspectorSchema {
            sections: vec![
                section("Node", &["node"], node_fields()),
                section("Icon and image", &["node"], icon_fields()),
                section("Edge", &["edge"], edge_fields()),
                section("Animation", &["edge"], animation_fields()),
                section("Subgraph", &["subgraph"], container_fields()),
                cell_section(),
                diagram_section("Grid Layout", vec![direction_field()]),
            ],
        }
    }

    fn auto_layout(&self, model: &dyn DiagramModel, opts: &LayoutOptions<'_>) -> Geometry {
        let Some(g) = model.as_any().downcast_ref::<GridModel>() else {
            return Geometry::default();
        };
        // The base kind sizes the elements; the grid decides where they go.
        let empty = Geometry::default();
        let base_opts = LayoutOptions {
            measurer: opts.measurer,
            node_spacing: opts.node_spacing,
            rank_spacing: opts.rank_spacing,
            fixed: &empty,
            place: &[],
        };
        let sized = g.base_kind.auto_layout(&*g.base, &base_opts);
        let els = g.base.elements();
        let comp = compute(
            g,
            &els,
            &|e| sized.rects.get(&e.id).map_or(FALLBACK_SIZE, Rect::size),
            opts.measurer,
        );
        let mut geo = Geometry {
            rects: comp.rects,
            ..Geometry::default()
        };
        route(g, &els, &mut geo, opts.measurer);
        geo
    }

    fn reroute(
        &self,
        model: &dyn DiagramModel,
        geometry: &mut Geometry,
        measurer: TextMeasurerRef<'_>,
    ) {
        if let Some(g) = model.as_any().downcast_ref::<GridModel>() {
            let els = g.base.elements();
            route(g, &els, geometry, measurer);
        }
    }

    fn placement_command(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        moved: &[(ElementId, Rect)],
        measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        let g = model.as_any().downcast_ref::<GridModel>()?;
        let els = g.base.elements();
        let comp = compute(
            g,
            &els,
            &|e| geometry.rects.get(&e.id).map_or(FALLBACK_SIZE, Rect::size),
            measurer,
        );
        let by_id: HashMap<ElementId, &ElementRef> = els.iter().map(|e| (e.id, e)).collect();
        let moved_ids: HashSet<ElementId> = moved.iter().map(|(id, _)| *id).collect();
        // A container carries its descendants: only the outermost moved element places itself.
        let carried = |e: &ElementRef| {
            let mut cur = e.parent;
            for _ in 0..els.len() {
                match cur {
                    Some(p) if moved_ids.contains(&p) => return true,
                    Some(p) => cur = by_id.get(&p).and_then(|x| x.parent),
                    None => break,
                }
            }
            false
        };
        let mut cmds = Vec::new();
        for (id, rect) in moved {
            let Some(e) = by_id.get(id).filter(|e| e.ends.is_none() && !carried(e)) else {
                continue;
            };
            let parent = e.parent.filter(|p| by_id.contains_key(p));
            let Some(grid) = comp.grids.get(&parent) else {
                continue;
            };
            let at = rect.center();
            let (Some(row), Some(col)) = (locate(&grid.rows, at.y), locate(&grid.cols, at.x))
            else {
                continue;
            };
            if row.abs() > SAFE_MAX || col.abs() > SAFE_MAX || comp.cells.get(id) == Some(&(row, col)) {
                continue;
            }
            let inline = |key: &str| match g.property(*id, key) {
                Some(PropValue::Int(v)) => Some(v),
                _ => None,
            };
            for (key, value, current) in [("row", row, inline("row")), ("column", col, inline("column"))] {
                if current != Some(value) {
                    cmds.push(ModelCommand::SetProperty {
                        ids: vec![*id],
                        key: key.to_owned(),
                        value: PropValue::Int(value),
                    });
                }
            }
        }
        let cmd = match cmds.len() {
            0 => return None,
            1 => cmds.remove(0),
            _ => ModelCommand::Batch(cmds),
        };
        // A base without inline placement (or a refusal) leaves the drag a snap-back.
        model.clone_box().apply(&cmd).ok()?;
        Some(cmd)
    }

    fn build_scene(
        &self,
        model: &dyn DiagramModel,
        geometry: &Geometry,
        cx: &SceneContext<'_>,
    ) -> Scene {
        let Some(g) = model.as_any().downcast_ref::<GridModel>() else {
            return Scene::new();
        };
        let mut scene = Scene::new();
        if cx.lod == alp_render::Lod::Full {
            for p in guides(g, geometry, cx) {
                scene.push(p);
            }
        }
        for p in g.base_kind.build_scene(&*g.base, geometry, cx).prims {
            scene.push(p);
        }
        scene
    }
}

/// Registry entry for this type (see `register_kinds!` in `registry.rs`).
pub const KIND: &dyn DiagramKind = &GridLayout;

#[cfg(test)]
mod tests {
    use super::*;
    use alp_mermaid_common::config::ConfigSources;
    use alp_mermaid_common::preamble::parse_preamble;
    use alp_render::text::ApproxMeasurer;

    struct Doc {
        model: Box<dyn DiagramModel>,
        cst: Cst,
        diags: Vec<Diagnostic>,
        geo: Geometry,
    }

    fn doc(src: &str) -> Doc {
        let pre = parse_preamble(src);
        let fm = pre
            .frontmatter
            .as_ref()
            .map_or(Value::Null, |f| f.config.clone());
        let cfg = EffectiveConfig::resolve(
            ConfigSources {
                frontmatter: &fm,
                directives: &pre.directive_config,
                site: &Value::Null,
            },
            &KIND.defaults(),
        );
        let base = crate::registry::registry()
            .all()
            .iter()
            .copied()
            .find(|k| k.detect(&src[pre.body_start..]));
        let input = ParseInput {
            src,
            body_start: pre.body_start,
            preamble: &pre,
            config: &cfg,
            base,
        };
        let ParseOutcome::Parsed(out) = KIND.parse(&input) else {
            panic!("grid layout has a parser");
        };
        let model = out.model.expect("model");
        let empty = Geometry::default();
        let geo = KIND.auto_layout(
            &*model,
            &LayoutOptions {
                measurer: &ApproxMeasurer,
                node_spacing: 50.0,
                rank_spacing: 50.0,
                fixed: &empty,
                place: &[],
            },
        );
        let mut diags = out.diagnostics;
        diags.extend(model.validate());
        Doc {
            model,
            cst: out.cst.expect("cst"),
            diags,
            geo,
        }
    }

    fn corpus(name: &str) -> String {
        alp_testkit::corpus::list("grid_layout")
            .into_iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("corpus file {name}"))
            .text
    }

    impl Doc {
        fn id(&self, name: &str) -> ElementId {
            self.model
                .elements()
                .iter()
                .find(|e| e.mermaid_id.as_deref() == Some(name))
                .unwrap_or_else(|| panic!("element {name}"))
                .id
        }
        fn rect(&self, name: &str) -> Rect {
            self.geo.rects[&self.id(name)]
        }
        fn codes(&self) -> Vec<&'static str> {
            self.diags.iter().map(|d| d.code).collect()
        }
    }

    fn req(row: Option<i64>, col: Option<i64>) -> Request {
        Request { row, col }
    }

    #[test]
    fn the_placement_table() {
        let none = req(None, None);
        // Neither: row-major with ceil(sqrt(n)) columns, or `columns`.
        assert_eq!(
            place(&[none; 5], 0),
            [(1, 1), (1, 2), (1, 3), (2, 1), (2, 2)]
        );
        assert_eq!(place(&[none; 3], 2), [(1, 1), (1, 2), (2, 1)]);
        assert_eq!(place(&[none; 1], 0), [(1, 1)]);
        assert!(place(&[], 0).is_empty());
        // Explicit cells first, so an unplaced element goes around them.
        assert_eq!(
            place(&[none, req(Some(1), Some(1))], 0),
            [(1, 2), (1, 1)]
        );
        // Row-only: first free column; column-only: first free row.
        assert_eq!(
            place(
                &[req(Some(1), Some(1)), req(Some(1), None), req(Some(1), None)],
                0
            ),
            [(1, 1), (1, 2), (1, 3)]
        );
        assert_eq!(
            place(&[req(Some(1), Some(2)), req(None, Some(2))], 0),
            [(1, 2), (2, 2)]
        );
        // Zero and negative coordinates are ordinary; two explicit requests share a cell.
        assert_eq!(
            place(&[req(Some(0), Some(-3)), req(Some(0), Some(-3))], 0),
            [(0, -3), (0, -3)]
        );
    }

    #[test]
    fn the_spec_example_is_placed_in_its_cells() {
        let d = doc(&corpus("x-spec-example.mmd"));
        assert!(d.codes().is_empty(), "{:?}", d.diags);
        let (a, b, c) = (d.rect("A"), d.rect("B"), d.rect("C"));
        let col2 = b.x0.min(c.x0);
        assert!((col2 - a.x1 - 40.0).abs() < 1e-6, "columnGap 40: {a:?} {b:?} {c:?}");
        assert!(c.y0 > b.y1, "row 2 is below row 1");
        assert!(c.x1 >= b.x1 - 1e-6, "C is right-aligned in column 2");
        assert!(d.geo.routes.len() == 2, "both edges are routed");
        for r in d.geo.routes.values() {
            assert!(r.windows(2).all(|w| w[0].x == w[1].x || w[0].y == w[1].y));
        }
    }

    #[test]
    fn inline_placement_wins_over_the_map() {
        let d = doc(&corpus("x-map-and-inline.mmd"));
        let c = d.id("C");
        assert_eq!(d.model.property(c, "column"), Some(PropValue::Int(3)));
        assert_eq!(d.model.property(c, "row"), Some(PropValue::Int(2)));
        let b = d.id("B");
        assert_eq!(d.model.property(b, "column"), Some(PropValue::Int(2)));
        // A and B share a row; C is below, in the third column.
        assert!((d.rect("A").y0 - d.rect("B").y0).abs() < 1e-6);
        assert!(d.rect("C").y0 > d.rect("A").y1);
        assert!(d.rect("C").x0 > d.rect("B").x1);
    }

    #[test]
    fn sparse_coordinates_collapse_to_adjacent_tracks() {
        let d = doc(&corpus("x-sparse-collapse.mmd"));
        let (top, far, side) = (d.rect("Top"), d.rect("Far"), d.rect("Side"));
        assert!((far.y0 - top.y1 - 50.0).abs() < 1e-6, "row 100 follows row 1");
        assert!((side.x0 - top.x1 - 50.0).abs() < 1e-6, "column 50 follows column 1");
    }

    #[test]
    fn zero_and_negative_coordinates_order_the_tracks() {
        let d = doc(&corpus("x-zero-negative.mmd"));
        // Columns -2, 0, 1; rows -1, 0, 1.
        assert!(d.rect("C").x0 < d.rect("A").x0 && d.rect("A").x0 < d.rect("B").x0);
        assert!(d.rect("C").y0 < d.rect("A").y0 && d.rect("A").y0 < d.rect("D").y0);
    }

    #[test]
    fn siblings_in_one_cell_stack_in_declaration_order() {
        let d = doc(&corpus("x-stacking.mmd"));
        let (a, b, c) = (d.rect("A"), d.rect("B"), d.rect("C"));
        assert!(a.y1 < b.y0 && b.y1 < c.y0);
        assert!((b.y0 - a.y1 - 12.0).abs() < 1e-6, "cellGap 12");
        assert!(d.rect("D").x0 > a.x1);
    }

    #[test]
    fn row_only_and_column_only_requests_find_a_free_cell() {
        let d = doc(&corpus("x-row-only-column-only.mmd"));
        let at = |n: &str| (d.rect(n).x0, d.rect(n).y0);
        // A is (1,1); B and C fill row 1 to the right.
        assert!(at("B").0 > at("A").0 && at("C").0 > at("B").0);
        assert!((at("B").1 - at("A").1).abs() < 1e-6);
        // D and E use column 1 below A.
        assert!(at("D").1 > at("A").1 && at("E").1 > at("D").1);
    }

    #[test]
    fn a_subgraph_has_its_own_local_grid() {
        let d = doc(&corpus("x-nested-subgraph.mmd"));
        let g = d.rect("group");
        for n in ["in1", "in2", "in3"] {
            let r = d.rect(n);
            assert!(g.contains(Point::new(r.x0, r.y0)) && g.contains(Point::new(r.x1, r.y1)));
            assert!(r.x0 >= g.x0 + 20.0 - 1e-6, "padding");
        }
        // Local row 1 of the group is above its row 2, whatever the outer grid says.
        assert!(d.rect("in1").y1 < d.rect("in2").y0);
        // The outer grid: Outside, Beside and the group are one row of three columns.
        assert!(d.rect("out1").x1 < d.rect("out2").x0 && d.rect("out2").x1 < g.x0);
    }

    #[test]
    fn a_state_base_is_drawn_from_the_map_and_a_drag_writes_the_map() {
        let src = corpus("x-state-base-map.mmd");
        let d = doc(&src);
        let (idle, running, done) = (d.rect("Idle"), d.rect("Running"), d.rect("Done"));
        assert!(running.x0 > idle.x1, "Running is in column 2");
        assert!(done.y0 > running.y1, "Done is in row 2");
        assert!(!d.codes().contains(&"GRID_PLACEMENT_READ_ONLY"));
        // Drop Idle two columns to the right: only `column` of its map entry changes.
        let moved = [(d.id("Idle"), idle + kurbo::Vec2::new(400.0, 0.0))];
        let cmd = KIND
            .placement_command(&*d.model, &d.geo, &moved, &ApproxMeasurer)
            .expect("a command");
        let edits = KIND.plan_edits(&*d.model, &d.cst, &cmd).expect("a plan");
        let mut out = src.clone();
        for e in edits.iter().rev() {
            out.replace_range(e.range.clone(), &e.new_text);
        }
        assert!(out.contains("row: 1\n        column: 4"), "{out}");
        assert!(out.contains("Running: { row: 1, column: 2 }") && out.contains("Done: { row: 2, column: 2 }"), "{out}");
        // The edited text and the edited model agree.
        let mut model = d.model.clone_box();
        model.apply(&cmd).unwrap();
        let again = doc(&out);
        let (a, b) = (again.rect("Idle"), again.rect("Running"));
        assert!(a.x0 > b.x1, "Idle is now right of Running: {a:?} {b:?}");
    }

    #[test]
    fn an_agentflow_base_places_inline() {
        let d = doc(&corpus("x-agentflow-base.mmd"));
        assert!(!d.codes().contains(&"GRID_PLACEMENT_READ_ONLY"));
        assert!(d.rect("plan").x0 > d.rect("ask").x1);
        assert!(d.rect("search").y0 > d.rect("plan").y1);
    }

    #[test]
    fn a_drag_becomes_one_inline_edit() {
        let src = corpus("x-spec-example.mmd");
        let d = doc(&src);
        let b = d.id("B");
        let r = d.rect("B");
        // Drop B beyond the last column: column 3, the row stays explicit.
        let far = d.geo.bounds().unwrap().x1 + 80.0;
        let moved = [(b, r + kurbo::Vec2::new(far - r.center().x, 0.0))];
        let cmd = KIND
            .placement_command(&*d.model, &d.geo, &moved, &ApproxMeasurer)
            .expect("a command");
        assert_eq!(
            cmd,
            ModelCommand::SetProperty {
                ids: vec![b],
                key: "column".into(),
                value: PropValue::Int(3),
            }
        );
        let edits = KIND.plan_edits(&*d.model, &d.cst, &cmd).expect("a plan");
        let mut out = src.clone();
        for e in edits.iter().rev() {
            out.replace_range(e.range.clone(), &e.new_text);
        }
        let (before, after): (Vec<_>, Vec<_>) = (src.lines().collect(), out.lines().collect());
        assert_eq!(before.len(), after.len());
        let changed = before.iter().zip(&after).filter(|(x, y)| x != y).count();
        assert_eq!(changed, 1, "{out}");
        assert!(out.contains("B[\"Beta\"]@{ row: 1, column: 3 }"), "{out}");
    }

    #[test]
    fn dropping_in_the_same_cell_changes_nothing() {
        let d = doc(&corpus("x-spec-example.mmd"));
        let b = d.id("B");
        let r = d.rect("B") + kurbo::Vec2::new(3.0, 2.0);
        assert_eq!(
            KIND.placement_command(&*d.model, &d.geo, &[(b, r)], &ApproxMeasurer),
            None
        );
    }

    #[test]
    fn a_container_drag_does_not_place_its_children() {
        let d = doc(&corpus("x-nested-subgraph.mmd"));
        let g = d.id("group");
        let shift = kurbo::Vec2::new(900.0, 0.0);
        let mut moved = vec![(g, d.rect("group") + shift)];
        for n in ["in1", "in2", "in3"] {
            moved.push((d.id(n), d.rect(n) + shift));
        }
        let cmd = KIND
            .placement_command(&*d.model, &d.geo, &moved, &ApproxMeasurer)
            .expect("a command");
        match cmd {
            ModelCommand::SetProperty { ids, key, .. } => {
                assert_eq!(ids, vec![g]);
                assert_eq!(key, "column");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn diagnostics() {
        let d = doc(&corpus("x-bad-coordinate.mmd"));
        let bad = d
            .diags
            .iter()
            .filter(|x| x.code == "GRID_INVALID_COORDINATE")
            .count();
        assert_eq!(bad, 2, "a string row and a fractional row: {:?}", d.diags);
        assert!(d.diags.iter().all(|x| x.severity != Severity::Error));
        let conflict = doc(
            "---\nconfig:\n  layout: grid\n---\nflowchart TD\n    A@{ row: 1, column: 1, verticalAlign: top }\n    B@{ row: 1, column: 1, verticalAlign: bottom }\n",
        );
        assert!(conflict.codes().contains(&"GRID_CELL_ALIGNMENT_CONFLICT"));
        let reserved = doc(
            "---\nconfig:\n  layout: grid\n  grid:\n    placements:\n      __x: { row: 1, column: 1 }\n---\nflowchart TD\n    A\n",
        );
        assert!(reserved.codes().contains(&"GRID_MAP_KEY_RESERVED"));
        let none = doc(&corpus("x-spec-example.mmd"));
        assert!(none.codes().is_empty());
    }

    #[test]
    fn a_document_without_a_base_is_an_error() {
        let pre = parse_preamble("---\nconfig:\n  layout: grid\n---\nflowchart TD\n");
        let cfg = EffectiveConfig::resolve(
            ConfigSources {
                frontmatter: &Value::Null,
                directives: &Value::Null,
                site: &Value::Null,
            },
            &KIND.defaults(),
        );
        let input = ParseInput {
            src: "flowchart TD\n",
            body_start: pre.body_start,
            preamble: &pre,
            config: &cfg,
            base: None,
        };
        let ParseOutcome::Parsed(out) = KIND.parse(&input) else {
            panic!("parsed");
        };
        assert!(out.model.is_none());
        assert_eq!(out.diagnostics[0].severity, Severity::Error);
    }

    #[test]
    fn templates_parse_without_errors() {
        for t in KIND.templates() {
            let d = doc(t.source);
            assert!(
                d.diags.iter().all(|x| x.severity != Severity::Error),
                "{}: {:?}",
                t.name,
                d.diags
            );
            assert!(!d.geo.rects.is_empty(), "{}", t.name);
        }
    }

    #[test]
    fn the_scene_has_guides_under_the_base_scene() {
        let d = doc(&corpus("x-spec-example.mmd"));
        let cfg = EffectiveConfig::resolve(
            ConfigSources {
                frontmatter: &Value::Null,
                directives: &Value::Null,
                site: &Value::Null,
            },
            &KIND.defaults(),
        );
        let preview = HashMap::new();
        let cx = SceneContext {
 styles: alp_core::no_styles(),
            lod: alp_render::Lod::Full,
            visible: None,
            preview: &preview,
            measurer: &ApproxMeasurer,
            config: &cfg,
        };
        let scene = KIND.build_scene(&*d.model, &d.geo, &cx);
        let Some(Prim::Path { stroke: Some(s), .. }) = scene.prims.first() else {
            panic!("the guides come first");
        };
        assert!(s.dash.is_some());
        let far = alp_render::Lod::Plain;
        let cx2 = SceneContext {
 styles: alp_core::no_styles(), lod: far, ..cx };
        assert!(KIND.build_scene(&*d.model, &d.geo, &cx2).len() < scene.len());
    }

    /// The placement of every corpus document, kept in `grid_layout/snapshots/corpus_summary.txt`
    /// (the crate has no `insta` dependency). Review the diff after a change; regenerate with
    /// `ALPANA_UPDATE_SNAPSHOTS=1 cargo test -p alp-diagrams grid_layout::`.
    #[test]
    fn corpus_placement_snapshot() {
        let mut out = String::new();
        let invalid = alp_testkit::corpus::invalid("grid_layout");
        for f in alp_testkit::corpus::list("grid_layout")
            .into_iter()
            .filter(|f| !invalid.iter().any(|(n, _)| *n == f.name))
        {
            let d = doc(&f.text);
            let mut codes = d.codes();
            codes.sort_unstable();
            out.push_str(&format!("== {} {codes:?}\n", f.name));
            let g = d.model.as_any().downcast_ref::<GridModel>().expect("grid");
            let els = g.base.elements();
            let comp = compute(
                g,
                &els,
                &|e| d.geo.rects.get(&e.id).map_or(FALLBACK_SIZE, Rect::size),
                &ApproxMeasurer,
            );
            for e in els.iter().filter(|e| e.ends.is_none()) {
                let name = e.mermaid_id.clone().unwrap_or_else(|| e.layout_key.clone());
                let cell = comp.cells.get(&e.id).copied().unwrap_or_default();
                let r = d.geo.rects[&e.id];
                out.push_str(&format!(
                    "  {name} cell=({}, {}) rect=({:.0}, {:.0}, {:.0}, {:.0})\n",
                    cell.0, cell.1, r.x0, r.y0, r.x1, r.y1
                ));
            }
        }
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/grid_layout/snapshots/corpus_summary.txt"
        );
        if std::env::var_os("ALPANA_UPDATE_SNAPSHOTS").is_some() {
            std::fs::create_dir_all(std::path::Path::new(path).parent().unwrap()).unwrap();
            std::fs::write(path, &out).unwrap();
        }
        let want = std::fs::read_to_string(path)
            .expect("run with ALPANA_UPDATE_SNAPSHOTS=1 to create the snapshot");
        assert!(
            want == out,
            "the corpus placement changed; review it, then regenerate the snapshot\n{out}"
        );
    }

    #[test]
    fn hostile_input_never_panics() {
        for src in [
            "---\nconfig:\n  layout: grid\n  grid:\n    columns: 999999999999\n    rowGap: -5\n    placements: 7\n---\nflowchart TD\n    A@{ row: 9007199254740993, column: -9007199254740992 }\n    A --> A\n",
            "---\nconfig:\n  layout: grid\n  grid:\n    placements:\n      A: [1, null, { row: 1e30 }]\n---\nflowchart TD\n    A\n    A --> B\n",
            "---\nconfig:\n  layout: grid\n---\nflowchart TD\n    subgraph s\n    subgraph t\n    s --> t\n",
        ] {
            let d = doc(src);
            assert!(d.geo.rects.values().all(|r| r.x0.is_finite() && r.y1.is_finite()));
        }
    }
}
