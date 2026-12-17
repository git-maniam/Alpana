//! The five files of a diagram (`docs/OPENTOFU.md` §8). Deterministic: the same diagram and
//! data give the same bytes. Nothing is guessed: a required value that is not known becomes a
//! `# TODO` line.
//!
//! The stored data is untrusted, so only arguments and blocks the catalogue lists are written.
//! Anything else (a `provisioner`, `lifecycle`, `count`, ...) stays in the data and is reported.
//! Kept declarations are the one exception: they are copied as they are, and counted.
//!
//! Of the relations, only dependency is generated; Strict exclusion is not applied yet.

use crate::catalogue::{Block, Catalogue, Field, Resource};
use crate::relations;
use crate::resolve::{hcl_name, Resolution};
use crate::write::{is_identifier, is_traversal, quoted, value, Body};
use alp_core::{InfraGraph, TofuBlock, TofuData, TofuResource, TofuSidecar, TofuValue};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The section names, which are also the file names without `.tofu`.
pub const SECTIONS: [&str; 5] = ["versions", "providers", "variables", "main", "outputs"];

/// What one resource still needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    /// `type.name`.
    pub address: String,
    /// Layout key of its node; `None` for a companion.
    pub key: Option<String>,
    /// Arguments the provider requires that have no value (`tofu.missing_argument`).
    pub missing: Vec<String>,
    /// Alternatives of which only one is allowed and several are given (`tofu.conflict`).
    pub conflicting: Vec<String>,
    /// Arguments worth filling that have no value.
    pub to_fill: Vec<String>,
    /// Stored arguments and blocks that are not in the catalogue, so are not written.
    pub ignored: Vec<String>,
}

/// Generated code.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Generated {
    /// Text of each of [`SECTIONS`]; empty or ending in one newline.
    pub files: [String; 5],
    /// Provider arguments without a value.
    pub provider_missing: Vec<String>,
    /// Stored provider arguments that are not written.
    pub provider_ignored: Vec<String>,
    /// Dependencies left out because they close a cycle, as `a → b → a` (`tofu.cycle`).
    pub cycles: Vec<String>,
    /// Declarations copied unchecked from the stored data.
    pub kept: usize,
    /// One entry per resource block, in output order.
    pub summary: Vec<Summary>,
}

/// One resource block before ordering.
struct Draft {
    resource_type: String,
    name: String,
    body: Body,
    needs: BTreeSet<String>,
    summary: Summary,
}

/// What a field or block can draw on.
struct Context<'a> {
    /// Addresses of the node's ancestors, nearest first, as `(type, name)`.
    ancestors: Vec<(&'a str, &'a str)>,
    /// Companions that hold this node's parent, by type.
    via: BTreeMap<String, String>,
}

impl Context<'_> {
    /// The reference that containment gives a field, if any.
    fn parent_ref(&self, field: &Field) -> Option<TofuValue> {
        for target in &field.refs {
            let (t, attribute) = target.split_once('.')?;
            let name = self
                .via
                .get(t)
                .map(String::as_str)
                .or_else(|| self.ancestors.iter().find(|a| a.0 == t).map(|a| a.1));
            if let Some(name) = name {
                return Some(TofuValue::Ref {
                    address: format!("{t}.{name}"),
                    path: attribute.to_owned(),
                });
            }
        }
        None
    }
}

pub(crate) fn is_list(field: &Field) -> bool {
    matches!(
        field.value_type.get(0).and_then(|k| k.as_str()),
        Some("list" | "set")
    )
}

/// The value of a catalogue field: containment first, then the stored value.
fn field_value(field: &Field, stored: Option<&TofuValue>, cx: &Context<'_>) -> Option<TofuValue> {
    let parent = field.parent.then(|| cx.parent_ref(field)).flatten();
    match parent {
        None => stored.cloned(),
        Some(first) if is_list(field) => {
            let mut items = vec![first];
            if let Some(TofuValue::List { value }) = stored {
                for v in value {
                    if !items.contains(v) {
                        items.push(v.clone());
                    }
                }
            }
            Some(TofuValue::List { value: items })
        }
        Some(only) => Some(only),
    }
}

