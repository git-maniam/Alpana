//! IP targets of an AWS load balancer (`docs/OPENTOFU.md` §11). A connection to a node gives a
//! balancer its listener; targets that are plain private addresses (containers, appliances,
//! another network) have no node to connect to, so the balancer's own form holds them: a
//! listener (port, protocol, certificate), a target group of type `ip` (port, protocol) and the
//! addresses. They are stored as companions of the balancer, which write a listener, a target
//! group and one attachment per address. An address is never anything but a private one, so
//! nothing public is ever registered.

use super::{address, present, reference, text, unique, write_derived, Draft, Owner};
use crate::access;
use crate::catalogue::Catalogue;
use alp_core::{TofuBlock, TofuResource, TofuValue};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// The form fields of a balancer for its IP targets: (field, companion, argument, hint).
pub const IP_FIELDS: [(&str, &str, &str, &str); 7] = [
    (
        "@ip_targets",
        "aws_lb_target_group_attachment",
        "target_id",
        "Private IP addresses, comma-separated, of targets that are not nodes in the diagram",
    ),
    (
        "@ip_availability_zone",
        "aws_lb_target_group_attachment",
        "availability_zone",
        "Enter all when these private targets are outside the load balancer VPC",
    ),
    (
        "@ip_listener_port",
        "aws_lb_listener",
        "port",
        "Port the balancer listens on for these targets",
    ),
    (
        "@ip_listener_protocol",
        "aws_lb_listener",
        "protocol",
        "HTTP, HTTPS, TCP or TLS",
    ),
    (
        "@ip_certificate",
        "aws_lb_listener",
        "certificate_arn",
        "Certificate ARN, for HTTPS and TLS",
    ),
    (
        "@ip_target_port",
        "aws_lb_target_group",
        "port",
        "Port the targets listen on",
    ),
    (
        "@ip_target_protocol",
        "aws_lb_target_group",
        "protocol",
        "HTTP, HTTPS, TCP or TLS",
    ),
];

/// Whether `ip` may be registered as an IP target: a private (RFC 1918) or shared (RFC 6598)
/// address, as the provider's own documentation allows.
pub fn is_target_address(ip: &str) -> bool {
    ip.parse::<std::net::Ipv4Addr>().is_ok_and(|a| {
        let o = a.octets();
        a.is_private() || (o[0] == 100 && (64..128).contains(&o[1]))
    })
}

fn string(v: Option<&TofuValue>) -> Option<&str> {
    match v {
        Some(TofuValue::String { value }) => Some(value),
        _ => None,
    }
}

/// The addresses a balancer holds.
pub fn addresses(
    held: &indexmap::IndexMap<String, indexmap::IndexMap<String, TofuValue>>,
) -> Vec<String> {
    match held
        .get("aws_lb_target_group_attachment")
        .and_then(|a| a.get("target_id"))
    {
        Some(TofuValue::List { value }) => value
            .iter()
            .filter_map(|v| string(Some(v)).map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

pub(super) fn ip_targets(
    catalogue: &Catalogue,
    owners: &BTreeMap<String, Owner>,
    names: &mut HashSet<(String, String)>,
    drafts: &mut Vec<Draft>,
    open: &mut BTreeMap<String, BTreeSet<Option<u16>>>,
) {
    if catalogue.cloud != "aws" {
        return;
    }
    for (key, lb) in owners {
        let ips = addresses(&lb.held);
        if lb.resource_type != "aws_lb" || ips.is_empty() {
            continue;
        }
        let held = |companion: &str, name: &str| lb.held.get(companion).and_then(|c| c.get(name));
        let protocol = |companion: &str| {
            string(held(companion, "protocol")).filter(|p| access::is_lb_protocol(p))
        };
        let number = |p: Option<u16>| {
            p.map(|p| TofuValue::Number {
                value: p.to_string(),
            })
        };
        let listener_port = access::port(held("aws_lb_listener", "port"));
        let listener_protocol = protocol("aws_lb_listener");
        let target_port = access::port(held("aws_lb_target_group", "port"));
        let target_protocol = protocol("aws_lb_target_group");
        let zone = string(held("aws_lb_target_group_attachment", "availability_zone"))
            .filter(|z| *z == "all");
        let vpc = lb
            .ancestors
            .iter()
            .find(|(t, _)| t == "aws_vpc")
            .map(|(t, n)| reference(&format!("{t}.{n}"), "id"));
        let has_vpc = vpc.is_some();

        let group = unique(
            names,
            "aws_lb_target_group",
            &format!("{}_ip_targets", lb.name),
        );
        let stored = TofuResource {
            args: present([
                ("target_type", Some(text("ip"))),
                ("vpc_id", vpc),
                ("port", number(target_port)),
                ("protocol", target_protocol.map(text)),
            ]),
            ..Default::default()
        };
        if let Some(mut d) = write_derived(catalogue, "aws_lb_target_group", &group, stored, &[]) {
            for (absent, what) in [
                (!has_vpc, "vpc_id"),
                (target_port.is_none(), "ip_target_port"),
                (target_protocol.is_none(), "ip_target_protocol"),
            ] {
                if absent {
                    d.body.comment(&format!("TODO: {what}"));
                    d.summary.missing.push(what.to_owned());
                }
            }
            drafts.push(d);
        }
        let group_address = format!("aws_lb_target_group.{group}");

        let listener = unique(names, "aws_lb_listener", &format!("{}_ip", lb.name));
        let certificate = listener_protocol
            .filter(|p| access::needs_certificate(p))
            .and_then(|_| string(held("aws_lb_listener", "certificate_arn")));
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
                ("load_balancer_arn", Some(reference(&address(lb), "arn"))),
                ("port", number(listener_port)),
                ("protocol", listener_protocol.map(text)),
                ("certificate_arn", certificate.map(text)),
            ]),
            blocks: vec![action],
            ..Default::default()
        };
        if let Some(mut d) = write_derived(catalogue, "aws_lb_listener", &listener, stored, &[]) {
            for (absent, what) in [
                (listener_port.is_none(), "ip_listener_port"),
                (listener_protocol.is_none(), "ip_listener_protocol"),
                (
                    listener_protocol.is_some_and(access::needs_certificate)
                        && certificate.is_none(),
                    "ip_certificate",
                ),
            ] {
                if absent {
                    d.body.comment(&format!("TODO: {what}"));
                    d.summary.missing.push(what.to_owned());
                }
            }
            if listener_protocol.is_some_and(|p| !access::fits(&lb.kind, p)) {
                d.summary
                    .conflicting
                    .push("listener_protocol and load_balancer_type".to_owned());
            }
            if open
                .get(key)
                .is_some_and(|ports| ports.contains(&listener_port))
            {
                d.summary
                    .conflicting
                    .push("listener port also used by a connection".to_owned());
            }
            drafts.push(d);
        }
        for (i, ip) in ips.iter().enumerate() {
            let name = unique(
                names,
                "aws_lb_target_group_attachment",
                &format!("{group}_{}", i + 1),
            );
            let stored = TofuResource {
                args: present([
                    ("target_group_arn", Some(reference(&group_address, "arn"))),
                    ("target_id", Some(text(ip))),
                    ("availability_zone", zone.map(text)),
                ]),
                ..Default::default()
            };
            drafts.extend(write_derived(
                catalogue,
                "aws_lb_target_group_attachment",
                &name,
                stored,
                &[],
            ));
        }
        open.entry(key.clone()).or_default().insert(listener_port);
    }
}
