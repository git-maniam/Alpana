//! The canvas picture of a configuration whose declarations the app keeps as text.
//!
//! Real configurations compute names (`"rg-${local.prefix}"`) and carry nested blocks the
//! catalogue does not list, so most of their resources are kept verbatim (`docs/OPENTOFU.md`
//! §9.1). Each known, single resource still gets a canvas node, placed from what its own
//! declaration references, and joined by display-only [`relations::REFERENCE`] connections.
//! Nothing here is written back as HCL: the kept text stays the only owner of the declaration.
//! Labels are display text; a variable default or a local is read for them, never evaluated.

use super::{mentioned, split_ref, unsafe_text, Candidate, Item};
use crate::catalogue::Catalogue;
use crate::hcl::{Body, Expr};
use crate::import::Node;
use crate::relations;
use alp_core::tofu::{TofuLink, TofuValue};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Display names: the string defaults of variables and the string locals.
struct Names<'a> {
    variables: HashMap<&'a str, &'a Expr>,
    locals: HashMap<&'a str, &'a Expr>,
}

impl<'a> Names<'a> {
    fn new(items: &'a [Item], values: &'a [(String, Expr)]) -> Self {
        let mut variables = HashMap::new();
        let mut locals = HashMap::new();
        for item in items {
            let block = &item.decl.block;
            match (block.kind.as_str(), block.labels.as_slice()) {
                ("variable", [name]) => {
                    if let Some(default) = block.body.get("default") {
                        variables.insert(name.as_str(), default);
                    }
                }
                ("locals", []) => {
                    for (name, value) in &block.body.attrs {
                        locals.insert(name.as_str(), value);
                    }
                }
                _ => {}
            }
        }
        // Values from `.tfvars` files win over defaults; a later file wins over an earlier one.
        for (name, value) in values {
            variables.insert(name.as_str(), value);
        }
        Self { variables, locals }
    }

    /// The text of `e`, and whether every part of it was known. A part that is not known (a
    /// random suffix, an attribute of another resource) shows as `…`.
    fn text(&self, e: &Expr, depth: u8) -> Option<(String, bool)> {
        if depth > 6 {
            return None;
        }
        match e {
            Expr::Str(s) => Some((s.clone(), true)),
            Expr::Num(n) => Some((n.clone(), true)),
            Expr::Ref(path) => match path.split_once('.') {
                Some(("var", name)) => self.text(self.variables.get(name)?, depth + 1),
                Some(("local", name)) => self.text(self.locals.get(name)?, depth + 1),
                _ => None,
            },
            Expr::Other(raw) => {
                let inner = raw.strip_prefix('"')?.strip_suffix('"')?;
                if inner.contains("%{") || inner.contains('\\') {
                    return None;
                }
                let (mut out, mut whole) = (String::new(), true);
                let mut rest = inner;
                while let Some(at) = rest.find("${") {
                    out.push_str(&rest[..at]);
                    let after = &rest[at + 2..];
                    let end = after.find('}')?;
                    let part = after[..end].trim();
                    let known = (!part.contains(['(', '"', '?', '[']))
                        .then(|| {
                            self.text(&Expr::Ref(part.to_owned()), depth + 1)
                                .filter(|(_, ok)| *ok)
                        })
                        .flatten();
                    match known {
                        Some((v, _)) => out.push_str(&v),
                        None => {
                            out.push('…');
                            whole = false;
                        }
                    }
                    rest = &after[end + 1..];
                }
                out.push_str(rest);
                Some((out, whole))
            }
            _ => None,
        }
    }
}

