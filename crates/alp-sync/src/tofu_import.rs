//! Redrawing a diagram from OpenTofu text (CR-010, `docs/OPENTOFU.md` §12).
//!
//! A review proposes; [`apply`] makes the change with ordinary model commands, so that elements
//! that stay keep their places, and records everything as one undo step.

use crate::document::{ApplyOptions, DocumentEngine};
use alp_core::tofu::TofuFile;
use alp_core::tofu::{TofuData, TofuLink, TofuSidecar};
use alp_core::{ElementId, ElementKind, ModelCommand, PropValue};
use alp_render::text::TextMeasurer;
use alp_tofu::import::{declarations, import_with, ImportError, Imported, Node};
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
    /// The files added beside the five; they are saved with the diagram.
    pub files: Vec<TofuFile>,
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
    review_with(engine, text, &[])
}

/// The `.tfvars` files among `files`, as (name, text).
fn variable_files(files: &[TofuFile]) -> Vec<(String, String)> {
    files
        .iter()
        .filter(|f| !TofuFile::is_declarations(&f.name))
        .map(|f| (f.name.clone(), f.text.clone()))
        .collect()
}

/// [`review`] with the files the user added: `.tofu` and `.tf` text is already part of `text`;
/// `.tfvars` values only name the drawn resources.
///
/// # Errors
/// As [`review`].
pub fn review_with(
    engine: &DocumentEngine,
    text: &str,
    files: &[TofuFile],
) -> Result<TofuReview, ImportError> {
    let cloud = engine
        .tofu_resolution()
        .and_then(|r| r.cloud)
        .or_else(|| engine.sidecar().preset.clone())
        .ok_or(ImportError::Cloud)?;
    let imported = import_with(text, &cloud, &variable_files(files))?;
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
    let previously_kept: BTreeSet<&str> = match engine.tofu() {
        Some(TofuSidecar::V1(data)) => data
            .kept
            .iter()
            .filter_map(|k| k.address.as_deref())
            .collect(),
        _ => BTreeSet::new(),
    };
    let becoming_kept = now
        .keys()
        .filter(|address| {
            !previously_kept.contains(address.as_str())
                && imported
                    .data
                    .kept
                    .iter()
                    .any(|k| k.address.as_ref() == Some(*address))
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
        files: files.to_vec(),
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

    fn add_command(node: &Node, parent: Option<ElementId>) -> ModelCommand {
        let mut props = vec![("label".to_owned(), PropValue::Str(node.label.clone()))];
        if !node.module {
            props.push(("icon".to_owned(), PropValue::Str(node.icon.clone())));
        }
        let kind = if node.group { "group" } else { "service" };
        ModelCommand::AddElement {
            kind: ElementKind(kind.into()),
            id_hint: Some(node.name.clone()),
            props,
            parent,
        }
    }

    fn add(&mut self, node: &Node, parent: Option<ElementId>) -> Result<String, ApplyError> {
        let new = self.run(Self::add_command(node, parent))?;
        new.first()
            .and_then(|id| self.engine.element(*id))
            .map(|e| e.layout_key.clone())
            .ok_or_else(|| ApplyError::Refused("no element was made".into()))
    }

    /// Runs commands as one text change; `None` when the document cannot take that path (the
    /// document is then unchanged and the caller runs them one by one).
    fn bulk(&mut self, commands: &[ModelCommand]) -> Option<Vec<ElementId>> {
        let report = self
            .engine
            .apply_commands_bulk(commands, self.measurer, self.group)
            .ok()?;
        if report.refused.is_some() {
            return None;
        }
        self.changed = true;
        Some(report.new_elements)
    }

    /// Adds the waiting nodes, many in one step when the document allows it, and records their
    /// layout keys.
    fn flush_adds(
        &mut self,
        pending: &mut Vec<(&Node, Option<ElementId>)>,
        keys: &mut BTreeMap<String, String>,
    ) -> Result<(), ApplyError> {
        let waiting = std::mem::take(pending);
        if waiting.is_empty() {
            return Ok(());
        }
        let commands: Vec<ModelCommand> = waiting
            .iter()
            .map(|(n, p)| Self::add_command(n, *p))
            .collect();
        let made = if waiting.len() > 1 {
            self.bulk(&commands)
        } else {
            None
        };
        let Some(made) = made else {
            for (node, parent) in waiting {
                let key = self.add(node, parent)?;
                keys.insert(node.address.clone(), key);
            }
            return Ok(());
        };
        // Each new element goes to the waiting node it matches: same kind, label and container.
        let mut free: Vec<Option<(&Node, Option<ElementId>)>> =
            waiting.into_iter().map(Some).collect();
        for id in made {
            let Some(e) = self.engine.element(id).filter(|e| e.ends.is_none()) else {
                continue;
            };
            let slot = free.iter_mut().find(|w| {
                w.as_ref().is_some_and(|(n, p)| {
                    n.group == e.is_container && n.label == e.label && *p == e.parent
                })
            });
            if let Some(slot) = slot {
                if let Some((node, _)) = slot.take() {
                    keys.insert(node.address.clone(), e.layout_key.clone());
                }
            }
        }
        if free.iter().any(Option::is_some) {
            return Err(ApplyError::Refused("an element was not made".into()));
        }
        Ok(())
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

        // Containers come before their contents. New nodes wait and are added together, until
        // one needs a container that is itself still waiting.
        let mut keys: BTreeMap<String, String> = BTreeMap::new();
        let mut pending: Vec<(&Node, Option<ElementId>)> = Vec::new();
        for node in &review.imported.nodes {
            if node
                .parent
                .as_ref()
                .is_some_and(|p| pending.iter().any(|(n, _)| &n.address == p))
            {
                self.flush_adds(&mut pending, &mut keys)?;
            }
            let parent = node
                .parent
                .as_ref()
                .and_then(|p| keys.get(p))
                .and_then(|k| element(self.engine, k));
            let existing = now
                .get(&node.address)
                .filter(|k| element(self.engine, k).is_some())
                .cloned();
            match existing {
                None => pending.push((node, parent)),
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
                    keys.insert(node.address.clone(), key);
                }
            }
        }
        self.flush_adds(&mut pending, &mut keys)?;

        let sides = review.imported.sides.clone();
        let mut links: indexmap::IndexMap<String, TofuLink> = indexmap::IndexMap::new();
        // Each link takes a free connection between its ends; the ones that have none are made
        // together and handed out in the order they were asked for.
        let mut wanted: Vec<(&TofuLink, &String, &String, ElementId, ElementId)> = Vec::new();
        for link in &review.imported.links {
            let (Some(source), Some(target)) = (keys.get(&link.source), keys.get(&link.target))
            else {
                continue;
            };
            let (Some(a), Some(b)) = (element(self.engine, source), element(self.engine, target))
            else {
                continue;
            };
            wanted.push((link, source, target, a, b));
        }
        let mut taken: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut slots: Vec<Option<String>> = Vec::with_capacity(wanted.len());
        let mut connects: Vec<ModelCommand> = Vec::new();
        for (link, _, _, a, b) in &wanted {
            let free = self.edges(*a, *b).into_iter().find(|k| !taken.contains(k));
            match &free {
                Some(k) => {
                    taken.insert(k.clone());
                }
                None => connects.push(ModelCommand::Connect {
                    from: *a,
                    to: *b,
                    props: connection_props(link, &sides),
                }),
            }
            slots.push(free);
        }
        let made = if connects.len() > 1 {
            self.bulk(&connects)
        } else {
            None
        };
        if made.is_none() {
            // One at a time, as an edit on the canvas would.
            for ((link, _, _, a, b), slot) in wanted.iter().zip(slots.iter_mut()) {
                if slot.is_none() {
                    self.run(ModelCommand::Connect {
                        from: *a,
                        to: *b,
                        props: connection_props(link, &sides),
                    })?;
                    *slot = self
                        .edges(*a, *b)
                        .into_iter()
                        .find(|k| !taken.contains(k) && !links.contains_key(k));
                    if let Some(k) = slot {
                        taken.insert(k.clone());
                    }
                }
            }
        } else if let Some(made) = made {
            let mut edges: Vec<Option<(String, (ElementId, ElementId))>> = made
                .into_iter()
                .filter_map(|id| self.engine.element(id))
                .filter_map(|e| Some((e.layout_key.clone(), e.ends?)))
                .map(Some)
                .collect();
            for ((_, _, _, a, b), slot) in wanted.iter().zip(slots.iter_mut()) {
                if slot.is_none() {
                    let found = edges.iter_mut().find(|e| {
                        e.as_ref()
                            .is_some_and(|(_, ends)| *ends == (*a, *b) || *ends == (*b, *a))
                    });
                    *slot = found.and_then(Option::take).map(|(k, _)| k);
                }
            }
        }
        for ((link, source, target, _, _), slot) in wanted.iter().zip(slots) {
            let key = slot.ok_or_else(|| ApplyError::Refused("no connection was made".into()))?;
            let mut link = (*link).clone();
            link.source.clone_from(source);
            link.target.clone_from(target);
            links.insert(key, link);
        }

        let mut data = review.imported.data.clone();
        data.strict = old.strict;
        data.extra = old.extra;
        data.files.clone_from(&review.files);
        data.resources = std::mem::take(&mut data.resources)
            .into_iter()
            .filter_map(|(address, r)| Some((keys.get(&address)?.clone(), r)))
            .collect();
        data.links = links;
        for k in &mut data.kept {
            k.group = k.group.as_ref().and_then(|a| keys.get(a).cloned());
        }
        self.changed |= self.engine.set_tofu_in_group(data, self.group);
        // Most of the diagram is new: lay it all out, as for pasted Mermaid (spec §9), in the
        // same undo step. An established diagram keeps the positions its owner chose.
        let drawn = review.imported.nodes.len();
        if drawn > 0 && review.additions.len() * 2 > drawn {
            self.changed |= self.engine.auto_arrange_in_group(self.measurer, self.group);
        }
        Ok(())
    }

    /// Whether an element stands for a resource (and so containment may move out of it).
    fn is_resource(&self, id: Option<ElementId>, now: &BTreeMap<String, String>) -> bool {
        id.and_then(|i| self.engine.element(i))
            .is_some_and(|e| now.values().any(|k| *k == e.layout_key))
    }
}

/// What a new connection shows: a reference from the kept text carries its label and an arrow.
fn connection_props(
    link: &TofuLink,
    sides: &BTreeMap<(String, String), (String, String)>,
) -> Vec<(String, PropValue)> {
    let mut props = Vec::new();
    if let Some((from, to)) = sides.get(&(link.source.clone(), link.target.clone())) {
        props.push(("from_port".to_owned(), PropValue::Str(from.clone())));
        props.push(("to_port".to_owned(), PropValue::Str(to.clone())));
    }
    if link.relation == alp_tofu::relations::REFERENCE {
        if let Some(alp_core::tofu::TofuValue::String { value }) = link.args.get("label") {
            props.push(("label".to_owned(), PropValue::Str(value.clone())));
        }
        props.push(("to_arrow".to_owned(), PropValue::Bool(true)));
    }
    props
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
    let stored: Vec<TofuFile> = match engine.tofu() {
        Some(TofuSidecar::V1(d)) => d.files.clone(),
        _ => Vec::new(),
    };
    let current = engine.tofu_generate().zip(cloud).and_then(|(g, cloud)| {
        let text: Vec<_> = g.files.iter().filter(|f| !f.is_empty()).cloned().collect();
        import_with(&text.join("\n"), &cloud, &variable_files(&stored)).ok()
    });
    if current.as_ref() == Some(&review.imported) && stored == review.files {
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
