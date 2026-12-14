//! R-tree backed hit testing and culling over element bounds, with z-order.

use kurbo::{Point, Rect};
use rstar::{RTree, RTreeObject, AABB};

#[derive(Debug, Clone, Copy)]
struct Entry<Id: Copy> {
    id: Id,
    /// Index in the build iteration order; later is on top.
    z: usize,
    rect: Rect,
}

fn aabb(r: Rect) -> AABB<[f64; 2]> {
    let r = r.abs();
    AABB::from_corners([r.x0, r.y0], [r.x1, r.y1])
}

impl<Id: Copy> RTreeObject for Entry<Id> {
    type Envelope = AABB<[f64; 2]>;

    fn envelope(&self) -> Self::Envelope {
        aabb(self.rect)
    }
}

/// Spatial index of element bounds. Iteration order at build time defines z-order.
#[derive(Debug, Clone)]
pub struct HitIndex<Id: Copy + Eq> {
    tree: RTree<Entry<Id>>,
    len: usize,
    bounds: Option<Rect>,
}

impl<Id: Copy + Eq> HitIndex<Id> {
    /// Build an index from `(id, bounds)` pairs; later items are drawn above earlier ones.
    pub fn build(items: impl IntoIterator<Item = (Id, Rect)>) -> Self {
        Self::build_parts(items.into_iter().map(|(id, rect)| (id, rect, &[][..])))
    }

