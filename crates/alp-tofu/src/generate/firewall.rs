//! Network connections on Google Cloud (`docs/OPENTOFU.md` §11): one `google_compute_firewall`
//! per connection, matching the two instances by network tag. The source instance gets its tag
//! and the target its own in `tags`. Ports come only from the connection, as on AWS; nothing is
//! opened to a range of addresses.

use super::{address, append, find, text, unique, Draft, Owner};
use crate::access::{self, Access};
use crate::catalogue::Catalogue;
use alp_core::{TofuBlock, TofuResource, TofuValue};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// A tag is lower case with dashes.
fn tag(o: &Owner) -> String {
    o.name.replace('_', "-")
}

pub(super) fn firewall(
    catalogue: &Catalogue,
    access: &Access<'_>,
    owners: &BTreeMap<String, Owner>,
    names: &mut HashSet<(String, String)>,
    drafts: &mut Vec<Draft>,
) {
    if catalogue.cloud != "gcp" {
        return;
    }
    let mut tags: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for link in &access.network {
        let (Some(from), Some(to)) = (
            owners.get(link.source.as_str()),
            owners.get(link.target.as_str()),
        ) else {
            continue;
        };
        let protocol = access::protocol(link.args.get("protocol"));
        let first = access::port(link.args.get("from_port"));
        let last = access::port(link.args.get("to_port")).or(first);
        let ports = first.zip(last).filter(|(a, b)| a <= b).map(|(a, b)| {
            if a == b {
                a.to_string()
            } else {
                format!("{a}-{b}")
            }
        });
        let name = unique(
            names,
            "google_compute_firewall",
            &format!("{}_from_{}", to.name, from.name),
        );
        let mut allow = TofuBlock {
            block_type: "allow".into(),
            ..Default::default()
        };
        if let Some(p) = protocol {
            allow.args.insert("protocol".into(), text(p));
        }
        if let Some(ports) = &ports {
            allow.args.insert(
                "ports".into(),
                TofuValue::List {
                    value: vec![text(ports)],
                },
            );
        }
        let list = |t: String| TofuValue::List {
            value: vec![text(&t)],
        };
        let stored = TofuResource {
            args: [
                ("name".to_owned(), text(&name.replace('_', "-"))),
                ("source_tags".to_owned(), list(tag(from))),
                ("target_tags".to_owned(), list(tag(to))),
            ]
            .into_iter()
            .collect(),
            blocks: vec![allow],
            ..Default::default()
        };
        let Some(mut d) = super::write_derived(
            catalogue,
            "google_compute_firewall",
            &name,
            stored,
            &to.ancestors,
        ) else {
            continue;
        };
        // TCP and UDP need ports here, as on AWS: a rule is never opened to every port.
        if protocol.is_none() || ports.is_none() {
            let what = if protocol.is_none() {
                "protocol, from_port, to_port"
            } else {
                "from_port, to_port"
            };
            d.body.comment(&format!("TODO: {what}"));
            d.summary.missing.push(what.to_owned());
        }
        drafts.push(d);
        tags.entry(address(from)).or_default().insert(tag(from));
        tags.entry(address(to)).or_default().insert(tag(to));
    }
    for (owner, set) in tags {
        let Some(d) = find(drafts, &owner) else {
            continue;
        };
        // A `tags` typed on the instance is not overwritten: the rule would not match it.
        if d.body.text.contains("\n  tags ") || d.body.text.starts_with("  tags ") {
            d.summary
                .conflicting
                .push("tags and its connection".to_owned());
            continue;
        }
        let items: Vec<String> = set.iter().map(|t| crate::write::quoted(t)).collect();
        append(d, "tags", format!("[{}]", items.join(", ")));
    }
}
