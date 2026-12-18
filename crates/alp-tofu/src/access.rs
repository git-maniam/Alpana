//! The companions that Network and IAM connections need on AWS (`docs/OPENTOFU.md` §11).
//! Actions and ports come only from the connection; nothing is inferred from a label.
//!
//! Provider facts: a security group made by OpenTofu has no egress rule until one is declared,
//! and `ec2.amazonaws.com` / `lambda.amazonaws.com` assume instance and function roles
//! (`resources/r/security_group`, `iam_role`, `lambda_function` of the pinned provider docs).

use crate::relations::{self, ENCRYPTION, EVENT, IAM, NETWORK, TARGET};
use crate::resolve::Resolution;
use crate::write::{quoted, Body};
use alp_core::{TofuData, TofuLink, TofuValue};
use std::collections::{BTreeMap, BTreeSet};

/// A port the provider accepts.
pub(crate) fn port(v: Option<&TofuValue>) -> Option<u16> {
    match v {
        Some(TofuValue::Number { value }) => value.parse().ok().filter(|p| *p > 0),
        _ => None,
    }
}

pub(crate) fn protocol(v: Option<&TofuValue>) -> Option<&str> {
    match v {
        Some(TofuValue::String { value }) if value == "tcp" || value == "udp" => Some(value),
        _ => None,
    }
}

/// `service:Action`, with `*` allowed, or `*` alone.
pub(crate) fn is_action(a: &str) -> bool {
    let word = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'*' | b'?'))
    };
    a == "*" || a.split_once(':').is_some_and(|(s, n)| word(s) && word(n))
}

/// An S3 event name such as `s3:ObjectCreated:*`.
pub(crate) fn is_event(s: &str) -> bool {
    s.strip_prefix("s3:").is_some_and(|rest| {
        !rest.is_empty()
            && rest.len() <= 128
            && rest
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b':' | b'*' | b'-' | b'_'))
    })
}

/// HTTP codes for a health check: digits, `-` and `,`.
pub(crate) fn is_matcher(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'-' | b','))
}

/// A key prefix or suffix: one line.
pub(crate) fn is_filter(s: &str) -> bool {
    !s.is_empty() && s.len() <= 1024 && !s.chars().any(char::is_control)
}

/// A listener or target protocol this relation supports.
pub(crate) fn is_lb_protocol(s: &str) -> bool {
    matches!(s, "HTTP" | "HTTPS" | "TCP" | "TLS")
}

/// HTTPS and TLS listeners need a certificate.
pub(crate) fn needs_certificate(protocol: &str) -> bool {
    matches!(protocol, "HTTPS" | "TLS")
}

/// What the provider accepts for a load balancer of this type (`application` unless set).
pub(crate) fn fits(load_balancer_type: &str, protocol: &str) -> bool {
    match load_balancer_type {
        "application" => matches!(protocol, "HTTP" | "HTTPS"),
        "network" => matches!(protocol, "TCP" | "TLS"),
        _ => false,
    }
}

/// A role name as typed: one line, not empty.
pub(crate) fn is_role(s: &str) -> bool {
    !s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control)
}