    /// Like [`HitIndex::build`], for elements drawn in several pieces: each `(id, bounds, parts)`
    /// is found through its bounds and through every part, and counts once in every query.
    pub fn build_parts<'a>(items: impl IntoIterator<Item = (Id, Rect, &'a [Rect])>) -> Self {
        let mut bounds: Option<Rect> = None;
        let mut entries: Vec<Entry<Id>> = Vec::new();
        let mut len = 0;
        for (z, (id, rect, parts)) in items.into_iter().enumerate() {
            len += 1;
            for rect in std::iter::once(rect).chain(parts.iter().copied()) {
                let rect = rect.abs();
                bounds = Some(bounds.map_or(rect, |b| b.union(rect)));
                entries.push(Entry { id, z, rect });
            }
        }
        Self {
            tree: RTree::bulk_load(entries),
            len,
            bounds,
        }
    }

    /// Number of indexed elements.
    pub fn len(&self) -> usize {
        self.len
    }

    /// True when nothing is indexed.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Union of all element bounds, if any.
    pub fn bounds(&self) -> Option<Rect> {
        self.bounds
    }

    fn sorted(mut v: Vec<&Entry<Id>>) -> Vec<Id> {
        v.sort_by_key(|e| e.z);
        v.dedup_by_key(|e| e.z);
        v.into_iter().map(|e| e.id).collect()
    }

    /// Elements whose bounds intersect `r`, in z-order (bottom first).
    pub fn query_rect(&self, r: Rect) -> Vec<Id> {
        Self::sorted(self.tree.locate_in_envelope_intersecting(aabb(r)).collect())
    }

    /// Elements whose bounds lie fully inside `r`, in z-order (bottom first).
    pub fn query_contained(&self, r: Rect) -> Vec<Id> {
        Self::sorted(self.tree.locate_in_envelope(aabb(r)).collect())
    }

    /// Topmost element whose bounds, inflated by `tolerance` on every side, contain `p`.
    pub fn hit_point(&self, p: Point, tolerance: f64) -> Option<Id> {
        let t = tolerance.max(0.0);
        let probe = AABB::from_corners([p.x - t, p.y - t], [p.x + t, p.y + t]);
        self.tree
            .locate_in_envelope_intersecting(probe)
            .max_by_key(|e| e.z)
            .map(|e| e.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(n: usize) -> Vec<(u32, Rect)> {
        let side = (n as f64).sqrt().ceil() as usize;
        (0..n)
            .map(|i| {
                let (cx, cy) = ((i % side) as f64 * 20.0, (i / side) as f64 * 20.0);
                (i as u32, Rect::new(cx, cy, cx + 10.0, cy + 10.0))
            })
            .collect()
    }

    #[test]
    fn empty_index() {
        let h = HitIndex::<u32>::build([]);
        assert!(h.is_empty());
        assert_eq!(h.bounds(), None);
        assert_eq!(h.hit_point(Point::ZERO, 5.0), None);
        assert!(h.query_rect(Rect::new(-1e9, -1e9, 1e9, 1e9)).is_empty());
    }

    #[test]
    fn z_order_topmost_wins_and_queries_sorted() {
        let h = HitIndex::build([
            ('a', Rect::new(0.0, 0.0, 100.0, 100.0)),
            ('b', Rect::new(50.0, 50.0, 150.0, 150.0)),
            ('c', Rect::new(60.0, 60.0, 70.0, 70.0)),
        ]);
        assert_eq!(h.hit_point(Point::new(65.0, 65.0), 0.0), Some('c'));
        assert_eq!(h.hit_point(Point::new(55.0, 55.0), 0.0), Some('b'));
        assert_eq!(h.hit_point(Point::new(10.0, 10.0), 0.0), Some('a'));
        assert_eq!(h.hit_point(Point::new(200.0, 200.0), 0.0), None);
        assert_eq!(
            h.query_rect(Rect::new(55.0, 55.0, 65.0, 65.0)),
            vec!['a', 'b', 'c']
        );
        assert_eq!(
            h.query_contained(Rect::new(40.0, 40.0, 160.0, 160.0)),
            vec!['b', 'c']
        );
    }

    #[test]
    fn an_element_with_parts_is_found_at_each_part_once() {
        let parts = [
            Rect::new(0.0, 0.0, 10.0, 10.0),
            Rect::new(0.0, 20.0, 10.0, 30.0),
        ];
        let h = HitIndex::build_parts([
            ('a', parts[1], &parts[..]),
            ('b', Rect::new(50.0, 0.0, 60.0, 10.0), &[][..]),
        ]);
        assert_eq!(h.len(), 2);
        assert_eq!(h.hit_point(Point::new(5.0, 5.0), 0.0), Some('a'));
        assert_eq!(h.hit_point(Point::new(5.0, 15.0), 0.0), None);
        assert_eq!(
            h.query_rect(Rect::new(-1.0, -1.0, 70.0, 40.0)),
            vec!['a', 'b']
        );
        assert_eq!(h.bounds(), Some(Rect::new(0.0, 0.0, 60.0, 30.0)));
    }

    #[test]
    fn tolerance_inflates() {
        let h = HitIndex::build([(1u8, Rect::new(0.0, 0.0, 10.0, 10.0))]);
        assert_eq!(h.hit_point(Point::new(12.0, 5.0), 0.0), None);
        assert_eq!(h.hit_point(Point::new(12.0, 5.0), 2.5), Some(1));
    }

    #[test]
    fn denormalised_rects_are_normalised() {
        let h = HitIndex::build([(1u8, Rect::new(10.0, 10.0, 0.0, 0.0))]);
        assert_eq!(h.hit_point(Point::new(5.0, 5.0), 0.0), Some(1));
    }

    #[test]
    fn hundred_thousand_items_match_brute_force_and_are_deterministic() {
        let items = grid(100_000);
        let h = HitIndex::build(items.clone());
        let again = HitIndex::build(items.clone());
        assert_eq!(h.len(), 100_000);
        for q in [
            Rect::new(0.0, 0.0, 100.0, 100.0),
            Rect::new(1234.0, 987.0, 1500.0, 1300.0),
            Rect::new(-50.0, -50.0, 5.0, 5.0),
            Rect::new(1e7, 1e7, 2e7, 2e7),
        ] {
            let got = h.query_rect(q);
            assert_eq!(got, again.query_rect(q), "deterministic");
            let brute_closed: Vec<u32> = items
                .iter()
                .filter(|(_, r)| r.x0 <= q.x1 && r.x1 >= q.x0 && r.y0 <= q.y1 && r.y1 >= q.y0)
                .map(|(i, _)| *i)
                .collect();
            assert_eq!(got, brute_closed);
        }
        assert_eq!(h.hit_point(Point::new(5.0, 5.0), 0.0), Some(0));
        let side = (100_000f64).sqrt().ceil() as u32;
        assert_eq!(h.hit_point(Point::new(25.0, 45.0), 0.0), Some(2 * side + 1));
        assert_eq!(h.hit_point(Point::new(15.0, 5.0), 0.0), None);
    }
}
