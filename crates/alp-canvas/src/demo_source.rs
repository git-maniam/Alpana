//! [`CanvasSource`] over the M1 demo shape document, so the canvas can be exercised (tests,
//! benchmarks) without a real diagram type. It also shows how a host applies [`CanvasAction`]s.

use crate::source::{CanvasAction, CanvasElement, CanvasSource, ElementBehaviour, ElementClass};
use alp_core::{
    Command, Doc, ElementId, ElementKind, Palette, PaletteAction, PaletteItem, PaletteSection,
    Shape, ShapeKind, UndoStack,
};
use alp_render::text::{ApproxMeasurer, TextMeasurer};
use alp_render::{Lod, Scene};
use kurbo::{Point, Rect};
use std::collections::HashMap;

/// Size of shapes created from the palette.
const NEW_SIZE: (f64, f64) = (160.0, 80.0);

/// A demo document with its undo stack, adapted to [`CanvasSource`].
pub struct DemoSource {
    doc: Doc,
    undo: UndoStack,
    elements: Vec<CanvasElement>,
    built_rev: Option<u64>,
    palette: Palette,
    measurer: ApproxMeasurer,
    /// When false the canvas is read-only.
    pub editable: bool,
}

fn kind_of(item: &str) -> ShapeKind {
    match item {
        "rect" => ShapeKind::Rect,
        "ellipse" => ShapeKind::Ellipse,
        "diamond" => ShapeKind::Diamond,
        _ => ShapeKind::RoundRect,
    }
}

fn demo_palette() -> Palette {
    let item = |id: &str, name: &str, aliases: &[&str]| PaletteItem {
        id: id.to_owned(),
        name: name.to_owned(),
        aliases: aliases.iter().map(|s| (*s).to_owned()).collect(),
        syntax_hint: String::new(),
        icon_shape: id.to_owned(),
        action: PaletteAction::AddElement {
            kind: ElementKind::new("node"),
            props: Vec::new(),
        },
    };
    Palette {
        sections: vec![PaletteSection {
            title: "Basic".to_owned(),
            items: vec![
                item("roundrect", "Rounded", &["process"]),
                item("rect", "Rectangle", &["box"]),
                item("ellipse", "Ellipse", &["circle", "oval"]),
                item("diamond", "Diamond", &["decision", "rhombus"]),
            ],
        }],
    }
}

impl DemoSource {
    /// Wrap a document.
    pub fn new(doc: Doc) -> Self {
        let mut s = Self {
            doc,
            undo: UndoStack::default(),
            elements: Vec::new(),
            built_rev: None,
            palette: demo_palette(),
            measurer: ApproxMeasurer,
            editable: true,
        };
        s.refresh();
        s
    }

    /// A grid of `n` demo shapes ([`alp_core::demo::grid`]).
    pub fn grid(n: usize) -> Self {
        Self::new(alp_core::demo::grid(n))
    }

    /// The document.
    pub fn doc(&self) -> &Doc {
        &self.doc
    }

    /// The undo stack.
    pub fn undo_stack(&self) -> &UndoStack {
        &self.undo
    }

    fn refresh(&mut self) {
        if self.built_rev == Some(self.doc.rev()) {
            return;
        }
        self.elements = self
            .doc
            .shapes()
            .map(|s| CanvasElement {
                id: s.id,
                rect: s.rect,
                kind: ElementClass::Node,
                locked: s.locked,
                parent: None,
                label: s.label.clone(),
                ends: None,
                behaviour: ElementBehaviour::NODE,
            })
            .collect();
        self.built_rev = Some(self.doc.rev());
    }

