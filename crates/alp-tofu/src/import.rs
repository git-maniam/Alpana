//! Reading OpenTofu text back into a diagram (`docs/OPENTOFU.md` §9). Pure: it proposes, and
//! changes nothing.
//!
//! Fully modelled declarations are drawn only when the generator can reproduce them. Known,
//! single resources that cannot be modelled can instead have a canvas proxy while their original
//! declaration stays verbatim. Relations are inferred only when the generator reproduces them.

use crate::catalogue::{Catalogue, Field, Resource};
use crate::generate::{generate, Generated};
use crate::hcl::{self, Body, Decl, Expr};
use crate::relations;
use crate::resolve::{catalogue_for, resolve};
use alp_core::{
    InfraEdge, InfraGraph, InfraNode, TofuBlock, TofuData, TofuKept, TofuLink, TofuResource,
    TofuSidecar, TofuValue, TofuVariable,
};
mod proxy;

use indexmap::IndexMap;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Something to put on the canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// `type.name`, or `module.name`.
    pub address: String,
    /// The HCL name, the hint for its Mermaid id.
    pub name: String,
    /// What the canvas shows: the resource's own name where the text gives one.
    pub label: String,
    /// Icon code.
    pub icon: String,
    /// A container.
    pub group: bool,
    /// The proxy of a module, whose source stays kept.
    pub module: bool,
    /// Address of the containing node.
    pub parent: Option<String>,
}

/// What the text would become.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Imported {
    /// The new OpenTofu data. `resources` is keyed by address and `links` is empty.
    pub data: TofuData,
    /// Nodes, containers before their contents.
    pub nodes: Vec<Node>,
    /// Connections, with addresses as their ends.
    pub links: Vec<TofuLink>,
    /// Sides to connect, by `(source, target)` address: layout hints, never stored.
    pub sides: BTreeMap<(String, String), (String, String)>,
    /// Declarations kept as text: what and why.
    pub kept: Vec<(String, String)>,
    /// Literal secrets replaced by a variable.
    pub replaced_secrets: Vec<String>,
    /// Kept declarations that run code or hold what looks like a secret (`tofu.unsafe_kept`).
    pub unsafe_kept: Vec<String>,
}

/// Why nothing can be redrawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    /// `tofu.parse` or `tofu.limit`.
    Parse(hcl::ParseError),
    /// No declaration at all, which would remove every resource: that needs more than Apply.
    Empty,
    /// `tofu.duplicate_address`.
    Duplicate { address: String, line: usize },
    /// The cloud has no catalogue.
    Cloud,
}

/// One input declaration and what it is.
struct Item {
    decl: Decl,
    /// `type.name`, `module.name`, `var.name` or empty.
    address: String,
}

/// An address in a reference: `type.name` and what follows it.
fn split_ref(path: &str) -> Option<(String, String)> {
    let mut parts = path.splitn(3, '.');
    let (t, n) = (parts.next()?, parts.next()?);
    Some((
        format!("{t}.{n}"),
        parts.next().unwrap_or_default().to_owned(),
    ))
}

/// The address a value refers to, when it is exactly a reference to `attribute` of one.
fn target_of(e: Option<&Expr>, attribute: &str) -> Option<String> {
    match e? {
        Expr::Ref(path) => split_ref(path).and_then(|(a, rest)| (rest == attribute).then_some(a)),
        _ => None,
    }
}

fn to_value(e: &Expr, known: &BTreeSet<String>) -> Option<TofuValue> {
    Some(match e {
        Expr::Str(v) => TofuValue::String { value: v.clone() },
        Expr::Num(v) => TofuValue::Number { value: v.clone() },
        Expr::Bool(v) => TofuValue::Bool { value: *v },
        Expr::Null => TofuValue::Null,
        Expr::List(items) => TofuValue::List {
            value: items
                .iter()
                .map(|v| to_value(v, known))
                .collect::<Option<_>>()?,
        },
        Expr::Object(members) => {
            let mut out = IndexMap::new();
            for (k, v) in members {
                if out.insert(k.clone(), to_value(v, known)?).is_some() {
                    return None;
                }
            }
            TofuValue::Object { value: out }
        }
        Expr::Ref(path) => match path.strip_prefix("var.") {
            Some(name) if !name.contains(['.', '[']) => TofuValue::Var {
                name: name.to_owned(),
            },
            _ => {
                let (address, path) = split_ref(path)?;
                if !known.contains(&address) {
                    return None;
                }
                TofuValue::Ref { address, path }
            }
        },
        Expr::Call(..) | Expr::Other(_) => return None,
    })
}

/// The arguments and blocks of a resource, when all of them are in the catalogue.
fn convert(
    body: &Body,
    fields: &[Field],
    blocks: &[crate::catalogue::Block],
    known: &BTreeSet<String>,
) -> Result<(IndexMap<String, TofuValue>, Vec<TofuBlock>), String> {
    let mut args = IndexMap::new();
    for (name, expr) in &body.attrs {
        let listed = fields.iter().any(|f| {
            &f.name == name
                || f.secret
                    .as_ref()
                    .is_some_and(|s| &s.write_only == name || &s.version == name)
        });
        if !listed {
            return Err(format!("`{name}` is not an argument the app edits"));
        }
        let value = to_value(expr, known).ok_or_else(|| format!("`{name}` is an expression"))?;
        if args.insert(name.clone(), value).is_some() {
            return Err(format!("`{name}` is given twice"));
        }
    }
    let mut out = Vec::new();
    for block in &body.blocks {
        let spec = blocks
            .iter()
            .find(|b| b.name == block.kind && block.labels.is_empty())
            .ok_or_else(|| format!("block `{}` is not one the app edits", block.kind))?;
        let (args, blocks) = convert(&block.body, &spec.fields, &spec.blocks, known)?;
        out.push(TofuBlock {
            block_type: block.kind.clone(),
            args,
            blocks,
            ..Default::default()
        });
    }
    Ok((args, out))
}

/// Order-free form of a body, for comparing what was read with what would be written.
fn canonical(body: &Body) -> String {
    fn expr(e: &Expr) -> String {
        match e {
            Expr::Object(members) => {
                let mut m: Vec<_> = members
                    .iter()
                    .map(|(k, v)| format!("{k:?}:{}", expr(v)))
                    .collect();
                m.sort();
                format!("{{{}}}", m.join(","))
            }
            Expr::List(items) => {
                let items: Vec<_> = items.iter().map(expr).collect();
                format!("[{}]", items.join(","))
            }
            Expr::Call(name, args) => {
                let args: Vec<_> = args.iter().map(expr).collect();
                format!("{name}({})", args.join(","))
            }
            other => format!("{other:?}"),
        }
    }
    let mut attrs: Vec<_> = body
        .attrs
        .iter()
        .map(|(k, v)| format!("{k}={}", expr(v)))
        .collect();
    attrs.sort();
    // Blocks of one type keep their order; types may be written in any order.
    let mut blocks: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for b in &body.blocks {
        blocks.entry(&b.kind).or_default().push(format!(
            "{:?}{{{}}}",
            b.labels,
            canonical(&b.body)
        ));
    }
    format!("{};{blocks:?}", attrs.join(";"))
}

/// The generated resource declarations by address.
fn written(generated: &Generated) -> HashMap<String, String> {
    hcl::parse(&generated.files[3])
        .unwrap_or_default()
        .into_iter()
        .filter(|d| d.block.kind == "resource" && d.block.labels.len() == 2)
        .map(|d| {
            (
                format!("{}.{}", d.block.labels[0], d.block.labels[1]),
                canonical(&d.block.body),
            )
        })
        .collect()
}

/// A drawn resource while it is still a candidate.
#[derive(Clone)]
struct Candidate {
    resource: TofuResource,
    parent: Option<String>,
    depends: Vec<String>,
}