/// Addresses a value refers to.
fn collect_refs(v: &TofuValue, out: &mut BTreeSet<String>) {
    match v {
        TofuValue::Ref { address, .. } if is_traversal(address) => {
            out.insert(address.clone());
        }
        TofuValue::List { value } => value.iter().for_each(|v| collect_refs(v, out)),
        TofuValue::Object { value } => value.values().for_each(|v| collect_refs(v, out)),
        _ => {}
    }
}

/// A stored name as it may be shown: anything odd is escaped.
fn shown(name: &str) -> String {
    if is_identifier(name) {
        name.to_owned()
    } else {
        quoted(name)
    }
}

/// Writes the catalogue's arguments and blocks of one block level.
#[allow(clippy::too_many_arguments)]
fn members<'a>(
    body: &mut Body,
    depth: usize,
    fields: &[Field],
    blocks: &[Block],
    args: impl Iterator<Item = (&'a String, &'a TofuValue)> + Clone,
    stored_blocks: &[TofuBlock],
    cx: &Context<'_>,
    prefix: &str,
    draft: (&mut BTreeSet<String>, &mut Summary),
) {
    let (needs, summary) = draft;
    let mut attrs: Vec<(String, TofuValue)> = Vec::new();
    for f in fields {
        let stored = args.clone().find(|(k, _)| **k == f.name).map(|(_, v)| v);
        match field_value(f, stored, cx) {
            Some(v) => attrs.push((f.name.clone(), v)),
            None => {
                let name = format!("{prefix}{}", f.name);
                if f.required {
                    body.comment(&format!("TODO: {name}"));
                    summary.missing.push(name);
                } else if f.asked {
                    summary.to_fill.push(name);
                }
            }
        }
    }
    for (k, _) in args {
        if !fields.iter().any(|f| &f.name == k) {
            summary.ignored.push(format!("{prefix}{}", shown(k)));
        }
    }
    for (_, v) in &attrs {
        collect_refs(v, needs);
    }
    let lines: Vec<(String, String)> = attrs.iter().map(|(k, v)| (k.clone(), value(v))).collect();
    body.attributes(&lines);

    let empty = TofuBlock::default();
    for spec in blocks {
        let mut found: Vec<&TofuBlock> = stored_blocks
            .iter()
            .filter(|b| b.block_type == spec.name)
            .collect();
        let inherited = spec
            .fields
            .iter()
            .any(|f| f.parent && cx.parent_ref(f).is_some());
        let minimum = spec.initial_count().max(usize::from(inherited));
        if found.len() < minimum {
            found.resize(minimum, &empty);
        }
        // A single containment edge describes only the first instance (e.g. a VM's primary NIC).
        let detached = Context {
            ancestors: Vec::new(),
            via: BTreeMap::new(),
        };
        for (ordinal, stored) in found.into_iter().enumerate() {
            let mut inner = Body::new(depth + 1);
            members(
                &mut inner,
                depth + 1,
                &spec.fields,
                &spec.blocks,
                stored.args.iter(),
                &stored.blocks,
                if ordinal == 0 { cx } else { &detached },
                &format!("{prefix}{}.", spec.name),
                (needs, summary),
            );
            body.block(&spec.name, &inner);
        }
    }
    for b in stored_blocks {
        if !blocks.iter().any(|s| s.name == b.block_type) {
            summary
                .ignored
                .push(format!("{prefix}{}", shown(&b.block_type)));
        }
    }
}

fn draft(
    spec: &Resource,
    name: String,
    key: Option<&str>,
    stored: Option<&TofuResource>,
    cx: &Context<'_>,
) -> Draft {
    let mut body = Body::new(1);
    let mut needs = BTreeSet::new();
    let mut summary = Summary {
        address: format!("{}.{name}", spec.resource_type),
        key: key.map(str::to_owned),
        missing: Vec::new(),
        conflicting: Vec::new(),
        to_fill: Vec::new(),
        ignored: Vec::new(),
    };
    let args = stored.map(|r| &r.args);
    let blocks = stored.map_or(&[][..], |r| &r.blocks[..]);
    // A rule that one of several names must be present, such as a load balancer's subnets.
    for rule in &spec.one_of {
        // Only what will be written counts.
        let given = |n: &&String| {
            spec.field(n).is_some_and(|f| {
                args.is_some_and(|a| a.contains_key(*n)) || (f.parent && cx.parent_ref(f).is_some())
            }) || (spec.blocks.iter().any(|b| &&b.name == n)
                && blocks.iter().any(|b| &&b.block_type == n))
        };
        let present = rule.names.iter().filter(given).count();
        let names = rule.names.join(" or ");
        if present == 0 {
            body.comment(&format!("TODO: {names}"));
            summary.missing.push(names);
        } else if present > 1 && rule.exclusive {
            body.comment(&format!("TODO: only one of {names}"));
            summary.conflicting.push(names);
        }
    }
    static NONE: std::sync::LazyLock<indexmap::IndexMap<String, TofuValue>> =
        std::sync::LazyLock::new(indexmap::IndexMap::new);
    members(
        &mut body,
        1,
        &spec.fields,
        &spec.blocks,
        args.unwrap_or(&NONE).iter(),
        blocks,
        cx,
        "",
        (&mut needs, &mut summary),
    );
    Draft {
        resource_type: spec.resource_type.clone(),
        name,
        body,
        needs,
        summary,
    }
}

