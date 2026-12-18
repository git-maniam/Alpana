//! Relations along connections (`docs/OPENTOFU.md` §11). Only relations that generate code are
//! offered. The stored data is untrusted: a link counts only when its ends match its connection.

use crate::catalogue::Catalogue;
use crate::resolve::Resolution;
use alp_core::tofu::{TofuData, TofuLink};
use std::collections::{BTreeMap, BTreeSet};

/// The kept text says the source refers to the target. Drawn for the picture, generates
/// nothing: the declaration stays with its kept text (`docs/OPENTOFU.md` §9.1).
pub const REFERENCE: &str = "reference";

/// `A → B` adds B to A's `depends_on`.
pub const DEPENDENCY: &str = "dependency";

/// Traffic from the source to the target: security groups and rules.
pub const NETWORK: &str = "network";
/// A load balancer forwards to the target: listener, target group, attachment and rules.
pub const TARGET: &str = "target";
/// A bucket calls a function when objects change: a notification and a permission.
pub const EVENT: &str = "event";
/// The source key encrypts the target.
pub const ENCRYPTION: &str = "encryption";
/// The source may act on the target: a role and its policy.
pub const IAM: &str = "iam";

/// Targets on Google Cloud that take a grant on themselves, never on the project: the target
/// type, the member resource, its argument naming the target and the attribute it takes
/// (`r/*_iam` of the pinned provider).
pub(crate) const GOOGLE_RESOURCE_GRANTS: [(&str, &str, &str, &str); 7] = [
    (
        "google_storage_bucket",
        "google_storage_bucket_iam_member",
        "bucket",
        "name",
    ),
    (
        "google_pubsub_topic",
        "google_pubsub_topic_iam_member",
        "topic",
        "name",
    ),
    (
        "google_secret_manager_secret",
        "google_secret_manager_secret_iam_member",
        "secret_id",
        "secret_id",
    ),
    (
        "google_bigquery_dataset",
        "google_bigquery_dataset_iam_member",
        "dataset_id",
        "dataset_id",
    ),
    (
        "google_cloud_run_v2_service",
        "google_cloud_run_v2_service_iam_member",
        "name",
        "name",
    ),
    (
        "google_cloudfunctions2_function",
        "google_cloudfunctions2_function_iam_member",
        "cloud_function",
        "name",
    ),
    (
        "google_compute_instance",
        "google_compute_instance_iam_member",
        "instance_name",
        "name",
    ),
];

/// The grant members that also name where the target lives (their optional place argument and
/// the attribute of the target it takes), so a grant never falls back to a provider default.
pub(crate) const GOOGLE_GRANT_PLACE: [(&str, &str, &str); 3] = [
    (
        "google_cloud_run_v2_service_iam_member",
        "location",
        "location",
    ),
    (
        "google_cloudfunctions2_function_iam_member",
        "location",
        "location",
    ),
    ("google_compute_instance_iam_member", "zone", "zone"),
];

/// Secrets that can be given a value from a variable: the secret type, its version resource and
/// the argument of the version that names the secret.
pub(crate) const SECRET_VERSIONS: [(&str, &str, &str); 2] = [
    (
        "google_secret_manager_secret",
        "google_secret_manager_secret_version",
        "secret",
    ),
    (
        "aws_secretsmanager_secret",
        "aws_secretsmanager_secret_version",
        "secret_id",
    ),
];

const AZURE_PRINCIPALS: [&str; 5] = [
    "azurerm_linux_virtual_machine",
    "azurerm_windows_virtual_machine",
    "azurerm_kubernetes_cluster",
    "azurerm_linux_web_app",
    "azurerm_linux_function_app",
];
/// What a key vault or key ring can encrypt on Azure and Google: the owner of the key, then the
/// target. The generator writes the key itself (`generate/encryption.rs`).
pub(crate) const KEYED: [(&str, &str); 11] = [
    ("azurerm_key_vault", "azurerm_disk_encryption_set"),
    ("azurerm_key_vault", "azurerm_storage_account"),
    ("google_kms_key_ring", "google_sql_database_instance"),
    ("google_kms_key_ring", "google_pubsub_topic"),
    ("google_kms_key_ring", "google_storage_bucket"),
    ("google_kms_key_ring", "google_bigquery_dataset"),
    ("google_kms_key_ring", "google_cloudfunctions2_function"),
    ("google_kms_key_ring", "google_redis_instance"),
    ("google_kms_key_ring", "google_firestore_database"),
    ("google_kms_key_ring", "google_container_cluster"),
    ("google_kms_key_ring", "google_cloud_run_v2_service"),
];

