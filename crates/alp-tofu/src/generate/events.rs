//! Event triggers from a bucket to a function, a queue or a topic (`docs/OPENTOFU.md` §11, A11).
//!
//! One `aws_s3_bucket_notification` per bucket holds a `lambda_function` block for each
//! connection, so a second connection adds a block and the last one removing takes the whole
//! resource away. The function needs `aws_lambda_permission` first; the provider's example
//! (`r/s3_bucket_notification`, "Add notification configuration to Lambda Function") orders the
//! two with `depends_on`. A queue or topic takes one `aws_sqs_queue_policy` or
//! `aws_sns_topic_policy` that lets `s3.amazonaws.com` send from the buckets that point at it.

use super::{address, append, derived, reference, text, unique, write_derived, Draft, Owner};
use crate::access::{self, Access};
use crate::catalogue::Catalogue;
use crate::write::Body;
use alp_core::{TofuBlock, TofuLink, TofuResource, TofuValue};
use std::collections::{BTreeMap, BTreeSet, HashSet};

const QUEUE: &str = "aws_sqs_queue";
const TOPIC: &str = "aws_sns_topic";

pub(super) fn notify(
    catalogue: &Catalogue,
    access: &Access<'_>,
    owners: &BTreeMap<String, Owner>,
    names: &mut HashSet<(String, String)>,
    drafts: &mut Vec<Draft>,
) {
    let mut by_bucket: BTreeMap<&str, Vec<&TofuLink>> = BTreeMap::new();
    for link in &access.events {
        by_bucket.entry(&link.source).or_default().push(link);
    }
    // One policy for each queue or topic, whichever buckets point at it.
    let mut sources: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (bucket_key, links) in &by_bucket {
        let Some(bucket) = owners.get(*bucket_key) else {
            continue;
        };
        for link in links {
            if owners
                .get(link.target.as_str())
                .is_some_and(|o| matches!(o.resource_type.as_str(), QUEUE | TOPIC))
            {
                let list = sources.entry(&link.target).or_default();
                let bucket_address = address(bucket);
                if !list.contains(&bucket_address) {
                    list.push(bucket_address);
                }
            }
        }
    }
    let mut policies: BTreeMap<&str, String> = BTreeMap::new();
    for (key, buckets) in &sources {
        let target = &owners[*key];
        let policy_type = if target.resource_type == QUEUE {
            "aws_sqs_queue_policy"
        } else {
            "aws_sns_topic_policy"
        };
        let name = unique(names, policy_type, &format!("{}_from_s3", target.name));
        let (action, argument, attribute) = if target.resource_type == QUEUE {
            ("sqs:SendMessage", "queue_url", "url")
        } else {
            ("sns:Publish", "arn", "arn")
        };
        let target_address = address(target);
        let Some(mut d) = derived(
            catalogue,
            policy_type,
            &name,
            [(argument, Some(reference(&target_address, attribute)))],
            &[],
        ) else {
            continue;
        };
        append(
            &mut d,
            "policy",
            access::notify(
                action,
                &format!("{target_address}.arn"),
                &buckets
                    .iter()
                    .map(|b| format!("{b}.arn"))
                    .collect::<Vec<_>>(),
            ),
        );
        d.needs.insert(target_address);
        d.needs.extend(buckets.iter().cloned());
        policies.insert(key, d.summary.address.clone());
        drafts.push(d);
    }
    for (bucket_key, links) in by_bucket {
        let Some(bucket) = owners.get(bucket_key) else {
            continue;
        };
        let bucket_address = address(bucket);
        let mut blocks = Vec::new();
        let mut permissions: BTreeMap<String, String> = BTreeMap::new();
        for link in links {
            let Some(function) = owners.get(link.target.as_str()) else {
                continue;
            };
            let function_address = address(function);
            let (block_type, argument) = match function.resource_type.as_str() {
                QUEUE => ("queue", "queue_arn"),
                TOPIC => ("topic", "topic_arn"),
                _ => ("lambda_function", "lambda_function_arn"),
            };
            let mut args = indexmap::IndexMap::new();
            args.insert(argument.to_owned(), reference(&function_address, "arn"));
            let events = access::strings(link.args.get("events"), access::is_event);
            if !events.is_empty() {
                args.insert(
                    "events".to_owned(),
                    TofuValue::List {
                        value: events.into_iter().map(text).collect(),
                    },
                );
            }
            for name in ["filter_prefix", "filter_suffix"] {
                if let Some(TofuValue::String { value }) = link.args.get(name) {
                    if access::is_filter(value) {
                        args.insert(name.to_owned(), text(value));
                    }
                }
            }
            blocks.push(TofuBlock {
                block_type: block_type.into(),
                args,
                ..Default::default()
            });
            if let Some(policy) = policies.get(link.target.as_str()) {
                permissions.insert(function_address, policy.clone());
                continue;
            }
            if permissions.contains_key(&function_address) {
                continue;
            }
            let name = unique(
                names,
                "aws_lambda_permission",
                &format!("{}_from_{}", function.name, bucket.name),
            );
            let args = [
                ("function_name", Some(reference(&function_address, "arn"))),
                ("action", Some(text("lambda:InvokeFunction"))),
                ("principal", Some(text("s3.amazonaws.com"))),
                ("source_arn", Some(reference(&bucket_address, "arn"))),
            ];
            if let Some(mut d) = derived(catalogue, "aws_lambda_permission", &name, args, &[]) {
                d.needs.insert(function_address.clone());
                d.needs.insert(bucket_address.clone());
                permissions.insert(function_address, d.summary.address.clone());
                drafts.push(d);
            }
        }
        if blocks.is_empty() {
            continue;
        }
        let name = unique(
            names,
            "aws_s3_bucket_notification",
            &format!("{}_events", bucket.name),
        );
        let stored = TofuResource {
            args: [("bucket".to_owned(), reference(&bucket_address, "id"))]
                .into_iter()
                .collect(),
            blocks,
            ..Default::default()
        };
        let Some(mut d) =
            write_derived(catalogue, "aws_s3_bucket_notification", &name, stored, &[])
        else {
            continue;
        };
        let after: BTreeSet<String> = permissions.into_values().collect();
        let mut head = Body::new(1);
        head.attributes(&[(
            "depends_on".to_owned(),
            format!("[{}]", after.iter().cloned().collect::<Vec<_>>().join(", ")),
        )]);
        d.body.text.push('\n');
        d.body.text.push_str(&head.text);
        d.needs.extend(after);
        drafts.push(d);
    }
}