/// `azurerm_linux_web_app` → `Linux Web App`.
fn title(resource_type: &str) -> String {
    resource_type
        .split_once('_')
        .map_or(resource_type, |(_, rest)| rest)
        .split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or_else(String::new, |f| {
                f.to_uppercase().chain(c).collect::<String>()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// What a person calls the resource: its name argument, with the address range of a network
/// when it has one, otherwise its kind and HCL name.
fn label(names: &Names, resource_type: &str, hcl_name: &str, body: &Body) -> String {
    named(names, body).unwrap_or_else(|| format!("{} {hcl_name}", title(resource_type)))
}

/// [`label`] when the declaration gives the resource a name of its own.
fn named(names: &Names, body: &Body) -> Option<String> {
    let named = [
        "name",
        "account_id",
        "domain_name",
        "function_name",
        "secret_id",
    ]
    .iter()
    .find_map(|k| body.get(k))
    .and_then(|e| names.text(e, 0))
    .filter(|(t, _)| !t.trim_matches('…').is_empty());
    let (mut text, _) = named?;
    let range = ["address_space", "address_prefixes", "ip_cidr_range"]
        .iter()
        .find_map(|k| body.get(k))
        .and_then(|e| match e {
            Expr::List(items) => items.first(),
            other => Some(other),
        })
        .and_then(|e| names.text(e, 0))
        .map(|(t, _)| t);
    if let Some(range) = range.filter(|r| r.contains('/')) {
        text.push_str(&format!(" ({range})"));
    }
    Some(text)
}

/// The addresses named by every argument called `name` in `body`, nested blocks included.
fn named_by(body: &Body, name: &str, out: &mut Vec<String>) {
    if let Some(e) = body.get(name) {
        let one = Body {
            attrs: vec![(name.to_owned(), e.clone())],
            blocks: Vec::new(),
        };
        let mut found = Vec::new();
        references(&one, &mut found);
        out.extend(found.into_iter().map(|(a, _, _)| a));
    }
    for block in &body.blocks {
        named_by(&block.body, name, out);
    }
}

/// Every address a value mentions, with the argument path it sits under.
fn references(body: &Body, out: &mut Vec<(String, String, bool)>) {
    fn expr(e: &Expr, top: &str, direct: bool, out: &mut Vec<(String, String, bool)>) {
        match e {
            Expr::Ref(path) => {
                out.extend(split_ref(path).map(|(a, _)| (a, top.to_owned(), direct)))
            }
            Expr::List(items) => items.iter().for_each(|e| expr(e, top, direct, out)),
            Expr::Object(pairs) => pairs.iter().for_each(|(_, e)| expr(e, top, false, out)),
            Expr::Call(_, args) => args.iter().for_each(|e| expr(e, top, false, out)),
            Expr::Other(raw) => {
                // `"${a.b.c}"` and friends: only a plain traversal inside the template counts.
                let mut rest = raw.as_str();
                while let Some(at) = rest.find("${") {
                    let after = &rest[at + 2..];
                    let Some(end) = after.find('}') else { break };
                    let mut mention = Vec::new();
                    mentioned(&Expr::Ref(after[..end].trim().to_owned()), &mut mention);
                    out.extend(mention.into_iter().map(|a| (a, top.to_owned(), false)));
                    rest = &after[end + 1..];
                }
            }
            _ => {}
        }
    }
    for (name, value) in &body.attrs {
        expr(value, name, true, out);
    }
    for block in &body.blocks {
        let mut inner = Vec::new();
        references(&block.body, &mut inner);
        out.extend(
            inner
                .into_iter()
                .map(|(a, _, direct)| (a, block.kind.clone(), direct)),
        );
    }
}

/// What the canvas shows.
pub(super) struct Plan {
    /// Every node, containers before what they hold.
    pub nodes: Vec<Node>,
    /// Connections between nodes that the kept text declares.
    pub links: Vec<TofuLink>,
    /// The sides each connection leaves and enters (`source, target` → `from, to`), chosen so
    /// the grid layout reads as layers: what depends on something sits above it.
    pub sides: BTreeMap<(String, String), (String, String)>,
}

/// The display-only connection `a → b`.
fn reference(a: &str, b: &str, label: &str) -> TofuLink {
    let mut link = TofuLink {
        relation: relations::REFERENCE.to_owned(),
        source: a.to_owned(),
        target: b.to_owned(),
        ..Default::default()
    };
    if !label.is_empty() {
        link.args.insert(
            "label".to_owned(),
            TofuValue::String {
                value: label.to_owned(),
            },
        );
    }
    link
}

pub(super) fn plan(
    items: &[Item],
    catalogue: &Catalogue,
    drawn: &BTreeMap<String, Candidate>,
    made: &BTreeSet<String>,
    bodies: &HashMap<String, Body>,
    existing: &[TofuLink],
    values: &[(String, Expr)],
) -> Plan {
    let names = Names::new(items, values);
    struct Entry {
        name: String,
        icon: String,
        container: bool,
        label: String,
        proxy: bool,
        parent: Option<String>,
    }
    let mut canvas: BTreeMap<String, Entry> = BTreeMap::new();
    for (address, c) in drawn {
        let Some(spec) = catalogue.get(&c.resource.resource_type) else {
            continue;
        };
        canvas.insert(
            address.clone(),
            Entry {
                name: c.resource.name.clone(),
                icon: spec.icons.first().cloned().unwrap_or_default(),
                container: spec.container,
                label: bodies
                    .get(address)
                    .and_then(|b| named(&names, b))
                    .unwrap_or_else(|| c.resource.name.clone()),
                proxy: false,
                parent: c.parent.clone(),
            },
        );
    }
    for item in items {
        let block = &item.decl.block;
        let [resource_type, name] = block.labels.as_slice() else {
            continue;
        };
        if block.kind != "resource"
            || drawn.contains_key(&item.address)
            || made.contains(&item.address)
            || block.body.get("count").is_some()
            || block.body.get("for_each").is_some()
            || unsafe_text(&item.decl)
        {
            continue;
        }
        let Some(spec) = catalogue.get(resource_type).filter(|s| s.drawable()) else {
            continue;
        };
        canvas.insert(
            item.address.clone(),
            Entry {
                name: name.clone(),
                icon: spec.icons[0].clone(),
                container: spec.container,
                label: label(&names, resource_type, name, &block.body),
                proxy: true,
                parent: None,
            },
        );
    }

    // A service account that exactly one workload runs as is a band of that workload, as a
    // person draws it, not a second box: its label joins the workload's and the grants it
    // holds leave from the workload. Its declaration stays as written text.
    let mut folded: BTreeMap<String, String> = BTreeMap::new();
    let accounts: Vec<String> = canvas
        .iter()
        .filter(|(a, e)| e.proxy && a.starts_with("google_service_account."))
        .map(|(a, _)| a.clone())
        .collect();
    for account in accounts {
        let mut users: BTreeSet<String> = BTreeSet::new();
        for (address, body) in bodies {
            let mut found = Vec::new();
            for arg in ["service_account", "service_account_email"] {
                named_by(body, arg, &mut found);
            }
            if found.contains(&account) && *address != account {
                users.insert(address.clone());
            }
        }
        let mut users = users.into_iter();
        if let (Some(user), None) = (users.next(), users.next()) {
            if canvas.contains_key(&user) {
                let name = canvas[&account].label.clone();
                if let Some(e) = canvas.get_mut(&user) {
                    e.label = format!("{} \u{B7} runs as {name}", e.label);
                }
                canvas.remove(&account);
                folded.insert(account, user);
            }
        }
    }

    // What each node references among the nodes, from its own declaration.
    let mut mentions: BTreeMap<&str, Vec<(String, String, bool)>> = BTreeMap::new();
    for address in canvas.keys() {
        let mut found = Vec::new();
        if let Some(body) = bodies.get(address) {
            references(body, &mut found);
        }
        found.retain(|(a, _, _)| a != address && canvas.contains_key(a));
        mentions.insert(address.as_str(), found);
    }

    // Containment: the deepest container the declaration names among its own arguments.
    let named: BTreeMap<&str, BTreeSet<&str>> = canvas
        .iter()
        .map(|(a, e)| {
            let set: BTreeSet<&str> = if e.parent.is_some() {
                e.parent.iter().map(String::as_str).collect()
            } else {
                mentions[a.as_str()]
                    .iter()
                    .filter(|(t, _, direct)| *direct && canvas[t].container)
                    .map(|(t, _, _)| t.as_str())
                    .collect()
            };
            (a.as_str(), set)
        })
        .collect();
    let ancestors = |start: &str| -> BTreeSet<String> {
        let mut seen = BTreeSet::new();
        let mut queue = vec![start.to_owned()];
        while let Some(a) = queue.pop() {
            for p in named.get(a.as_str()).into_iter().flatten() {
                if *p != start && seen.insert((*p).to_owned()) {
                    queue.push((*p).to_owned());
                }
            }
        }
        seen
    };
    let depth: BTreeMap<String, usize> = canvas
        .keys()
        .map(|a| (a.clone(), ancestors(a).len()))
        .collect();
    let mut parents: BTreeMap<String, Option<String>> = BTreeMap::new();
    for address in canvas.keys() {
        // A container cannot sit in something that sits in it.
        let parent = named[address.as_str()]
            .iter()
            .filter(|p| !ancestors(p).contains(address) && **p != address.as_str())
            .max_by_key(|p| (depth[**p], std::cmp::Reverse(**p)))
            .map(|p| (*p).to_owned());
        parents.insert(address.clone(), parent);
    }

    // A node that names no container but points at nodes that share one (a storage container
    // and its account) sits with them.
    for (address, found) in &mentions {
        if parents[*address].is_some() || canvas[*address].container {
            continue;
        }
        let homes: BTreeSet<Option<&String>> = found
            .iter()
            .filter(|(t, _, direct)| *direct && !canvas[t].container)
            .map(|(t, _, _)| parents[t].as_ref())
            .collect();
        if let (1, Some(Some(home))) = (homes.len(), homes.iter().next()) {
            parents.insert((*address).to_owned(), Some((*home).clone()));
        }
    }

    // Containers before their contents.
    let mut nodes = Vec::new();
    let mut placed: BTreeSet<&str> = BTreeSet::new();
    while placed.len() < canvas.len() {
        let before = placed.len();
        for (address, e) in &canvas {
            let parent = parents[address].as_deref();
            if !placed.contains(address.as_str()) && parent.is_none_or(|p| placed.contains(p)) {
                placed.insert(address);
                nodes.push(Node {
                    address: address.clone(),
                    name: e.name.clone(),
                    label: e.label.clone(),
                    icon: e.icon.clone(),
                    group: e.container,
                    module: false,
                    parent: parents[address].clone(),
                });
            }
        }
        if placed.len() == before {
            // A containment cycle: the rest go to the top level rather than vanish.
            for (address, e) in &canvas {
                if placed.insert(address) {
                    nodes.push(Node {
                        address: address.clone(),
                        name: e.name.clone(),
                        label: e.label.clone(),
                        icon: e.icon.clone(),
                        group: e.container,
                        module: false,
                        parent: None,
                    });
                }
            }
        }
    }

    // Connections: what a declaration points at, and who holds a role on what.
    let mut links: Vec<TofuLink> = Vec::new();
    let known = |links: &[TofuLink], a: &str, b: &str| {
        links
            .iter()
            .chain(existing)
            .any(|l| l.source == a && l.target == b)
    };
    let in_the_same_place = |a: &str, b: &str| {
        // Its container or one of that container's ancestors says it already.
        let (pa, pb) = (parents[a].as_deref(), parents[b].as_deref());
        pa == Some(b) || pb == Some(a) || ancestors(a).contains(b) || ancestors(b).contains(a)
    };
    for (address, found) in &mentions {
        let a = canvas[*address].proxy;
        for (target, _, _) in found {
            let b = canvas[target].proxy;
            if !(a || b) || canvas[target].container || in_the_same_place(address, target) {
                continue;
            }
            if known(&links, address, target) {
                continue;
            }
            // A bare reference carries no label: a role (below) says what the link means.
            links.push(reference(address, target, ""));
        }
    }
    // A drawn node that names a declaration which is not drawn (an inbound SAML config, say)
    // reaches what that declaration names, one hop on.
    for (address, entry) in &canvas {
        if !entry.proxy {
            continue;
        }
        let mut direct = Vec::new();
        if let Some(body) = bodies.get(address) {
            references(body, &mut direct);
        }
        let hidden: BTreeSet<String> = direct
            .into_iter()
            .map(|(a, _, _)| a)
            .filter(|a| a != address && !canvas.contains_key(a) && !folded.contains_key(a))
            .collect();
        for x in hidden {
            let mut onward = Vec::new();
            if let Some(body) = bodies.get(&x) {
                references(body, &mut onward);
            }
            for (target, _, _) in onward {
                if target == *address
                    || !canvas.contains_key(&target)
                    || canvas[&target].container
                    || in_the_same_place(address, &target)
                    || known(&links, address, &target)
                    || known(&links, &target, address)
                {
                    continue;
                }
                links.push(reference(address, &target, ""));
            }
        }
    }
    // (resource type, who holds the role, what it is on, the argument that names the role)
    const GRANTS: [(&str, &str, &str, &str); 3] = [
        (
            "azurerm_role_assignment",
            "principal_id",
            "scope",
            "role_definition_name",
        ),
        (
            "google_storage_bucket_iam_member",
            "member",
            "bucket",
            "role",
        ),
        (
            "google_secret_manager_secret_iam_member",
            "member",
            "secret_id",
            "role",
        ),
    ];
    for item in items {
        let block = &item.decl.block;
        let Some((_, holder_arg, scope_arg, role_arg)) = GRANTS.iter().find(|(t, ..)| {
            block.kind == "resource" && block.labels.first().map(String::as_str) == Some(*t)
        }) else {
            continue;
        };
        let at = |name: &str| {
            let mut v = Vec::new();
            if let Some(e) = block.body.get(name) {
                let one = Body {
                    attrs: vec![(name.to_owned(), e.clone())],
                    blocks: Vec::new(),
                };
                let mut found = Vec::new();
                references(&one, &mut found);
                v.extend(found.into_iter().map(|(a, _, _)| a));
            }
            v.into_iter()
                .find(|a| canvas.contains_key(a) || folded.contains_key(a))
                .map(|a| folded.get(&a).cloned().unwrap_or(a))
        };
        let (Some(holder), Some(scope)) = (at(holder_arg), at(scope_arg)) else {
            continue;
        };
        if holder == scope || known(&links, &holder, &scope) {
            // The role is the more useful label than a bare reference.
            links.retain(|l| !(l.source == holder && l.target == scope && l.args.is_empty()));
            if known(&links, &holder, &scope) {
                continue;
            }
        }
        let role = match block.body.get(role_arg) {
            // `roles/secretmanager.secretAccessor` reads `secretAccessor`.
            Some(Expr::Str(s)) => {
                let role = s.strip_prefix("roles/").unwrap_or(s);
                role.rsplit('.').next().unwrap_or(role).to_owned()
            }
            _ => "role".to_owned(),
        };
        links.push(reference(&holder, &scope, &role));
    }
    // `a → holder → target` already says that `a` uses `target`: a direct arrow beside a
    // role-labelled path only crowds the picture.
    let paths: Vec<(String, String)> = links
        .iter()
        .filter(|l| !l.args.is_empty())
        .map(|l| (l.source.clone(), l.target.clone()))
        .collect();
    let snapshot: Vec<(String, String)> = links
        .iter()
        .map(|l| (l.source.clone(), l.target.clone()))
        .collect();
    links.retain(|l| {
        !l.args.is_empty()
            || !paths.iter().any(|(holder, target)| {
                *target == l.target
                    && *holder != l.source
                    && snapshot.iter().any(|(s, t)| *s == l.source && t == holder)
            })
    });
    let all: Vec<&TofuLink> = existing.iter().chain(&links).collect();
    let sides = sides(&all, &parents, &canvas.keys().cloned().collect::<Vec<_>>());
    Plan {
        nodes,
        links,
        sides,
    }
}

/// Where a node sits among its ancestors, the outermost first, ending with itself.
fn chain(parents: &BTreeMap<String, Option<String>>, node: &str) -> Vec<String> {
    let mut out = vec![node.to_owned()];
    while let Some(Some(p)) = parents.get(out.last().map_or("", String::as_str)) {
        if out.contains(p) {
            break;
        }
        out.push(p.clone());
    }
    out.reverse();
    out
}

/// The grid the layout builds is walked along the sides an edge names, one container at a time,
/// between the two children of the container that hold its ends. Per container: rank those
/// children by what depends on what, send each dependency downward, and fan several of them out
/// instead of stacking one column.
fn sides(
    links: &[&TofuLink],
    parents: &BTreeMap<String, Option<String>>,
    nodes: &[String],
) -> BTreeMap<(String, String), (String, String)> {
    // The two children of the closest shared container, per link.
    let mut by_scope: BTreeMap<String, Vec<(String, String, usize)>> = BTreeMap::new();
    for (at, l) in links.iter().enumerate() {
        if !nodes.contains(&l.source) || !nodes.contains(&l.target) {
            continue;
        }
        let (a, b) = (chain(parents, &l.source), chain(parents, &l.target));
        let shared = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
        let (Some(x), Some(y)) = (a.get(shared), b.get(shared)) else {
            continue;
        };
        let scope = if shared == 0 {
            String::new()
        } else {
            a[shared - 1].clone()
        };
        by_scope
            .entry(scope)
            .or_default()
            .push((x.clone(), y.clone(), at));
    }
    let mut out = BTreeMap::new();
    for pairs in by_scope.into_values() {
        let mut order: Vec<&str> = Vec::new();
        for (x, y, _) in &pairs {
            for n in [x, y] {
                if !order.contains(&n.as_str()) {
                    order.push(n);
                }
            }
        }
        // Longest path from the sources, ignoring an edge that closes a cycle.
        let mut rank: BTreeMap<&str, usize> = order.iter().map(|n| (*n, 0)).collect();
        for _ in 0..order.len() {
            let mut moved = false;
            for (x, y, _) in &pairs {
                let (rx, ry) = (rank[x.as_str()], rank[y.as_str()]);
                if x != y && ry <= rx && rx < order.len() {
                    rank.insert(y, rx + 1);
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
        let mut used: BTreeMap<(&str, bool), usize> = BTreeMap::new();
        let mut chosen: BTreeMap<(&str, &str), (&str, &str)> = BTreeMap::new();
        for (x, y, at) in &pairs {
            let fan = ["B", "R", "L"];
            let sides = *chosen.entry((x, y)).or_insert_with(|| {
                let down = rank[y.as_str()] > rank[x.as_str()];
                let n = used.entry((x, down)).or_default();
                let pick = fan[*n % fan.len()];
                *n += 1;
                match (down, pick) {
                    (true, "B") => ("B", "T"),
                    (true, "R") => ("R", "L"),
                    (true, _) => ("L", "R"),
                    // A peer or a dependency that points up: beside it.
                    (false, _) => ("R", "L"),
                }
            });
            let l = links[*at];
            out.insert(
                (l.source.clone(), l.target.clone()),
                (sides.0.to_owned(), sides.1.to_owned()),
            );
        }
    }
    out
}
