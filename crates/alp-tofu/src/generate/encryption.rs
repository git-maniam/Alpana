//! Encryption keys (`docs/OPENTOFU.md` §11). Most targets name their key in one of their own
//! arguments, which the catalogue marks with a reference to the key type; those need no code
//! here. A bucket's encryption is a resource of its own: SSE-KMS with the key
//! (`r/s3_bucket_server_side_encryption_configuration` of the pinned provider).

use super::{address, reference, text, unique, write_derived, Draft, Owner};
use crate::access::Access;
use crate::catalogue::Catalogue;
use alp_core::{TofuBlock, TofuResource};
use std::collections::{BTreeMap, HashSet};

pub(super) fn encrypt(
    catalogue: &Catalogue,
    access: &Access<'_>,
    owners: &BTreeMap<String, Owner>,
    names: &mut HashSet<(String, String)>,
    drafts: &mut Vec<Draft>,
) {
    for link in &access.encryption {
        let (Some(key), Some(bucket)) = (
            owners.get(link.source.as_str()),
            owners
                .get(link.target.as_str())
                .filter(|o| o.resource_type == "aws_s3_bucket"),
        ) else {
            continue;
        };
        let name = unique(
            names,
            "aws_s3_bucket_server_side_encryption_configuration",
            &format!("{}_encryption", bucket.name),
        );
        let default = TofuBlock {
            block_type: "apply_server_side_encryption_by_default".into(),
            args: [
                ("sse_algorithm".to_owned(), text("aws:kms")),
                (
                    "kms_master_key_id".to_owned(),
                    reference(&address(key), "arn"),
                ),
            ]
            .into_iter()
            .collect(),
            ..Default::default()
        };
        let stored = TofuResource {
            args: [("bucket".to_owned(), reference(&address(bucket), "id"))]
                .into_iter()
                .collect(),
            blocks: vec![TofuBlock {
                block_type: "rule".into(),
                blocks: vec![default],
                ..Default::default()
            }],
            ..Default::default()
        };
        drafts.extend(write_derived(
            catalogue,
            "aws_s3_bucket_server_side_encryption_configuration",
            &name,
            stored,
            &[],
        ));
    }
}