/// Containment parents that need a companion (a subnet group), for one resource.
fn companions<'a>(
    catalogue: &'a Catalogue,
    spec: &Resource,
    cx: &Context<'_>,
) -> Vec<(&'a Resource, &'static str)> {
    spec.fields
        .iter()
        .filter(|f| f.parent)
        .flat_map(|f| &f.refs)
        .filter_map(|r| catalogue.get(r.split('.').next()?))
        .filter(|c| !c.drawable())
        // Only when the node really sits in something the companion can list.
        .filter(|c| {
            c.fields
                .iter()
                .any(|f| f.parent && cx.parent_ref(f).is_some())
        })
        .map(|c| (c, "subnet_group"))
        .collect()
}

/// Writes `depends_on` for the dependency links, leaving out any that would close a cycle with
/// the references already made.
fn depend(
    drafts: &mut [Draft],
    resolution: &Resolution,
    data: &TofuData,
    cycles: &mut Vec<String>,
) {
    let address: HashMap<&str, String> = drafts
        .iter()
        .filter_map(|d| Some((d.summary.key.as_deref()?, d.summary.address.clone())))
        .collect();
    let mut needs: BTreeMap<String, BTreeSet<String>> = drafts
        .iter()
        .map(|d| (d.summary.address.clone(), d.needs.clone()))
        .collect();
    let mut added: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for link in relations::live(resolution, data).filter(|l| l.relation == relations::DEPENDENCY) {
        let ends = address
            .get(link.source.as_str())
            .zip(address.get(link.target.as_str()));
        let Some((source, target)) = ends else {
            continue;
        };
        if let Some(cycle) = relations::cycle(&needs, source, target) {
            cycles.push(cycle);
        } else {
            needs
                .entry(source.clone())
                .or_default()
                .insert(target.clone());
            added
                .entry(source.clone())
                .or_default()
                .insert(target.clone());
        }
    }
    for d in drafts {
        let Some(targets) = added.remove(&d.summary.address) else {
            continue;
        };
        d.needs.extend(targets.iter().cloned());
        let targets: Vec<_> = targets.into_iter().collect();
        let mut head = Body::new(1);
        head.attributes(&[("depends_on".to_owned(), format!("[{}]", targets.join(", ")))]);
        if !d.body.text.is_empty() {
            head.text.push('\n');
        }
        d.body.text.insert_str(0, &head.text);
    }
}

/// Emits the smallest `(type, name)` whose references have all been emitted, until none is left.
fn ordered(mut drafts: Vec<Draft>) -> Vec<Draft> {
    drafts.sort_by(|a, b| (&a.resource_type, &a.name).cmp(&(&b.resource_type, &b.name)));
    let known: HashSet<String> = drafts.iter().map(|d| d.summary.address.clone()).collect();
    let mut done: HashSet<String> = HashSet::new();
    let mut out = Vec::with_capacity(drafts.len());
    while !drafts.is_empty() {
        let ready = drafts.iter().position(|d| {
            d.needs
                .iter()
                .all(|n| done.contains(n) || !known.contains(n))
        });
        // A cycle has nothing ready; keep the sorted order rather than lose a block.
        let d = drafts.remove(ready.unwrap_or(0));
        done.insert(d.summary.address.clone());
        out.push(d);
    }
    out
}