/// The Azure built-in role "Key Vault Crypto Service Encryption User" (read a key, wrap and unwrap;
/// Microsoft's list of built-in roles for security). The encryption relation writes the role
/// assignment for it, so the importer does not read that assignment as an IAM link as well.
pub(crate) const KEY_ROLE: &str = "Key Vault Crypto Service Encryption User";

const GCP_PRINCIPALS: [&str; 2] = ["google_compute_instance", "google_cloud_run_v2_service"];

/// The relations a connection between these two resource types can carry.
pub fn offered(catalogue: &Catalogue, source: &str, target: &str) -> Vec<&'static str> {
    let mut out = vec![DEPENDENCY];
    let has = |t: &str, attribute: &str| {
        catalogue
            .get(t)
            .is_some_and(|r| r.attributes.contains(attribute))
    };
    if KEYED.contains(&(source, target)) {
        out.push(ENCRYPTION);
    }
    match catalogue.cloud.as_str() {
        // Resources that can carry a system-assigned identity.
        "azure" => {
            if AZURE_PRINCIPALS.contains(&source) && has(target, "id") {
                out.push(IAM);
            }
            // Only machines that take a network interface: the rule names their two groups.
            let takes_interface = |t: &str| {
                catalogue.get(t).is_some_and(|r| {
                    r.fields
                        .iter()
                        .any(|f| f.refs.iter().any(|r| r == "azurerm_network_interface.id"))
                })
            };
            if takes_interface(source) && takes_interface(target) {
                out.push(NETWORK);
            }
            return out;
        }
        "gcp" => {
            // Only where the grant can be limited to the bucket, or where the project is the
            // documented level (Cloud SQL). Never widen another target to the whole project.
            if source == "google_compute_instance" && target == "google_compute_instance" {
                out.push(NETWORK);
            }
            if GCP_PRINCIPALS.contains(&source)
                && (target == "google_sql_database_instance"
                    || GOOGLE_RESOURCE_GRANTS.iter().any(|g| g.0 == target))
            {
                out.push(IAM);
            }
            return out;
        }
        "aws" => {}
        _ => return out,
    }
    let guarded = |t: &str| {
        catalogue.get(t).is_some_and(|r| {
            r.fields
                .iter()
                .any(|f| f.refs.iter().any(|r| r == "aws_security_group.id"))
        })
    };
    if guarded(source) && guarded(target) {
        out.push(NETWORK);
    }
    // Other targets need resources the catalogue does not have.
    if source == "aws_lb"
        && matches!(
            target,
            "aws_instance" | "aws_lambda_function" | "aws_autoscaling_group"
        )
    {
        out.push(TARGET);
    }
    // A key goes to what has an argument that names a key, or to a bucket (its own resource).
    if source == "aws_kms_key"
        && (target == "aws_s3_bucket"
            || catalogue.get(target).is_some_and(|r| {
                r.fields
                    .iter()
                    .any(|f| f.refs.iter().any(|t| t.starts_with("aws_kms_key.")))
            }))
    {
        out.push(ENCRYPTION);
    }
    if source == "aws_s3_bucket"
        && matches!(
            target,
            "aws_lambda_function" | "aws_sqs_queue" | "aws_sns_topic"
        )
    {
        out.push(EVENT);
    }
    if matches!(source, "aws_instance" | "aws_lambda_function")
        && catalogue
            .get(target)
            .is_some_and(|r| r.attributes.contains("arn"))
    {
        out.push(IAM);
    }
    out
}

/// Links that still belong to their connection, in connection order.
pub(crate) fn live<'a>(
    resolution: &'a Resolution,
    data: &'a TofuData,
) -> impl Iterator<Item = &'a TofuLink> {
    resolution.ends.iter().filter_map(|(key, (from, to))| {
        data.links.get(key).filter(|l| {
            (&l.source == from && &l.target == to) || (&l.source == to && &l.target == from)
        })
    })
}

/// A path from `from` to `to` along `next`, both ends included.
pub(crate) fn path(
    next: &BTreeMap<String, BTreeSet<String>>,
    from: &str,
    to: &str,
) -> Option<Vec<String>> {
    let mut queue = vec![vec![from.to_owned()]];
    let mut seen = BTreeSet::new();
    while let Some(route) = queue.pop() {
        let last = route.last()?;
        if last == to {
            return Some(route);
        }
        if seen.insert(last.clone()) {
            for n in next.get(last).into_iter().flatten() {
                let mut longer = route.clone();
                longer.push(n.clone());
                queue.push(longer);
            }
        }
    }
    None
}

/// The cycle that making `source` depend on `target` would close.
pub(crate) fn cycle(
    next: &BTreeMap<String, BTreeSet<String>>,
    source: &str,
    target: &str,
) -> Option<String> {
    let mut route = path(next, target, source)?;
    route.insert(0, source.to_owned());
    Some(route.join(" → "))
}