/// The provider's rule for a Google service account id.
pub(crate) fn is_account_id(s: &str) -> bool {
    let b = s.as_bytes();
    (6..=30).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b[b.len() - 1] != b'-'
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

/// Strings of a stored list that pass `keep`.
pub(crate) fn strings(v: Option<&TofuValue>, keep: fn(&str) -> bool) -> Vec<&str> {
    match v {
        Some(TofuValue::List { value }) => value
            .iter()
            .filter_map(|v| match v {
                TofuValue::String { value } if keep(value) => Some(value.as_str()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// An ARN suffix such as `/*`: no quotes, escapes or templates.
pub(crate) fn is_suffix(s: &str) -> bool {
    s.len() <= 256
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"/*:_.-?".contains(&c))
}

/// The network and IAM connections of a diagram.
#[derive(Default)]
pub(crate) struct Access<'a> {
    pub network: Vec<&'a TofuLink>,
    /// Load-balancer target connections.
    pub targets: Vec<&'a TofuLink>,
    /// Event triggers: bucket to function.
    pub events: Vec<&'a TofuLink>,
    /// The key that encrypts each target: the target's key to the key's node.
    pub keys: BTreeMap<&'a str, &'a str>,
    /// Encryption connections, in order.
    pub encryption: Vec<&'a TofuLink>,
    /// IAM connections by principal.
    pub grants: BTreeMap<&'a str, Vec<&'a TofuLink>>,
    /// Nodes that need a security group.
    pub guarded: BTreeSet<&'a str>,
}

pub(crate) fn access<'a>(resolution: &'a Resolution, data: Option<&'a TofuData>) -> Access<'a> {
    let mut out = Access::default();
    let types: BTreeMap<&str, &str> = resolution
        .resources
        .iter()
        .map(|m| (m.key.as_str(), m.resource_type.as_str()))
        .collect();
    let cloud = resolution.cloud.as_deref().and_then(crate::catalogue_for);
    let (Some(data), Some(catalogue)) = (data, cloud) else {
        return out;
    };
    for link in relations::live(resolution, data) {
        let ends = types
            .get(link.source.as_str())
            .zip(types.get(link.target.as_str()));
        let Some((source, target)) = ends else {
            continue;
        };
        if !relations::offered(catalogue, source, target).contains(&link.relation.as_str()) {
            continue;
        }
        if link.relation == NETWORK {
            out.guarded.insert(&link.source);
            out.guarded.insert(&link.target);
            out.network.push(link);
        } else if link.relation == TARGET {
            // Only what has a security group argument gets one (not a function or a group).
            let guarded = |t: &str| {
                catalogue.get(t).is_some_and(|r| {
                    r.fields
                        .iter()
                        .any(|f| f.refs.iter().any(|r| r == "aws_security_group.id"))
                })
            };
            if guarded(source) {
                out.guarded.insert(&link.source);
            }
            if guarded(target) {
                out.guarded.insert(&link.target);
            }
            out.targets.push(link);
        } else if link.relation == ENCRYPTION {
            // One key for each target: the first connection counts.
            if !out.keys.contains_key(link.target.as_str()) {
                out.keys.insert(&link.target, &link.source);
                out.encryption.push(link);
            }
        } else if link.relation == EVENT {
            out.events.push(link);
        } else if link.relation == IAM {
            out.grants.entry(&link.source).or_default().push(link);
        }
    }
    out
}

/// `jsonencode` of an IAM policy document with the given statements (already formatted).
fn document(statements: &[String]) -> String {
    let list: String = statements
        .iter()
        .map(|s| format!("    {{\n{s}    }},\n"))
        .collect();
    format!("jsonencode({{\n  Version = \"2012-10-17\"\n  Statement = [\n{list}  ]\n}})")
}

/// The policy of a queue or topic that lets S3 send to it, only for the given buckets.
pub(crate) fn notify(action: &str, resource: &str, buckets: &[String]) -> String {
    let sources = match buckets {
        [one] => one.clone(),
        many => format!("[{}]", many.join(", ")),
    };
    let mut body = Body::new(3);
    body.attributes(&[
        ("Effect".to_owned(), "\"Allow\"".to_owned()),
        ("Action".to_owned(), quoted(action)),
        (
            "Principal".to_owned(),
            "{ Service = \"s3.amazonaws.com\" }".to_owned(),
        ),
        ("Resource".to_owned(), resource.to_owned()),
        (
            "Condition".to_owned(),
            format!("{{ ArnEquals = {{ \"aws:SourceArn\" = {sources} }} }}"),
        ),
    ]);
    document(&[body.text])
}

/// The trust policy that lets a service assume a role.
pub(crate) fn assume(service: &str) -> String {
    let mut body = Body::new(3);
    body.attributes(&[
        ("Effect".to_owned(), "\"Allow\"".to_owned()),
        ("Action".to_owned(), "\"sts:AssumeRole\"".to_owned()),
        (
            "Principal".to_owned(),
            format!("{{ Service = {} }}", quoted(service)),
        ),
    ]);
    document(&[body.text])
}

/// The policy of one principal: a statement for each target with actions.
pub(crate) fn policy(grants: &[(String, Vec<String>, Vec<String>)]) -> String {
    let statements: Vec<String> = grants
        .iter()
        .map(|(address, actions, suffixes)| {
            let actions: Vec<String> = actions.iter().map(|a| quoted(a)).collect();
            let resources: Vec<String> = suffixes
                .iter()
                .map(|s| {
                    if s.is_empty() {
                        format!("{address}.arn")
                    } else {
                        format!("\"${{{address}.arn}}{s}\"")
                    }
                })
                .collect();
            let mut body = Body::new(3);
            body.attributes(&[
                ("Effect".to_owned(), "\"Allow\"".to_owned()),
                ("Action".to_owned(), format!("[{}]", actions.join(", "))),
                ("Resource".to_owned(), format!("[{}]", resources.join(", "))),
            ]);
            body.text
        })
        .collect();
    document(&statements)
}
