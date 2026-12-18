//! Which resource each node of a diagram stands for (`docs/OPENTOFU.md` §7). Pure and read-only:
//! viewing a diagram never changes its stored data.

use crate::catalogue::{self, Catalogue};
use alp_core::{InfraGraph, TofuData, TofuSidecar};
use std::collections::{BTreeMap, HashSet};

/// A problem code from the closed set of `docs/OPENTOFU.md` §16. Wording belongs to the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    /// The stored cloud and the chosen preset disagree.
    Conflict,
    /// An icon stands for several resource types and none is chosen.
    TypeNeeded,
    /// A stored entry's type does not fit its node's icon.
    TypeMismatch,
    /// A node or group that stands for no resource.
    Unmapped,
    /// A connection without a relation.
    UnmappedEdge,
    /// Relations that could not be tied to one connection.
    AmbiguousLink,
    /// The data is from a newer version and is read-only.
    FutureVersion,
}

impl Code {
    /// The stable name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Conflict => "tofu.conflict",
            Self::TypeNeeded => "tofu.type_needed",
            Self::TypeMismatch => "tofu.type_mismatch",
            Self::Unmapped => "tofu.unmapped",
            Self::UnmappedEdge => "tofu.unmapped_edge",
            Self::AmbiguousLink => "tofu.ambiguous_link",
            Self::FutureVersion => "tofu.future_version",
        }
    }
}

/// One problem, attached to a layout key when it concerns one element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// What is wrong.
    pub code: Code,
    /// The node or connection.
    pub key: Option<String>,
}

/// A node that stands for a resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mapped {
    /// Layout key of the node.
    pub key: String,
    /// Full provider type.
    pub resource_type: String,
    /// HCL name.
    pub name: String,
    /// Not stored yet: it follows from the icon.
    pub implicit: bool,
}

/// What the diagram means in OpenTofu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resolution {
    /// The active cloud, if the diagram has one.
    pub cloud: Option<String>,
    /// True when code can be generated: a catalogue for the cloud, no conflict, readable data.
    pub available: bool,
    /// Resources in diagram order.
    pub resources: Vec<Mapped>,
    /// Layout keys whose icon requires an explicit type choice.
    pub choices: std::collections::BTreeMap<String, Vec<String>>,
    /// Generated parent references by node and inspector path.
    pub inherited: BTreeMap<String, BTreeMap<String, String>>,
    /// Connections a relation can be attached to: direct, with a resource at both ends.
    pub relatable: Vec<String>,
    /// Written ends of each relatable connection.
    pub ends: BTreeMap<String, (String, String)>,
    /// "Strictly align with OpenTofu" is on.
    pub strict: bool,
    /// With Strict on, the nodes, groups and connections that generate nothing.
    pub excluded: Vec<(String, Code)>,
    /// Problems in diagram order.
    pub problems: Vec<Problem>,
}

/// The catalogue of a cloud.
pub fn catalogue_for(cloud: &str) -> Option<&'static Catalogue> {
    match cloud {
        "aws" => Some(catalogue::aws()),
        "azure" => Some(catalogue::azure()),
        "gcp" => Some(catalogue::gcp()),
        _ => None,
    }
}

/// The HCL name for a new resource on the node `key`, before making it unique.
pub fn hcl_name(key: &str) -> String {
    let mut name: String = key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
        name.insert(0, '_');
    }
    name
}

