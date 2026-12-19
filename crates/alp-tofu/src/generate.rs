//! The five files of a diagram (`docs/OPENTOFU.md` §8). Deterministic: the same diagram and
//! data give the same bytes. Nothing is guessed: a required value that is not known becomes a
//! `# TODO` line.
//!
//! The stored data is untrusted, so only arguments and blocks the catalogue lists are written.
//! Anything else (a `provisioner`, `lifecycle`, `count`, ...) stays in the data and is reported.
//! Kept declarations are the one exception: they are copied as they are, and counted.
//!
//! Strict exclusion is not applied yet.

use crate::access::{self, Access};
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
    /// Secrets stored as literal values, which are never written (D10).
    pub literal_secrets: Vec<String>,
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

mod encryption;
mod events;
mod firewall;
mod iptargets;
mod nsg;
mod secrets;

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
    /// Companions its connections give it (a security group, a role), by type.
    attach: BTreeMap<&'static str, String>,
    /// For a companion: the arguments its owner stores for it.
    stored: Option<&'a indexmap::IndexMap<String, TofuValue>>,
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

    /// The reference that a connection gives a field, if any.
    fn attached_ref(&self, field: &Field) -> Option<TofuValue> {
        field.refs.iter().find_map(|target| {
            let (t, attribute) = target.split_once('.')?;
            let name = self.attach.get(t)?;
            Some(TofuValue::Ref {
                address: format!("{t}.{name}"),
                path: attribute.to_owned(),
            })
        })
    }
}

pub(crate) fn is_list(field: &Field) -> bool {
    matches!(
        field.value_type.get(0).and_then(|k| k.as_str()),
        Some("list" | "set")
    )
}