    /// Apply one action, as a host would. `coalesce` is an undo key: consecutive actions with the
    /// same `Some(key)` become one undo step. Returns the ids of newly created elements (the
    /// host selects them). Actions the demo document cannot express (connections, containers)
    /// are ignored.
    pub fn apply(&mut self, action: CanvasAction, coalesce: Option<u64>) -> Vec<ElementId> {
        let mut created = Vec::new();
        match action {
            CanvasAction::SetRects(sets) => {
                let _ = self
                    .undo
                    .exec(&mut self.doc, Command::SetRects(sets), coalesce);
            }
            CanvasAction::Delete(ids) => {
                let ids: Vec<_> = ids
                    .into_iter()
                    .filter(|id| self.doc.get(*id).is_some())
                    .collect();
                if !ids.is_empty() {
                    let _ = self.undo.exec(&mut self.doc, Command::Remove(ids), None);
                }
            }
            CanvasAction::Duplicate { ids, offset } => {
                let originals: Vec<Shape> = ids
                    .iter()
                    .filter_map(|id| self.doc.get(*id).cloned())
                    .collect();
                let clones: Vec<Shape> = originals
                    .into_iter()
                    .map(|mut s| {
                        s.id = self.doc.alloc_id();
                        s.rect = s.rect + offset;
                        s
                    })
                    .collect();
                let new_ids: Vec<_> = clones.iter().map(|s| s.id).collect();
                if !clones.is_empty()
                    && self
                        .undo
                        .exec(&mut self.doc, Command::Add(clones), None)
                        .is_ok()
                {
                    created = new_ids;
                }
            }
            CanvasAction::AddFromPalette { item, at, .. } => {
                let id = self.doc.alloc_id();
                let (w, h) = NEW_SIZE;
                let shape = Shape {
                    id,
                    kind: kind_of(&item),
                    rect: Rect::new(
                        at.x - w / 2.0,
                        at.y - h / 2.0,
                        at.x + w / 2.0,
                        at.y + h / 2.0,
                    ),
                    label: format!("N{}", id.0),
                    locked: false,
                };
                if self
                    .undo
                    .exec(&mut self.doc, Command::Add(vec![shape]), None)
                    .is_ok()
                {
                    created = vec![id];
                }
            }
            CanvasAction::EditLabel { id, text } => {
                let _ = self
                    .undo
                    .exec(&mut self.doc, Command::SetLabel(id, text), None);
            }
            // The demo has no fragments to surround with.
            CanvasAction::SurroundWith(_) => {}
            CanvasAction::Undo => {
                self.undo.undo(&mut self.doc);
            }
            CanvasAction::Redo => {
                self.undo.redo(&mut self.doc);
            }
            CanvasAction::ConnectToNew { .. }
            | CanvasAction::Connect { .. }
            | CanvasAction::Reconnect { .. }
            | CanvasAction::Reparent { .. }
            | CanvasAction::InsertInEdge { .. }
            | CanvasAction::MoveRow { .. }
            | CanvasAction::RevealInCode(_)
            | CanvasAction::SetDefaultEdgeFromPalette(_)
            | CanvasAction::SetEdgeRoute { .. }
            | CanvasAction::AddDraftEdge { .. }
            | CanvasAction::UpdateDraftEdge { .. }
            | CanvasAction::PromoteDraftEdge { .. } => {}
        }
        self.refresh();
        created
    }
}

impl CanvasSource for DemoSource {
    fn revision(&self) -> u64 {
        self.doc.rev()
    }

    fn elements(&self) -> &[CanvasElement] {
        &self.elements
    }

    fn route(&self, _edge: ElementId) -> Option<&[Point]> {
        None
    }

    fn scene(&self, ids: &[ElementId], preview: &HashMap<ElementId, Rect>, lod: Lod) -> Scene {
        alp_core::demo::build_scene(&self.doc, ids, preview, lod)
    }

    fn palette(&self) -> &Palette {
        &self.palette
    }

    fn editable(&self) -> bool {
        self.editable
    }

    fn measurer(&self) -> &dyn TextMeasurer {
        &self.measurer
    }

    fn bounds(&self) -> Option<Rect> {
        self.doc.bounds()
    }
}
