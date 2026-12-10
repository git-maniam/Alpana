use indexmap::IndexMap;
use kurbo::Rect;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ElementId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeKind {
    Rect,
    RoundRect,
    Ellipse,
    Diamond,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub id: ElementId,
    pub kind: ShapeKind,
    pub rect: Rect,
    pub label: String,
    pub locked: bool,
}

/// Shapes in z-order (first = bottom). Every mutation bumps `rev`.
#[derive(Debug, Clone, Default)]
pub struct Doc {
    shapes: IndexMap<ElementId, Shape>,
    next_id: u64,
    rev: u64,
}

impl PartialEq for Doc {
    /// Content equality (z-order included); `rev` is bookkeeping and ignored.
    fn eq(&self, other: &Self) -> bool {
        self.shapes.len() == other.shapes.len()
            && self
                .shapes
                .iter()
                .zip(other.shapes.iter())
                .all(|(a, b)| a == b)
    }
}

impl Doc {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn shapes(&self) -> impl Iterator<Item = &Shape> {
        self.shapes.values()
    }

    pub fn get(&self, id: ElementId) -> Option<&Shape> {
        self.shapes.get(&id)
    }

    pub fn len(&self) -> usize {
        self.shapes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty()
    }

    pub fn rev(&self) -> u64 {
        self.rev
    }

    pub fn alloc_id(&mut self) -> ElementId {
        let id = ElementId(self.next_id);
        self.next_id += 1;
        id
    }

    /// Union of all shape rects.
    pub fn bounds(&self) -> Option<Rect> {
        self.shapes
            .values()
            .map(|s| s.rect)
            .reduce(|a, b| a.union(b))
    }

    /// Position in z-order.
    pub fn index_of(&self, id: ElementId) -> Option<usize> {
        self.shapes.get_index_of(&id)
    }

    // --- crate-private mutation, used by `Command::apply` ---

    pub(crate) fn touch(&mut self) {
        self.rev += 1;
    }

    pub(crate) fn map_mut(&mut self) -> &mut IndexMap<ElementId, Shape> {
        &mut self.shapes
    }

    /// Keep `alloc_id` ahead of any id that was inserted from outside.
    pub(crate) fn note_id(&mut self, id: ElementId) {
        self.next_id = self.next_id.max(id.0 + 1);
    }
}