/// Runs the real generator over a proposed model.
fn regenerate(
    catalogue: &Catalogue,
    drawn: &BTreeMap<String, Candidate>,
    links: &[TofuLink],
    provider: &IndexMap<String, TofuValue>,
) -> Option<Generated> {
    let mut data = TofuData {
        cloud: Some(catalogue.cloud.clone()),
        provider: provider.clone(),
        ..Default::default()
    };
    let mut graph = InfraGraph {
        cloud: Some(catalogue.cloud.clone()),
        ..Default::default()
    };
    for (address, c) in drawn {
        let spec = catalogue.get(&c.resource.resource_type)?;
        graph.nodes.push(InfraNode {
            key: address.clone(),
            icon: spec.icons.first().cloned(),
            group: spec.container,
            junction: false,
            parent: c.parent.clone(),
        });
        data.resources.insert(address.clone(), c.resource.clone());
        // The variables a secret's companions read are declared by the input already.
        for value in c.resource.companions.values().flat_map(|a| a.values()) {
            if let TofuValue::Var { name } = value {
                data.variables.entry(name.clone()).or_default();
            }
        }
    }
    let dependencies = drawn.iter().flat_map(|(a, c)| {
        c.depends.iter().map(move |d| TofuLink {
            relation: relations::DEPENDENCY.to_owned(),
            source: a.clone(),
            target: d.clone(),
            ..Default::default()
        })
    });
    let mut count: HashMap<(String, String), usize> = HashMap::new();
    for link in dependencies.chain(links.iter().cloned()) {
        let n = count
            .entry((link.source.clone(), link.target.clone()))
            .or_default();
        let key = format!("{}→{}#{n}", link.source, link.target);
        *n += 1;
        graph.edges.push(InfraEdge {
            key: key.clone(),
            from: link.source.clone(),
            to: link.target.clone(),
            indirect: false,
        });
        data.links.insert(key, link);
    }
    let sidecar = TofuSidecar::V1(Box::new(data));
    let resolution = resolve(&graph, Some(&sidecar), Some(&catalogue.cloud), None);
    generate(&graph, &resolution, Some(&sidecar), catalogue)
}

/// The containment parent of a resource: the deepest container its parent arguments name.
fn parent_of(
    spec: &Resource,
    resource: &TofuResource,
    drawn: &BTreeMap<String, Candidate>,
    items: &HashMap<String, Body>,
    catalogue: &Catalogue,
) -> Vec<String> {
    fn refs(v: &TofuValue, out: &mut Vec<String>) {
        match v {
            TofuValue::Ref { address, .. } => out.push(address.clone()),
            TofuValue::List { value } => value.first().into_iter().for_each(|v| refs(v, out)),
            _ => {}
        }
    }
    fn walk(
        fields: &[Field],
        blocks: &[crate::catalogue::Block],
        args: &IndexMap<String, TofuValue>,
        stored: &[TofuBlock],
        out: &mut Vec<String>,
    ) {
        for f in fields.iter().filter(|f| f.parent) {
            args.get(&f.name).into_iter().for_each(|v| refs(v, out));
        }
        for spec in blocks {
            if let Some(b) = stored.iter().find(|b| b.block_type == spec.name) {
                walk(&spec.fields, &spec.blocks, &b.args, &b.blocks, out);
            }
        }
    }
    let mut named = Vec::new();
    walk(
        &spec.fields,
        &spec.blocks,
        &resource.args,
        &resource.blocks,
        &mut named,
    );
    let mut out = Vec::new();
    for address in named {
        if drawn.contains_key(&address) {
            out.push(address);
            continue;
        }
        // A subnet group stands between a database and its subnets.
        let Some(body) = items.get(&address) else {
            continue;
        };
        let companion = address.split('.').next().and_then(|t| catalogue.get(t));
        for f in companion
            .iter()
            .filter(|c| !c.drawable())
            .flat_map(|c| &c.fields)
            .filter(|f| f.parent)
        {
            let first = match body.get(&f.name) {
                Some(Expr::List(items)) => items.first(),
                other => other,
            };
            if let Some(Expr::Ref(path)) = first {
                if let Some((a, _)) = split_ref(path) {
                    if drawn.contains_key(&a) {
                        out.push(a);
                    }
                }
            }
        }
    }
    out
}

/// Sets each candidate's parent to the deepest of the containers it names.
fn nest(
    drawn: &mut BTreeMap<String, Candidate>,
    items: &HashMap<String, Body>,
    catalogue: &Catalogue,
) {
    let named: BTreeMap<String, Vec<String>> = drawn
        .iter()
        .filter_map(|(a, c)| {
            let spec = catalogue.get(&c.resource.resource_type)?;
            Some((
                a.clone(),
                parent_of(spec, &c.resource, drawn, items, catalogue),
            ))
        })
        .collect();
    let depth = |start: &str| {
        let mut seen = BTreeSet::new();
        let mut queue: Vec<&str> = vec![start];
        while let Some(a) = queue.pop() {
            for p in named.get(a).into_iter().flatten() {
                if p != start && seen.insert(p.as_str()) {
                    queue.push(p);
                }
            }
        }
        seen.len()
    };
    // A machine that reaches its network through a companion (an Azure network interface) sits
    // in the deepest container that companion names (its subnet).
    let mut through: BTreeMap<String, String> = BTreeMap::new();
    for address in drawn.keys() {
        let Some(body) = items.get(address) else {
            continue;
        };
        let mut seen = Vec::new();
        body.attrs.iter().for_each(|(_, e)| mentioned(e, &mut seen));
        let mut best: Option<(usize, String)> = None;
        for companion in &seen {
            let ctype = companion.split('.').next().unwrap_or_default();
            if drawn.contains_key(companion) || catalogue.get(ctype).is_none_or(|c| c.drawable()) {
                continue;
            }
            let Some(cbody) = items.get(companion) else {
                continue;
            };
            let mut inner = Vec::new();
            let mut blocks: Vec<&hcl::Block> = cbody.blocks.iter().collect();
            cbody
                .attrs
                .iter()
                .for_each(|(_, e)| mentioned(e, &mut inner));
            while let Some(b) = blocks.pop() {
                b.body
                    .attrs
                    .iter()
                    .for_each(|(_, e)| mentioned(e, &mut inner));
                blocks.extend(&b.body.blocks);
            }
            for target in inner {
                let is_container = drawn.get(&target).is_some_and(|t| {
                    catalogue
                        .get(&t.resource.resource_type)
                        .is_some_and(|r| r.container)
                });
                if is_container {
                    let d = depth(&target);
                    if best.as_ref().is_none_or(|(bd, _)| d > *bd) {
                        best = Some((d, target));
                    }
                }
            }
        }
        if let Some((d, target)) = best {
            let current = named
                .get(address)
                .into_iter()
                .flatten()
                .map(|p| depth(p))
                .max();
            if current.is_none_or(|c| d > c) {
                through.insert(address.clone(), target);
            }
        }
    }
    for (address, c) in drawn.iter_mut() {
        c.parent = named
            .get(address)
            .into_iter()
            .flatten()
            .filter(|p| *p != address)
            .max_by_key(|p| depth(p))
            .cloned();
        if let Some(target) = through.get(address) {
            c.parent = Some(target.clone());
        }
    }
}

fn text(v: &str) -> TofuValue {
    TofuValue::String {
        value: v.to_owned(),
    }
}

fn link(relation: &str, source: &str, target: &str, args: &[(&str, Option<&Expr>)]) -> TofuLink {
    let none = BTreeSet::new();
    TofuLink {
        relation: relation.to_owned(),
        source: source.to_owned(),
        target: target.to_owned(),
        args: args
            .iter()
            .filter_map(|(k, v)| Some(((*k).to_owned(), to_value((*v)?, &none)?)))
            .collect(),
        ..Default::default()
    }
}

