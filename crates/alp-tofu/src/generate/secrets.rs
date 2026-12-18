//! A secret's value from a variable (`docs/OPENTOFU.md` §10, D10): the version resource that
//! holds it is written beside the secret, with the write-only argument reading an ephemeral
//! variable. The same variable may feed a database password, so one input supplies both
//! independently, and nothing reads a write-only value back.

use super::{address, reference, unique, write_derived, Draft, Owner};
use crate::catalogue::Catalogue;
use crate::relations::SECRET_VERSIONS;
use alp_core::{TofuData, TofuResource};
use std::collections::{BTreeMap, HashSet};

pub(super) fn versions(
    catalogue: &Catalogue,
    data: Option<&TofuData>,
    owners: &BTreeMap<String, Owner>,
    names: &mut HashSet<(String, String)>,
    drafts: &mut Vec<Draft>,
) {
    let Some(data) = data else {
        return;
    };
    for (key, owner) in owners {
        let Some((_, version, link)) = SECRET_VERSIONS.iter().find(|v| v.0 == owner.resource_type)
        else {
            continue;
        };
        let Some(held) = data
            .resources
            .get(key)
            .and_then(|r| r.companions.get(*version))
        else {
            continue;
        };
        let Some(spec) = catalogue.get(version) else {
            continue;
        };
        // Only the arguments the secret declares, and only variables that exist.
        let mut args = indexmap::IndexMap::new();
        args.insert((*link).to_owned(), reference(&address(owner), "id"));
        for (name, value) in held {
            let known = spec.field(name).is_some()
                || spec.fields.iter().any(|f| {
                    f.secret
                        .as_ref()
                        .is_some_and(|s| &s.write_only == name || &s.version == name)
                });
            let declared = match value {
                alp_core::TofuValue::Var { name } => data.variables.contains_key(name),
                _ => true,
            };
            if known && declared {
                args.insert(name.clone(), value.clone());
            }
        }
        let name = unique(names, version, &format!("{}_version", owner.name));
        let stored = TofuResource {
            args,
            ..Default::default()
        };
        drafts.extend(write_derived(catalogue, version, &name, stored, &[]));
    }
}
