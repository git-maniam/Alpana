//! Network connections on Azure (`docs/OPENTOFU.md` §11). A virtual machine reaches its subnet
//! through a network interface, so each connected machine gets an interface of its own, an
//! application security group, and the association between them. The target gets a network
//! security group on its interface, and one inbound rule per connection names the two
//! application security groups. A rule never names a subnet or an address range, so it cannot
//! widen past the two machines; ports come only from the connection. Outbound traffic keeps the
//! provider's default rules, so there is no outbound rule.

use super::{address, reference, text, unique, write_derived, Draft, Owner};
use crate::access::{self, Access};
use crate::catalogue::Catalogue;
use alp_core::{TofuBlock, TofuResource, TofuValue};
use std::collections::{BTreeMap, HashSet};

const NIC: &str = "azurerm_network_interface";
const ASG: &str = "azurerm_application_security_group";
const NSG: &str = "azurerm_network_security_group";

/// The names a connected machine gets: its interface and its application security group.
pub(super) fn attach(
    catalogue: &Catalogue,
    resource_type: &str,
    name: &str,
    names: &mut HashSet<(String, String)>,
) -> Option<(String, String)> {
    let takes_interface = catalogue.get(resource_type).is_some_and(|r| {
        r.fields
            .iter()
            .any(|f| f.refs.iter().any(|r| r == "azurerm_network_interface.id"))
    });
    takes_interface.then(|| {
        (
            unique(names, NIC, &format!("{name}_nic")),
            unique(names, ASG, &format!("{name}_asg")),
        )
    })
}

/// Reference to the resource group's location, when the node sits in one.
fn location(o: &Owner) -> Option<TofuValue> {
    let (t, n) = o
        .ancestors
        .iter()
        .find(|a| a.0 == "azurerm_resource_group")?;
    Some(reference(&format!("{t}.{n}"), "location"))
}

fn args<const N: usize>(
    items: [(&str, Option<TofuValue>); N],
) -> indexmap::IndexMap<String, TofuValue> {
    items
        .into_iter()
        .filter_map(|(k, v)| Some((k.to_owned(), v?)))
        .collect()
}

fn ids(address: &str) -> TofuValue {
    TofuValue::List {
        value: vec![reference(address, "id")],
    }
}

