//! Encryption keys (`docs/OPENTOFU.md` §11). Most targets name their key in one of their own
//! arguments, which the catalogue marks with a reference to the key type; those need no code
//! here. A bucket's encryption is a resource of its own: SSE-KMS with the key
//! (`r/s3_bucket_server_side_encryption_configuration` of the pinned provider).

use super::{
    address, append, derived, draft, find, reference, require_identity, require_rbac, text, unique,
    write_derived, Context, Draft, Owner,
};
use crate::access::Access;
use crate::catalogue::Catalogue;
use crate::relations::{KEYED, KEY_ROLE};
use crate::write::Body;
use alp_core::{TofuBlock, TofuResource, TofuValue};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Where a key goes on a target: the nested block that holds the argument (empty for a
/// top-level argument) and the argument itself (`r/*` of the pinned providers).
fn key_argument(target: &str) -> Option<(&'static str, &'static str)> {
    Some(match target {
        "azurerm_disk_encryption_set" => ("", "key_vault_key_id"),
        "google_sql_database_instance" => ("", "encryption_key_name"),
        "google_pubsub_topic" => ("", "kms_key_name"),
        "google_cloudfunctions2_function" => ("", "kms_key_name"),
        "google_redis_instance" => ("", "customer_managed_key"),
        "google_storage_bucket" => ("encryption", "default_kms_key_name"),
        "google_bigquery_dataset" => ("default_encryption_configuration", "kms_key_name"),
        "google_firestore_database" => ("cmek_config", "kms_key_name"),
        "google_container_cluster" => ("database_encryption", "key_name"),
        _ => return None,
    })
}

/// Arguments a key block needs next to the key itself, with the value the provider documents
/// (`google_container_cluster.database_encryption.state`: "ENCRYPTED" or "DECRYPTED").
fn block_constants(target: &str) -> &'static [(&'static str, &'static str)] {
    match target {
        "google_container_cluster" => &[("state", "\"ENCRYPTED\"")],
        _ => &[],
    }
}

