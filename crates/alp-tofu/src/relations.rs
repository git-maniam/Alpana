//! Relations along connections (`docs/OPENTOFU.md` §11). Only relations that generate code are
//! offered. The stored data is untrusted: a link counts only when its ends match its connection.

use crate::resolve::Resolution;
use alp_core::tofu::{TofuData, TofuLink};
use std::collections::{BTreeMap, BTreeSet};

/// `A → B` adds B to A's `depends_on`.
pub const DEPENDENCY: &str = "dependency";

/// The relations a connection can carry.
pub const OFFERED: [&str; 1] = [DEPENDENCY];

/// Links that still belong to their connection, in connection order.
pub(crate) fn live<'a>(
    resolution: &'a Resolution,
    data: &'a TofuData,
) -> impl Iterator<Item = &'a TofuLink> {
    resolution.ends.iter().filter_map(|(key, (from, to))| {
        data.links.get(key).filter(|l| {
            (&l.source == from && &l.target == to) || (&l.source == to && &l.target == from)
        })
    })
}

/// A path from `from` to `to` along `next`, both ends included.
pub(crate) fn path(
    next: &BTreeMap<String, BTreeSet<String>>,
    from: &str,
    to: &str,
) -> Option<Vec<String>> {
    let mut queue = vec![vec![from.to_owned()]];
    let mut seen = BTreeSet::new();
    while let Some(route) = queue.pop() {
        let last = route.last()?;
        if last == to {
            return Some(route);
        }
        if seen.insert(last.clone()) {
            for n in next.get(last).into_iter().flatten() {
                let mut longer = route.clone();
                longer.push(n.clone());
                queue.push(longer);
            }
        }
    }
    None
}

/// The cycle that making `source` depend on `target` would close.
pub(crate) fn cycle(
    next: &BTreeMap<String, BTreeSet<String>>,
    source: &str,
    target: &str,
) -> Option<String> {
    let mut route = path(next, target, source)?;
    route.insert(0, source.to_owned());
    Some(route.join(" → "))
}
