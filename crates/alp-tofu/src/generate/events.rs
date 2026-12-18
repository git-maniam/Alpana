//! Event triggers from a bucket to a function (`docs/OPENTOFU.md` §11, A11).
//!
//! One `aws_s3_bucket_notification` per bucket holds a `lambda_function` block for each
//! connection, so a second connection adds a block and the last one removing takes the whole
//! resource away. The function needs `aws_lambda_permission` first; the provider's example
//! (`r/s3_bucket_notification`, "Add notification configuration to Lambda Function") orders the
//! two with `depends_on`.

use super::{address, derived, reference, text, unique, write_derived, Draft, Owner};
use crate::access::{self, Access};
use crate::catalogue::Catalogue;
use crate::write::Body;
use alp_core::{TofuBlock, TofuLink, TofuResource, TofuValue};
use std::collections::{BTreeMap, BTreeSet, HashSet};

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
            let mut args = indexmap::IndexMap::new();
            args.insert(
                "lambda_function_arn".to_owned(),
                reference(&function_address, "arn"),
            );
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
                block_type: "lambda_function".into(),
                args,
                ..Default::default()
            });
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