pub(super) fn network(
    catalogue: &Catalogue,
    access: &Access<'_>,
    owners: &BTreeMap<String, Owner>,
    names: &mut HashSet<(String, String)>,
    drafts: &mut Vec<Draft>,
) {
    if catalogue.cloud != "azure" {
        return;
    }
    let own = |o: &Owner| Some((o.attach.get(NIC)?.clone(), o.attach.get(ASG)?.clone()));
    let mut done: HashSet<String> = HashSet::new();
    // The target's group and rule count, by target key.
    let mut groups: BTreeMap<String, (String, u32)> = BTreeMap::new();
    for link in &access.network {
        let (Some(from), Some(to)) = (
            owners.get(link.source.as_str()),
            owners.get(link.target.as_str()),
        ) else {
            continue;
        };
        let (Some((from_nic, from_asg)), Some((to_nic, to_asg))) = (own(from), own(to)) else {
            continue;
        };
        for (o, nic, asg) in [(from, &from_nic, &from_asg), (to, &to_nic, &to_asg)] {
            if !done.insert(address(o)) {
                continue;
            }
            interface(catalogue, o, nic, asg, names, drafts);
        }
        let nic_address = format!("{NIC}.{to_nic}");
        let (group, count) = groups
            .entry(link.target.clone())
            .or_insert_with(|| (unique(names, NSG, &format!("{}_nsg", to.name)), 0));
        let group = group.clone();
        if *count == 0 {
            let stored = TofuResource {
                args: args([("name", Some(text(&group))), ("location", location(to))]),
                ..Default::default()
            };
            drafts.extend(write_derived(catalogue, NSG, &group, stored, &to.ancestors));
            let label = unique(
                names,
                "azurerm_network_interface_security_group_association",
                &format!("{}_nsg", to.name),
            );
            let stored = TofuResource {
                args: args([
                    ("network_interface_id", Some(reference(&nic_address, "id"))),
                    (
                        "network_security_group_id",
                        Some(reference(&format!("{NSG}.{group}"), "id")),
                    ),
                ]),
                ..Default::default()
            };
            drafts.extend(write_derived(
                catalogue,
                "azurerm_network_interface_security_group_association",
                &label,
                stored,
                &[],
            ));
        }
        *count += 1;
        // Priorities are 100 to 4096 and unique per group; the first rules sit 10 apart.
        let priority = (90 + 10 * *count).min(4096);
        let protocol = match access::protocol(link.args.get("protocol")) {
            Some("tcp") => Some("Tcp"),
            Some("udp") => Some("Udp"),
            _ => None,
        };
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
            "azurerm_network_security_rule",
            &format!("{}_from_{}", to.name, from.name),
        );
        let stored = TofuResource {
            args: args([
                ("name", Some(text(&name))),
                (
                    "network_security_group_name",
                    Some(reference(&format!("{NSG}.{group}"), "name")),
                ),
                (
                    "priority",
                    Some(TofuValue::Number {
                        value: priority.to_string(),
                    }),
                ),
                ("direction", Some(text("Inbound"))),
                ("access", Some(text("Allow"))),
                ("protocol", protocol.map(text)),
                ("source_port_range", Some(text("*"))),
                ("destination_port_range", ports.as_deref().map(text)),
                (
                    "source_application_security_group_ids",
                    Some(ids(&format!("{ASG}.{from_asg}"))),
                ),
                (
                    "destination_application_security_group_ids",
                    Some(ids(&format!("{ASG}.{to_asg}"))),
                ),
            ]),
            ..Default::default()
        };
        let Some(mut d) = write_derived(
            catalogue,
            "azurerm_network_security_rule",
            &name,
            stored,
            &to.ancestors,
        ) else {
            continue;
        };
        // TCP and UDP need ports: a rule is never opened to every port.
        if ports.is_none() {
            d.body.comment("TODO: from_port, to_port");
            d.summary.missing.push("from_port, to_port".to_owned());
        }
        drafts.push(d);
    }
}

/// The interface, application security group and association of one connected machine.
fn interface(
    catalogue: &Catalogue,
    o: &Owner,
    nic: &str,
    asg: &str,
    names: &mut HashSet<(String, String)>,
    drafts: &mut Vec<Draft>,
) {
    let group = TofuResource {
        args: args([("name", Some(text(asg))), ("location", location(o))]),
        ..Default::default()
    };
    drafts.extend(write_derived(catalogue, ASG, asg, group, &o.ancestors));
    // The subnet is the one the machine sits in; without one the interface says so.
    let subnet = o.ancestors.iter().find(|a| a.0 == "azurerm_subnet");
    let ip = TofuBlock {
        block_type: "ip_configuration".into(),
        args: args([
            ("name", Some(text("internal"))),
            (
                "subnet_id",
                subnet.map(|(t, n)| reference(&format!("{t}.{n}"), "id")),
            ),
            ("private_ip_address_allocation", Some(text("Dynamic"))),
        ]),
        ..Default::default()
    };
    let stored = TofuResource {
        args: args([("name", Some(text(nic))), ("location", location(o))]),
        blocks: vec![ip],
        ..Default::default()
    };
    if let Some(mut d) = write_derived(catalogue, NIC, nic, stored, &o.ancestors) {
        if subnet.is_none() {
            d.body.comment("TODO: subnet_id");
            d.summary.missing.push("subnet_id".to_owned());
        }
        drafts.push(d);
    }
    let label = unique(
        names,
        "azurerm_network_interface_application_security_group_association",
        &format!("{}_asg", o.name),
    );
    let stored = TofuResource {
        args: args([
            (
                "network_interface_id",
                Some(reference(&format!("{NIC}.{nic}"), "id")),
            ),
            (
                "application_security_group_id",
                Some(reference(&format!("{ASG}.{asg}"), "id")),
            ),
        ]),
        ..Default::default()
    };
    drafts.extend(write_derived(
        catalogue,
        "azurerm_network_interface_application_security_group_association",
        &label,
        stored,
        &[],
    ));
}
