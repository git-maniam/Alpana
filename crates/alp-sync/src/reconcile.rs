//! Matching the elements of a freshly parsed model to those of the previous valid model, so
//! that elements keep their internal id and therefore their geometry (spec §10.4).
//!
//! Pure functions, no engine state. Matching order (spec §10.4):
//!
//! 1. by Mermaid id (same element kind);
//! 2. by `(kind, endpoints, label)` for edges, by `(kind, label)` for other elements;
//!    an edge whose label was edited still matches on `(kind, endpoints)`;
//! 3. by ordinal (the n-th element of a kind), for elements that are not edges.
//!
//! Elements that are not edges are matched first so that edge endpoints can be translated to the
//! old ids. Every old element is used at most once and ties are resolved in source order, so the
//! result is deterministic.

use alp_core::{ElementId, ElementKind, ElementRef};
use std::collections::{HashMap, VecDeque};

/// For each element of `new` (in order), the id of the matching element of `old`, or `None` when
/// the element is new. Returns `(index into new, matched old id)` pairs, one per new element,
/// in the order of `new`.
pub fn match_elements(old: &[ElementRef], new: &[ElementRef]) -> Vec<(usize, Option<ElementId>)> {
    let mut matched: Vec<Option<usize>> = vec![None; new.len()];
    let mut taken = vec![false; old.len()];

    match_non_edges(old, new, &mut matched, &mut taken);
    match_edges(old, new, &mut matched, &mut taken);

    matched
        .into_iter()
        .enumerate()
        .map(|(i, m)| (i, m.map(|o| old[o].id)))
        .collect()
}

/// The ids of `old` elements that no new element matched (the elements that disappeared).
pub fn removed_ids(old: &[ElementRef], matches: &[(usize, Option<ElementId>)]) -> Vec<ElementId> {
    let kept: std::collections::HashSet<ElementId> =
        matches.iter().filter_map(|(_, id)| *id).collect();
    old.iter()
        .map(|e| e.id)
        .filter(|id| !kept.contains(id))
        .collect()
}

type Queue = VecDeque<usize>;

/// Pair new elements with queued old candidates under `key`. `new_idx` iterates the candidates
/// of the new side in order; `old_idx` those of the old side.
fn pair_by<K: std::hash::Hash + Eq>(
    old: impl Iterator<Item = (K, usize)>,
    new: impl Iterator<Item = (K, usize)>,
    matched: &mut [Option<usize>],
    taken: &mut [bool],
) {
    let mut queues: HashMap<K, Queue> = HashMap::new();
    for (k, o) in old {
        queues.entry(k).or_default().push_back(o);
    }
    for (k, n) in new {
        if matched[n].is_some() {
            continue;
        }
        if let Some(q) = queues.get_mut(&k) {
            if let Some(o) = q.pop_front() {
                matched[n] = Some(o);
                taken[o] = true;
            }
        }
    }
}

fn match_non_edges(
    old: &[ElementRef],
    new: &[ElementRef],
    matched: &mut [Option<usize>],
    taken: &mut [bool],
) {
    // 1. Mermaid id.
    {
        let o = old.iter().enumerate().filter_map(|(i, e)| {
            let id = e.mermaid_id.as_deref()?;
            (e.ends.is_none() && !taken[i]).then_some(((&e.kind, id), i))
        });
        let n = new.iter().enumerate().filter_map(|(i, e)| {
            let id = e.mermaid_id.as_deref()?;
            e.ends.is_none().then_some(((&e.kind, id), i))
        });
        // `taken` is read while building the old iterator, so collect first.
        let o: Vec<_> = o.collect();
        pair_by(o.into_iter(), n, matched, taken);
    }
    // 2. Kind and non-empty label.
    {
        let o: Vec<_> = old
            .iter()
            .enumerate()
            .filter(|(i, e)| e.ends.is_none() && !taken[*i] && !e.label.is_empty())
            .map(|(i, e)| ((&e.kind, e.label.as_str()), i))
            .collect();
        let n = new
            .iter()
            .enumerate()
            .filter(|(_, e)| e.ends.is_none() && !e.label.is_empty())
            .map(|(i, e)| ((&e.kind, e.label.as_str()), i));
        pair_by(o.into_iter(), n, matched, taken);
    }
    // 3. Kind and ordinal.
    {
        let o: Vec<_> = old
            .iter()
            .enumerate()
            .filter(|(i, e)| e.ends.is_none() && !taken[*i])
            .map(|(i, e)| ((&e.kind, e.ordinal), i))
            .collect();
        let n = new
            .iter()
            .enumerate()
            .filter(|(_, e)| e.ends.is_none())
            .map(|(i, e)| ((&e.kind, e.ordinal), i));
        pair_by(o.into_iter(), n, matched, taken);
    }
}

