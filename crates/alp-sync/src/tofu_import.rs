//! Redrawing a diagram from OpenTofu text (CR-010, `docs/OPENTOFU.md` §12).
//!
//! A review proposes; [`apply`] makes the change with ordinary model commands, so that elements
//! that stay keep their places, and records everything as one undo step.

use crate::document::{ApplyOptions, DocumentEngine};
use alp_core::tofu::{TofuData, TofuLink, TofuSidecar};
use alp_core::{ElementId, ElementKind, ModelCommand, PropValue};
use alp_render::text::TextMeasurer;
use alp_tofu::import::{declarations, import, ImportError, Imported, Node};
use std::collections::{BTreeMap, BTreeSet};

/// What the text would do to the diagram.
#[derive(Debug, Clone, PartialEq)]
pub struct TofuReview {
    /// The document revision it was made against.
    pub revision: u64,
    /// The proposal.
    pub imported: Imported,
    /// Addresses that get a new element.
    pub additions: Vec<String>,
    /// Elements that go, by address.
    pub removals: Vec<String>,
    /// Elements that stay and get different values.
    pub updates: usize,
    /// Connections the text makes that are not there now, as `relation: a → b`.
    pub links_added: Vec<String>,
    /// Connections there now that the text no longer makes.
    pub links_removed: Vec<String>,
    /// Addresses drawn now whose declaration will be kept as text instead.
    pub becoming_kept: Vec<String>,
}

/// Splits a pasted buffer that holds several of the five files into them, keeping each
/// declaration's bytes. `None` when everything belongs to one file, so the paste stays put.
#[must_use]
pub fn split_sections(text: &str) -> Option<[String; 5]> {
    let mut parts: [Vec<&str>; 5] = Default::default();
    for d in alp_tofu::hcl::parse(text).ok()? {
        let at = match d.block.kind.as_str() {
            "terraform" => 0,
            "provider" => 1,
            "variable" => 2,
            "output" => 4,
            _ => 3,
        };
        parts[at].push(text.get(d.span)?);
    }
    if parts.iter().filter(|p| !p.is_empty()).count() < 2 {
        return None;
    }
    Some(parts.map(|p| p.join("\n")))
}

/// Why a reviewed redraw cannot be made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyError {
    /// The document changed after the review (`A10`).
    Stale,
    /// The diagram cannot take OpenTofu.
    Unavailable,
    /// The result would not fit in the file (`tofu.limit`).
    TooLarge,
    /// A canvas edit was refused.
    Refused(String),
}

/// The elements that stand for resources and modules now, by address.
fn standing(engine: &DocumentEngine) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(resolution) = engine.tofu_resolution() {
        for m in resolution.resources {
            out.insert(format!("{}.{}", m.resource_type, m.name), m.key);
        }
    }
    if let Some(TofuSidecar::V1(data)) = engine.tofu() {
        for k in &data.kept {
            if let (Some(address), Some(group)) = (&k.address, &k.group) {
                out.insert(address.clone(), group.clone());
            }
        }
    }
    out
}

/// Reads `text` and says what redrawing from it would change. Changes nothing.
///
/// # Errors
/// As [`import`]; `Cloud` also when the diagram has no cloud.
pub fn review(engine: &DocumentEngine, text: &str) -> Result<TofuReview, ImportError> {
    let cloud = engine
        .tofu_resolution()
        .and_then(|r| r.cloud)
        .or_else(|| engine.sidecar().preset.clone())
        .ok_or(ImportError::Cloud)?;
    let imported = import(text, &cloud)?;
    let now = standing(engine);
    let next: BTreeSet<&str> = imported.nodes.iter().map(|n| n.address.as_str()).collect();
    let removals: Vec<String> = now
        .keys()
        .filter(|a| !next.contains(a.as_str()))
        .cloned()
        .collect();
    let declares_nothing = imported.nodes.is_empty()
        && imported
            .data
            .kept
            .iter()
            .all(|k| k.address.is_none() && k.section == "main");
    if declares_nothing && !removals.is_empty() {
        return Err(ImportError::Empty);
    }
    let becoming_kept = removals
        .iter()
        .filter(|a| {
            imported
                .data
                .kept
                .iter()
                .any(|k| k.address.as_ref() == Some(*a))
        })
        .cloned()
        .collect();
    let written = engine
        .tofu_generate()
        .map(|g| declarations(&g.files[3]))
        .unwrap_or_default();
    let read = declarations(text);
    let updates = next
        .iter()
        .filter(|a| now.contains_key(**a) && written.get(**a) != read.get(**a))
        .count();
    let shown = |relation: &str, a: &str, b: &str| format!("{relation}: {a} → {b}");
    let address: BTreeMap<&str, &str> = now.iter().map(|(a, k)| (k.as_str(), a.as_str())).collect();
    let before: BTreeSet<String> = match engine.tofu() {
        Some(TofuSidecar::V1(d)) => d
            .links
            .values()
            .filter_map(|l| {
                Some(shown(
                    &l.relation,
                    address.get(l.source.as_str())?,
                    address.get(l.target.as_str())?,
                ))
            })
            .collect(),
        _ => BTreeSet::new(),
    };
    let after: BTreeSet<String> = imported
        .links
        .iter()
        .map(|l| shown(&l.relation, &l.source, &l.target))
        .collect();
    Ok(TofuReview {
        links_added: after.difference(&before).cloned().collect(),
        links_removed: before.difference(&after).cloned().collect(),
        revision: engine.revision(),
        additions: next
            .iter()
            .filter(|a| !now.contains_key(**a))
            .map(|a| (*a).to_owned())
            .collect(),
        removals,
        updates,
        becoming_kept,
        imported,
    })
}

