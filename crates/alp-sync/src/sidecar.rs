//! Conversion between the in-memory [`LayoutSidecar`] (alp-core) and the on-disk
//! [`LayoutBlock`] (alp-io, Appendix E).
//!
//! The block can carry more than the sidecar models (unknown fields, unknown `pos` entries, the
//! writer's `$schema`). Those are kept in [`BlockExtras`] and written back unchanged, so a file
//! written by a newer Alpana loses nothing when an older one saves it.

use alp_core::{ForeignLink, ForeignShape, LayoutSidecar};
use alp_io::layout_block::{
    Camera, EdgeRoute, ForeignEntry, ForeignLinkEntry, LayoutBlock, PosEntry,
};
use indexmap::IndexMap;
use kurbo::{Point, Rect};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

/// Parts of a decoded block that the sidecar does not represent.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BlockExtras {
    /// `$schema` URL.
    pub schema: Option<String>,
    /// Unknown top-level fields.
    pub extra: BTreeMap<String, Value>,
    /// `pos` entries of an unknown shape.
    pub unknown_pos: IndexMap<String, Value>,
    /// Label position along a manual route, by edge key.
    pub label_t: IndexMap<String, f64>,
}

/// Most foreign shapes read from one block (ADR-0028).
pub const MAX_FOREIGN: usize = 2000;
/// Longest label of a foreign shape or link, in bytes.
pub const MAX_FOREIGN_LABEL: usize = 64 * 1024;

/// A foreign entry is valid when its kind is registered, the item is in that kind's palette,
/// the label is short and the rectangle is finite. The block is untrusted (ADR-0028).
fn valid_foreign(f: &ForeignEntry) -> Option<ForeignShape> {
    let kind = crate::convert::kind_named(&f.kind)?;
    let palette = kind.palette();
    let item = palette
        .sections
        .iter()
        .flat_map(|s| &s.items)
        .find(|i| i.id == f.item)?;
    if f.label.len() > MAX_FOREIGN_LABEL || f.rect.iter().any(|n| !n.is_finite()) {
        return None;
    }
    let [x, y, w, h] = f.rect;
    Some(ForeignShape {
        kind: f.kind.clone(),
        item: f.item.clone(),
        // The name always comes from the palette, never from the file.
        name: item.name.clone(),
        label: f.label.clone(),
        rect: Rect::new(x, y, x + w.max(0.0), y + h.max(0.0)),
    })
}

/// The writer name stamped into blocks.
pub fn app_name() -> String {
    format!("Alpana {}", env!("CARGO_PKG_VERSION"))
}

/// Decode a block into a sidecar plus the parts the sidecar cannot hold.
pub fn sidecar_from_block(block: &LayoutBlock) -> (LayoutSidecar, BlockExtras) {
    let mut sc = LayoutSidecar::default();
    let mut ex = BlockExtras {
        schema: block.schema.clone(),
        extra: block.extra.clone(),
        ..BlockExtras::default()
    };
    for (key, entry) in &block.pos {
        match entry {
            PosEntry::Rect([x, y, w, h]) => {
                // Stored as x, y, width, height; a negative size is repaired to zero.
                let r = Rect::new(*x, *y, x + w.max(0.0), y + h.max(0.0));
                sc.positions.insert(key.clone(), r);
            }
            PosEntry::Edge(route) => {
                let pts: Vec<Point> = route
                    .route
                    .iter()
                    .map(|[x, y]| Point::new(*x, *y))
                    .collect();
                sc.waypoints.insert(key.clone(), pts);
                if let Some(t) = route.label_t {
                    ex.label_t.insert(key.clone(), t);
                }
            }
            PosEntry::Unknown(v) => {
                ex.unknown_pos.insert(key.clone(), v.clone());
            }
        }
    }
    sc.collapsed = block.collapsed.iter().cloned().collect();
    sc.locked = block.locked.iter().cloned().collect();
    sc.z = block.z.clone();
    sc.preset = block.preset.clone();
    sc.style = block.style.clone();
    sc.tofu = block.tofu.clone().map(Into::into);
    sc.camera = block.camera.map(|c| (Point::new(c.x, c.y), c.zoom));
    for (key, f) in block.foreign.iter().take(MAX_FOREIGN) {
        if let Some(shape) = valid_foreign(f) {
            sc.foreign.insert(key.clone(), shape);
        }
    }
    for (key, l) in &block.foreign_links {
        let known = |k: &str| sc.foreign.contains_key(k) || block.pos.contains_key(k);
        let touches_foreign = sc.foreign.contains_key(&l.from) || sc.foreign.contains_key(&l.to);
        if touches_foreign
            && known(&l.from)
            && known(&l.to)
            && l.label
                .as_ref()
                .is_none_or(|t| t.len() <= MAX_FOREIGN_LABEL)
            && sc.foreign_links.len() < MAX_FOREIGN * 4
        {
            sc.foreign_links.insert(key.clone(), {
                let mut link = ForeignLink::new(&l.from, &l.to, l.label.clone());
                if !l.line.is_empty() {
                    link.line = l.line.clone();
                }
                if !l.start.is_empty() {
                    link.start = l.start.clone();
                }
                if !l.end.is_empty() {
                    link.end = l.end.clone();
                }
                link.validated()
            });
        }
    }
    (sc, ex)
}