/// A key vault or key ring that encrypts a target gets one key of its own, shared by what it
/// encrypts. The key is derived from the vault or ring, and what only the owner of the target
/// can decide (who may use the key) is left as a comment.
pub(super) fn keyed(
    catalogue: &Catalogue,
    access: &Access<'_>,
    owners: &BTreeMap<String, Owner>,
    names: &mut HashSet<(String, String)>,
    drafts: &mut Vec<Draft>,
) {
    let mut made: HashMap<String, String> = HashMap::new();
    let mut cloud_run_keys: HashMap<String, String> = HashMap::new();
    for link in &access.encryption {
        let (Some(holder), Some(target)) = (
            owners.get(link.source.as_str()),
            owners.get(link.target.as_str()),
        ) else {
            continue;
        };
        if !KEYED.contains(&(holder.resource_type.as_str(), target.resource_type.as_str())) {
            continue;
        }
        let azure = holder.resource_type == "azurerm_key_vault";
        let key_type = if azure {
            "azurerm_key_vault_key"
        } else {
            "google_kms_crypto_key"
        };
        let target_address = address(target);
        // The key and its address, written once for the holder.
        let key_name = match made.get(&address(holder)) {
            Some(name) => name.clone(),
            None => {
                let name = unique(names, key_type, &format!("{}_key", holder.name));
                let dashed = format!("{}-key", holder.name.replace('_', "-"));
                let args = if azure {
                    [
                        ("name", Some(text(&dashed))),
                        ("key_vault_id", Some(reference(&address(holder), "id"))),
                        ("key_type", Some(text("RSA"))),
                        (
                            "key_size",
                            Some(TofuValue::Number {
                                value: "2048".into(),
                            }),
                        ),
                        (
                            "key_opts",
                            Some(TofuValue::List {
                                value: [
                                    "decrypt",
                                    "encrypt",
                                    "sign",
                                    "unwrapKey",
                                    "verify",
                                    "wrapKey",
                                ]
                                .iter()
                                .map(|o| text(o))
                                .collect(),
                            }),
                        ),
                    ]
                } else {
                    [
                        ("name", Some(text(&dashed))),
                        ("key_ring", Some(reference(&address(holder), "id"))),
                        ("key_type", None),
                        ("key_size", None),
                        ("key_opts", None),
                    ]
                };
                let Some(d) = derived(catalogue, key_type, &name, args, &holder.ancestors) else {
                    continue;
                };
                drafts.push(d);
                made.insert(address(holder), name.clone());
                name
            }
        };
        let key_address = format!("{key_type}.{key_name}");
        // Who may use the key depends on an identity the app cannot name: say so on the key.
        let todo = if azure {
            format!("TODO: let the identity of {target_address} use this key (a role assignment or an access policy)")
        } else {
            format!("TODO: let the service agent of {target_address} use this key (roles/cloudkms.cryptoKeyEncrypterDecrypter, which needs the project number)")
        };
        if let Some(k) = find(drafts, &key_address) {
            k.body.comment(&todo);
        }
        if target.resource_type == "azurerm_storage_account" {
            let name = unique(
                names,
                "azurerm_storage_account_customer_managed_key",
                &format!("{}_key", target.name),
            );
            drafts.extend(derived(
                catalogue,
                "azurerm_storage_account_customer_managed_key",
                &name,
                [
                    ("key_vault_key_id", Some(reference(&key_address, "id"))),
                    ("storage_account_id", Some(reference(&target_address, "id"))),
                ],
                &[],
            ));
            if let Some(d) = find(drafts, &target_address) {
                require_identity(d);
            }
            let vault = address(holder);
            allow_key(catalogue, names, drafts, &vault, target, &key_address);
            continue;
        }
        if target.resource_type == "google_cloud_run_v2_service" {
            let Some(d) = find(drafts, &target_address) else {
                continue;
            };
            if cloud_run_keys
                .get(&target_address)
                .is_some_and(|key| key != &key_address)
            {
                d.summary
                    .conflicting
                    .push("template.encryption_key and multiple encryption connections".into());
                continue;
            }
            let mut stored = target.stored.clone().unwrap_or_default();
            let templates: Vec<_> = stored
                .blocks
                .iter()
                .enumerate()
                .filter(|(_, b)| b.block_type == "template")
                .map(|(i, _)| i)
                .collect();
            if templates.len() > 1 {
                d.summary
                    .conflicting
                    .push("template and its encryption connection".into());
                continue;
            }
            let index = match templates.first() {
                Some(index) => *index,
                None => {
                    stored.blocks.push(TofuBlock {
                        block_type: "template".into(),
                        ..Default::default()
                    });
                    stored.blocks.len() - 1
                }
            };
            let key = reference(&key_address, "id");
            let args = &mut stored.blocks[index].args;
            if args
                .get("encryption_key")
                .is_some_and(|value| value != &key)
            {
                d.summary
                    .conflicting
                    .push("template.encryption_key and its encryption connection".into());
                continue;
            }
            args.insert("encryption_key".into(), key);
            let Some(spec) = catalogue.get(&target.resource_type) else {
                continue;
            };
            let cx = Context {
                ancestors: target
                    .ancestors
                    .iter()
                    .map(|(t, n)| (t.as_str(), n.as_str()))
                    .collect(),
                via: target.via.clone(),
                attach: target.attach.clone(),
                stored: None,
            };
            *d = draft(
                spec,
                target.name.clone(),
                d.summary.key.as_deref(),
                Some(&stored),
                &cx,
            );
            cloud_run_keys.insert(target_address, key_address);
            continue;
        }
        let Some((block, argument)) = key_argument(&target.resource_type) else {
            continue;
        };
        let Some(d) = find(drafts, &target_address) else {
            continue;
        };
        let expression = format!("{key_address}.id");
        let typed = if block.is_empty() {
            d.body.text.starts_with(&format!("  {argument} "))
                || d.body.text.contains(&format!("\n  {argument} "))
        } else {
            d.body.text.contains(&format!("  {block} {{\n"))
        };
        if typed {
            d.summary
                .conflicting
                .push(format!("{argument} and its encryption connection"));
            continue;
        }
        if block.is_empty() {
            append(d, argument, expression);
        } else {
            let mut inner = Body::new(2);
            let mut attributes: Vec<(String, String)> = block_constants(&target.resource_type)
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect();
            attributes.push((argument.to_owned(), expression));
            inner.attributes(&attributes);
            d.body.block(block, &inner);
        }
        if target.resource_type == "azurerm_disk_encryption_set" {
            let vault = address(holder);
            allow_key(catalogue, names, drafts, &vault, target, &key_address);
        }
    }
}

/// Let the system-assigned identity of a storage account or disk encryption set use the key of
/// its vault: one role assignment on the vault.
fn allow_key(
    catalogue: &Catalogue,
    names: &mut HashSet<(String, String)>,
    drafts: &mut Vec<Draft>,
    vault: &str,
    target: &Owner,
    key_address: &str,
) {
    let target_address = address(target);
    if let Some(k) = find(drafts, key_address) {
        // The grant below replaces the comment that asked the owner for one.
        let todo = format!(
            "  # TODO: let the identity of {target_address} use this key (a role assignment or an access policy)\n"
        );
        k.body.text = k.body.text.replace(&todo, "");
    }
    let name = unique(
        names,
        "azurerm_role_assignment",
        &format!("{}_key", target.name),
    );
    let made = derived(
        catalogue,
        "azurerm_role_assignment",
        &name,
        [
            ("scope", Some(reference(vault, "id"))),
            ("role_definition_name", Some(text(KEY_ROLE))),
            (
                "principal_id",
                Some(reference(&target_address, "identity[0].principal_id")),
            ),
        ],
        &[],
    );
    drafts.extend(made);
    if let Some(d) = find(drafts, vault) {
        require_rbac(d);
    }
    if let Some(d) = find(drafts, &target_address) {
        require_identity(d);
    }
}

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