/// The addresses a value mentions.
/// Whether a declaration, or one of its blocks, has an argument that is exactly `<address>.id`.
fn names_id(body: &Body, address: &str) -> bool {
    let mut blocks: Vec<&hcl::Block> = body.blocks.iter().collect();
    let mut found = body
        .attrs
        .iter()
        .any(|(_, e)| target_of(Some(e), "id").as_deref() == Some(address));
    while let Some(b) = blocks.pop() {
        found |= b
            .body
            .attrs
            .iter()
            .any(|(_, e)| target_of(Some(e), "id").as_deref() == Some(address));
        blocks.extend(&b.body.blocks);
    }
    found
}

fn mentioned(e: &Expr, out: &mut Vec<String>) {
    match e {
        Expr::Ref(path) => out.extend(split_ref(path).map(|(a, _)| a)),
        Expr::List(items) => items.iter().for_each(|e| mentioned(e, out)),
        _ => {}
    }
}

/// The IAM grants of an `aws_iam_policy` document: target, actions, ARN suffixes.
fn statements(policy: Option<&Expr>) -> Vec<(String, Vec<Expr>, Vec<String>)> {
    let Some(Expr::Call(name, call)) = policy else {
        return Vec::new();
    };
    let (true, Some(Expr::Object(document))) = (name == "jsonencode", call.first()) else {
        return Vec::new();
    };
    let get =
        |o: &[(String, Expr)], k: &str| o.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let Some(Expr::List(list)) = get(document, "Statement") else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|s| {
            let Expr::Object(s) = s else { return None };
            let (Some(Expr::List(actions)), Some(Expr::List(resources))) =
                (get(s, "Action"), get(s, "Resource"))
            else {
                return None;
            };
            let mut target = None;
            let mut suffixes = Vec::new();
            for r in &resources {
                let (address, suffix) = match r {
                    Expr::Ref(path) => (split_ref(path)?.0, String::new()),
                    // `"${type.name.arn}/*"`
                    Expr::Other(raw) => {
                        let inner = raw.strip_prefix("\"${")?.strip_suffix('"')?;
                        let (path, suffix) = inner.split_once('}')?;
                        (split_ref(path)?.0, suffix.to_owned())
                    }
                    _ => return None,
                };
                target = Some(address);
                suffixes.push(suffix);
            }
            Some((target?, actions, suffixes))
        })
        .collect()
}

