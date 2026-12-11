//! A complete toy diagram type for testing the document engine without a real parser.
//!
//! ```text
//! toy
//! %% comment
//! node a "Label"
//! edge a b
//! ```
//!
//! Elements are `node` (id, optional label) and `edge` (from, to). The canonical form lists
//! nodes, then edges, one per line, indented by four spaces.

#![allow(dead_code)]

use alp_core::kind::{
    DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory, ParseInput, ParseOutcome,
    ParseOutput, Since, SyntaxStatus,
};
use alp_core::layout::{DragAxis, ElementBehaviour, ResizeEdges};
use alp_core::{
    DiagramModel, ElementId, ElementKind, ElementRef, Geometry, LayoutOptions, ModelCommand,
    ModelError, PropValue, SerializeStyle, SpanMap, TextMeasurerRef,
};
use alp_mermaid_common::cst::{Cst, CstBuilder, NodeId, NodeKind, TokKind};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::{Diagnostic, KindDefaults, Severity, TextEdit};
use alp_sync::{FixedKind, KindResolver};
use kurbo::{Point, Rect};
use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub mod kinds;

pub const HEADER: NodeKind = NodeKind(1);
pub const NODE: NodeKind = NodeKind(2);
pub const EDGE: NodeKind = NodeKind(3);

/// How the toy kind behaves.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Correct minimal edits.
    Good,
    /// `plan_edits` is wrong for `AddElement` (writes the wrong label).
    BadPlan,
    /// `plan_edits` always returns `None`.
    NoPlan,
}

pub struct ToyKind {
    pub mode: Mode,
    /// A finished move also relabels the first moved node to `"Moved"` (`placement_command`).
    pub placement: bool,
    /// Geometry is computed from the model (`derived_geometry`).
    pub derived: bool,
    /// A structured kind: `slot_command`, `slot_indicator`, directional `element_behaviour`,
    /// edge rows in `Geometry::rects`, and refusals from `placement_command`.
    pub slots: bool,
}

pub static TOY: ToyKind = ToyKind {
    mode: Mode::Good,
    placement: false,
    derived: false,
    slots: false,
};
pub static BAD_TOY: ToyKind = ToyKind {
    mode: Mode::BadPlan,
    placement: false,
    derived: false,
    slots: false,
};
pub static NOPLAN_TOY: ToyKind = ToyKind {
    mode: Mode::NoPlan,
    placement: false,
    derived: false,
    slots: false,
};
/// A kind with a placement command and sidecar geometry.
pub static PLACE_TOY: ToyKind = ToyKind {
    mode: Mode::Good,
    placement: true,
    derived: false,
    slots: false,
};
/// A kind with derived geometry and no placement command.
pub static DERIVED_TOY: ToyKind = ToyKind {
    mode: Mode::Good,
    placement: false,
    derived: true,
    slots: false,
};
/// A kind with derived geometry and a placement command.
pub static DERIVED_PLACE_TOY: ToyKind = ToyKind {
    mode: Mode::Good,
    placement: true,
    derived: true,
    slots: false,
};

/// A structured kind: derived geometry, slot commands and directional behaviour.
pub static SLOT_TOY: ToyKind = ToyKind {
    mode: Mode::Good,
    placement: true,
    derived: true,
    slots: true,
};
/// The same slot hooks on a kind with sidecar geometry: `slot_command` must not run for it.
pub static SLOT_FREE_TOY: ToyKind = ToyKind {
    mode: Mode::Good,
    placement: true,
    derived: false,
    slots: true,
};

/// The command `SLOT_TOY` makes of a drop at `at`: the label records the column.
pub fn slot_label(label: &str, at: Point) -> String {
    format!("{label}@{}", (at.x / CELL_W).floor() as i64)
}

/// A command the toy model refuses with the reason `no property <key>`.
fn refused(key: &str) -> ModelCommand {
    ModelCommand::SetProperty {
        ids: Vec::new(),
        key: key.to_owned(),
        value: PropValue::None,
    }
}

pub fn resolver() -> Arc<dyn KindResolver> {
    Arc::new(FixedKind(&TOY))
}

pub fn resolver_for(kind: &'static ToyKind) -> Arc<dyn KindResolver> {
    Arc::new(FixedKind(kind))
}