/// The value of a catalogue field: containment or connections first, then the stored value.
fn field_value(field: &Field, stored: Option<&TofuValue>, cx: &Context<'_>) -> Option<TofuValue> {
    let parent = field.parent.then(|| cx.parent_ref(field)).flatten();
    match parent.or_else(|| cx.attached_ref(field)) {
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

/// The data without references to resources that are no longer drawn, or `None` if all are.
fn without_dangling(
    data: &TofuData,
    resolution: &Resolution,
    catalogue: &Catalogue,
) -> Option<TofuData> {
    let drawn: BTreeSet<String> = resolution
        .resources
        .iter()
        .map(|m| format!("{}.{}", m.resource_type, m.name))
        .collect();
    fn list(
        args: &mut indexmap::IndexMap<String, TofuValue>,
        drawn: &BTreeSet<String>,
        catalogue: &Catalogue,
    ) -> bool {
        let mut changed = false;
        for v in args.values_mut() {
            if let TofuValue::List { value } = v {
                let before = value.len();
                // Only references to drawable kinds can go stale; companions and kept text stay.
                value.retain(|i| match i {
                    TofuValue::Ref { address, .. } => {
                        drawn.contains(address)
                            || !address
                                .split('.')
                                .next()
                                .and_then(|t| catalogue.get(t))
                                .is_some_and(|c| c.drawable())
                    }
                    _ => true,
                });
                changed |= value.len() != before;
            }
        }
        changed
    }
    let mut out = data.clone();
    let mut changed = false;
    for r in out.resources.values_mut() {
        changed |= list(&mut r.args, &drawn, catalogue);
        for c in r.companions.values_mut() {
            changed |= list(c, &drawn, catalogue);
        }
    }
    changed.then_some(out)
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
        let find = |name: &str| args.clone().find(|(k, _)| *k == name).map(|(_, v)| v);
        let mut stored = find(&f.name);
        if f.sensitive || f.secret.is_some() {
            // A secret is only ever a reference to a variable.
            if stored.is_some_and(|v| !matches!(v, TofuValue::Var { .. })) {
                summary.literal_secrets.push(format!("{prefix}{}", f.name));
                stored = None;
            }
            if let Some(secret) = &f.secret {
                if let Some(var @ TofuValue::Var { .. }) = find(&secret.write_only) {
                    let version = match find(&secret.version) {
                        Some(v @ TofuValue::Number { .. }) => v.clone(),
                        _ => TofuValue::Number { value: "1".into() },
                    };
                    attrs.push((secret.write_only.clone(), var.clone()));
                    attrs.push((secret.version.clone(), version));
                    continue;
                }
            }
        }
        let replaced = !is_list(f)
            && cx
                .attached_ref(f)
                .is_some_and(|r| stored.is_some_and(|s| *s != r));
        if replaced {
            summary
                .conflicting
                .push(format!("{prefix}{} and its connection", f.name));
        }
        let value = field_value(f, stored, cx);
        // A list shorter than the documented minimum is reported, not hidden. A network or
        // gateway load balancer needs only one subnet.
        let only_one = matches!(
            find("load_balancer_type"),
            Some(TofuValue::String { value }) if value == "network" || value == "gateway"
        );
        if let (Some(TofuValue::List { value: items }), true) = (&value, f.min > 1 && !only_one) {
            if items.len() < f.min {
                let name = format!("{prefix}{} ({} needed)", f.name, f.min);
                body.comment(&format!("TODO: {name}"));
                summary.missing.push(name);
            }
        }
        match value {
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
    // What a connection to a field needs set beside it (an encryption key needs the flag).
    for f in fields.iter().filter(|f| cx.attached_ref(f).is_some()) {
        for (name, flag) in &f.with {
            attrs.retain(|(k, _)| k != name);
            attrs.push((name.clone(), TofuValue::Bool { value: *flag }));
        }
    }
    for (k, _) in args {
        let known = fields.iter().any(|f| {
            &f.name == k
                || f.secret
                    .as_ref()
                    .is_some_and(|s| &s.write_only == k || &s.version == k)
        });
        if !known {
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
        let attached = spec.fields.iter().any(|f| cx.attached_ref(f).is_some());
        let minimum = spec.initial_count().max(usize::from(inherited || attached));
        if found.len() < minimum {
            found.resize(minimum, &empty);
        }
        // A single containment edge describes only the first instance (e.g. a VM's primary NIC).
        let detached = Context {
            ancestors: Vec::new(),
            via: BTreeMap::new(),
            attach: BTreeMap::new(),
            stored: None,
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
            check_choices(
                &mut inner,
                &spec.one_of,
                (&spec.fields, &spec.blocks),
                (Some(&stored.args), &stored.blocks),
                if ordinal == 0 { cx } else { &detached },
                (summary, &format!("{prefix}{}: ", spec.name)),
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

/// Notes, as a comment and in the summary, each either/or rule that nothing (or too much) satisfies.
fn check_choices(
    body: &mut Body,
    rules: &[crate::catalogue::Choice],
    (fields, specs): (&[Field], &[Block]),
    (args, stored_blocks): (Option<&indexmap::IndexMap<String, TofuValue>>, &[TofuBlock]),
    cx: &Context<'_>,
    (summary, prefix): (&mut Summary, &str),
) {
    for rule in rules {
        // Only what will be written counts.
        let given = |n: &&String| {
            fields.iter().find(|f| &&f.name == n).is_some_and(|f| {
                args.is_some_and(|a| a.contains_key(*n)) || (f.parent && cx.parent_ref(f).is_some())
            }) || (specs.iter().any(|b| &&b.name == n)
                && stored_blocks.iter().any(|b| &&b.block_type == n))
        };
        let present = rule.names.iter().filter(given).count();
        let names = format!("{prefix}{}", rule.names.join(" or "));
        if present == 0 {
            body.comment(&format!("TODO: {names}"));
            summary.missing.push(names);
        } else if present > 1 && rule.exclusive {
            body.comment(&format!("TODO: only one of {names}"));
            summary.conflicting.push(names);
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
        literal_secrets: Vec::new(),
        ignored: Vec::new(),
    };
    let args = stored.map(|r| &r.args).or(cx.stored);
    let blocks = stored.map_or(&[][..], |r| &r.blocks[..]);
    // A rule that one of several names must be present, such as a load balancer's subnets.
    check_choices(
        &mut body,
        &spec.one_of,
        (&spec.fields, &spec.blocks),
        (args, blocks),
        cx,
        (&mut summary, ""),
    );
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

/// A node that connections add companions to.
struct Owner {
    resource_type: String,
    /// `load_balancer_type` of a load balancer; `application` when not set.
    kind: String,
    name: String,
    attach: BTreeMap<&'static str, String>,
    ancestors: Vec<(String, String)>,
    via: BTreeMap<String, String>,
    stored: Option<TofuResource>,
    /// The companions the user attached (client ingress, an IP target), with only the variables
    /// that are declared.
    held: indexmap::IndexMap<String, indexmap::IndexMap<String, TofuValue>>,
}

fn reference(address: &str, path: &str) -> TofuValue {
    TofuValue::Ref {
        address: address.to_owned(),
        path: path.to_owned(),
    }
}

/// A companion written from arguments the app derived.
fn derived<const N: usize>(
    catalogue: &Catalogue,
    resource_type: &str,
    name: &str,
    args: [(&str, Option<TofuValue>); N],
    ancestors: &[(String, String)],
) -> Option<Draft> {
    let stored = TofuResource {
        args: present(args),
        ..Default::default()
    };
    write_derived(catalogue, resource_type, name, stored, ancestors)
}

fn present<const N: usize>(
    args: [(&str, Option<TofuValue>); N],
) -> indexmap::IndexMap<String, TofuValue> {
    args.into_iter()
        .filter_map(|(k, v)| Some((k.to_owned(), v?)))
        .collect()
}

fn write_derived(
    catalogue: &Catalogue,
    resource_type: &str,
    name: &str,
    stored: TofuResource,
    ancestors: &[(String, String)],
) -> Option<Draft> {
    let spec = catalogue.get(resource_type)?;
    let cx = Context {
        ancestors: ancestors
            .iter()
            .map(|(t, n)| (t.as_str(), n.as_str()))
            .collect(),
        via: BTreeMap::new(),
        attach: BTreeMap::new(),
        stored: None,
    };
    Some(draft(spec, name.to_owned(), None, Some(&stored), &cx))
}

/// Writes an argument the app formats itself, after those already there.
fn append(d: &mut Draft, name: &str, expression: String) {
    d.summary.missing.retain(|m| m != name);
    d.body.text = d.body.text.replace(&format!("  # TODO: {name}\n"), "");
    // Rewrite the attribute lines it joins, so that their `=` stay aligned.
    let mut pairs = Vec::new();
    let mut lines: Vec<&str> = d.body.text.lines().collect();
    while let Some((key, value)) = lines.last().and_then(|l| {
        let (key, value) = l.strip_prefix("  ")?.split_once(" = ")?;
        let single = !value.ends_with('{') && !value.ends_with('[') && !value.ends_with('(');
        let plain = !key.starts_with([' ', '#', '}']);
        (plain && single).then(|| (key.trim_end().to_owned(), value.to_owned()))
    }) {
        pairs.insert(0, (key, value));
        lines.pop();
    }
    d.body.text = lines.iter().map(|l| format!("{l}\n")).collect();
    pairs.push((name.to_owned(), expression));
    d.body.attributes(&pairs);
}

/// The security groups, rules, roles and policies of the connections.
fn connect(
    catalogue: &Catalogue,
    access: &Access<'_>,
    owners: &BTreeMap<String, Owner>,
    names: &mut HashSet<(String, String)>,
    drafts: &mut Vec<Draft>,
) {
    let group = |o: &Owner| {
        let name = o.attach.get("aws_security_group")?;
        Some(format!("aws_security_group.{name}"))
    };
    // Every owner that was given a group, whether a connection or its own listener guards it.
    for o in owners.values() {
        if let Some(name) = o.attach.get("aws_security_group") {
            drafts.extend(derived(
                catalogue,
                "aws_security_group",
                name,
                [],
                &o.ancestors,
            ));
        }
    }
    let mut rules = HashSet::new();
    let traffic = access.network.iter().map(|l| {
        let from = access::port(l.args.get("from_port"));
        let to = access::port(l.args.get("to_port")).or(from);
        (*l, access::protocol(l.args.get("protocol")), from, to)
    });
    // A target connection also needs the rules: every supported protocol runs over TCP.
    let forwarded = access.targets.iter().map(|l| {
        let port = access::port(l.args.get("target_port"));
        (*l, Some("tcp"), port, port)
    });
    for (link, protocol, from, to) in traffic.chain(forwarded) {
        let (Some(source), Some(target)) = (
            owners.get(link.source.as_str()),
            owners.get(link.target.as_str()),
        ) else {
            continue;
        };
        let (Some(from_sg), Some(to_sg)) = (group(source), group(target)) else {
            continue;
        };
        let ordered = from.zip(to).is_none_or(|(a, b)| a <= b);
        let number = |p: Option<u16>| {
            p.filter(|_| ordered).map(|p| TofuValue::Number {
                value: p.to_string(),
            })
        };
        for (direction, own, peer, label) in [
            (
                "ingress",
                &to_sg,
                &from_sg,
                format!("{}_from_{}", target.name, source.name),
            ),
            (
                "egress",
                &from_sg,
                &to_sg,
                format!("{}_to_{}", source.name, target.name),
            ),
        ] {
            if !rules.insert((own.clone(), peer.clone(), direction, protocol, from, to)) {
                continue;
            }
            let resource_type = format!("aws_vpc_security_group_{direction}_rule");
            let name = unique(names, &resource_type, &label);
            let args = [
                ("security_group_id", Some(reference(own, "id"))),
                ("referenced_security_group_id", Some(reference(peer, "id"))),
                (
                    "ip_protocol",
                    protocol.map(|p| TofuValue::String {
                        value: p.to_owned(),
                    }),
                ),
                ("from_port", number(from)),
                ("to_port", number(to)),
            ];
            let Some(mut d) = derived(catalogue, &resource_type, &name, args, &[]) else {
                continue;
            };
            // The provider allows no ports for some protocols; TCP and UDP need them.
            // A target connection reports its own port.
            if (from.is_none() && link.relation == relations::NETWORK) || !ordered {
                d.body.comment("TODO: from_port, to_port");
                d.summary.missing.push("from_port, to_port".to_owned());
            }
            drafts.push(d);
        }
    }
    forward(catalogue, access, owners, names, drafts);
    events::notify(catalogue, access, owners, names, drafts);
    encryption::encrypt(catalogue, access, owners, names, drafts);
    encryption::keyed(catalogue, access, owners, names, drafts);
    firewall::firewall(catalogue, access, owners, names, drafts);
    nsg::network(catalogue, access, owners, names, drafts);
    for (principal, links) in &access.grants {
        let Some(o) = owners.get(*principal).filter(|_| catalogue.cloud == "aws") else {
            continue;
        };
        let Some(role) = o.attach.get("aws_iam_role") else {
            continue;
        };
        let role_address = format!("aws_iam_role.{role}");
        let service = if o.resource_type == "aws_lambda_function" {
            "lambda.amazonaws.com"
        } else {
            "ec2.amazonaws.com"
        };
        let Some(mut head) = derived(catalogue, "aws_iam_role", role, [], &[]) else {
            continue;
        };
        append(&mut head, "assume_role_policy", access::assume(service));
        // One statement per target, with the actions of every connection to it.
        let mut targets: BTreeMap<String, (BTreeSet<String>, BTreeSet<String>)> = BTreeMap::new();
        for link in links {
            let Some(target) = owners.get(link.target.as_str()) else {
                continue;
            };
            let actions = access::strings(link.args.get("actions"), access::is_action);
            if actions.is_empty() {
                head.summary
                    .missing
                    .push(format!("actions on {}", target.name));
                head.body
                    .comment(&format!("TODO: actions on {}", target.name));
                continue;
            }
            let entry = targets
                .entry(format!("{}.{}", target.resource_type, target.name))
                .or_default();
            entry.0.extend(actions.into_iter().map(str::to_owned));
            let suffixes = access::strings(link.args.get("arn_suffixes"), access::is_suffix);
            if suffixes.is_empty() {
                entry.1.insert(String::new());
            } else {
                entry.1.extend(suffixes.into_iter().map(str::to_owned));
            }
        }
        drafts.push(head);
        if let Some(profile) = o.attach.get("aws_iam_instance_profile") {
            drafts.extend(derived(
                catalogue,
                "aws_iam_instance_profile",
                profile,
                [("role", Some(reference(&role_address, "name")))],
                &[],
            ));
        }
        if targets.is_empty() {
            continue;
        }
        let policy = unique(names, "aws_iam_policy", &format!("{}_policy", o.name));
        let Some(mut body) = derived(catalogue, "aws_iam_policy", &policy, [], &[]) else {
            continue;
        };
        body.needs.extend(targets.keys().cloned());
        let grants: Vec<_> = targets
            .into_iter()
            .map(|(a, (actions, suffixes))| {
                (
                    a,
                    actions.into_iter().collect(),
                    suffixes.into_iter().collect(),
                )
            })
            .collect();
        append(&mut body, "policy", access::policy(&grants));
        drafts.push(body);
        let attachment = unique(names, "aws_iam_role_policy_attachment", &policy);
        let policy_address = format!("aws_iam_policy.{policy}");
        drafts.extend(derived(
            catalogue,
            "aws_iam_role_policy_attachment",
            &attachment,
            [
                ("role", Some(reference(&role_address, "name"))),
                ("policy_arn", Some(reference(&policy_address, "arn"))),
            ],
            &[],
        ));
    }
}

fn address(o: &Owner) -> String {
    format!("{}.{}", o.resource_type, o.name)
}

fn text(v: &str) -> TofuValue {
    TofuValue::String {
        value: v.to_owned(),
    }
}

/// The role typed on a connection; a grant without one is reported and left out.
fn role(link: &alp_core::TofuLink) -> Option<&str> {
    match link.args.get("role") {
        Some(TofuValue::String { value }) if access::is_role(value) => Some(value),
        _ => None,
    }
}

/// A role assignment per grant, from the principal's system-assigned identity.
fn grant_azure(
    catalogue: &Catalogue,
    access: &Access<'_>,
    owners: &BTreeMap<String, Owner>,
    names: &mut HashSet<(String, String)>,
    drafts: &mut Vec<Draft>,
) {
    if catalogue.cloud != "azure" {
        return;
    }
    let mut made = HashSet::new();
    for (principal, links) in &access.grants {
        let Some(source) = owners.get(*principal) else {
            continue;
        };
        let source_address = address(source);
        for link in links {
            let Some(target) = owners.get(link.target.as_str()) else {
                continue;
            };
            let Some(role) = role(link) else {
                if let Some(d) = find(drafts, &source_address) {
                    let what = format!("role on {}", target.name);
                    d.body.comment(&format!("TODO: {what}"));
                    d.summary.missing.push(what);
                }
                continue;
            };
            let target_address = address(target);
            if !made.insert((
                source_address.clone(),
                target_address.clone(),
                role.to_owned(),
            )) {
                continue;
            }
            let label = format!("{}_{}", source.name, target.name);
            let name = unique(names, "azurerm_role_assignment", &label);
            drafts.extend(derived(
                catalogue,
                "azurerm_role_assignment",
                &name,
                [
                    ("scope", Some(reference(&target_address, "id"))),
                    ("role_definition_name", Some(text(role))),
                    (
                        "principal_id",
                        Some(reference(&source_address, "identity[0].principal_id")),
                    ),
                ],
                &[],
            ));
            if target.resource_type == "azurerm_key_vault" {
                if let Some(d) = find(drafts, &target_address) {
                    require_rbac(d);
                }
            }
        }
        if let Some(d) = find(drafts, &source_address) {
            require_identity(d);
        }
    }
}

fn find<'a>(drafts: &'a mut [Draft], address: &str) -> Option<&'a mut Draft> {
    drafts.iter_mut().find(|d| d.summary.address == address)
}

/// Key Vault accepts role assignments only with role-based access control on.
fn require_rbac(d: &mut Draft) {
    const NAME: &str = "rbac_authorization_enabled";
    if d.summary.missing.iter().any(|m| m == NAME) {
        append(d, NAME, "true".to_owned());
    } else if d
        .body
        .text
        .lines()
        .any(|l| l.trim_start().starts_with(NAME) && l.ends_with("false"))
    {
        d.summary
            .conflicting
            .push(format!("{NAME} = false and a role assignment"));
    }
}

fn require_identity(d: &mut Draft) {
    // An identity block the catalogue made for its missing type: the grant names the type.
    const OPEN: &str = "  identity {\n    # TODO: identity.type\n";
    if d.body.text.contains(OPEN) {
        d.body.text = d
            .body
            .text
            .replace(OPEN, "  identity {\n    type = \"SystemAssigned\"\n");
        d.summary.missing.retain(|m| m != "identity.type");
    }
    // A stored identity block is the user's; only its type is checked.
    if d.body.text.contains("  identity {\n") {
        if !d.body.text.contains("\"SystemAssigned") {
            d.summary
                .conflicting
                .push("identity type and a role assignment".to_owned());
        }
    } else {
        let mut inner = Body::new(2);
        inner.attributes(&[("type".to_owned(), "\"SystemAssigned\"".to_owned())]);
        d.body.block("identity", &inner);
    }
    // The identity also satisfies "identity or service_principal".
    let rule = "identity or service_principal";
    d.summary.missing.retain(|m| m != rule);
    d.body.text = d.body.text.replace(&format!("  # TODO: {rule}\n"), "");
}

/// A service account per principal and a project grant for each role.
fn grant_google(
    catalogue: &Catalogue,
    data: Option<&TofuData>,
    access: &Access<'_>,
    owners: &BTreeMap<String, Owner>,
    names: &mut HashSet<(String, String)>,
    drafts: &mut Vec<Draft>,
) {
    if catalogue.cloud != "gcp" {
        return;
    }
    let project = data
        .and_then(|d| d.provider.get("project"))
        .filter(|v| matches!(v, TofuValue::String { .. }));
    for (principal, links) in &access.grants {
        let Some(source) = owners.get(*principal) else {
            continue;
        };
        let Some(account) = source.attach.get("google_service_account") else {
            continue;
        };
        let account_address = format!("google_service_account.{account}");
        let id = links.iter().find_map(|l| match l.args.get("account_id") {
            Some(TofuValue::String { value }) if access::is_account_id(value) => Some(text(value)),
            _ => None,
        });
        let Some(mut head) = derived(
            catalogue,
            "google_service_account",
            account,
            [("account_id", id)],
            &[],
        ) else {
            continue;
        };
        // `(target index in the grant table and address, role)`; no target means the project.
        let mut roles = BTreeSet::new();
        for link in links {
            let Some(target) = owners.get(link.target.as_str()) else {
                continue;
            };
            match role(link) {
                Some(r) => {
                    let own = relations::GOOGLE_RESOURCE_GRANTS
                        .iter()
                        .position(|g| g.0 == target.resource_type)
                        .map(|i| (i, address(target)));
                    roles.insert((own, r));
                }
                None => {
                    head.body.comment("TODO: role on the connection");
                    head.summary.missing.push("role".to_owned());
                }
            }
        }
        drafts.push(head);
        for (own, role) in roles {
            if let Some((index, target)) = own {
                let (_, member, argument, attribute) = relations::GOOGLE_RESOURCE_GRANTS[index];
                let base = format!("{}_{}_grant", source.name, argument.trim_end_matches("_id"));
                let name = unique(names, member, &base);
                let place = relations::GOOGLE_GRANT_PLACE
                    .iter()
                    .find(|p| p.0 == member)
                    .map_or(("", None), |p| (p.1, Some(reference(&target, p.2))));
                drafts.extend(derived(
                    catalogue,
                    member,
                    &name,
                    [
                        (argument, Some(reference(&target, attribute))),
                        place,
                        ("role", Some(text(role))),
                        ("member", Some(reference(&account_address, "member"))),
                    ],
                    &[],
                ));
                continue;
            }
            let base = format!("{}_grant", source.name);
            let name = unique(names, "google_project_iam_member", &base);
            drafts.extend(derived(
                catalogue,
                "google_project_iam_member",
                &name,
                [
                    ("project", project.cloned()),
                    ("role", Some(text(role))),
                    ("member", Some(reference(&account_address, "member"))),
                ],
                &[],
            ));
        }
    }
}

pub use iptargets::{addresses as ip_target_addresses, is_target_address, IP_FIELDS};

/// The companion that holds who may call a load balancer: an ingress rule whose address comes
/// from a variable.
pub const CLIENT_INGRESS: &str = "aws_vpc_security_group_ingress_rule";

/// Listeners, target groups and attachments for the load-balancer target connections: one
/// listener per load balancer and port, one group per listener and target port, one attachment
/// per target.
fn forward(
    catalogue: &Catalogue,
    access: &Access<'_>,
    owners: &BTreeMap<String, Owner>,
    names: &mut HashSet<(String, String)>,
    drafts: &mut Vec<Draft>,
) {
    type Listeners<'a> = BTreeMap<(&'a str, Option<u16>), Vec<&'a alp_core::TofuLink>>;
    let mut listeners: Listeners<'_> = BTreeMap::new();
    for link in &access.targets {
        let port = access::port(link.args.get("listener_port"));
        listeners
            .entry((link.source.as_str(), port))
            .or_default()
            .push(link);
    }
    let mut open: BTreeMap<String, BTreeSet<Option<u16>>> = BTreeMap::new();
    for ((lb_key, listener_port), links) in listeners {
        let Some(lb) = owners.get(lb_key) else {
            continue;
        };
        let lb_address = address(lb);
        let typed = |name: &'static str| {
            links.iter().find_map(|l| match l.args.get(name) {
                Some(TofuValue::String { value }) => Some(value.as_str()),
                _ => None,
            })
        };
        let differ = |name: &str| {
            links
                .iter()
                .any(|l| l.args.get(name) != links[0].args.get(name))
        };
        let protocol = typed("listener_protocol").filter(|p| access::is_lb_protocol(p));
        let label = listener_port.map_or_else(|| lb.name.clone(), |p| format!("{}_{p}", lb.name));

        // Target port and protocol decide the group; a listener forwards to one group.
        let target_port = access::port(links[0].args.get("target_port"));
        let target_protocol = typed("target_protocol").filter(|p| access::is_lb_protocol(p));
        let group = unique(names, "aws_lb_target_group", &format!("{label}_tg"));
        let vpc = std::iter::once(lb)
            .chain(links.iter().filter_map(|l| owners.get(l.target.as_str())))
            .flat_map(|o| &o.ancestors)
            .find(|(t, _)| t == "aws_vpc")
            .map(|(t, n)| reference(&format!("{t}.{n}"), "id"));
        let number = |p: Option<u16>| {
            p.map(|p| TofuValue::Number {
                value: p.to_string(),
            })
        };
        let has_vpc = vpc.is_some();
        // A group holds one kind of target: functions or instances.
        let kind = |l: &&&alp_core::TofuLink| {
            owners
                .get(l.target.as_str())
                .is_some_and(|o| o.resource_type == "aws_lambda_function")
        };
        let functions = links.iter().filter(kind).count();
        let lambda = functions > 0 && functions == links.len();
        let health = typed("health_path").or(typed("health_matcher")).is_some();
        let stored = TofuResource {
            args: present(if lambda {
                [
                    ("target_type", Some(text("lambda"))),
                    ("vpc_id", None),
                    ("port", None),
                    ("protocol", None),
                ]
            } else {
                [
                    ("target_type", None),
                    ("vpc_id", vpc),
                    ("port", number(target_port)),
                    ("protocol", target_protocol.map(text)),
                ]
            }),
            blocks: if health {
                vec![TofuBlock {
                    block_type: "health_check".into(),
                    args: present([
                        ("path", typed("health_path").map(text)),
                        ("matcher", typed("health_matcher").map(text)),
                    ]),
                    ..Default::default()
                }]
            } else {
                Vec::new()
            },
            ..Default::default()
        };
        let Some(mut head) = write_derived(catalogue, "aws_lb_target_group", &group, stored, &[])
        else {
            continue;
        };
        if functions > 0 && !lambda {
            head.summary
                .conflicting
                .push("functions and instances on one listener".to_owned());
        }
        if differ("health_path") || differ("health_matcher") {
            head.summary
                .conflicting
                .push("health check on one listener".to_owned());
        }
        for (absent, what) in [
            (!lambda && !has_vpc, "vpc_id"),
            (!lambda && target_port.is_none(), "target_port"),
            (!lambda && target_protocol.is_none(), "target_protocol"),
        ] {
            if absent {
                head.body.comment(&format!("TODO: {what}"));
                head.summary.missing.push(what.to_owned());
            }
        }
        if !lambda && (differ("target_port") || differ("target_protocol")) {
            head.summary
                .conflicting
                .push("target port or protocol on one listener".to_owned());
        }
        drafts.push(head);
        let group_address = format!("aws_lb_target_group.{group}");

        let listener = unique(names, "aws_lb_listener", &label);
        let certificate = protocol
            .filter(|p| access::needs_certificate(p))
            .and_then(|_| typed("certificate_arn"));
        let action = TofuBlock {
            block_type: "default_action".to_owned(),
            args: present([
                ("type", Some(text("forward"))),
                ("target_group_arn", Some(reference(&group_address, "arn"))),
            ]),
            ..Default::default()
        };
        let stored = TofuResource {
            args: present([
                ("load_balancer_arn", Some(reference(&lb_address, "arn"))),
                ("port", number(listener_port)),
                ("protocol", protocol.map(text)),
                ("certificate_arn", certificate.map(text)),
            ]),
            blocks: vec![action],
            ..Default::default()
        };
        if let Some(mut d) = write_derived(catalogue, "aws_lb_listener", &listener, stored, &[]) {
            for (absent, what) in [
                (listener_port.is_none(), "listener_port"),
                (protocol.is_none(), "listener_protocol"),
                (
                    protocol.is_some_and(access::needs_certificate) && certificate.is_none(),
                    "certificate_arn",
                ),
            ] {
                if absent {
                    d.body.comment(&format!("TODO: {what}"));
                    d.summary.missing.push(what.to_owned());
                }
            }
            if differ("listener_protocol") || differ("certificate_arn") {
                d.summary
                    .conflicting
                    .push("protocol or certificate on one port".to_owned());
            }
            if protocol.is_some_and(|p| !access::fits(&lb.kind, p)) {
                d.summary
                    .conflicting
                    .push("listener_protocol and load_balancer_type".to_owned());
            }
            drafts.push(d);
        }

        for link in &links {
            let Some(target) = owners.get(link.target.as_str()) else {
                continue;
            };
            let label = format!("{group}_{}", target.name);
            if target.resource_type == "aws_autoscaling_group" {
                let name = unique(names, "aws_autoscaling_attachment", &label);
                drafts.extend(derived(
                    catalogue,
                    "aws_autoscaling_attachment",
                    &name,
                    [
                        (
                            "autoscaling_group_name",
                            Some(reference(&address(target), "name")),
                        ),
                        (
                            "lb_target_group_arn",
                            Some(reference(&group_address, "arn")),
                        ),
                    ],
                    &[],
                ));
                continue;
            }
            let function = target.resource_type == "aws_lambda_function";
            let name = unique(names, "aws_lb_target_group_attachment", &label);
            let id = if function { "arn" } else { "id" };
            let Some(mut d) = derived(
                catalogue,
                "aws_lb_target_group_attachment",
                &name,
                [
                    ("target_group_arn", Some(reference(&group_address, "arn"))),
                    ("target_id", Some(reference(&address(target), id))),
                    (
                        "port",
                        number(access::port(link.args.get("target_port")).filter(|_| !function)),
                    ),
                ],
                &[],
            ) else {
                continue;
            };
            if function {
                // The balancer may call the function only once it is allowed to
                // (`r/lb_target_group_attachment`, "Lambda Target").
                let permission = unique(names, "aws_lambda_permission", &format!("{label}_lb"));
                let allow = derived(
                    catalogue,
                    "aws_lambda_permission",
                    &permission,
                    [
                        (
                            "function_name",
                            Some(reference(&address(target), "function_name")),
                        ),
                        ("action", Some(text("lambda:InvokeFunction"))),
                        (
                            "principal",
                            Some(text("elasticloadbalancing.amazonaws.com")),
                        ),
                        ("source_arn", Some(reference(&group_address, "arn"))),
                    ],
                    &[],
                );
                if let Some(allow) = allow {
                    let after = allow.summary.address.clone();
                    let mut head = Body::new(1);
                    head.attributes(&[("depends_on".to_owned(), format!("[{after}]"))]);
                    d.body.text.push('\n');
                    d.body.text.push_str(&head.text);
                    d.needs.insert(after);
                    drafts.push(allow);
                }
            }
            drafts.push(d);
        }
        open.entry(lb_key.to_owned())
            .or_default()
            .insert(listener_port);
    }
    iptargets::ip_targets(catalogue, owners, names, drafts, &mut open);
    // Who may reach the load balancer is never guessed: the callers come from a variable the
    // user names (it has no default), or the security group says so and Problems warns.
    for (lb_key, ports) in open {
        let Some(lb) = owners.get(lb_key.as_str()) else {
            continue;
        };
        let Some(group) = lb.attach.get("aws_security_group") else {
            continue;
        };
        let caller = lb
            .held
            .get(CLIENT_INGRESS)
            .and_then(|a| a.get("cidr_ipv4"))
            .filter(|v| matches!(v, TofuValue::Var { .. }))
            .cloned();
        let Some(caller) = caller else {
            if let Some(d) = find(drafts, &format!("aws_security_group.{group}")) {
                d.body
                    .comment("TODO: client_cidr (who may call this load balancer)");
                d.summary.missing.push("client_cidr".to_owned());
            }
            continue;
        };
        let group_address = format!("aws_security_group.{group}");
        for port in ports {
            let name = unique(
                names,
                CLIENT_INGRESS,
                &port.map_or_else(
                    || format!("{}_clients", lb.name),
                    |p| format!("{}_clients_{p}", lb.name),
                ),
            );
            let number = port.map(|p| TofuValue::Number {
                value: p.to_string(),
            });
            let Some(mut d) = derived(
                catalogue,
                CLIENT_INGRESS,
                &name,
                [
                    ("security_group_id", Some(reference(&group_address, "id"))),
                    ("cidr_ipv4", Some(caller.clone())),
                    ("ip_protocol", Some(text("tcp"))),
                    ("from_port", number.clone()),
                    ("to_port", number),
                ],
                &[],
            ) else {
                continue;
            };
            if port.is_none() {
                d.body.comment("TODO: from_port, to_port");
                d.summary.missing.push("from_port, to_port".to_owned());
            }
            drafts.push(d);
        }
    }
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

/// The kept declarations of one kind, read back.
fn kept_blocks(data: Option<&TofuData>, kind: &str) -> Vec<crate::hcl::Block> {
    data.iter()
        .flat_map(|d| &d.kept)
        .filter_map(|k| crate::hcl::parse(&k.text).ok())
        .flatten()
        .map(|d| d.block)
        .filter(|b| b.kind == kind)
        .collect()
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
    access: &Access<'_>,
    data: Option<&TofuData>,
    mut visit: impl FnMut(&Resource, &str, Option<&str>, &Context<'_>),
) -> HashSet<(String, String)> {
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
            attach: BTreeMap::new(),
            stored: None,
        };
        let key = m.key.as_str();
        // A balancer with IP targets is reached through its listener, so it is guarded too.
        let ip_targets = m.resource_type == "aws_lb"
            && data
                .and_then(|d| d.resources.get(key))
                .is_some_and(|r| !iptargets::addresses(&r.companions).is_empty());
        if (access.guarded.contains(key) || ip_targets) && catalogue.cloud == "aws" {
            let own = unique(&mut names, "aws_security_group", &format!("{name}_sg"));
            cx.attach.insert("aws_security_group", own);
        }
        if access.guarded.contains(key) && catalogue.cloud == "azure" {
            if let Some((nic, asg)) = nsg::attach(catalogue, &m.resource_type, name, &mut names) {
                cx.attach.insert("azurerm_network_interface", nic);
                cx.attach.insert("azurerm_application_security_group", asg);
            }
        }
        if let Some(source) = access.keys.get(key) {
            if let Some((_, key_name)) = mapped.get(source) {
                cx.attach.insert("aws_kms_key", key_name.clone());
            }
        }
        if access.grants.contains_key(key) && catalogue.cloud == "gcp" {
            let base = format!("{name}_sa");
            let account = unique(&mut names, "google_service_account", &base);
            cx.attach.insert("google_service_account", account);
        }
        if access.grants.contains_key(key) && catalogue.cloud == "aws" {
            let role = unique(&mut names, "aws_iam_role", &format!("{name}_role"));
            cx.attach.insert("aws_iam_role", role);
            if m.resource_type == "aws_instance" {
                let profile = format!("{name}_profile");
                let own = unique(&mut names, "aws_iam_instance_profile", &profile);
                cx.attach.insert("aws_iam_instance_profile", own);
            }
        }
        for (companion, role) in companions(catalogue, spec, &cx) {
            let own = unique(
                &mut names,
                &companion.resource_type,
                &format!("{name}_{role}"),
            );
            let inner = Context {
                ancestors: cx.ancestors.clone(),
                via: BTreeMap::new(),
                attach: BTreeMap::new(),
                stored: data
                    .and_then(|d| d.resources.get(m.key.as_str()))
                    .and_then(|r| r.companions.get(&companion.resource_type)),
            };
            visit(companion, &own, None, &inner);
            cx.via.insert(companion.resource_type.clone(), own);
        }
        visit(spec, name, Some(&m.key), &cx);
    }
    names
}

/// `base`, or `base_2` and so on until no resource of the type has it.
fn unique(names: &mut HashSet<(String, String)>, resource_type: &str, base: &str) -> String {
    let mut own = base.to_owned();
    let mut n = 1;
    while !names.insert((resource_type.to_owned(), own.clone())) {
        n += 1;
        own = format!("{base}_{n}");
    }
    own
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
    let none = Access::default();
    visit_resources(
        graph,
        resolution,
        catalogue,
        &none,
        None,
        |spec, _, key, cx| {
            if let Some(key) = key.filter(|_| !cx.ancestors.is_empty()) {
                let mut refs = BTreeMap::new();
                collect(&mut refs, "", &spec.fields, &spec.blocks, cx);
                if !refs.is_empty() {
                    result.insert(key.to_owned(), refs);
                }
            }
        },
    );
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
    // A picked resource that has left the diagram is dropped, not written.
    let pruned = data.and_then(|d| without_dangling(d, resolution, catalogue));
    let data = pruned.as_ref().or(data);
    let mut drafts = Vec::new();
    let access = access::access(resolution, data);
    // What each connected node was given, with the address of the node.
    let mut owners: BTreeMap<String, Owner> = BTreeMap::new();
    let mut names = visit_resources(
        graph,
        resolution,
        catalogue,
        &access,
        data,
        |spec, name, key, cx| {
            let stored = key.and_then(|k| data?.resources.get(k));
            drafts.push(draft(spec, name.to_owned(), key, stored, cx));
            if let Some(key) = key {
                owners.insert(
                    key.to_owned(),
                    Owner {
                        resource_type: spec.resource_type.clone(),
                        kind: match stored.and_then(|r| r.args.get("load_balancer_type")) {
                            Some(TofuValue::String { value }) => value.clone(),
                            _ => "application".to_owned(),
                        },
                        name: name.to_owned(),
                        attach: cx.attach.clone(),
                        via: cx.via.clone(),
                        stored: stored.cloned(),
                        ancestors: cx
                            .ancestors
                            .iter()
                            .map(|(t, n)| ((*t).to_owned(), (*n).to_owned()))
                            .collect(),
                        held: stored
                            .map(|r| {
                                r.companions
                                    .iter()
                                    .map(|(t, args)| {
                                        let args = args
                                            .iter()
                                            .filter(|(_, v)| match v {
                                                TofuValue::Var { name } => data.is_some_and(|d| {
                                                    d.variables.contains_key(name)
                                                }),
                                                _ => true,
                                            })
                                            .map(|(k, v)| (k.clone(), v.clone()))
                                            .collect();
                                        (t.clone(), args)
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                    },
                );
            }
        },
    );
    connect(catalogue, &access, &owners, &mut names, &mut drafts);
    grant_azure(catalogue, &access, &owners, &mut names, &mut drafts);
    grant_google(catalogue, data, &access, &owners, &mut names, &mut drafts);
    secrets::versions(catalogue, data, &owners, &mut names, &mut drafts);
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
    // A kept declaration that already says it is not written a second time: OpenTofu rejects
    // a second `required_providers` and a second default provider.
    let own_provider = kept_blocks(data, "provider").iter().any(|b| {
        b.labels.first().map(String::as_str) == Some(provider_name(catalogue))
            && b.body.get("alias").is_none()
    });
    let own_requirements = kept_blocks(data, "terraform")
        .iter()
        .any(|b| b.body.blocks.iter().any(|b| b.kind == "required_providers"));
    let provider = if own_provider {
        String::new()
    } else {
        provider(catalogue, data, &mut out)
    };
    out.kept = data.map_or(0, |d| d.kept.len());
    // Nor is the version bound, when a kept block already sets one.
    let own_version = kept_blocks(data, "terraform")
        .iter()
        .any(|b| b.body.get("required_version").is_some());
    let versions = if own_requirements && own_version {
        String::new()
    } else if own_requirements {
        "terraform {\n  required_version = \"~> 1.13.0\"\n}\n".to_owned()
    } else {
        versions(catalogue)
    };
    let generated = [
        versions,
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