/// The connections the companions suggest, grouped so that each group is accepted or refused
/// together. Nothing here is trusted: a group stays only if regenerating gives the input.
fn suggest(
    catalogue: &Catalogue,
    drawn: &BTreeMap<String, Candidate>,
    items: &HashMap<String, Body>,
) -> Vec<Vec<TofuLink>> {
    let of_type = |t: &'static str| {
        let mut found: Vec<_> = items
            .iter()
            .filter(|(a, _)| a.split('.').next() == Some(t))
            .collect();
        found.sort_by_key(|(a, _)| a.as_str());
        found
    };
    // Which drawn resource uses a companion through one of its arguments.
    let user_of = |companion: &str| {
        drawn
            .keys()
            .find(|a| {
                let mut seen = Vec::new();
                if let Some(body) = items.get(*a) {
                    body.attrs.iter().for_each(|(_, e)| mentioned(e, &mut seen));
                    let mut blocks: Vec<&hcl::Block> = body.blocks.iter().collect();
                    while let Some(b) = blocks.pop() {
                        b.body
                            .attrs
                            .iter()
                            .for_each(|(_, e)| mentioned(e, &mut seen));
                        blocks.extend(&b.body.blocks);
                    }
                }
                seen.iter().any(|s| s == companion)
            })
            .cloned()
    };
    let mut groups: BTreeMap<String, Vec<TofuLink>> = BTreeMap::new();

    for (_, rule) in of_type("aws_vpc_security_group_ingress_rule") {
        let owner = |name: &str| target_of(rule.get(name), "id").and_then(|sg| user_of(&sg));
        if let (Some(source), Some(target)) = (
            owner("referenced_security_group_id"),
            owner("security_group_id"),
        ) {
            let l = link(
                relations::NETWORK,
                &source,
                &target,
                &[
                    ("protocol", rule.get("ip_protocol")),
                    ("from_port", rule.get("from_port")),
                    ("to_port", rule.get("to_port")),
                ],
            );
            let mut l = l;
            if l.args.get("to_port") == l.args.get("from_port") {
                l.args.shift_remove("to_port");
            }
            let key = format!("network {source} {target} {:?}", l.args);
            groups.entry(key).or_default().push(l);
        }
    }
    // A tagged firewall rule of the shape `generate/firewall.rs` writes: one source tag, one
    // target tag, one `allow` block. Anything else stays kept text; a suggestion that does not
    // regenerate the input is dropped afterwards.
    for (_, rule) in of_type("google_compute_firewall") {
        let one = |k: &str| match rule.get(k) {
            Some(Expr::List(l)) => match l.as_slice() {
                [Expr::Str(s)] => Some(s.clone()),
                _ => None,
            },
            _ => None,
        };
        let instance = |tag: &str| {
            let mut found = drawn.keys().filter(|a| {
                a.strip_prefix("google_compute_instance.")
                    .is_some_and(|n| n.replace('_', "-") == tag)
            });
            let first = found.next().cloned();
            found.next().is_none().then_some(first).flatten()
        };
        let (Some(from), Some(to)) = (one("source_tags"), one("target_tags")) else {
            continue;
        };
        let (Some(source), Some(target)) = (instance(&from), instance(&to)) else {
            continue;
        };
        let [allow] = rule
            .blocks
            .iter()
            .filter(|b| b.kind == "allow")
            .collect::<Vec<_>>()[..]
        else {
            continue;
        };
        let (mut first, mut last) = (None, None);
        if let Some(Expr::List(ports)) = allow.body.get("ports") {
            if let [Expr::Str(p)] = ports.as_slice() {
                let (a, b) = p.split_once('-').unwrap_or((p, p));
                first = Some(Expr::Num(a.to_owned()));
                last = Some(Expr::Num(b.to_owned()));
            }
        }
        let mut l = link(
            relations::NETWORK,
            &source,
            &target,
            &[
                ("protocol", allow.body.get("protocol")),
                ("from_port", first.as_ref()),
                ("to_port", last.as_ref()),
            ],
        );
        if l.args.get("to_port") == l.args.get("from_port") {
            l.args.shift_remove("to_port");
        }
        let key = format!("network {source} {target} {:?}", l.args);
        groups.entry(key).or_default().push(l);
    }
    // An Azure inbound rule of the shape `generate/nsg.rs` writes: one application security group
    // on each side. Each group is tied to a machine through its interface's association. Anything
    // else stays kept text; a suggestion that does not regenerate the input is dropped afterwards.
    for (_, rule) in of_type("azurerm_network_security_rule") {
        let group = |k: &str| match rule.get(k) {
            Some(Expr::List(l)) => match l.as_slice() {
                [one] => target_of(Some(one), "id"),
                _ => None,
            },
            _ => None,
        };
        let machine = |asg: &str| {
            let mut found =
                of_type("azurerm_network_interface_application_security_group_association")
                    .into_iter()
                    .filter(|(_, a)| {
                        target_of(a.get("application_security_group_id"), "id").as_deref()
                            == Some(asg)
                    })
                    .filter_map(|(_, a)| target_of(a.get("network_interface_id"), "id"))
                    .filter_map(|nic| user_of(&nic));
            let first = found.next();
            found.next().is_none().then_some(first).flatten()
        };
        let (Some(from), Some(to)) = (
            group("source_application_security_group_ids"),
            group("destination_application_security_group_ids"),
        ) else {
            continue;
        };
        let (Some(source), Some(target)) = (machine(&from), machine(&to)) else {
            continue;
        };
        let protocol = match rule.get("protocol") {
            Some(Expr::Str(p)) => Some(Expr::Str(p.to_ascii_lowercase())),
            _ => None,
        };
        let (mut first, mut last) = (None, None);
        if let Some(Expr::Str(p)) = rule.get("destination_port_range") {
            let (a, b) = p.split_once('-').unwrap_or((p, p));
            first = Some(Expr::Num(a.to_owned()));
            last = Some(Expr::Num(b.to_owned()));
        }
        let mut l = link(
            relations::NETWORK,
            &source,
            &target,
            &[
                ("protocol", protocol.as_ref()),
                ("from_port", first.as_ref()),
                ("to_port", last.as_ref()),
            ],
        );
        if l.args.get("to_port") == l.args.get("from_port") {
            l.args.shift_remove("to_port");
        }
        let key = format!("network {source} {target} {:?}", l.args);
        groups.entry(key).or_default().push(l);
    }
    // What a group holds: an instance by id, a function by arn, or a scaling group's own
    // attachment. A guess here is dropped later unless regenerating gives the same text.
    let mut held: Vec<(String, String, Option<&Expr>)> = Vec::new();
    for (_, attachment) in of_type("aws_lb_target_group_attachment") {
        let (Some(group), Some(target)) = (
            target_of(attachment.get("target_group_arn"), "arn"),
            target_of(attachment.get("target_id"), "id")
                .or_else(|| target_of(attachment.get("target_id"), "arn")),
        ) else {
            continue;
        };
        held.push((group, target, attachment.get("port")));
    }
    for (_, attachment) in of_type("aws_autoscaling_attachment") {
        let (Some(group), Some(target)) = (
            target_of(attachment.get("lb_target_group_arn"), "arn"),
            target_of(attachment.get("autoscaling_group_name"), "name"),
        ) else {
            continue;
        };
        held.push((group, target, None));
    }
    for (group, instance, port) in held {
        let listener = of_type("aws_lb_listener").into_iter().find(|(_, l)| {
            l.blocks
                .iter()
                .any(|b| target_of(b.body.get("target_group_arn"), "arn").as_ref() == Some(&group))
        });
        let (Some((_, listener)), Some(tg)) = (listener, items.get(&group)) else {
            continue;
        };
        let Some(lb) = target_of(listener.get("load_balancer_arn"), "arn") else {
            continue;
        };
        let l = link(
            relations::TARGET,
            &lb,
            &instance,
            &[
                ("listener_protocol", listener.get("protocol")),
                ("listener_port", listener.get("port")),
                ("certificate_arn", listener.get("certificate_arn")),
                ("target_protocol", tg.get("protocol")),
                ("target_port", port),
            ],
        );
        groups
            .entry(format!("target {lb} {group}"))
            .or_default()
            .push(l);
    }
    for (_, encryption) in of_type("aws_s3_bucket_server_side_encryption_configuration") {
        let Some(bucket) = target_of(encryption.get("bucket"), "id") else {
            continue;
        };
        let keys: Vec<String> = encryption
            .blocks
            .iter()
            .filter(|b| b.kind == "rule")
            .flat_map(|r| &r.body.blocks)
            .filter(|b| b.kind == "apply_server_side_encryption_by_default")
            .filter_map(|b| target_of(b.body.get("kms_master_key_id"), "arn"))
            .collect();
        if let [key] = &keys[..] {
            let l = link(relations::ENCRYPTION, key, &bucket, &[]);
            groups
                .entry(format!("encryption {key} {bucket}"))
                .or_default()
                .push(l);
        }
    }
    // A key vault or key ring that owns a key: the targets that name that key, and a storage
    // account's own key resource. A suggestion stays only if regenerating gives the input.
    for (key_type, holder_argument) in [
        ("azurerm_key_vault_key", "key_vault_id"),
        ("google_kms_crypto_key", "key_ring"),
    ] {
        for (key, body) in of_type(key_type) {
            let Some(holder) = target_of(body.get(holder_argument), "id") else {
                continue;
            };
            let users = items.iter().filter(|(a, b)| {
                let target_type = a.split('.').next().unwrap_or_default();
                crate::relations::KEYED
                    .contains(&(holder.split('.').next().unwrap_or_default(), target_type))
                    && names_id(b, key)
            });
            for (target, _) in users {
                let l = link(relations::ENCRYPTION, &holder, target, &[]);
                groups
                    .entry(format!("encryption {holder} {target}"))
                    .or_default()
                    .push(l);
            }
            for (_, stored) in of_type("azurerm_storage_account_customer_managed_key") {
                if target_of(stored.get("key_vault_key_id"), "id").as_deref() != Some(key) {
                    continue;
                }
                if let Some(account) = target_of(stored.get("storage_account_id"), "id") {
                    let l = link(relations::ENCRYPTION, &holder, &account, &[]);
                    groups
                        .entry(format!("encryption {holder} {account}"))
                        .or_default()
                        .push(l);
                }
            }
        }
    }
    for (_, notification) in of_type("aws_s3_bucket_notification") {
        let Some(bucket) = target_of(notification.get("bucket"), "id") else {
            continue;
        };
        for block in notification
            .blocks
            .iter()
            .filter(|b| matches!(b.kind.as_str(), "lambda_function" | "queue" | "topic"))
        {
            let argument = match block.kind.as_str() {
                "queue" => "queue_arn",
                "topic" => "topic_arn",
                _ => "lambda_function_arn",
            };
            let Some(function) = target_of(block.body.get(argument), "arn") else {
                continue;
            };
            let l = link(
                relations::EVENT,
                &bucket,
                &function,
                &[
                    ("events", block.body.get("events")),
                    ("filter_prefix", block.body.get("filter_prefix")),
                    ("filter_suffix", block.body.get("filter_suffix")),
                ],
            );
            groups.entry(format!("event {bucket}")).or_default().push(l);
        }
    }
    for (_, attachment) in of_type("aws_iam_role_policy_attachment") {
        let (Some(role), Some(policy)) = (
            target_of(attachment.get("role"), "name"),
            target_of(attachment.get("policy_arn"), "arn"),
        ) else {
            continue;
        };
        // An instance reaches its role through a profile.
        let holder = of_type("aws_iam_instance_profile")
            .into_iter()
            .find(|(_, p)| target_of(p.get("role"), "name").as_ref() == Some(&role))
            .map_or_else(|| role.clone(), |(a, _)| a.clone());
        let Some(owner) = user_of(&holder) else {
            continue;
        };
        for (target, actions, suffixes) in
            statements(items.get(&policy).and_then(|p| p.get("policy")))
        {
            let actions = Expr::List(actions);
            let suffixes = (suffixes != [String::new()])
                .then(|| Expr::List(suffixes.into_iter().map(Expr::Str).collect()));
            let l = link(
                relations::IAM,
                &owner,
                &target,
                &[
                    ("actions", Some(&actions)),
                    ("arn_suffixes", suffixes.as_ref()),
                ],
            );
            groups.entry(format!("iam {owner}")).or_default().push(l);
        }
    }
    for (_, grant) in of_type("azurerm_role_assignment") {
        // The grant of a key connection belongs to that connection (`generate/encryption.rs`).
        let key_grant = matches!(grant.get("role_definition_name"), Some(Expr::Str(r)) if r == relations::KEY_ROLE)
            && target_of(grant.get("scope"), "id")
                .is_some_and(|t| t.starts_with("azurerm_key_vault."));
        if key_grant {
            continue;
        }
        if let (Some(source), Some(target)) = (
            target_of(grant.get("principal_id"), "identity[0].principal_id"),
            target_of(grant.get("scope"), "id"),
        ) {
            let l = link(
                relations::IAM,
                &source,
                &target,
                &[("role", grant.get("role_definition_name"))],
            );
            groups.entry(format!("iam {source}")).or_default().push(l);
        }
    }
    let google = |grant: &Body, target: String, groups: &mut BTreeMap<String, Vec<TofuLink>>| {
        let Some(account) = target_of(grant.get("member"), "member") else {
            return;
        };
        let Some(owner) = user_of(&account) else {
            return;
        };
        let mut l = link(
            relations::IAM,
            &owner,
            &target,
            &[("role", grant.get("role"))],
        );
        if let Some(Expr::Str(id)) = items.get(&account).and_then(|a| a.get("account_id")) {
            l.args.insert("account_id".to_owned(), text(id));
        }
        groups.entry(format!("iam {owner}")).or_default().push(l);
    };
    for (_, member, argument, attribute) in relations::GOOGLE_RESOURCE_GRANTS {
        for (_, grant) in of_type(member) {
            if let Some(target) = target_of(grant.get(argument), attribute) {
                google(grant, target, &mut groups);
            }
        }
    }
    // A project grant names no target: it is drawn only when one instance can be meant.
    let databases: Vec<_> = drawn
        .keys()
        .filter(|a| a.starts_with("google_sql_database_instance."))
        .collect();
    if let [database] = databases[..] {
        for (_, grant) in of_type("google_project_iam_member") {
            google(grant, database.clone(), &mut groups);
        }
    }
    let _ = catalogue;
    groups.into_values().collect()
}