/// Build a block from a sidecar.
///
/// `keys` are the layout keys of the model's elements in source order. Entries are written in
/// that order (so the output does not depend on the history of the sidecar) and entries whose
/// key is not in `keys` are dropped. `None` keeps everything (used while the code has no valid
/// model, so a broken edit never destroys the saved layout).
pub fn block_from_sidecar(
    sidecar: &LayoutSidecar,
    extras: &BlockExtras,
    kind: &str,
    body: &str,
    keys: Option<&[String]>,
) -> LayoutBlock {
    let mut block = LayoutBlock::new(kind, app_name());
    block.schema = extras.schema.clone();
    block.extra = extras.extra.clone();
    let keep: Option<HashSet<&str>> = keys.map(|k| k.iter().map(String::as_str).collect());
    let keeps = |k: &str| keep.as_ref().is_none_or(|s| s.contains(k));

    let emit = |key: &str, block: &mut LayoutBlock| {
        if block.pos.contains_key(key) {
            return;
        }
        if let Some(r) = sidecar.positions.get(key) {
            block.pos.insert(
                key.to_owned(),
                PosEntry::Rect([r.x0, r.y0, r.width(), r.height()]),
            );
        } else if let Some(w) = sidecar.waypoints.get(key) {
            block.pos.insert(
                key.to_owned(),
                PosEntry::Edge(EdgeRoute {
                    route: w.iter().map(|p| [p.x, p.y]).collect(),
                    label_t: extras.label_t.get(key).copied(),
                    extra: BTreeMap::new(),
                }),
            );
        } else if let Some(v) = extras.unknown_pos.get(key) {
            block
                .pos
                .insert(key.to_owned(), PosEntry::Unknown(v.clone()));
        }
    };
    match keys {
        Some(keys) => {
            for k in keys {
                emit(k, &mut block);
            }
        }
        None => {
            let all: Vec<&String> = sidecar
                .positions
                .keys()
                .chain(sidecar.waypoints.keys())
                .chain(extras.unknown_pos.keys())
                .collect();
            for k in all {
                emit(k, &mut block);
            }
        }
    }
    block.collapsed = sidecar
        .collapsed
        .iter()
        .filter(|k| keeps(k))
        .cloned()
        .collect();
    block.locked = sidecar
        .locked
        .iter()
        .filter(|k| keeps(k))
        .cloned()
        .collect();
    block.z = sidecar.z.iter().filter(|k| keeps(k)).cloned().collect();
    block.preset = sidecar.preset.clone();
    block.tofu = sidecar.tofu.as_ref().map(|t| t.ordered(keys).into());
    // Styles in model order (or sorted when there is no model), so the output does not depend
    // on the order they were set in.
    let mut style_keys: Vec<&String> = match keys {
        Some(ks) => ks
            .iter()
            .filter(|k| sidecar.style.contains_key(*k))
            .collect(),
        None => sidecar.style.keys().collect(),
    };
    if keys.is_none() {
        style_keys.sort();
    }
    for k in style_keys {
        let mut props: Vec<(&String, &String)> = sidecar.style[k].iter().collect();
        props.sort();
        block.style.insert(
            k.clone(),
            props
                .into_iter()
                .map(|(a, b)| (a.clone(), b.clone()))
                .collect(),
        );
    }
    block.camera = sidecar.camera.map(|(p, zoom)| Camera {
        x: p.x,
        y: p.y,
        zoom,
    });
    // Foreign shapes are not in the model, so the key filter does not apply to them.
    for (key, f) in &sidecar.foreign {
        block.foreign.insert(
            key.clone(),
            ForeignEntry {
                kind: f.kind.clone(),
                item: f.item.clone(),
                name: f.name.clone(),
                label: f.label.clone(),
                rect: [f.rect.x0, f.rect.y0, f.rect.width(), f.rect.height()],
            },
        );
    }
    for (key, l) in &sidecar.foreign_links {
        block.foreign_links.insert(
            key.clone(),
            ForeignLinkEntry {
                from: l.from.clone(),
                to: l.to.clone(),
                label: l.label.clone(),
                line: if l.line == "solid" {
                    String::new()
                } else {
                    l.line.clone()
                },
                start: if l.start == "none" {
                    String::new()
                } else {
                    l.start.clone()
                },
                end: if l.end == "none" {
                    String::new()
                } else {
                    l.end.clone()
                },
            },
        );
    }
    block.stamp(body);
    block
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_keeps_everything_including_unknowns() {
        let mut b = LayoutBlock::new("flowchart", "Alpana 0.0.1");
        b.pos
            .insert("a".into(), PosEntry::Rect([10.0, 20.0, 100.0, 40.0]));
        b.pos.insert(
            "a→b#0".into(),
            PosEntry::Edge(EdgeRoute {
                route: vec![[1.0, 2.0], [3.0, 4.0]],
                label_t: Some(0.25),
                extra: BTreeMap::new(),
            }),
        );
        b.pos.insert(
            "z".into(),
            PosEntry::Unknown(serde_json::json!({"future": 1})),
        );
        b.collapsed = vec!["g".into()];
        b.locked = vec!["a".into()];
        b.z = vec!["a".into(), "g".into()];
        b.camera = Some(Camera {
            x: 5.0,
            y: 6.0,
            zoom: 2.0,
        });
        b.extra.insert("future".into(), serde_json::json!(true));
        let (sc, ex) = sidecar_from_block(&b);
        assert_eq!(sc.positions["a"], Rect::new(10.0, 20.0, 110.0, 60.0));
        assert_eq!(sc.waypoints["a→b#0"].len(), 2);
        let keys: Vec<String> = ["a", "a→b#0", "z", "g"].map(String::from).to_vec();
        let mut back = block_from_sidecar(&sc, &ex, "flowchart", "flowchart TD\n", Some(&keys));
        back.app = b.app.clone();
        back.hash = String::new();
        b.hash = String::new();
        assert_eq!(back, b);
    }

    #[test]
    fn prunes_unknown_keys_and_orders_by_model() {
        let mut sc = LayoutSidecar::default();
        sc.positions
            .insert("b".into(), Rect::new(0.0, 0.0, 1.0, 1.0));
        sc.positions
            .insert("a".into(), Rect::new(0.0, 0.0, 2.0, 2.0));
        sc.positions
            .insert("gone".into(), Rect::new(0.0, 0.0, 3.0, 3.0));
        sc.z = vec!["gone".into(), "a".into()];
        let keys = vec!["a".to_owned(), "b".to_owned()];
        let b = block_from_sidecar(&sc, &BlockExtras::default(), "k", "x", Some(&keys));
        assert_eq!(b.pos.keys().collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(b.z, ["a"]);
        let all = block_from_sidecar(&sc, &BlockExtras::default(), "k", "x", None);
        assert_eq!(all.pos.len(), 3);
        assert!(all.matches_body("x"));
    }
}