fn versions(catalogue: &Catalogue) -> String {
    let parts: Vec<u64> = catalogue
        .version
        .split('.')
        .filter_map(|p| p.parse().ok())
        .collect();
    let part = |i: usize| parts.get(i).copied().unwrap_or(0);
    let (major, minor, patch) = (part(0), part(1), part(2));
    let constraint = if patch == 0 {
        format!("~> {major}.{minor}")
    } else {
        format!(">= {major}.{minor}.{patch}, < {}.0.0", major + 1)
    };
    let cloud = provider_name(catalogue);
    format!(
        "terraform {{\n  required_version = \"~> 1.13.0\"\n\n  required_providers {{\n    {cloud} = {{\n      source  = {}\n      version = {}\n    }}\n  }}\n}}\n",
        quoted(&catalogue.source),
        quoted(&constraint),
    )
}

fn provider_name(catalogue: &Catalogue) -> &str {
    catalogue
        .source
        .rsplit('/')
        .next()
        .unwrap_or(&catalogue.cloud)
}

fn provider(catalogue: &Catalogue, data: Option<&TofuData>, out: &mut Generated) -> String {
    let mut body = Body::new(1);
    let mut attrs = Vec::new();
    for name in &catalogue.provider_args {
        match data.and_then(|d| d.provider.get(name)) {
            Some(v) => attrs.push((name.clone(), value(v))),
            None => {
                body.comment(&format!("TODO: {name}"));
                out.provider_missing.push(name.clone());
            }
        }
    }
    for (k, v) in data.iter().flat_map(|d| d.provider.iter()) {
        if !catalogue.provider_args.contains(k) {
            if catalogue
                .provider_fields
                .iter()
                .any(|f| f.name == *k && f.extra && crate::input::matches_type(v, &f.value_type))
            {
                attrs.push((k.clone(), value(v)));
            } else {
                out.provider_ignored.push(shown(k));
            }
        }
    }
    body.attributes(&attrs);
    if catalogue.cloud == "azure" {
        body.block("features", &Body::new(2));
    }
    format!(
        "provider {} {{\n{}}}\n",
        quoted(provider_name(catalogue)),
        body.text
    )
}

fn variables(data: Option<&TofuData>) -> String {
    let mut all: Vec<_> = data
        .iter()
        .flat_map(|d| &d.variables)
        .filter(|(name, _)| is_identifier(name))
        .collect();
    all.sort_by_key(|(name, _)| name.as_str());
    let blocks: Vec<String> = all
        .into_iter()
        .map(|(name, v)| {
            let type_name = match v.variable_type.as_str() {
                t @ ("number" | "bool") => t,
                _ => "string",
            };
            let mut attrs = vec![("type".to_owned(), type_name.to_owned())];
            if !v.description.is_empty() {
                attrs.push(("description".to_owned(), quoted(&v.description)));
            }
            if v.sensitive {
                attrs.push(("sensitive".to_owned(), "true".to_owned()));
            }
            if v.ephemeral {
                attrs.push(("ephemeral".to_owned(), "true".to_owned()));
            }
            let mut body = Body::new(1);
            body.attributes(&attrs);
            format!("variable {} {{\n{}}}\n", quoted(name), body.text)
        })
        .collect();
    blocks.join("\n")
}