/// Takes out of the stored arguments what the accepted connections now write themselves.
fn strip(
    drawn: &BTreeMap<String, Candidate>,
    made: &BTreeSet<String>,
) -> BTreeMap<String, Candidate> {
    fn value(v: &TofuValue, made: &BTreeSet<String>) -> Option<TofuValue> {
        match v {
            TofuValue::Ref { address, .. } if made.contains(address) => None,
            TofuValue::List { value: items } => {
                let left: Vec<_> = items.iter().filter_map(|v| value(v, made)).collect();
                (!left.is_empty() || items.is_empty()).then_some(TofuValue::List { value: left })
            }
            other => Some(other.clone()),
        }
    }
    fn args(a: &mut IndexMap<String, TofuValue>, made: &BTreeSet<String>) {
        *a = a
            .iter()
            .filter_map(|(k, v)| Some((k.clone(), value(v, made)?)))
            .collect();
    }
    fn blocks(list: &mut [TofuBlock], made: &BTreeSet<String>) {
        for b in list.iter_mut() {
            args(&mut b.args, made);
            blocks(&mut b.blocks, made);
        }
    }
    let mut out = drawn.clone();
    for c in out.values_mut() {
        args(&mut c.resource.args, made);
        blocks(&mut c.resource.blocks, made);
    }
    out
}

/// Whether a kept declaration runs code or holds what looks like a literal secret.
pub(crate) fn unsafe_text(decl: &Decl) -> bool {
    fn walk(body: &Body) -> bool {
        body.attrs.iter().any(|(k, v)| {
            !crate::input::safe_key(k)
                && matches!(v, Expr::Str(s) if !s.is_empty())
                && !k.ends_with("_id")
                && !k.ends_with("_arn")
        }) || body
            .blocks
            .iter()
            .any(|b| b.kind == "provisioner" || b.kind == "connection" || walk(&b.body))
    }
    // What the provider itself calls sensitive, whatever its name.
    let marked = decl.block.kind == "resource"
        && ["aws", "azure", "gcp"]
            .iter()
            .filter_map(|c| catalogue_for(c))
            .find_map(|c| c.get(decl.block.labels.first()?))
            .is_some_and(|spec| {
                decl.block.body.attrs.iter().any(|(k, v)| {
                    spec.sensitive.contains(k) && matches!(v, Expr::Str(_) | Expr::Other(_))
                })
            });
    marked
        || walk(&decl.block.body)
        || (decl.block.kind == "data"
            && decl.block.labels.first().map(String::as_str) == Some("external"))
}

/// Whether kept text runs code or holds what looks like a literal secret
/// (`tofu.unsafe_kept`).
pub fn is_unsafe_kept(text: &str) -> bool {
    hcl::parse(text).is_ok_and(|d| d.iter().any(unsafe_text))
}

/// Each resource declaration of a text by address, in an order-free form, so that two texts
/// can be compared.
pub fn declarations(text: &str) -> HashMap<String, String> {
    hcl::parse(text)
        .unwrap_or_default()
        .into_iter()
        .filter(|d| d.block.kind == "resource" && d.block.labels.len() == 2)
        .map(|d| {
            (
                format!("{}.{}", d.block.labels[0], d.block.labels[1]),
                canonical(&d.block.body),
            )
        })
        .collect()
}

/// The provider arguments of a canonical default provider block.
fn model_provider(catalogue: &Catalogue, decl: &Decl) -> Option<IndexMap<String, TofuValue>> {
    if decl.commented {
        return None;
    }
    let none = BTreeSet::new();
    let mut out = IndexMap::new();
    for (name, e) in &decl.block.body.attrs {
        let field = catalogue.provider_fields.iter().find(|f| &f.name == name)?;
        let v = to_value(e, &none).filter(|v| crate::input::matches_type(v, &field.value_type))?;
        out.insert(name.clone(), v);
    }
    let features_only =
        decl.block.body.blocks.iter().all(|b| {
            catalogue.cloud == "azure" && b.kind == "features" && b.body == Body::default()
        });
    features_only.then_some(out)
}

/// Whether a `terraform` block says only what the generator writes.
fn model_terraform(catalogue: &Catalogue, decl: &Decl) -> bool {
    let Some(generated) = regenerate(catalogue, &BTreeMap::new(), &[], &IndexMap::new()) else {
        return false;
    };
    let Some(ours) = hcl::parse(&generated.files[0])
        .ok()
        .and_then(|mut d| d.pop())
    else {
        return false;
    };
    let mut version_only = ours.block.body.clone();
    version_only.blocks.clear();
    let theirs = canonical(&decl.block.body);
    !decl.commented
        && decl.block.labels.is_empty()
        && (theirs == canonical(&ours.block.body) || theirs == canonical(&version_only))
}

fn model_variable(decl: &Decl) -> Option<TofuVariable> {
    let mut out = TofuVariable::default();
    for (name, e) in &decl.block.body.attrs {
        match (name.as_str(), e) {
            ("type", Expr::Ref(t)) if matches!(t.as_str(), "string" | "number" | "bool") => {
                out.variable_type = t.clone();
            }
            ("description", Expr::Str(v)) => out.description = v.clone(),
            ("sensitive", Expr::Bool(v)) => out.sensitive = *v,
            ("ephemeral", Expr::Bool(v)) => out.ephemeral = *v,
            _ => return None,
        }
    }
    (!decl.commented && !out.variable_type.is_empty() && decl.block.body.blocks.is_empty())
        .then_some(out)
}

/// Replaces literal secrets of a resource by variables, in the text model that is compared and
/// stored, so no literal reaches the file.
fn hide_secrets(
    spec: &Resource,
    name: &str,
    body: &mut Body,
    variables: &mut IndexMap<String, TofuVariable>,
    replaced: &mut Vec<String>,
) {
    let secrets: Vec<_> = spec
        .fields
        .iter()
        .filter(|f| f.sensitive || f.secret.is_some())
        .collect();
    for field in secrets {
        let holder = field.secret.as_ref().map(|s| s.write_only.as_str());
        let literal = body.attrs.iter().position(|(k, v)| {
            (k == &field.name || Some(k.as_str()) == holder)
                && !matches!(v, Expr::Ref(_) | Expr::Null)
        });
        let Some(at) = literal else { continue };
        let variable = format!("{name}_{}", field.name);
        let reference = Expr::Ref(format!("var.{variable}"));
        match &field.secret {
            Some(secret) => {
                body.attrs[at] = (secret.write_only.clone(), reference);
                if body.get(&secret.version).is_none() {
                    body.attrs
                        .push((secret.version.clone(), Expr::Num("1".to_owned())));
                }
            }
            None => body.attrs[at].1 = reference,
        }
        variables.insert(
            variable,
            TofuVariable {
                variable_type: "string".to_owned(),
                ephemeral: field.secret.is_some(),
                sensitive: true,
                description: format!("{} of {}.{name}", field.name, spec.resource_type),
                ..Default::default()
            },
        );
        replaced.push(format!("{}.{name}.{}", spec.resource_type, field.name));
    }
}