/// Resolves a diagram. `preset` is the preset stored with the document; `locked` is the cloud the
/// document was first seen to have, which later icons never change. `graph.cloud` is the preset,
/// or else the cloud the icons point to now.
pub fn resolve(
    graph: &InfraGraph,
    tofu: Option<&TofuSidecar>,
    preset: Option<&str>,
    locked: Option<&str>,
) -> Resolution {
    let mut out = Resolution::default();
    let problem = |code, key: Option<&str>| Problem {
        code,
        key: key.map(str::to_owned),
    };
    let data: Option<&TofuData> = match tofu {
        Some(TofuSidecar::V1(d)) => Some(d),
        Some(TofuSidecar::Opaque(_)) => {
            out.cloud = preset.map(str::to_owned).or_else(|| graph.cloud.clone());
            out.problems.push(problem(Code::FutureVersion, None));
            return out;
        }
        None => None,
    };
    let stored = data.and_then(|d| d.cloud.as_deref());
    out.cloud = preset
        .or(stored)
        .or(locked)
        .or(graph.cloud.as_deref())
        .map(str::to_owned);
    if preset.zip(stored).is_some_and(|(p, s)| p != s) {
        out.problems.push(problem(Code::Conflict, None));
        return out;
    }
    let Some(catalogue) = out.cloud.as_deref().and_then(catalogue_for) else {
        return out;
    };
    out.available = true;

    // Names already taken, by stored resources and by kept declarations.
    let mut taken: HashSet<(String, String)> = HashSet::new();
    if let Some(d) = data {
        for r in d.resources.values() {
            taken.insert((r.resource_type.clone(), r.name.clone()));
        }
        for address in d.kept.iter().filter_map(|k| k.address.as_deref()) {
            if let Some((t, n)) = address.split_once('.') {
                taken.insert((t.to_owned(), n.to_owned()));
            }
        }
    }

    for node in &graph.nodes {
        // A kept declaration may have a canvas proxy. Its original HCL is emitted verbatim;
        // do not infer a second generated resource from the proxy's icon.
        if data.is_some_and(|d| {
            d.kept.iter().any(|k| {
                k.group.as_deref() == Some(node.key.as_str())
                    && k.address
                        .as_deref()
                        .is_some_and(|a| !a.starts_with("module."))
            })
        }) {
            continue;
        }
        let icon = node.icon.as_deref().unwrap_or("");
        let types: Vec<&str> = catalogue
            .types_for_icon(icon)
            // The generic Cloud Network artwork also exists as an unrelated service.
            .filter(|t| node.group || t.resource_type != "google_compute_subnetwork")
            .map(|r| r.resource_type.as_str())
            .collect();
        if let Some(entry) = data.and_then(|d| d.resources.get(&node.key)) {
            if types.contains(&entry.resource_type.as_str()) {
                out.resources.push(Mapped {
                    key: node.key.clone(),
                    resource_type: entry.resource_type.clone(),
                    name: entry.name.clone(),
                    implicit: false,
                });
            } else {
                out.problems
                    .push(problem(Code::TypeMismatch, Some(&node.key)));
            }
            continue;
        }
        if types.len() > 1 {
            out.choices.insert(
                node.key.clone(),
                types.iter().map(|t| (*t).to_owned()).collect(),
            );
        }
        match types[..] {
            [] if node.junction => {}
            [] => out.problems.push(problem(Code::Unmapped, Some(&node.key))),
            [only] => {
                let base = hcl_name(&node.key);
                let mut name = base.clone();
                let mut n = 1;
                while !taken.insert((only.to_owned(), name.clone())) {
                    n += 1;
                    name = format!("{base}_{n}");
                }
                out.resources.push(Mapped {
                    key: node.key.clone(),
                    resource_type: only.to_owned(),
                    name,
                    implicit: true,
                });
            }
            _ => out
                .problems
                .push(problem(Code::TypeNeeded, Some(&node.key))),
        }
    }

    let mapped: HashSet<&str> = out.resources.iter().map(|m| m.key.as_str()).collect();
    out.relatable = graph
        .edges
        .iter()
        .filter(|e| {
            !e.indirect && mapped.contains(e.from.as_str()) && mapped.contains(e.to.as_str())
        })
        .map(|e| e.key.clone())
        .collect();
    out.ends = graph
        .edges
        .iter()
        .filter(|e| out.relatable.contains(&e.key))
        .map(|e| (e.key.clone(), (e.from.clone(), e.to.clone())))
        .collect();
    for edge in &graph.edges {
        if !data.is_some_and(|d| d.links.contains_key(&edge.key)) {
            out.problems
                .push(problem(Code::UnmappedEdge, Some(&edge.key)));
        }
    }
    if data.is_some_and(|d| !d.unresolved_links.is_empty()) {
        out.problems.push(problem(Code::AmbiguousLink, None));
    }
    out.strict = data.is_some_and(|d| d.strict);
    if let Some(d) = data.filter(|_| out.strict) {
        let live: HashSet<(&str, &str)> = crate::relations::live(&out, d)
            .map(|l| (l.source.as_str(), l.target.as_str()))
            .collect();
        let related = |key: &str| {
            out.ends.get(key).is_some_and(|(a, b)| {
                d.links.contains_key(key)
                    && (live.contains(&(a.as_str(), b.as_str()))
                        || live.contains(&(b.as_str(), a.as_str())))
            })
        };
        out.excluded = out
            .problems
            .iter()
            .filter(|p| !matches!(p.code, Code::UnmappedEdge | Code::AmbiguousLink))
            .filter_map(|p| Some((p.key.clone()?, p.code)))
            .chain(
                graph
                    .edges
                    .iter()
                    .filter(|e| !related(&e.key))
                    .map(|e| (e.key.clone(), Code::UnmappedEdge)),
            )
            .collect();
    }
    out.inherited = crate::generate::inherited(graph, &out, catalogue);
    out
}