// ---- model ----------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub enum Item {
    Node {
        id: ElementId,
        name: String,
        label: String,
        stmt: Option<NodeId>,
    },
    Edge {
        id: ElementId,
        from: String,
        to: String,
        stmt: Option<NodeId>,
    },
}

impl Item {
    fn id(&self) -> ElementId {
        match self {
            Item::Node { id, .. } | Item::Edge { id, .. } => *id,
        }
    }
    fn set_id(&mut self, new: ElementId) {
        match self {
            Item::Node { id, .. } | Item::Edge { id, .. } => *id = new,
        }
    }
    fn stmt(&self) -> Option<NodeId> {
        match self {
            Item::Node { stmt, .. } | Item::Edge { stmt, .. } => *stmt,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ToyModel {
    pub items: Vec<Item>,
    pub spans: SpanMap,
    pub next: u64,
}

fn valid_ident(s: &str) -> bool {
    !s.is_empty()
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !matches!(s, "node" | "edge" | "toy")
}

fn clean_label(s: &str) -> String {
    s.replace('"', "'").replace(['\n', '\r'], " ")
}

impl ToyModel {
    fn node_names(&self) -> HashSet<&str> {
        self.items
            .iter()
            .filter_map(|i| match i {
                Item::Node { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect()
    }

    fn free_id(&self) -> String {
        let names = self.node_names();
        (1..)
            .map(|k| format!("n{k}"))
            .find(|n| !names.contains(n.as_str()))
            .unwrap_or_default()
    }

    fn fresh(&mut self) -> ElementId {
        self.next += 1;
        ElementId(self.next)
    }

    fn name_of(&self, id: ElementId) -> Option<&str> {
        self.items.iter().find_map(|i| match i {
            Item::Node { id: x, name, .. } if *x == id => Some(name.as_str()),
            _ => None,
        })
    }

    fn apply_inner(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        match cmd {
            ModelCommand::AddElement {
                kind,
                id_hint,
                props,
                parent,
            } => {
                if kind.0 != "node" || parent.is_some() {
                    return Err(ModelError::Unsupported);
                }
                let names = self.node_names();
                let name = match id_hint {
                    Some(h) if valid_ident(h) && !names.contains(h.as_str()) => h.clone(),
                    _ => self.free_id(),
                };
                let label = props
                    .iter()
                    .find(|(k, _)| k == "label")
                    .and_then(|(_, v)| v.as_str())
                    .map_or_else(|| name.clone(), clean_label);
                let id = self.fresh();
                self.items.push(Item::Node {
                    id,
                    name,
                    label,
                    stmt: None,
                });
                Ok(())
            }
            ModelCommand::RemoveElements { ids, .. } => {
                let mut gone_names = HashSet::new();
                for id in ids {
                    match self.items.iter().find(|i| i.id() == *id) {
                        None => return Err(ModelError::UnknownElement),
                        Some(Item::Node { name, .. }) => {
                            gone_names.insert(name.clone());
                        }
                        Some(_) => {}
                    }
                }
                let ids: HashSet<_> = ids.iter().copied().collect();
                self.items.retain(|i| match i {
                    Item::Node { id, .. } => !ids.contains(id),
                    Item::Edge { id, from, to, .. } => {
                        !ids.contains(id) && !gone_names.contains(from) && !gone_names.contains(to)
                    }
                });
                Ok(())
            }
            ModelCommand::SetProperty { ids, key, value } => {
                if key != "label" {
                    return Err(ModelError::Invalid(format!("no property {key}")));
                }
                for id in ids {
                    let Some(item) = self.items.iter_mut().find(|i| i.id() == *id) else {
                        return Err(ModelError::UnknownElement);
                    };
                    match item {
                        Item::Node { name, label, .. } => {
                            *label = match value {
                                PropValue::Str(s) => clean_label(s),
                                PropValue::None => name.clone(),
                                _ => return Err(ModelError::Invalid("label is text".into())),
                            }
                        }
                        Item::Edge { .. } => {
                            return Err(ModelError::Invalid("edges have no label".into()))
                        }
                    }
                }
                Ok(())
            }
            ModelCommand::Connect { from, to, .. } => {
                let a = self
                    .name_of(*from)
                    .ok_or(ModelError::UnknownElement)?
                    .to_owned();
                let b = self
                    .name_of(*to)
                    .ok_or(ModelError::UnknownElement)?
                    .to_owned();
                let id = self.fresh();
                self.items.push(Item::Edge {
                    id,
                    from: a,
                    to: b,
                    stmt: None,
                });
                Ok(())
            }
            ModelCommand::Batch(cmds) => {
                for c in cmds {
                    self.apply_inner(c)?;
                }
                Ok(())
            }
            _ => Err(ModelError::Unsupported),
        }
    }
}

impl DiagramModel for ToyModel {
    fn kind_id(&self) -> DiagramTypeId {
        DiagramTypeId("toy")
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        let pad = " ".repeat(style.indent);
        let mut out = String::from("toy\n");
        for i in &self.items {
            if let Item::Node { name, label, .. } = i {
                out.push_str(&format!("{pad}node {name} \"{label}\"\n"));
            }
        }
        for i in &self.items {
            if let Item::Edge { from, to, .. } = i {
                out.push_str(&format!("{pad}edge {from} {to}\n"));
            }
        }
        out
    }

    fn apply(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        let mut m = self.clone();
        m.apply_inner(cmd)?;
        *self = m;
        Ok(())
    }

    fn elements(&self) -> Vec<ElementRef> {
        let by_name: HashMap<&str, ElementId> = self
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Node { id, name, .. } => Some((name.as_str(), *id)),
                _ => None,
            })
            .collect();
        let (mut nodes, mut edges) = (0u32, 0u32);
        let mut parallel: HashMap<(&str, &str), usize> = HashMap::new();
        let mut out = Vec::with_capacity(self.items.len());
        for i in &self.items {
            match i {
                Item::Node {
                    id, name, label, ..
                } => {
                    out.push(ElementRef {
                        id: *id,
                        kind: ElementKind::new("node"),
                        mermaid_id: Some(name.clone()),
                        label: label.clone(),
                        parent: None,
                        ends: None,
                        layout_key: name.clone(),
                        ordinal: nodes,
                        is_container: false,
                    });
                    nodes += 1;
                }
                Item::Edge { id, from, to, .. } => {
                    let k = parallel.entry((from.as_str(), to.as_str())).or_default();
                    let key = alp_io::layout_block::edge_key(from, to, *k);
                    *k += 1;
                    let ends = by_name
                        .get(from.as_str())
                        .copied()
                        .zip(by_name.get(to.as_str()).copied());
                    out.push(ElementRef {
                        id: *id,
                        kind: ElementKind::new("edge"),
                        mermaid_id: None,
                        label: String::new(),
                        parent: None,
                        ends,
                        layout_key: key,
                        ordinal: edges,
                        is_container: false,
                    });
                    edges += 1;
                }
            }
        }
        out
    }

    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        self.items.iter().find_map(|i| match i {
            Item::Node {
                id: x, label, name, ..
            } if *x == id => match key {
                "label" => Some(PropValue::Str(label.clone())),
                "id" => Some(PropValue::Str(name.clone())),
                _ => None,
            },
            _ => None,
        })
    }

    fn diagram_property(&self, _key: &str) -> Option<PropValue> {
        None
    }

    fn validate(&self) -> Vec<Diagnostic> {
        Vec::new()
    }

    fn source_spans(&self) -> &SpanMap {
        &self.spans
    }

    fn remap_ids(&mut self, choose: &mut dyn FnMut(&ElementRef) -> ElementId) {
        let refs = self.elements();
        let mut map = HashMap::new();
        for r in &refs {
            map.insert(r.id, choose(r));
        }
        for i in &mut self.items {
            let new = map[&i.id()];
            i.set_id(new);
        }
        self.spans.spans = std::mem::take(&mut self.spans.spans)
            .into_iter()
            .map(|(k, v)| (map.get(&k).copied().unwrap_or(k), v))
            .collect();
        self.next = self.next.max(map.values().map(|i| i.0).max().unwrap_or(0));
    }

    fn clone_box(&self) -> Box<dyn DiagramModel> {
        Box::new(self.clone())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

// ---- parser ---------------------------------------------------------------------------------

struct Tok<'a> {
    kind: TokKind,
    text: &'a str,
}

fn scan(stmt: &str) -> Vec<Tok<'_>> {
    let mut out = Vec::new();
    let mut i = 0;
    let b = stmt.as_bytes();
    while i < b.len() {
        let start = i;
        if b[i] == b' ' || b[i] == b'\t' {
            while i < b.len() && (b[i] == b' ' || b[i] == b'\t') {
                i += 1;
            }
            out.push(Tok {
                kind: TokKind::Whitespace,
                text: &stmt[start..i],
            });
        } else if b[i] == b'"' {
            i += 1;
            while i < b.len() && b[i] != b'"' {
                i += 1;
            }
            i = (i + 1).min(b.len());
            out.push(Tok {
                kind: TokKind::Str,
                text: &stmt[start..i],
            });
        } else {
            while i < b.len() && !matches!(b[i], b' ' | b'\t' | b'"') {
                i += 1;
            }
            out.push(Tok {
                kind: TokKind::Word,
                text: &stmt[start..i],
            });
        }
    }
    out
}

fn parse_toy(input: &ParseInput<'_>) -> ParseOutput {
    let src = input.src;
    let mut b = CstBuilder::new(src);
    if input.body_start > 0 {
        b.token(TokKind::Other, input.body_start);
    }
    let mut diags: Vec<Diagnostic> = Vec::new();
    let mut model = ToyModel::default();
    let mut err = |span: Span, msg: &str| {
        diags.push(Diagnostic::new(Severity::Error, span, "toy-syntax", msg));
    };
    let mut seen_header = false;
    let mut names: HashSet<String> = HashSet::new();
    let mut edge_checks: Vec<(String, String, Span)> = Vec::new();
    let mut pos = input.body_start;
    for line in src[pos..].split_inclusive('\n') {
        let line_start = pos;
        pos += line.len();
        let nl = if line.ends_with("\r\n") {
            2
        } else {
            usize::from(line.ends_with('\n'))
        };
        let content = &line[..line.len() - nl];
        let trimmed = content.trim_start();
        let lead = content.len() - trimmed.len();
        if lead > 0 {
            b.token(TokKind::Whitespace, lead);
        }
        if trimmed.is_empty() {
        } else if trimmed.starts_with("%%") {
            b.token(TokKind::Comment, trimmed.len());
        } else {
            let (stmt, comment) = match trimmed.find("%%") {
                Some(i) => (&trimmed[..i], &trimmed[i..]),
                None => (trimmed, ""),
            };
            let stmt_trim = stmt.trim_end();
            let trail = stmt.len() - stmt_trim.len();
            let toks = scan(stmt_trim);
            let words: Vec<&Tok<'_>> = toks
                .iter()
                .filter(|t| t.kind != TokKind::Whitespace)
                .collect();
            let first = words.first().map_or("", |t| t.text);
            let kind = match first {
                "toy" => HEADER,
                "node" => NODE,
                "edge" => EDGE,
                _ => NodeKind::ERROR,
            };
            let span = line_start + lead..line_start + lead + stmt_trim.len();
            let node = b.start_node(kind);
            for t in &toks {
                b.token(t.kind, t.text.len());
            }
            b.finish_node();
            match kind {
                HEADER => {
                    if seen_header || words.len() != 1 {
                        err(span.clone(), "unexpected header");
                    }
                    seen_header = true;
                }
                NODE if seen_header => {
                    let ok = (2..=3).contains(&words.len())
                        && valid_ident(words[1].text)
                        && words.get(2).is_none_or(|t| t.kind == TokKind::Str);
                    if !ok {
                        err(span.clone(), "expected `node <id> \"label\"`");
                    } else if !names.insert(words[1].text.to_owned()) {
                        err(span.clone(), "duplicate node id");
                    } else {
                        let name = words[1].text.to_owned();
                        let label = words
                            .get(2)
                            .map_or_else(|| name.clone(), |t| t.text.trim_matches('"').to_owned());
                        model.next += 1;
                        let id = ElementId(model.next);
                        model.spans.spans.insert(id, span.clone());
                        model.items.push(Item::Node {
                            id,
                            name,
                            label,
                            stmt: Some(node),
                        });
                    }
                }
                EDGE if seen_header => {
                    if words.len() == 3 && words.iter().all(|t| t.kind == TokKind::Word) {
                        model.next += 1;
                        let id = ElementId(model.next);
                        model.spans.spans.insert(id, span.clone());
                        edge_checks.push((
                            words[1].text.to_owned(),
                            words[2].text.to_owned(),
                            span.clone(),
                        ));
                        model.items.push(Item::Edge {
                            id,
                            from: words[1].text.to_owned(),
                            to: words[2].text.to_owned(),
                            stmt: Some(node),
                        });
                    } else {
                        err(span.clone(), "expected `edge <from> <to>`");
                    }
                }
                _ => err(
                    span.clone(),
                    "expected `toy` first, then node/edge statements",
                ),
            }
            if trail > 0 {
                b.token(TokKind::Whitespace, trail);
            }
            if !comment.is_empty() {
                b.token(TokKind::Comment, comment.len());
            }
        }
        b.token(TokKind::Newline, nl);
    }
    for (from, to, span) in edge_checks {
        if !names.contains(&from) || !names.contains(&to) {
            err(span, "edge refers to an unknown node");
        }
    }
    let cst = b.finish();
    let model: Option<Box<dyn DiagramModel>> = if diags.is_empty() {
        Some(Box::new(model))
    } else {
        None
    };
    ParseOutput {
        model,
        cst: Some(cst),
        diagnostics: diags,
        passthrough: Vec::new(),
    }
}

// ---- the kind ---------------------------------------------------------------------------------

const CELL_W: f64 = 140.0;
const CELL_H: f64 = 80.0;
const COLS: usize = 6;

fn cell_rect(k: usize, w: f64) -> Rect {
    let (cx, cy) = ((k % COLS) as f64 * CELL_W, (k / COLS) as f64 * CELL_H);
    Rect::new(cx, cy, cx + w, cy + 40.0)
}

fn toy_model(m: &dyn DiagramModel) -> Option<&ToyModel> {
    m.as_any().downcast_ref::<ToyModel>()
}

impl DiagramKind for ToyKind {
    fn id(&self) -> DiagramTypeId {
        DiagramTypeId("toy")
    }
    fn display_name(&self) -> &'static str {
        "Toy"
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
        &["toy"]
    }
    fn defaults(&self) -> KindDefaults {
        KindDefaults {
            config_key: "toy",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }
    fn since(&self) -> Since {
        Since::UNSPECIFIED
    }
    fn docs_url(&self) -> &'static str {
        "https://example.invalid/toy"
    }

    fn parse(&self, input: &ParseInput<'_>) -> ParseOutcome {
        ParseOutcome::Parsed(parse_toy(input))
    }

    fn plan_edits(
        &self,
        before: &dyn DiagramModel,
        cst: &Cst,
        cmd: &ModelCommand,
    ) -> Option<Vec<TextEdit>> {
        if self.mode == Mode::NoPlan {
            return None;
        }
        let m = toy_model(before)?;
        let header = *cst.roots.iter().find(|r| cst.node(**r).kind == HEADER)?;
        let last_of = |pred: &dyn Fn(&Item) -> bool| -> Option<NodeId> {
            m.items.iter().rev().find(|i| pred(i)).and_then(Item::stmt)
        };
        let is_node = |i: &Item| matches!(i, Item::Node { .. });
        let is_edge = |i: &Item| matches!(i, Item::Edge { .. });
        let indent_of = |anchor: NodeId| -> String {
            if anchor == header {
                "    ".to_owned()
            } else {
                cst.indent_of(anchor).to_owned()
            }
        };
        match cmd {
            ModelCommand::AddElement { .. } => {
                let mut after = m.clone();
                after.apply_inner(cmd).ok()?;
                let Some(Item::Node { name, label, .. }) = after.items.last() else {
                    return None;
                };
                let label = if self.mode == Mode::BadPlan {
                    "WRONG"
                } else {
                    label
                };
                let anchor = last_of(&is_node).unwrap_or(header);
                let line = format!("{}node {name} \"{label}\"", indent_of(anchor));
                Some(vec![cst.insert_line_after_node(anchor, &line)])
            }
            ModelCommand::Connect { .. } => {
                let mut after = m.clone();
                after.apply_inner(cmd).ok()?;
                let Some(Item::Edge { from, to, .. }) = after.items.last() else {
                    return None;
                };
                let anchor = last_of(&is_edge)
                    .or_else(|| last_of(&is_node))
                    .unwrap_or(header);
                let line = format!("{}edge {from} {to}", indent_of(anchor));
                Some(vec![cst.insert_line_after_node(anchor, &line)])
            }
            ModelCommand::RemoveElements { ids, .. } => {
                let mut after = m.clone();
                after.apply_inner(cmd).ok()?;
                let kept: HashSet<NodeId> = after.items.iter().filter_map(Item::stmt).collect();
                // `after` keeps the statement ids of the survivors, so the rest is deleted.
                let mut doomed: Vec<NodeId> = m
                    .items
                    .iter()
                    .filter_map(Item::stmt)
                    .filter(|s| !kept.contains(s))
                    .collect();
                doomed.sort();
                doomed.dedup();
                let _ = ids;
                Some(doomed.into_iter().map(|s| cst.delete_node(s)).collect())
            }
            ModelCommand::SetProperty { ids, key, value } if key == "label" => {
                let mut after = m.clone();
                after.apply_inner(cmd).ok()?;
                let mut edits = Vec::new();
                for id in ids {
                    let Some(Item::Node {
                        stmt: Some(s),
                        label,
                        ..
                    }) = after.items.iter().find(|i| i.id() == *id)
                    else {
                        return None;
                    };
                    let _ = value;
                    let range = cst.node(*s).tokens.clone();
                    let tok = range
                        .into_iter()
                        .find(|t| cst.tokens[*t].kind == TokKind::Str);
                    match tok {
                        Some(t) => edits.push(cst.replace_token_text(t, format!("\"{label}\""))),
                        None => {
                            // No label token yet: append one to the statement.
                            let end = cst.node_span(*s).end;
                            edits.push(TextEdit {
                                range: end..end,
                                new_text: format!(" \"{label}\""),
                            });
                        }
                    }
                }
                Some(edits)
            }
            _ => None,
        }
    }

    fn derived_geometry(&self) -> bool {
        self.derived
    }

    /// `AddElement` at `at`: the label gets `@<column>`, and a drop above the canvas
    /// (`y < 0`) is refused. `Connect` released left of the origin (`x < 0`) is reversed.
    fn slot_command(
        &self,
        _model: &dyn DiagramModel,
        _geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        if !self.slots {
            return None;
        }
        match cmd {
            ModelCommand::AddElement { .. } if at.y < 0.0 => Some(refused("slot_above")),
            ModelCommand::AddElement {
                kind,
                id_hint,
                props,
                parent,
            } => Some(ModelCommand::AddElement {
                kind: kind.clone(),
                id_hint: id_hint.clone(),
                props: props
                    .iter()
                    .map(|(k, v)| match (k.as_str(), v.as_str()) {
                        ("label", Some(l)) => (k.clone(), PropValue::Str(slot_label(l, at))),
                        _ => (k.clone(), v.clone()),
                    })
                    .collect(),
                parent: *parent,
            }),
            ModelCommand::Connect { from, to, props } if at.x < 0.0 => {
                Some(ModelCommand::Connect {
                    from: *to,
                    to: *from,
                    props: props.clone(),
                })
            }
            _ => None,
        }
    }

    /// A vertical bar at the left edge of the column under `at`.
    fn slot_indicator(
        &self,
        _model: &dyn DiagramModel,
        _geometry: &Geometry,
        _moving: Option<ElementId>,
        at: Point,
    ) -> Option<(Point, Point)> {
        self.slots.then(|| {
            let x = (at.x / CELL_W).floor() * CELL_W;
            (Point::new(x, 0.0), Point::new(x, CELL_H))
        })
    }

    /// With `slots`: nodes move sideways and resize east and west, edges move up and down.
    fn element_behaviour(&self, model: &dyn DiagramModel, id: ElementId) -> ElementBehaviour {
        let edge = model
            .elements()
            .iter()
            .any(|e| e.id == id && e.ends.is_some());
        match (self.slots, edge) {
            (true, true) => ElementBehaviour {
                drag: DragAxis::Vertical,
                resize: ResizeEdges::NONE,
            },
            (true, false) => ElementBehaviour {
                drag: DragAxis::Horizontal,
                resize: ResizeEdges::E | ResizeEdges::W,
            },
            (false, true) => ElementBehaviour::EDGE,
            (false, false) => ElementBehaviour::NODE,
        }
    }

    fn placement_command(
        &self,
        model: &dyn DiagramModel,
        _geometry: &Geometry,
        moved: &[(ElementId, Rect)],
        _measurer: TextMeasurerRef<'_>,
    ) -> Option<ModelCommand> {
        if self.slots {
            let edge = |id: ElementId| {
                model
                    .elements()
                    .iter()
                    .any(|e| e.id == id && e.ends.is_some())
            };
            if moved.iter().any(|(id, _)| edge(*id)) {
                return Some(refused("moved_edge"));
            }
            if moved.iter().any(|(_, r)| r.x0 < 0.0) {
                return Some(refused("left_of_origin"));
            }
        }
        if !self.placement {
            return None;
        }
        let first = moved.iter().map(|(id, _)| *id).min()?;
        let is_node = model
            .elements()
            .iter()
            .any(|e| e.id == first && e.ends.is_none());
        is_node.then(|| rename(first, "Moved"))
    }

    fn auto_layout(&self, model: &dyn DiagramModel, opts: &LayoutOptions<'_>) -> Geometry {
        let mut g = Geometry::default();
        let Some(m) = toy_model(model) else {
            return g;
        };
        let elements = m.elements();
        let width =
            |e: &ElementRef| (opts.measurer.measure(&e.label, 14.0, false).width + 24.0).max(60.0);
        if opts.place.is_empty() {
            for (k, e) in elements.iter().filter(|e| e.ends.is_none()).enumerate() {
                g.rects.insert(e.id, cell_rect(k, width(e)));
            }
        } else {
            let mut occupied: HashSet<(i64, i64)> = opts
                .fixed
                .rects
                .values()
                .map(|r| {
                    (
                        (r.x0 / CELL_W).round() as i64,
                        (r.y0 / CELL_H).round() as i64,
                    )
                })
                .collect();
            let wanted: HashSet<ElementId> = opts.place.iter().copied().collect();
            let mut k = 0usize;
            for e in elements.iter().filter(|e| wanted.contains(&e.id)) {
                loop {
                    let cell = ((k % COLS) as i64, (k / COLS) as i64);
                    if occupied.insert(cell) {
                        break;
                    }
                    k += 1;
                }
                g.rects.insert(e.id, cell_rect(k, width(e)));
            }
        }
        g
    }

    fn reroute(&self, model: &dyn DiagramModel, geometry: &mut Geometry, _m: TextMeasurerRef<'_>) {
        geometry.routes.clear();
        geometry.label_pos.clear();
        let Some(m) = toy_model(model) else {
            return;
        };
        for e in m.elements() {
            if let Some((a, b)) = e.ends {
                if let (Some(ra), Some(rb)) = (geometry.rects.get(&a), geometry.rects.get(&b)) {
                    let (ca, cb) = (ra.center(), rb.center());
                    geometry.routes.insert(e.id, vec![ca, cb]);
                    if self.slots {
                        // A structured kind gives its edges a row to drag by.
                        let row = Rect::from_points(ca, cb).inflate(0.0, 4.0);
                        geometry.rects.insert(e.id, row);
                    }
                }
            }
        }
    }
}

// ---- conveniences for tests -------------------------------------------------------------------

pub fn add_node(id: &str, label: &str) -> ModelCommand {
    ModelCommand::AddElement {
        kind: ElementKind::new("node"),
        id_hint: Some(id.to_owned()),
        props: vec![("label".into(), PropValue::Str(label.into()))],
        parent: None,
    }
}

pub fn rename(id: ElementId, label: &str) -> ModelCommand {
    ModelCommand::SetProperty {
        ids: vec![id],
        key: "label".into(),
        value: PropValue::Str(label.into()),
    }
}

pub fn remove(ids: &[ElementId]) -> ModelCommand {
    ModelCommand::RemoveElements {
        ids: ids.to_vec(),
        keep_children: false,
    }
}

pub fn connect(from: ElementId, to: ElementId) -> ModelCommand {
    ModelCommand::Connect {
        from,
        to,
        props: Vec::new(),
    }
}

/// The element id of the node with Mermaid id `name`.
pub fn node_id(e: &alp_sync::DocumentEngine, name: &str) -> ElementId {
    e.elements()
        .iter()
        .find(|el| el.mermaid_id.as_deref() == Some(name) && el.ends.is_none())
        .map(|el| el.id)
        .unwrap_or_else(|| panic!("no node {name}"))
}

pub fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A hand-formatted document with comments, odd spacing and trailing comments.
pub const HAND: &str = "\
%% A hand-written toy diagram
toy
  %% the nodes
  node a   \"Alpha\"      %% first
node b \"Beta\"
\tnode c \"Gamma\"

  %% the edges
  edge a b
   edge b   c %% trailing
";