/// Reads `source` as OpenTofu for `cloud`.
///
/// # Errors
/// Text that cannot be delimited, a cap, or two declarations with one address. Nothing is then
/// proposed.
pub fn import(source: &str, cloud: &str) -> Result<Imported, ImportError> {
    import_with(source, cloud, &[])
}

/// The variable values of `.tfvars` and `.tfvars.json` files, later files first overridden.
/// A file that cannot be read gives no values; nothing is evaluated.
fn variable_values(files: &[(String, String)]) -> Vec<(String, hcl::Expr)> {
    let mut out = Vec::new();
    for (name, text) in files {
        if name.ends_with(".json") {
            if let Ok(serde_json::Value::Object(map)) = serde_json::from_str(text) {
                for (k, v) in map {
                    match v {
                        serde_json::Value::String(s) => out.push((k, hcl::Expr::Str(s))),
                        serde_json::Value::Number(n) => {
                            out.push((k, hcl::Expr::Num(n.to_string())))
                        }
                        _ => {}
                    }
                }
            }
        } else if let Ok(decls) = hcl::parse(&format!("locals {{\n{text}\n}}")) {
            for d in decls {
                out.extend(d.block.body.attrs);
            }
        }
    }
    out
}

/// [`import`], reading variable values from `tfvars` (file name, text) to name the drawn
/// resources. The values are used for labels only and are kept as written.
///
/// # Errors
/// As [`import`].
pub fn import_with(
    source: &str,
    cloud: &str,
    tfvars: &[(String, String)],
) -> Result<Imported, ImportError> {
    let catalogue = catalogue_for(cloud).ok_or(ImportError::Cloud)?;
    let provider_name = catalogue.source.rsplit('/').next().unwrap_or(cloud);
    let mut out = Imported::default();
    out.data.cloud = Some(cloud.to_owned());

    let mut items = Vec::new();
    let mut seen = BTreeSet::new();
    for decl in hcl::parse(source).map_err(ImportError::Parse)? {
        let labels = &decl.block.labels;
        let address = match (decl.block.kind.as_str(), labels.as_slice()) {
            ("resource", [t, n]) => format!("{t}.{n}"),
            ("module", [n]) => format!("module.{n}"),
            ("variable", [n]) => format!("var.{n}"),
            ("output", [n]) => format!("output.{n}"),
            ("data", [t, n]) => format!("data.{t}.{n}"),
            ("provider", [n]) if n == provider_name && decl.block.body.get("alias").is_none() => {
                format!("provider.{n}")
            }
            _ => String::new(),
        };
        if !address.is_empty() && !seen.insert(address.clone()) {
            return Err(ImportError::Duplicate {
                line: source[..decl.span.start].matches('\n').count() + 1,
                address,
            });
        }
        items.push(Item { decl, address });
    }

    // Resource bodies by address, with literal secrets already hidden.
    let mut bodies: HashMap<String, Body> = HashMap::new();
    let mut hidden: HashMap<String, (IndexMap<String, TofuVariable>, Vec<String>)> = HashMap::new();
    let mut known = BTreeSet::new();
    for item in items.iter().filter(|i| i.decl.block.kind == "resource") {
        let [t, n] = item.decl.block.labels.as_slice() else {
            continue;
        };
        known.insert(item.address.clone());
        let mut body = item.decl.block.body.clone();
        if let Some(spec) = catalogue.get(t) {
            let (mut variables, mut replaced) = (IndexMap::new(), Vec::new());
            hide_secrets(spec, n, &mut body, &mut variables, &mut replaced);
            if !replaced.is_empty() {
                hidden.insert(item.address.clone(), (variables, replaced));
            }
        }
        bodies.insert(item.address.clone(), body);
    }

    let mut reasons: HashMap<String, String> = HashMap::new();
    let mut drawn: BTreeMap<String, Candidate> = BTreeMap::new();
    for item in items.iter().filter(|i| i.decl.block.kind == "resource") {
        let Some(spec) = item
            .decl
            .block
            .labels
            .first()
            .and_then(|t| catalogue.get(t))
        else {
            reasons.insert(item.address.clone(), "not a type of this cloud".into());
            continue;
        };
        if !spec.drawable() {
            continue;
        }
        let mut body = bodies[&item.address].clone();
        let mut depends = Vec::new();
        if let Some(at) = body.attrs.iter().position(|(k, _)| k == "depends_on") {
            let (_, list) = body.attrs.remove(at);
            mentioned(&list, &mut depends);
        }
        let converted = match ["for_each", "count"].iter().find(|k| body.get(k).is_some()) {
            Some(k) => Err(format!("it uses `{k}`")),
            None => convert(&body, &spec.fields, &spec.blocks, &known),
        };
        let converted = converted.and_then(|c| {
            if item.decl.commented {
                Err("it has comments".to_owned())
            } else {
                Ok(c)
            }
        });
        match converted {
            Ok((args, blocks)) => {
                drawn.insert(
                    item.address.clone(),
                    Candidate {
                        resource: TofuResource {
                            resource_type: spec.resource_type.clone(),
                            name: item.decl.block.labels[1].clone(),
                            args,
                            blocks,
                            ..Default::default()
                        },
                        parent: None,
                        depends,
                    },
                );
            }
            Err(why) => {
                reasons.insert(item.address.clone(), why);
            }
        }
    }

    let mut provider = IndexMap::new();
    let provider_item = items
        .iter()
        .find(|i| i.address == format!("provider.{provider_name}"));
    let provider_model = provider_item.and_then(|i| model_provider(catalogue, &i.decl));
    if let Some(p) = &provider_model {
        provider = p.clone();
    }

    // A subnet group may list more subnets than the one its owner sits in; the others belong
    // to the owner (`TofuResource::companions`).
    for c in drawn.values_mut() {
        let Some(spec) = catalogue.get(&c.resource.resource_type) else {
            continue;
        };
        let owner = bodies.get(&format!("{}.{}", spec.resource_type, c.resource.name));
        for field in spec.fields.iter().filter(|f| f.parent) {
            let named = owner
                .and_then(|b| b.get(&field.name))
                .and_then(|e| match e {
                    Expr::Ref(path) => split_ref(path).map(|(a, _)| a),
                    _ => None,
                });
            let Some(companion) = named
                .as_deref()
                .and_then(|a| bodies.get(a).zip(a.split('.').next()))
            else {
                continue;
            };
            let Some(inner) = catalogue.get(companion.1).filter(|c| !c.drawable()) else {
                continue;
            };
            for f in inner
                .fields
                .iter()
                .filter(|f| f.parent && crate::generate::is_list(f))
            {
                let Some(Expr::List(items)) = companion.0.get(&f.name) else {
                    continue;
                };
                let extra: Option<Vec<TofuValue>> = items
                    .iter()
                    .skip(1)
                    .map(|e| to_value(e, &known).filter(|v| matches!(v, TofuValue::Ref { .. })))
                    .collect();
                if let Some(extra) = extra.filter(|e| !e.is_empty()) {
                    c.resource
                        .companions
                        .entry(inner.resource_type.clone())
                        .or_default()
                        .insert(f.name.clone(), TofuValue::List { value: extra });
                }
            }
        }
    }
    // A secret whose value comes from a variable: its version resource belongs to the secret
    // (`TofuResource::companions`).
    for (address, c) in drawn.iter_mut() {
        let Some((_, version, link)) = relations::SECRET_VERSIONS
            .iter()
            .find(|v| v.0 == c.resource.resource_type)
        else {
            continue;
        };
        let Some(body) = bodies.iter().find_map(|(a, b)| {
            (a.split('.').next() == Some(*version)
                && target_of(b.get(link), "id").as_ref() == Some(address))
            .then_some(b)
        }) else {
            continue;
        };
        let held: Option<IndexMap<String, TofuValue>> = body
            .attrs
            .iter()
            .filter(|(k, _)| k != link)
            .map(|(k, e)| Some((k.clone(), to_value(e, &known)?)))
            .collect();
        if let Some(held) = held.filter(|h| !h.is_empty() && body.blocks.is_empty()) {
            c.resource.companions.insert((*version).to_owned(), held);
        }
    }
    // The callers of a load balancer: an ingress rule on its security group whose range is a
    // variable belongs to the balancer (`generate::CLIENT_INGRESS`).
    for (address, c) in drawn.iter_mut() {
        if c.resource.resource_type != "aws_lb" {
            continue;
        }
        let groups: Vec<String> = match bodies
            .get(address)
            .and_then(|b| b.get("security_groups"))
            .and_then(|e| to_value(e, &known))
        {
            Some(TofuValue::List { value }) => value
                .into_iter()
                .filter_map(|v| match v {
                    TofuValue::Ref { address, .. } => Some(address),
                    _ => None,
                })
                .collect(),
            _ => continue,
        };
        let range = bodies.iter().find_map(|(a, b)| {
            let rule = a.split('.').next() == Some(crate::generate::CLIENT_INGRESS)
                && target_of(b.get("security_group_id"), "id").is_some_and(|g| groups.contains(&g));
            match b.get("cidr_ipv4").and_then(|e| to_value(e, &known)) {
                Some(v @ TofuValue::Var { .. }) if rule => Some(v),
                _ => None,
            }
        });
        if let Some(range) = range {
            c.resource.companions.insert(
                crate::generate::CLIENT_INGRESS.to_owned(),
                [("cidr_ipv4".to_owned(), range)].into_iter().collect(),
            );
        }
    }
    // IP targets of a load balancer: its listener, a target group of type `ip` and the addresses
    // (`generate::IP_FIELDS`). Read only when exactly one such listener forwards to one such group;
    // the regeneration check below drops the balancer's drawing if it would write something else.
    for (address, c) in drawn.iter_mut() {
        if c.resource.resource_type != "aws_lb" {
            continue;
        }
        let of = |t: &str| {
            let mut v: Vec<(&String, &Body)> = bodies
                .iter()
                .filter(|(a, _)| a.split('.').next() == Some(t))
                .collect();
            v.sort_by_key(|(a, _)| (a.len(), a.as_str()));
            v
        };
        let ip_group = |group: &str| {
            bodies
                .get(group)
                .is_some_and(|b| matches!(b.get("target_type"), Some(Expr::Str(t)) if t == "ip"))
        };
        let listeners: Vec<(&String, &Body, String)> = of("aws_lb_listener")
            .into_iter()
            .filter(|(_, b)| {
                target_of(b.get("load_balancer_arn"), "arn").as_deref() == Some(address)
            })
            .filter_map(|(a, b)| {
                let group = b
                    .blocks
                    .iter()
                    .filter(|x| x.kind == "default_action")
                    .find_map(|x| target_of(x.body.get("target_group_arn"), "arn"))?;
                ip_group(&group).then_some((a, b, group))
            })
            .collect();
        let [(_, listener, group)] = &listeners[..] else {
            continue;
        };
        let attachments: Vec<_> = of("aws_lb_target_group_attachment")
            .into_iter()
            .filter(|(_, b)| target_of(b.get("target_group_arn"), "arn").as_ref() == Some(group))
            .collect();
        let ips: Vec<TofuValue> = attachments
            .iter()
            .filter_map(|(_, b)| match b.get("target_id") {
                Some(Expr::Str(v)) => Some(text(v)),
                _ => None,
            })
            .collect();
        if ips.is_empty() {
            continue;
        }
        let group_body = &bodies[group];
        let mut take = |companion: &str, body: &Body, names: &[&str]| {
            for name in names {
                if let Some(v) = body.get(name).and_then(|e| to_value(e, &known)) {
                    c.resource
                        .companions
                        .entry(companion.to_owned())
                        .or_default()
                        .insert((*name).to_owned(), v);
                }
            }
        };
        take(
            "aws_lb_listener",
            listener,
            &["port", "protocol", "certificate_arn"],
        );
        take("aws_lb_target_group", group_body, &["port", "protocol"]);
        c.resource
            .companions
            .entry("aws_lb_target_group_attachment".to_owned())
            .or_default()
            .insert("target_id".to_owned(), TofuValue::List { value: ips });
        if attachments
            .iter()
            .all(|(_, b)| matches!(b.get("availability_zone"), Some(Expr::Str(v)) if v == "all"))
        {
            c.resource
                .companions
                .get_mut("aws_lb_target_group_attachment")
                .unwrap()
                .insert("availability_zone".to_owned(), text("all"));
        }
    }
    let expected: HashMap<&String, String> =
        bodies.iter().map(|(a, b)| (a, canonical(b))).collect();
    // Draw only what would be written back the same; dropping one can change another.
    loop {
        drawn.retain(|_, c| c.depends.iter().all(|d| d.contains('.')));
        let lost: Vec<String> = drawn
            .iter()
            .filter(|(_, c)| c.depends.iter().any(|d| !drawn.contains_key(d)))
            .map(|(a, _)| a.clone())
            .collect();
        nest(&mut drawn, &bodies, catalogue);
        let generated = regenerate(catalogue, &drawn, &[], &provider)
            .map(|g| written(&g))
            .unwrap_or_default();
        let wrong: Vec<String> = drawn
            .keys()
            .filter(|a| generated.get(*a) != expected.get(a))
            .cloned()
            .chain(lost)
            .collect();
        if wrong.is_empty() {
            break;
        }
        for a in wrong {
            drawn.remove(&a);
            reasons.insert(a, "it would be written differently".into());
        }
    }

    // Accept each group of suggested connections only if it reproduces the input.
    let mut links: Vec<TofuLink> = Vec::new();
    let mut made: BTreeSet<String> = BTreeSet::new();
    for group in suggest(catalogue, &drawn, &bodies) {
        let mut trial = links.clone();
        trial.extend(group.iter().cloned());
        // An identity type that can also be drawn (a service account) is folded into the
        // connection when that reproduces the input, and stays a node otherwise.
        let mut used = Vec::new();
        for l in &group {
            let mut blocks: Vec<&Body> = bodies.get(&l.source).into_iter().collect();
            while let Some(body) = blocks.pop() {
                body.attrs.iter().for_each(|(_, e)| mentioned(e, &mut used));
                blocks.extend(body.blocks.iter().map(|b| &b.body));
            }
        }
        let mut folded = drawn.clone();
        folded.retain(|a, c| {
            !(used.contains(a) && c.resource.resource_type == "google_service_account")
        });
        // A tagged Google firewall rule is a drawable type: it is taken off the canvas when the
        // connection writes it again, byte for byte.
        let mut unruled = drawn.clone();
        let rules: Vec<String> = unruled
            .keys()
            .filter(|a| {
                a.starts_with("google_compute_firewall.")
                    || a.starts_with("azurerm_application_security_group.")
                    || a.starts_with("azurerm_network_security_group.")
            })
            .cloned()
            .collect();
        let ruled = group.iter().any(|l| l.relation == relations::NETWORK) && !rules.is_empty();
        for r in &rules {
            unruled.remove(r);
        }
        let candidates = if ruled {
            vec![unruled, drawn.clone(), folded]
        } else {
            vec![drawn.clone(), folded]
        };
        for (position, candidate) in candidates.into_iter().enumerate() {
            let Some(generated) = regenerate(catalogue, &candidate, &trial, &provider) else {
                continue;
            };
            let generated = written(&generated);
            let same = generated
                .iter()
                .all(|(a, body)| expected.get(a) == Some(body));
            // Every suggested connection has to write something, or it proves nothing.
            let grown = generated.keys().any(|a| !candidate.contains_key(a))
                && (!ruled || position != 0 || rules.iter().any(|r| generated.contains_key(r)))
                // Nothing drawn may vanish: a security group taken off the canvas is written again.
                && (position != 0
                    || !ruled
                    || rules
                        .iter()
                        .filter(|r| r.starts_with("azurerm_"))
                        .all(|r| generated.contains_key(r)));
            if same && grown {
                made = generated
                    .into_keys()
                    .filter(|a| !candidate.contains_key(a))
                    .collect();
                drawn = candidate;
                links = trial;
                break;
            }
        }
    }
    // A connection that adds nothing is already part of another (a target carries its rules).
    let mut at = 0;
    while at < links.len() {
        let mut without = links.clone();
        let dropped = without.remove(at);
        let same = dropped.relation == relations::NETWORK
            && regenerate(catalogue, &drawn, &links, &provider).map(|g| written(&g))
                == regenerate(catalogue, &drawn, &without, &provider).map(|g| written(&g));
        if same {
            links = without;
        } else {
            at += 1;
        }
    }
    let stripped = strip(&drawn, &made);
    if let Some(generated) = regenerate(catalogue, &stripped, &links, &provider) {
        if written(&generated)
            .iter()
            .all(|(a, body)| expected.get(a) == Some(body))
        {
            drawn = stripped;
        }
    }
    // An Azure grant writes the identity and the vault setting itself; stored copies would
    // only move them.
    let mut plain = drawn.clone();
    for l in links
        .iter()
        .filter(|l| catalogue.cloud == "azure" && l.relation == relations::IAM)
    {
        if let Some(c) = plain.get_mut(&l.source) {
            c.resource.blocks.retain(|b| {
                b.block_type != "identity"
                    || b.args.len() != 1
                    || b.args.get("type") != Some(&text("SystemAssigned"))
            });
        }
        if let Some(c) = plain.get_mut(&l.target) {
            if c.resource.resource_type == "azurerm_key_vault" {
                let on = TofuValue::Bool { value: true };
                if c.resource.args.get("rbac_authorization_enabled") == Some(&on) {
                    c.resource.args.shift_remove("rbac_authorization_enabled");
                }
            }
        }
    }
    // A storage account's customer-managed key writes the identity the account needs.
    for l in links
        .iter()
        .filter(|l| catalogue.cloud == "azure" && l.relation == relations::ENCRYPTION)
    {
        if let Some(c) = plain
            .get_mut(&l.target)
            .filter(|c| c.resource.resource_type == "azurerm_storage_account")
        {
            c.resource.blocks.retain(|b| {
                b.block_type != "identity"
                    || b.args.len() != 1
                    || b.args.get("type") != Some(&text("SystemAssigned"))
            });
        }
    }
    if let Some(generated) = regenerate(catalogue, &plain, &links, &provider) {
        if written(&generated)
            .iter()
            .all(|(a, body)| expected.get(a) == Some(body))
        {
            drawn = plain;
        }
    }
    // Companions that need no connection, such as a subnet group.
    if let Some(generated) = regenerate(catalogue, &drawn, &links, &provider) {
        for (a, body) in written(&generated) {
            if !drawn.contains_key(&a) && expected.get(&a) == Some(&body) {
                made.insert(a);
            }
        }
    }

    // Nodes, containers first: the drawn ones, and a picture of each known resource whose
    // declaration stays as text, nested and joined from what that declaration references.
    let values = variable_values(tfvars);
    let shown = proxy::plan(&items, catalogue, &drawn, &made, &bodies, &links, &values);
    out.nodes = shown.nodes;
    out.sides = shown.sides;
    let dependencies = drawn.iter().flat_map(|(a, c)| {
        c.depends.iter().map(move |d| TofuLink {
            relation: relations::DEPENDENCY.to_owned(),
            source: a.clone(),
            target: d.clone(),
            ..Default::default()
        })
    });
    let explicit: Vec<TofuLink> = dependencies.collect();
    // A reference the connections already express is not a second connector.
    out.links = links
        .into_iter()
        .chain(explicit)
        .chain(shown.links)
        .collect();
    for (address, c) in &drawn {
        out.data
            .resources
            .insert(address.clone(), c.resource.clone());
        if let Some((variables, replaced)) = hidden.get(address) {
            out.data.variables.extend(variables.clone());
            out.replaced_secrets.extend(replaced.clone());
        }
    }
    out.data.provider = provider;

    // Everything that was not drawn, folded or modelled is kept, byte for byte.
    for (order, item) in items.iter().enumerate() {
        let kind = item.decl.block.kind.as_str();
        let address = &item.address;
        match kind {
            "resource" if drawn.contains_key(address) || made.contains(address) => continue,
            "terraform" if model_terraform(catalogue, &item.decl) => continue,
            "provider" if provider_model.is_some() && address.starts_with("provider.") => continue,
            "variable" => {
                if let (Some(v), Some(name)) =
                    (model_variable(&item.decl), item.decl.block.labels.first())
                {
                    out.data.variables.insert(name.clone(), v);
                    continue;
                }
            }
            _ => {}
        }
        let section = match kind {
            "terraform" => "versions",
            "provider" => "providers",
            "variable" => "variables",
            "output" => "outputs",
            _ => "main",
        };
        let module = kind == "module" && !address.is_empty();
        // A known single resource can still have a useful canvas representation even when
        // its body cannot be edited losslessly. Keep its declaration verbatim and bind the
        // node to that declaration; never guess how many instances count/for_each create.
        let proxy = if kind == "resource"
            && item.decl.block.body.get("count").is_none()
            && item.decl.block.body.get("for_each").is_none()
            && !unsafe_text(&item.decl)
        {
            item.decl
                .block
                .labels
                .first()
                .and_then(|t| catalogue.get(t))
                .filter(|spec| spec.drawable())
        } else {
            None
        };
        let group = (module || proxy.is_some()).then(|| address.clone());
        if let (Some(address), true, Some(name)) = (&group, module, item.decl.block.labels.first())
        {
            out.nodes.push(Node {
                address: address.clone(),
                name: name.clone(),
                label: name.clone(),
                icon: "cloud".to_owned(),
                group: true,
                module: true,
                parent: None,
            });
        }
        let what = if address.is_empty() {
            if kind.is_empty() {
                "comment"
            } else {
                kind
            }
        } else {
            address
        };
        let why = reasons.remove(address).unwrap_or_else(|| {
            match kind {
                "module" => "modules are drawn as one group",
                "resource" => "it belongs to no connection the app can rebuild",
                _ => "it stays as written",
            }
            .to_owned()
        });
        // A module drawn as a group is counted with the modules, not here.
        if !module {
            out.kept.push((what.to_owned(), why));
        }
        if unsafe_text(&item.decl) {
            out.unsafe_kept.push(what.to_owned());
        }
        out.data.kept.push(TofuKept {
            text: source[item.decl.span.clone()].to_owned(),
            order: u32::try_from(order).unwrap_or(u32::MAX),
            section: section.to_owned(),
            address: (!address.is_empty()).then(|| address.clone()),
            group,
            extra: Default::default(),
        });
    }
    Ok(out)
}