fn match_edges(
    old: &[ElementRef],
    new: &[ElementRef],
    matched: &mut [Option<usize>],
    taken: &mut [bool],
) {
    // 1. Mermaid id (`e1@-->`).
    {
        let o: Vec<_> = old
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                let id = e.mermaid_id.as_deref()?;
                (e.ends.is_some() && !taken[i]).then_some(((&e.kind, id), i))
            })
            .collect();
        let n = new.iter().enumerate().filter_map(|(i, e)| {
            let id = e.mermaid_id.as_deref()?;
            e.ends.is_some().then_some(((&e.kind, id), i))
        });
        pair_by(o.into_iter(), n, matched, taken);
    }

    // New edge endpoints translated to old ids.
    let new_index: HashMap<ElementId, usize> =
        new.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
    let old_of = |id: ElementId| -> Option<ElementId> {
        let i = *new_index.get(&id)?;
        matched[i].map(|o| old[o].id)
    };
    let new_ends: Vec<Option<(ElementId, ElementId)>> = new
        .iter()
        .map(|e| {
            let (a, b) = e.ends?;
            Some((old_of(a)?, old_of(b)?))
        })
        .collect();

    // 2. (kind, endpoints, label), then 2b. (kind, endpoints).
    type EdgeKey<'a> = (&'a ElementKind, ElementId, ElementId, Option<&'a str>);
    for with_label in [true, false] {
        let o: Vec<(EdgeKey<'_>, usize)> = old
            .iter()
            .enumerate()
            .filter(|(i, e)| e.ends.is_some() && !taken[*i])
            .filter_map(|(i, e)| {
                let (a, b) = e.ends?;
                Some(((&e.kind, a, b, with_label.then_some(e.label.as_str())), i))
            })
            .collect();
        let n: Vec<(EdgeKey<'_>, usize)> = new
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                let (a, b) = new_ends[i]?;
                Some(((&e.kind, a, b, with_label.then_some(e.label.as_str())), i))
            })
            .collect();
        pair_by(o.into_iter(), n.into_iter(), matched, taken);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: u64, mid: &str, label: &str, ordinal: u32) -> ElementRef {
        ElementRef {
            id: ElementId(id),
            kind: ElementKind::new("node"),
            mermaid_id: Some(mid.to_owned()),
            label: label.to_owned(),
            parent: None,
            ends: None,
            layout_key: mid.to_owned(),
            ordinal,
            is_container: false,
        }
    }

    fn edge(id: u64, a: u64, b: u64, label: &str, ordinal: u32) -> ElementRef {
        ElementRef {
            id: ElementId(id),
            kind: ElementKind::new("edge"),
            mermaid_id: None,
            label: label.to_owned(),
            parent: None,
            ends: Some((ElementId(a), ElementId(b))),
            layout_key: format!("{a}-{b}#0"),
            ordinal,
            is_container: false,
        }
    }

    fn ids(m: &[(usize, Option<ElementId>)]) -> Vec<Option<u64>> {
        m.iter().map(|(_, i)| i.map(|i| i.0)).collect()
    }

    #[test]
    fn matches_by_mermaid_id_even_when_reordered_or_relabelled() {
        let old = [node(10, "a", "A", 0), node(11, "b", "B", 1)];
        let new = [node(1, "b", "Bee", 0), node(2, "a", "A", 1)];
        assert_eq!(ids(&match_elements(&old, &new)), [Some(11), Some(10)]);
    }

    #[test]
    fn renamed_id_matches_by_label() {
        let old = [node(10, "a", "Start", 0), node(11, "b", "End", 1)];
        let new = [node(1, "s", "Start", 0), node(2, "b", "End", 1)];
        assert_eq!(ids(&match_elements(&old, &new)), [Some(10), Some(11)]);
    }

    #[test]
    fn renamed_id_and_label_matches_by_ordinal() {
        let old = [node(10, "a", "A", 0), node(11, "b", "B", 1)];
        let new = [node(1, "a", "A", 0), node(2, "x", "X", 1)];
        assert_eq!(ids(&match_elements(&old, &new)), [Some(10), Some(11)]);
    }

    #[test]
    fn new_and_removed_elements() {
        let old = [node(10, "a", "A", 0), node(11, "b", "B", 1)];
        let new = [
            node(1, "a", "A", 0),
            node(2, "b", "B", 1),
            node(3, "c", "C", 2),
        ];
        let m = match_elements(&old, &new);
        assert_eq!(ids(&m), [Some(10), Some(11), None]);
        let new2 = [node(1, "b", "B", 0)];
        let m2 = match_elements(&old, &new2);
        assert_eq!(ids(&m2), [Some(11)]);
        assert_eq!(removed_ids(&old, &m2), [ElementId(10)]);
    }

    #[test]
    fn each_old_element_is_used_once() {
        let old = [node(10, "a", "Same", 0)];
        let new = [node(1, "x", "Same", 0), node(2, "y", "Same", 1)];
        assert_eq!(ids(&match_elements(&old, &new)), [Some(10), None]);
    }

    #[test]
    fn edges_follow_their_renamed_endpoints() {
        let old = [
            node(10, "a", "A", 0),
            node(11, "b", "B", 1),
            edge(12, 10, 11, "", 0),
        ];
        let new = [
            node(1, "a2", "A", 0),
            node(2, "b", "B", 1),
            edge(3, 1, 2, "", 0),
        ];
        assert_eq!(
            ids(&match_elements(&old, &new)),
            [Some(10), Some(11), Some(12)]
        );
    }

    #[test]
    fn edge_with_edited_label_still_matches() {
        let old = [
            node(10, "a", "A", 0),
            node(11, "b", "B", 1),
            edge(12, 10, 11, "yes", 0),
        ];
        let new = [
            node(1, "a", "A", 0),
            node(2, "b", "B", 1),
            edge(3, 1, 2, "no", 0),
        ];
        assert_eq!(ids(&match_elements(&old, &new))[2], Some(12));
    }

    #[test]
    fn parallel_edges_pair_in_order_and_new_one_is_new() {
        let old = [
            node(10, "a", "A", 0),
            node(11, "b", "B", 1),
            edge(12, 10, 11, "", 0),
            edge(13, 10, 11, "", 1),
        ];
        let new = [
            node(1, "a", "A", 0),
            node(2, "b", "B", 1),
            edge(3, 1, 2, "", 0),
            edge(4, 1, 2, "", 1),
            edge(5, 1, 2, "", 2),
        ];
        assert_eq!(
            ids(&match_elements(&old, &new))[2..],
            [Some(12), Some(13), None]
        );
    }

    #[test]
    fn edge_to_unmatched_node_is_new() {
        let old = [
            node(10, "a", "A", 0),
            node(11, "b", "B", 1),
            edge(12, 10, 11, "", 0),
        ];
        let new = [
            node(1, "a", "A", 0),
            node(2, "q", "Q", 1),
            edge(3, 1, 2, "", 0),
        ];
        // `q` takes `b`'s identity by ordinal, so the edge A->q is A->b.
        assert_eq!(
            ids(&match_elements(&old, &new)),
            [Some(10), Some(11), Some(12)]
        );
        let new = [
            node(1, "a", "A", 0),
            node(2, "b", "B", 1),
            node(3, "c", "C", 2),
            edge(4, 1, 3, "", 0),
        ];
        assert_eq!(ids(&match_elements(&old, &new))[3], None);
    }

    #[test]
    fn empty_inputs() {
        assert!(match_elements(&[], &[]).is_empty());
        let new = [node(1, "a", "A", 0)];
        assert_eq!(ids(&match_elements(&[], &new)), [None]);
    }
}