fn element(engine: &DocumentEngine, key: &str) -> Option<ElementId> {
    engine
        .elements()
        .iter()
        .find(|e| e.ends.is_none() && e.layout_key == key)
        .map(|e| e.id)
}

struct Step<'a> {
    engine: &'a mut DocumentEngine,
    measurer: &'a dyn TextMeasurer,
    group: u64,
    changed: bool,
}

impl Step<'_> {
    /// Runs a command in the group and returns the elements it made.
    fn run(&mut self, command: ModelCommand) -> Result<Vec<ElementId>, ApplyError> {
        let options = ApplyOptions {
            coalesce: Some(self.group),
            ..ApplyOptions::default()
        };
        let report = self
            .engine
            .apply_command_opts(command, self.measurer, options)
            .map_err(|e| ApplyError::Refused(e.to_string()))?;
        if let Some(why) = report.refused {
            return Err(ApplyError::Refused(why));
        }
        self.changed = true;
        Ok(report.new_elements)
    }

    fn add(&mut self, node: &Node, parent: Option<ElementId>) -> Result<String, ApplyError> {
        let mut props = vec![("label".to_owned(), PropValue::Str(node.name.clone()))];
        if !node.module {
            props.push(("icon".to_owned(), PropValue::Str(node.icon.clone())));
        }
        let kind = if node.group { "group" } else { "service" };
        let new = self.run(ModelCommand::AddElement {
            kind: ElementKind(kind.into()),
            id_hint: Some(node.name.clone()),
            props,
            parent,
        })?;
        new.first()
            .and_then(|id| self.engine.element(*id))
            .map(|e| e.layout_key.clone())
            .ok_or_else(|| ApplyError::Refused("no element was made".into()))
    }

    /// The connections between two elements, as layout keys with their direction.
    fn edges(&self, a: ElementId, b: ElementId) -> Vec<String> {
        self.engine
            .elements()
            .iter()
            .filter(|e| e.ends.is_some_and(|ends| ends == (a, b) || ends == (b, a)))
            .map(|e| e.layout_key.clone())
            .collect()
    }

    fn redraw(&mut self, review: &TofuReview) -> Result<(), ApplyError> {
        let now = standing(self.engine);
        let old: TofuData = match self.engine.tofu() {
            Some(TofuSidecar::V1(d)) => (**d).clone(),
            None => TofuData::default(),
            Some(TofuSidecar::Opaque(_)) => return Err(ApplyError::Unavailable),
        };

        // Connections the text no longer makes, before their ends move or go.
        let wanted: Vec<(&str, &str)> = review
            .imported
            .links
            .iter()
            .filter_map(|l| Some((now.get(&l.source)?.as_str(), now.get(&l.target)?.as_str())))
            .collect();
        let mut left = wanted.clone();
        let gone: Vec<ElementId> = old
            .links
            .iter()
            .filter(|(_, l)| {
                let same = left
                    .iter()
                    .position(|(s, t)| *s == l.source && *t == l.target);
                same.map(|i| left.remove(i)).is_none()
            })
            .filter_map(|(key, _)| {
                self.engine
                    .elements()
                    .iter()
                    .find(|e| e.ends.is_some() && &e.layout_key == key)
                    .map(|e| e.id)
            })
            .collect();
        if !gone.is_empty() {
            self.run(ModelCommand::RemoveElements {
                ids: gone,
                keep_children: true,
            })?;
        }

        for address in &review.removals {
            if let Some(id) = now.get(address).and_then(|k| element(self.engine, k)) {
                self.run(ModelCommand::RemoveElements {
                    ids: vec![id],
                    keep_children: true,
                })?;
            }
        }

        // Containers come before their contents.
        let mut keys: BTreeMap<String, String> = BTreeMap::new();
        for node in &review.imported.nodes {
            let parent = node
                .parent
                .as_ref()
                .and_then(|p| keys.get(p))
                .and_then(|k| element(self.engine, k));
            let existing = now
                .get(&node.address)
                .filter(|k| element(self.engine, k).is_some())
                .cloned();
            let key = match existing {
                None => self.add(node, parent)?,
                Some(key) => {
                    let id = element(self.engine, &key).ok_or(ApplyError::Stale)?;
                    let at = self.engine.element(id).and_then(|e| e.parent);
                    // A diagram-only group around a top-level resource is left as it is.
                    if at != parent && (parent.is_some() || self.is_resource(at, &now)) {
                        self.run(ModelCommand::Reparent {
                            ids: vec![id],
                            parent,
                        })?;
                    }
                    key
                }
            };
            keys.insert(node.address.clone(), key);
        }

        let mut links: indexmap::IndexMap<String, TofuLink> = indexmap::IndexMap::new();
        for link in &review.imported.links {
            let (Some(source), Some(target)) = (keys.get(&link.source), keys.get(&link.target))
            else {
                continue;
            };
            let (Some(a), Some(b)) = (element(self.engine, source), element(self.engine, target))
            else {
                continue;
            };
            let free = self
                .edges(a, b)
                .into_iter()
                .find(|k| !links.contains_key(k));
            let key = match free {
                Some(k) => k,
                None => {
                    self.run(ModelCommand::Connect {
                        from: a,
                        to: b,
                        props: Vec::new(),
                    })?;
                    self.edges(a, b)
                        .into_iter()
                        .find(|k| !links.contains_key(k))
                        .ok_or_else(|| ApplyError::Refused("no connection was made".into()))?
                }
            };
            let mut link = link.clone();
            link.source.clone_from(source);
            link.target.clone_from(target);
            links.insert(key, link);
        }

        let mut data = review.imported.data.clone();
        data.strict = old.strict;
        data.extra = old.extra;
        data.resources = std::mem::take(&mut data.resources)
            .into_iter()
            .filter_map(|(address, r)| Some((keys.get(&address)?.clone(), r)))
            .collect();
        data.links = links;
        for k in &mut data.kept {
            k.group = k.group.as_ref().and_then(|a| keys.get(a).cloned());
        }
        self.changed |= self.engine.set_tofu_in_group(data, self.group);
        Ok(())
    }

    /// Whether an element stands for a resource (and so containment may move out of it).
    fn is_resource(&self, id: Option<ElementId>, now: &BTreeMap<String, String>) -> bool {
        id.and_then(|i| self.engine.element(i))
            .is_some_and(|e| now.values().any(|k| *k == e.layout_key))
    }
}