/// Puts the kept declarations of a section after the generated ones, untouched.
fn with_kept(mut text: String, data: Option<&TofuData>, section: &str) -> String {
    let mut kept: Vec<_> = data
        .iter()
        .flat_map(|d| &d.kept)
        .filter(|k| k.section == section)
        .collect();
    kept.sort_by_key(|k| k.order);
    for k in kept {
        if !text.is_empty() {
            if !text.ends_with('\n') {
                text.push('\n');
            }
            text.push('\n');
        }
        text.push_str(&k.text);
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

// Both the inspector and the writer must use identical companion names and ancestor order.
fn visit_resources(
    graph: &InfraGraph,
    resolution: &Resolution,
    catalogue: &Catalogue,
    mut visit: impl FnMut(&Resource, &str, Option<&str>, &Context<'_>),
) {
    let mapped: HashMap<&str, (&str, String)> = resolution
        .resources
        .iter()
        .map(|m| {
            // A stored name is untrusted: an unusable one is made usable.
            let name = if is_identifier(&m.name) {
                m.name.clone()
            } else {
                hcl_name(&m.name)
            };
            (m.key.as_str(), (m.resource_type.as_str(), name))
        })
        .collect();
    let parents: HashMap<&str, Option<&str>> = graph
        .nodes
        .iter()
        .map(|n| (n.key.as_str(), n.parent.as_deref()))
        .collect();
    let mut names: HashSet<(String, String)> = mapped
        .values()
        .map(|(t, n)| ((*t).to_owned(), n.clone()))
        .collect();

    for m in &resolution.resources {
        let (Some(spec), Some((_, name))) =
            (catalogue.get(&m.resource_type), mapped.get(m.key.as_str()))
        else {
            continue;
        };
        let mut ancestors = Vec::new();
        let mut seen = HashSet::new();
        let mut at = parents.get(m.key.as_str()).copied().flatten();
        // Unmapped groups in between are skipped over; `seen` stops a containment loop.
        while let Some(key) = at.filter(|k| seen.insert(*k)) {
            if let Some((t, n)) = mapped.get(key) {
                ancestors.push((*t, n.as_str()));
            }
            at = parents.get(key).copied().flatten();
        }
        let mut cx = Context {
            ancestors,
            via: BTreeMap::new(),
        };
        for (companion, role) in companions(catalogue, spec, &cx) {
            let base = format!("{name}_{role}");
            let mut own = base.clone();
            let mut n = 1;
            while !names.insert((companion.resource_type.clone(), own.clone())) {
                n += 1;
                own = format!("{base}_{n}");
            }
            let inner = Context {
                ancestors: cx.ancestors.clone(),
                via: BTreeMap::new(),
            };
            visit(companion, &own, None, &inner);
            cx.via.insert(companion.resource_type.clone(), own);
        }
        visit(spec, name, Some(&m.key), &cx);
    }
}

pub(crate) fn inherited(
    graph: &InfraGraph,
    resolution: &Resolution,
    catalogue: &Catalogue,
) -> BTreeMap<String, BTreeMap<String, String>> {
    fn collect(
        out: &mut BTreeMap<String, String>,
        prefix: &str,
        fields: &[Field],
        blocks: &[Block],
        cx: &Context<'_>,
    ) {
        for field in fields.iter().filter(|f| f.parent) {
            if let Some(reference) = cx.parent_ref(field) {
                out.insert(format!("{prefix}{}", field.name), value(&reference));
            }
        }
        for block in blocks {
            let index = if block.max_items == Some(1) {
                ""
            } else {
                "[0]"
            };
            collect(
                out,
                &format!("{prefix}{}{index}.", block.name),
                &block.fields,
                &block.blocks,
                cx,
            );
        }
    }
    let mut result = BTreeMap::new();
    visit_resources(graph, resolution, catalogue, |spec, _, key, cx| {
        if let Some(key) = key.filter(|_| !cx.ancestors.is_empty()) {
            let mut refs = BTreeMap::new();
            collect(&mut refs, "", &spec.fields, &spec.blocks, cx);
            if !refs.is_empty() {
                result.insert(key.to_owned(), refs);
            }
        }
    });
    result
}

/// Generates the files, or `None` when [`Resolution::available`] is false.
pub fn generate(
    graph: &InfraGraph,
    resolution: &Resolution,
    tofu: Option<&TofuSidecar>,
    catalogue: &Catalogue,
) -> Option<Generated> {
    if !resolution.available {
        return None;
    }
    let data = match tofu {
        Some(TofuSidecar::V1(d)) => Some(&**d),
        _ => None,
    };
    let mut drafts = Vec::new();
    visit_resources(graph, resolution, catalogue, |spec, name, key, cx| {
        let stored = key.and_then(|k| data?.resources.get(k));
        drafts.push(draft(spec, name.to_owned(), key, stored, cx));
    });
    let mut out = Generated::default();
    if let Some(data) = data {
        depend(&mut drafts, resolution, data, &mut out.cycles);
    }
    let mut main = Vec::new();
    for d in ordered(drafts) {
        main.push(format!(
            "resource {} {} {{\n{}}}\n",
            quoted(&d.resource_type),
            quoted(&d.name),
            d.body.text
        ));
        out.summary.push(d.summary);
    }
    let provider = provider(catalogue, data, &mut out);
    out.kept = data.map_or(0, |d| d.kept.len());
    let generated = [
        versions(catalogue),
        provider,
        variables(data),
        main.join("\n"),
        String::new(),
    ];
    for (i, text) in generated.into_iter().enumerate() {
        out.files[i] = with_kept(text, data, SECTIONS[i]);
    }
    Some(out)
}