/// Makes the reviewed change as one undo step.
///
/// # Errors
/// [`ApplyError`]; the document is then as before.
pub fn apply(
    engine: &mut DocumentEngine,
    review: &TofuReview,
    measurer: &dyn TextMeasurer,
) -> Result<(), ApplyError> {
    if engine.revision() != review.revision {
        return Err(ApplyError::Stale);
    }
    if engine.tofu_resolution().is_none() {
        return Err(ApplyError::Unavailable);
    }
    // Text that reads the same as what the diagram already says makes no undo step.
    let cloud = engine.tofu_resolution().and_then(|r| r.cloud);
    let current = engine.tofu_generate().zip(cloud).and_then(|(g, cloud)| {
        let text: Vec<_> = g.files.iter().filter(|f| !f.is_empty()).cloned().collect();
        import(&text.join("\n"), &cloud).ok()
    });
    if current.as_ref() == Some(&review.imported) {
        return Ok(());
    }
    // A key no other gesture uses.
    let group = (1 << 62) | review.revision;
    let mut step = Step {
        engine,
        measurer,
        group,
        changed: false,
    };
    let result = step.redraw(review);
    // A block over the cap would be written and then not load, so test the real bytes.
    let result = result.and_then(|()| {
        if step.engine.layout_loads() {
            Ok(())
        } else {
            Err(ApplyError::TooLarge)
        }
    });
    if result.is_err() && step.changed {
        step.engine.abandon_step();
    }
    result
}
