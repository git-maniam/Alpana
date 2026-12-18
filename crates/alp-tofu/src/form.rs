//! The same schema drives the two inspector scopes and validates their edits.
use crate::{
    access, catalogue_for, hcl_name, input, relations, Block, Catalogue, Field, Resolution,
};
use alp_core::tofu::{
    TofuBlock, TofuData, TofuLink, TofuResource, TofuValue, TofuVariable, MAX_TOFU_LINKS,
    MAX_TOFU_RESOURCES,
};
use indexmap::IndexMap;
use std::collections::{BTreeMap, BTreeSet};

type Args = IndexMap<String, TofuValue>;

#[derive(Clone, Debug)]
pub struct TofuField {
    pub name: String,
    pub value: String,
    pub required: bool,
    pub hint: String,
    pub editable: bool,
    pub inherited: Option<String>,
    /// A secret, with whether it already reads a variable.
    pub secret: Option<bool>,
    list: bool,
    /// Resources of the diagram this list may name, and whether each is named. Edit with the
    /// key `@pick:` + `name` and the address as text.
    pub picks: Vec<(String, bool)>,
}

#[derive(Clone, Debug)]
pub struct TofuForm {
    pub target: String,
    pub fields: Vec<TofuField>,
    pub choices: Vec<String>,
    pub controls: Vec<BlockControl>,
    /// The Strict setting, on the diagram's form.
    pub strict: Option<bool>,
    /// Set for a connection, which has a relation in place of fields.
    pub relation: Option<RelationForm>,
}

#[derive(Clone, Debug)]
pub struct RelationForm {
    pub current: Option<String>,
    pub source: String,
    pub target: String,
    /// The grant covers the whole project, not only the target.
    pub project_wide: bool,
    /// Relations the two resource types allow.
    pub options: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct BlockControl {
    pub path: String,
    pub count: usize,
    pub minimum: usize,
    pub can_add: bool,
    pub primary_inherited: bool,
}

/// A list without its references to other resources; any other value as it is.
fn literal_items(value: &TofuValue) -> TofuValue {
    match value {
        TofuValue::List { value } => TofuValue::List {
            value: value
                .iter()
                .filter(|v| !matches!(v, TofuValue::Ref { .. }))
                .cloned()
                .collect(),
        },
        other => other.clone(),
    }
}

/// The references a list holds.
fn reference_items(value: Option<&TofuValue>) -> Vec<TofuValue> {
    match value {
        Some(TofuValue::List { value }) => value
            .iter()
            .filter(|v| matches!(v, TofuValue::Ref { .. }))
            .cloned()
            .collect(),
        _ => Vec::new(),
    }
}

/// The resources a reference list could name: drawn resources of the types its field refers to.
fn candidates(
    r: &Resolution,
    field: &Field,
    owner: &str,
    named: &[TofuValue],
    parent: Option<&str>,
) -> Vec<(String, bool)> {
    let types: Vec<&str> = field
        .refs
        .iter()
        .filter_map(|t| t.split_once('.').map(|(t, _)| t))
        .collect();
    r.resources
        .iter()
        .filter(|m| m.key != owner && types.contains(&m.resource_type.as_str()))
        .map(|m| format!("{}.{}", m.resource_type, m.name))
        .filter(|a| !parent.is_some_and(|p| p.starts_with(&format!("{a}."))))
        .map(|a| {
            let on = named
                .iter()
                .any(|v| matches!(v, TofuValue::Ref { address, .. } if *address == a));
            (a, on)
        })
        .collect()
}

/// The name filter guards free-form additions; a field the provider requires or the catalogue
/// asks for (such as `secret_id`) is governed by the provider's sensitive flag.
fn writable(field: &Field) -> bool {
    !field.sensitive
        && field.secret.is_none()
        && (field.required || field.asked || input::safe_key(&field.name))
}

fn rows(
    out: &mut Vec<TofuField>,
    controls: &mut Vec<BlockControl>,
    prefix: &str,
    fields: &[Field],
    blocks: &[Block],
    args: Option<&Args>,
    stored: &[TofuBlock],
) {
    let start = out.len();
    for field in fields {
        let current = args.and_then(|a| a.get(&field.name));
        // The members of a list that name resources are chosen with the picker, not typed.
        let literals = current.map(literal_items);
        let current = literals.as_ref().or(current);
        if field.extra && current.is_none() {
            continue;
        }
        let safe = writable(field);
        let display = current.filter(|_| safe).and_then(input::display);
        let editable = safe && (current.is_none() || display.is_some());
        let hint = if !safe {
            "Use a secret variable"
        } else if !editable {
            "Managed reference"
        } else if field.parent {
            "From parent, if available"
        } else if field.asked && !field.required {
            "Recommended"
        } else {
            field.value_type.as_str().unwrap_or("JSON")
        };
        let secret = (field.sensitive || field.secret.is_some()).then(|| {
            let holder = field.secret.as_ref().map(|s| s.write_only.as_str());
            [Some(field.name.as_str()), holder]
                .into_iter()
                .flatten()
                .any(|n| matches!(args.and_then(|a| a.get(n)), Some(TofuValue::Var { .. })))
        });
        out.push(TofuField {
            secret,
            name: format!("{prefix}{}", field.name),
            value: display.unwrap_or_default(),
            required: field.required,
            hint: hint.into(),
            editable,
            inherited: None,
            picks: Vec::new(),
            list: crate::generate::is_list(field),
        });
    }
    out[start..].sort_by_key(|f| !f.required);
    for block in blocks {
        let children: Vec<_> = stored
            .iter()
            .filter(|b| b.block_type == block.name)
            .collect();
        let count = children.len().max(block.initial_count());
        let path = format!("{prefix}{}", block.name);
        let repeated = block.max_items != Some(1);
        if repeated || block.initial_count() == 0 {
            controls.push(BlockControl {
                path: path.clone(),
                count,
                minimum: block.initial_count(),
                primary_inherited: false,
                can_add: block.max_items.is_none_or(|max| count < max),
            });
        }
        for i in 0..count {
            let child = children.get(i);
            let child_path = if repeated {
                format!("{path}[{i}].")
            } else {
                format!("{path}.")
            };
            rows(
                out,
                controls,
                &child_path,
                &block.fields,
                &block.blocks,
                child.map(|b| &b.args),
                child.map_or(&[], |b| &b.blocks[..]),
            );
        }
    }
}

/// None selects the diagram. Element keys are the stable Architecture layout keys.
pub fn form(r: &Resolution, data: Option<&TofuData>, key: Option<&str>) -> Option<TofuForm> {
    if !r.available {
        return None;
    }
    let cloud = r.cloud.as_deref()?;
    let cat = catalogue_for(cloud)?;
    let mut fields = Vec::new();
    let mut choices = Vec::new();
    let mut controls = Vec::new();
    if let Some((k, (from, to))) = key.and_then(|k| r.ends.get_key_value(k)) {
        let link = data.and_then(|d| relations::live(r, d).find(|l| data_key(d, l) == Some(k)));
        let (source, target) = link.map_or((from, to), |l| (&l.source, &l.target));
        let options = offered(r, cat, source, target);
        for name in link.map_or(&[][..], |l| link_fields(cloud, &l.relation)) {
            fields.push(TofuField {
                name: (*name).to_owned(),
                value: link
                    .and_then(|l| l.args.get(*name))
                    .and_then(input::display)
                    .unwrap_or_default(),
                required: !matches!(
                    *name,
                    "to_port"
                        | "arn_suffixes"
                        | "account_id"
                        | "certificate_arn"
                        | "filter_prefix"
                        | "filter_suffix"
                        | "health_path"
                        | "health_matcher"
                ),
                hint: link_hint(name).into(),
                editable: true,
                inherited: None,
                secret: None,
                picks: Vec::new(),
                list: false,
            });
        }
        return Some(TofuForm {
            target: format!("{cloud}/link/{k}"),
            fields,
            choices,
            controls,
            strict: None,
            relation: Some(RelationForm {
                current: link.map(|l| l.relation.clone()),
                source: source.clone(),
                target: target.clone(),
                project_wide: cloud == "gcp"
                    && link.is_some_and(|l| l.relation == relations::IAM)
                    && r.resources.iter().any(|m| {
                        m.key == *target
                            && !relations::GOOGLE_RESOURCE_GRANTS
                                .iter()
                                .any(|g| g.0 == m.resource_type)
                    }),
                options,
            }),
        });
    }
    let target = if let Some(k) = key {
        if let Some(types) = r.choices.get(k) {
            choices.clone_from(types);
            format!("{cloud}/choose/{k}")
        } else {
            let mapped = r.resources.iter().find(|m| m.key == k)?;
            let spec = cat.get(&mapped.resource_type)?;
            let stored = data.and_then(|d| d.resources.get(k));
            rows(
                &mut fields,
                &mut controls,
                "",
                &spec.fields,
                &spec.blocks,
                stored.map(|v| &v.args),
                stored.map_or(&[], |v| &v.blocks[..]),
            );
            if let Some(refs) = r.inherited.get(k) {
                for control in &mut controls {
                    let prefix = format!("{}[0].", control.path);
                    control.primary_inherited = refs.keys().any(|path| path.starts_with(&prefix));
                }
                for f in &mut fields {
                    if let Some(reference) = refs.get(&f.name) {
                        f.inherited = Some(reference.clone());
                        if !f.list {
                            f.editable = false;
                            f.value = reference.clone();
                        } else {
                            f.hint = "Additional IDs as JSON".into();
                        }
                    }
                }
            }
            let own = r.inherited.get(k);
            for field in spec.fields.iter().filter(|f| {
                crate::generate::is_list(f)
                    && !f.refs.is_empty()
                    && !f.sensitive
                    && f.secret.is_none()
            }) {
                let named = reference_items(stored.and_then(|s| s.args.get(&field.name)));
                let parent = own.and_then(|m| m.get(&field.name)).map(String::as_str);
                let picks = candidates(r, field, k, &named, parent);
                if let Some(row) = fields.iter_mut().find(|row| row.name == field.name) {
                    row.editable = true;
                    row.picks = picks;
                    if field.min > 1 {
                        row.hint = format!("At least {} (picked or typed IDs)", field.min);
                    }
                }
            }
            // A secret takes its value from a variable, shared with other secrets.
            if let Some((_, version, _)) = relations::SECRET_VERSIONS
                .iter()
                .find(|v| v.0 == mapped.resource_type)
            {
                let current = stored
                    .and_then(|s| s.companions.get(*version))
                    .and_then(|c| {
                        c.values().find_map(|v| match v {
                            TofuValue::Var { name } => Some(name.clone()),
                            _ => None,
                        })
                    });
                let mut picks: Vec<(String, bool)> = data
                    .into_iter()
                    .flat_map(|d| &d.variables)
                    .filter(|(_, v)| v.ephemeral && v.sensitive)
                    .map(|(n, _)| (n.clone(), current.as_deref() == Some(n.as_str())))
                    .collect();
                picks.push((NEW_VARIABLE.to_owned(), false));
                fields.push(TofuField {
                    name: "@secretvalue".into(),
                    value: String::new(),
                    required: false,
                    hint: "Value from a variable".into(),
                    editable: false,
                    inherited: None,
                    secret: None,
                    picks,
                    list: false,
                });
            }
            // A load balancer says who may call it: a variable holds the address range.
            if mapped.resource_type == "aws_lb" {
                let current = stored
                    .and_then(|s| s.companions.get(crate::generate::CLIENT_INGRESS))
                    .and_then(|c| match c.get("cidr_ipv4") {
                        Some(TofuValue::Var { name }) => Some(name.clone()),
                        _ => None,
                    });
                let mut picks: Vec<(String, bool)> = data
                    .into_iter()
                    .flat_map(|d| &d.variables)
                    .filter(|(_, v)| !v.ephemeral && !v.sensitive && v.variable_type == "string")
                    .map(|(n, _)| (n.clone(), current.as_deref() == Some(n.as_str())))
                    .collect();
                picks.push((NEW_VARIABLE.to_owned(), false));
                fields.push(TofuField {
                    name: "@clientcidr".into(),
                    value: String::new(),
                    required: false,
                    hint: "Address range of the callers, from a variable with no default".into(),
                    editable: false,
                    inherited: None,
                    secret: None,
                    picks,
                    list: false,
                });
                // Targets that are plain private addresses have no node to connect to.
                for (name, companion, argument, hint) in crate::generate::IP_FIELDS {
                    let value = stored
                        .and_then(|s| s.companions.get(companion))
                        .and_then(|c| c.get(argument))
                        .map(|v| match v {
                            TofuValue::List { value } => value
                                .iter()
                                .filter_map(|v| match v {
                                    TofuValue::String { value } => Some(value.as_str()),
                                    _ => None,
                                })
                                .collect::<Vec<_>>()
                                .join(", "),
                            TofuValue::String { value } | TofuValue::Number { value } => {
                                value.clone()
                            }
                            _ => String::new(),
                        })
                        .unwrap_or_default();
                    fields.push(TofuField {
                        name: name.into(),
                        value,
                        required: false,
                        hint: hint.into(),
                        editable: true,
                        inherited: None,
                        secret: None,
                        picks: Vec::new(),
                        list: false,
                    });
                }
            }
            // A companion (a subnet group) takes its members from the owner.
            for field in spec.fields.iter().filter(|f| f.parent) {
                for companion in field
                    .refs
                    .iter()
                    .filter_map(|t| cat.get(t.split('.').next()?))
                    .filter(|c| !c.drawable())
                {
                    let sits = own.is_some_and(|m| {
                        m.values()
                            .any(|v| v.starts_with(&format!("{}.", companion.resource_type)))
                    });
                    for inner in companion
                        .fields
                        .iter()
                        .filter(|f| f.parent && crate::generate::is_list(f) && !f.refs.is_empty())
                    {
                        if !sits {
                            continue;
                        }
                        let held = stored
                            .and_then(|s| s.companions.get(&companion.resource_type))
                            .and_then(|a| a.get(&inner.name));
                        let named = reference_items(held);
                        fields.push(TofuField {
                            name: format!("{}/{}", companion.resource_type, inner.name),
                            value: String::new(),
                            required: false,
                            hint: if inner.min > 1 {
                                format!("At least {} with this resource's own", inner.min)
                            } else {
                                "Additional".into()
                            },
                            editable: false,
                            inherited: None,
                            secret: None,
                            picks: candidates(r, inner, k, &named, None),
                            list: true,
                        });
                    }
                }
            }
            format!("{cloud}/{}/{k}", mapped.resource_type)
        }
    } else {
        rows(
            &mut fields,
            &mut controls,
            "",
            &cat.provider_fields,
            &[],
            data.map(|d| &d.provider),
            &[],
        );
        format!("{cloud}/provider")
    };
    Some(TofuForm {
        target,
        fields,
        choices,
        controls,
        strict: key.is_none().then_some(r.strict),
        relation: None,
    })
}

/// Points a secret at a new variable (`text` is `set`), or takes it away (`text` is empty).
/// The value itself is never asked for or stored.
fn secret_edit(
    r: &Resolution,
    mut data: TofuData,
    cat: &Catalogue,
    ty: &str,
    k: &str,
    name: &str,
    text: &str,
) -> Result<TofuData, String> {
    let stale = "The OpenTofu selection changed";
    let m = r
        .resources
        .iter()
        .find(|m| m.key == k && m.resource_type == ty)
        .ok_or(stale)?;
    let field = cat
        .get(ty)
        .and_then(|spec| spec.field(name))
        .filter(|f| f.sensitive || f.secret.is_some())
        .ok_or(stale)?;
    let res = data
        .resources
        .entry(k.into())
        .or_insert_with(|| TofuResource {
            resource_type: ty.into(),
            name: m.name.clone(),
            ..Default::default()
        });
    let holder = field.secret.as_ref().map(|s| s.write_only.clone());
    // Drop the literal and whatever the field used before.
    let old: Vec<String> = [Some(name.to_owned()), holder.clone()]
        .into_iter()
        .flatten()
        .filter_map(|n| match res.args.shift_remove(&n) {
            Some(TofuValue::Var { name }) => Some(name),
            _ => None,
        })
        .collect();
    if let Some(secret) = &field.secret {
        res.args.shift_remove(&secret.version);
    }
    if text.is_empty() {
        for v in old {
            if !data.resources.values().any(|r| uses(&r.args, &v)) {
                data.variables.shift_remove(&v);
            }
        }
        return Ok(data);
    }
    let base = format!("{}_{name}", res.name);
    let mut variable = old.into_iter().next().unwrap_or_else(|| base.clone());
    if !data.variables.contains_key(&variable) || variable == base {
        let mut n = 1;
        while data.variables.contains_key(&variable) && uses_any(&data, &variable) {
            n += 1;
            variable = format!("{base}_{n}");
        }
    }
    let value = TofuValue::Var {
        name: variable.clone(),
    };
    let res = data.resources.get_mut(k).ok_or(stale)?;
    match &field.secret {
        Some(secret) => {
            res.args.insert(secret.write_only.clone(), value);
            res.args.insert(
                secret.version.clone(),
                TofuValue::Number { value: "1".into() },
            );
        }
        None => {
            res.args.insert(name.to_owned(), value);
        }
    }
    data.variables.insert(
        variable,
        TofuVariable {
            variable_type: "string".into(),
            ephemeral: field.secret.is_some(),
            sensitive: true,
            description: format!("{name} of {ty}.{}", res.name),
            ..Default::default()
        },
    );
    Ok(data)
}

fn uses(args: &Args, variable: &str) -> bool {
    args.values()
        .any(|v| matches!(v, TofuValue::Var { name } if name == variable))
}

fn uses_any(data: &TofuData, variable: &str) -> bool {
    data.resources
        .values()
        .any(|r| uses(&r.args, variable) || r.companions.values().any(|c| uses(c, variable)))
}

/// Sets one of the IP-target fields of a load balancer (`generate::IP_FIELDS`). Addresses must be
/// private ones; ports are 1 to 65535; protocols are those a listener takes.
fn ip_target_edit(
    r: &Resolution,
    mut data: TofuData,
    ty: &str,
    k: &str,
    field: &str,
    text: &str,
) -> Result<TofuData, String> {
    let stale = "The OpenTofu selection changed";
    let (_, companion, argument, _) = crate::generate::IP_FIELDS
        .iter()
        .find(|f| f.0 == field)
        .ok_or(stale)?;
    let m = r
        .resources
        .iter()
        .find(|m| m.key == k && m.resource_type == ty && ty == "aws_lb")
        .ok_or(stale)?;
    let text = text.trim();
    let value = if text.is_empty() {
        None
    } else {
        Some(match field {
            "@ip_targets" => {
                let mut ips: Vec<String> = Vec::new();
                for ip in text.split([',', ' ', '\n']).filter(|s| !s.is_empty()) {
                    if !crate::generate::is_target_address(ip) {
                        return Err(format!(
                            "{ip} is not a private address (10.x, 172.16-31.x, 192.168.x or 100.64-127.x)"
                        ));
                    }
                    if !ips.iter().any(|i| i == ip) {
                        ips.push(ip.to_owned());
                    }
                }
                if ips.len() > 200 {
                    return Err("At most 200 IP targets".into());
                }
                TofuValue::List {
                    value: ips
                        .into_iter()
                        .map(|value| TofuValue::String { value })
                        .collect(),
                }
            }
            "@ip_listener_port" | "@ip_target_port" => match text.parse::<u16>() {
                Ok(p) if p > 0 => TofuValue::Number {
                    value: p.to_string(),
                },
                _ => return Err("A port is a number from 1 to 65535".into()),
            },
            "@ip_certificate" => {
                if !text.starts_with("arn:") || text.contains(char::is_whitespace) {
                    return Err("A certificate is an ARN".into());
                }
                TofuValue::String {
                    value: text.to_owned(),
                }
            }
            "@ip_availability_zone" => {
                if text != "all" {
                    return Err(
                        "Enter all for private targets outside the VPC, or leave blank".into(),
                    );
                }
                TofuValue::String {
                    value: text.to_owned(),
                }
            }
            _ => {
                if !matches!(text, "HTTP" | "HTTPS" | "TCP" | "TLS") {
                    return Err("The protocol is HTTP, HTTPS, TCP or TLS".into());
                }
                TofuValue::String {
                    value: text.to_owned(),
                }
            }
        })
    };
    let res = data
        .resources
        .entry(k.into())
        .or_insert_with(|| TofuResource {
            resource_type: ty.into(),
            name: m.name.clone(),
            ..Default::default()
        });
    match value {
        Some(v) => {
            res.companions
                .entry((*companion).to_owned())
                .or_default()
                .insert((*argument).to_owned(), v);
        }
        None => {
            if let Some(c) = res.companions.get_mut(*companion) {
                c.shift_remove(*argument);
            }
            // Without addresses the listener and group have no purpose.
            if field == "@ip_targets" {
                for (_, c, _, _) in crate::generate::IP_FIELDS {
                    res.companions.shift_remove(c);
                }
            }
            res.companions.retain(|_, c| !c.is_empty());
        }
    }
    Ok(data)
}

/// The name that picks a new variable in the secret-value list.
pub const NEW_VARIABLE: &str = "new variable";

/// Names the variable that holds the callers' address range of a load balancer (`text` is its
/// name, or [`NEW_VARIABLE`]), or stops using it (`text` is the one in use). The variable has no
/// default, so nothing public is ever written for the user.
fn client_cidr(
    r: &Resolution,
    mut data: TofuData,
    ty: &str,
    k: &str,
    text: &str,
) -> Result<TofuData, String> {
    let stale = "The OpenTofu selection changed";
    let companion = crate::generate::CLIENT_INGRESS;
    let m = r
        .resources
        .iter()
        .find(|m| m.key == k && m.resource_type == ty && ty == "aws_lb")
        .ok_or(stale)?;
    let res = data
        .resources
        .entry(k.into())
        .or_insert_with(|| TofuResource {
            resource_type: ty.into(),
            name: m.name.clone(),
            ..Default::default()
        });
    let current = res
        .companions
        .get(companion)
        .and_then(|c| match c.get("cidr_ipv4") {
            Some(TofuValue::Var { name }) => Some(name.clone()),
            _ => None,
        });
    let owner = res.name.clone();
    let mut created = false;
    let chosen = if current.as_deref() == Some(text) {
        None
    } else if text == NEW_VARIABLE {
        let base = format!("{owner}_client_cidr");
        let mut name = base.clone();
        let mut n = 1;
        while data.variables.contains_key(&name) {
            n += 1;
            name = format!("{base}_{n}");
        }
        created = true;
        Some(name)
    } else if data
        .variables
        .get(text)
        .is_some_and(|v| !v.ephemeral && !v.sensitive && v.variable_type == "string")
    {
        Some(text.to_owned())
    } else {
        return Err("Only a plain string variable can hold the callers' range".into());
    };
    let res = data.resources.get_mut(k).ok_or(stale)?;
    res.companions.shift_remove(companion);
    if let Some(name) = &chosen {
        res.companions.insert(
            companion.to_owned(),
            [(
                "cidr_ipv4".to_owned(),
                TofuValue::Var { name: name.clone() },
            )]
            .into_iter()
            .collect(),
        );
    }
    if created {
        if let Some(name) = &chosen {
            data.variables.insert(
                name.clone(),
                TofuVariable {
                    variable_type: "string".into(),
                    description: format!("Address range (CIDR) allowed to call {ty}.{owner}"),
                    ..Default::default()
                },
            );
        }
    }
    if let Some(old) = current.filter(|o| chosen.as_ref() != Some(o)) {
        if !uses_any(&data, &old) {
            data.variables.shift_remove(&old);
        }
    }
    Ok(data)
}

/// Feeds a secret's value from a variable (`text` is its name, or [`NEW_VARIABLE`]), or stops
/// feeding it (`text` is the variable already in use). One ephemeral variable may feed several
/// secrets and database passwords; the value itself is never asked for or stored.
fn secret_value(
    r: &Resolution,
    mut data: TofuData,
    cat: &Catalogue,
    ty: &str,
    k: &str,
    text: &str,
) -> Result<TofuData, String> {
    let stale = "The OpenTofu selection changed";
    let (_, version, _) = *relations::SECRET_VERSIONS
        .iter()
        .find(|v| v.0 == ty)
        .ok_or(stale)?;
    let field = cat
        .get(version)
        .and_then(|v| v.fields.iter().find(|f| f.secret.is_some()))
        .ok_or(stale)?;
    let secret = field.secret.clone().ok_or(stale)?;
    let m = r
        .resources
        .iter()
        .find(|m| m.key == k && m.resource_type == ty)
        .ok_or(stale)?;
    let res = data
        .resources
        .entry(k.into())
        .or_insert_with(|| TofuResource {
            resource_type: ty.into(),
            name: m.name.clone(),
            ..Default::default()
        });
    let current = res
        .companions
        .get(version)
        .and_then(|c| match c.get(&secret.write_only) {
            Some(TofuValue::Var { name }) => Some(name.clone()),
            _ => None,
        });
    let owner = res.name.clone();
    let mut created = false;
    let chosen = if current.as_deref() == Some(text) {
        None
    } else if text == NEW_VARIABLE {
        let base = format!("{owner}_value");
        let mut name = base.clone();
        let mut n = 1;
        while data.variables.contains_key(&name) {
            n += 1;
            name = format!("{base}_{n}");
        }
        created = true;
        Some(name)
    } else if data
        .variables
        .get(text)
        .is_some_and(|v| v.ephemeral && v.sensitive)
    {
        Some(text.to_owned())
    } else {
        return Err("Only an ephemeral, sensitive variable can feed a secret".into());
    };
    let res = data.resources.get_mut(k).ok_or(stale)?;
    res.companions.shift_remove(version);
    if let Some(name) = &chosen {
        res.companions.insert(
            version.to_owned(),
            [
                (
                    secret.write_only.clone(),
                    TofuValue::Var { name: name.clone() },
                ),
                (
                    secret.version.clone(),
                    TofuValue::Number { value: "1".into() },
                ),
            ]
            .into_iter()
            .collect(),
        );
    }
    if created {
        if let Some(name) = &chosen {
            data.variables.insert(
                name.clone(),
                TofuVariable {
                    variable_type: "string".into(),
                    ephemeral: true,
                    sensitive: true,
                    description: format!("value of {ty}.{owner}"),
                    ..Default::default()
                },
            );
        }
    }
    // A variable that nothing uses any more goes with its last user.
    if let Some(old) = current.filter(|o| chosen.as_ref() != Some(o)) {
        if !uses_any(&data, &old) {
            data.variables.shift_remove(&old);
        }
    }
    Ok(data)
}

fn offered(r: &Resolution, cat: &Catalogue, source: &str, target: &str) -> Vec<String> {
    let kind = |k: &str| r.resources.iter().find(|m| m.key == k);
    kind(source)
        .zip(kind(target))
        .map_or_else(Vec::new, |(s, t)| {
            relations::offered(cat, &s.resource_type, &t.resource_type)
                .into_iter()
                .map(str::to_owned)
                .collect()
        })
}

fn link_fields(cloud: &str, relation: &str) -> &'static [&'static str] {
    match (cloud, relation) {
        (_, relations::NETWORK) => &["protocol", "from_port", "to_port"],
        (_, relations::TARGET) => &[
            "listener_protocol",
            "listener_port",
            "certificate_arn",
            "target_protocol",
            "target_port",
            "health_path",
            "health_matcher",
        ],
        ("aws", relations::EVENT) => &["events", "filter_prefix", "filter_suffix"],
        ("aws", relations::IAM) => &["actions", "arn_suffixes"],
        ("azure", relations::IAM) => &["role"],
        // The grant is made on the whole project.
        ("gcp", relations::IAM) => &["role", "account_id"],
        _ => &[],
    }
}

fn link_hint(name: &str) -> &'static str {
    match name {
        "protocol" => "tcp or udp",
        "listener_protocol" | "target_protocol" => "HTTP, HTTPS, TCP or TLS",
        "certificate_arn" => "Needed for HTTPS or TLS",
        "actions" => r#"["service:Action"]"#,
        "events" => r#"["s3:ObjectCreated:*"]"#,
        "health_path" => "Path such as /health, HTTP and HTTPS only",
        "health_matcher" => "HTTP codes such as 200 or 200-299",
        "filter_prefix" | "filter_suffix" => "Key prefix or suffix, optional",
        "arn_suffixes" => r#"["", "/*"]"#,
        "role" => "Role name",
        "account_id" => "6 to 30: a-z, 0-9, -",
        _ => "1 to 65535",
    }
}

/// One argument of a relation, checked before it is stored.
fn link_arg(args: &mut Args, name: &str, text: &str) -> Result<(), String> {
    if text.is_empty() {
        args.shift_remove(name);
        return Ok(());
    }
    let value = match name {
        "protocol" | "role" | "account_id" | "listener_protocol" | "target_protocol"
        | "certificate_arn" | "filter_prefix" | "filter_suffix" | "health_path"
        | "health_matcher" => TofuValue::String {
            value: text.to_owned(),
        },
        "actions" | "arn_suffixes" | "events" => {
            input::parse_field(text, &serde_json::json!(["list", "string"]))?
        }
        _ => input::parse_field(text, &serde_json::json!("number"))?,
    };
    let count = |keep| match &value {
        TofuValue::List { value: all } => all.len() == access::strings(Some(&value), keep).len(),
        _ => false,
    };
    let typed =
        |keep: fn(&str) -> bool| matches!(&value, TofuValue::String { value } if keep(value));
    let good = match name {
        "role" => typed(access::is_role),
        "listener_protocol" | "target_protocol" => typed(access::is_lb_protocol),
        "certificate_arn" => typed(|s| s.starts_with("arn:") && access::is_role(s)),
        "account_id" => typed(access::is_account_id),
        "protocol" => access::protocol(Some(&value)).is_some(),
        "actions" => count(access::is_action),
        "events" => count(access::is_event),
        "health_path" => typed(|s| s.starts_with('/') && access::is_filter(s)),
        "health_matcher" => typed(access::is_matcher),
        "filter_prefix" | "filter_suffix" => typed(access::is_filter),
        "arn_suffixes" => count(access::is_suffix),
        _ => access::port(Some(&value)).is_some(),
    };
    if !good {
        return Err(format!("{name}: expected {}", link_hint(name)));
    }
    args.insert(name.to_owned(), value);
    let port = |n| access::port(args.get(n));
    if port("from_port")
        .zip(port("to_port"))
        .is_some_and(|(a, b)| a > b)
    {
        return Err("The first port is above the last".into());
    }
    Ok(())
}

fn data_key<'a>(data: &'a TofuData, link: &TofuLink) -> Option<&'a String> {
    data.links
        .iter()
        .find_map(|(k, l)| std::ptr::eq(l, link).then_some(k))
}

/// `@relation` sets or (with no text) removes a connection's relation; `@reverse` swaps its ends.
fn link_edit(
    r: &Resolution,
    mut data: TofuData,
    cat: &Catalogue,
    k: &str,
    key: Option<&str>,
    text: &str,
) -> Result<TofuData, String> {
    let stale = "The OpenTofu selection changed";
    let (from, to) = r.ends.get(k).ok_or(stale)?;
    let current = relations::live(r, &data)
        .find(|l| data_key(&data, l).map(String::as_str) == Some(k))
        .cloned();
    let (mut source, mut target) = current.as_ref().map_or((from.clone(), to.clone()), |l| {
        (l.source.clone(), l.target.clone())
    });
    let relation = match key {
        Some("@relation") if text.is_empty() => {
            data.links.shift_remove(k);
            return Ok(data);
        }
        Some("@relation") if offered(r, cat, &source, &target).iter().any(|o| o == text) => {
            text.to_owned()
        }
        Some("@reverse") => {
            std::mem::swap(&mut source, &mut target);
            let relation = current.as_ref().ok_or(stale)?.relation.clone();
            if !offered(r, cat, &source, &target).contains(&relation) {
                return Err(format!("{relation} cannot run in that direction"));
            }
            relation
        }
        Some(name) => {
            let mut link = current.ok_or(stale)?;
            if !link_fields(&cat.cloud, &link.relation).contains(&name) {
                return Err(stale.into());
            }
            link_arg(&mut link.args, name, text)?;
            data.links.insert(k.into(), link);
            return Ok(data);
        }
        None => return Err(stale.into()),
    };
    if !data.links.contains_key(k)
        && data.links.len() + data.unresolved_links.len() >= MAX_TOFU_LINKS
    {
        return Err("OpenTofu relation limit reached".into());
    }
    if relation == relations::DEPENDENCY {
        let mut next: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for l in relations::live(r, &data) {
            if l.relation == relations::DEPENDENCY
                && data_key(&data, l).map(String::as_str) != Some(k)
            {
                next.entry(l.source.clone())
                    .or_default()
                    .insert(l.target.clone());
            }
        }
        if source == target {
            return Err("A resource cannot depend on itself".into());
        }
        if let Some(cycle) = relations::cycle(&next, &source, &target) {
            return Err(format!("Dependency cycle: {cycle}"));
        }
    }
    // Arguments survive a change of direction, not a change of relation.
    let args = current
        .filter(|l| l.relation == relation)
        .map(|l| l.args)
        .unwrap_or_default();
    data.links.insert(
        k.into(),
        TofuLink {
            relation,
            source,
            target,
            args,
            ..Default::default()
        },
    );
    Ok(data)
}

fn set(
    args: &mut Args,
    fields: &[Field],
    key: Option<&str>,
    text: &str,
    inherited: Option<&std::collections::BTreeMap<String, String>>,
) -> Result<(), String> {
    let lookup = |name: &str| {
        fields
            .iter()
            .find(|f| f.name == name && writable(f))
            .ok_or_else(|| format!("{name} is not a supported writable argument"))
    };
    if let Some(name) = key {
        let f = lookup(name)?;
        if args
            .get(name)
            .is_some_and(|v| input::display(&literal_items(v)).is_none())
        {
            return Err("Cannot replace a managed reference".into());
        }
        // Typing replaces the typed members; the picked references stay.
        let named = reference_items(args.get(name));
        let typed = if text.is_empty() {
            None
        } else {
            Some(input::parse_field(text, &f.value_type).map_err(|e| format!("{name}: {e}"))?)
        };
        let value = match (typed, named.is_empty()) {
            (typed, true) => typed,
            (Some(TofuValue::List { value }), false) => Some(TofuValue::List {
                value: value.into_iter().chain(named).collect(),
            }),
            (None, false) => Some(TofuValue::List { value: named }),
            (Some(other), false) => Some(other),
        };
        match value {
            Some(v) => {
                args.insert(name.into(), v);
            }
            None => {
                args.shift_remove(name);
            }
        }
    } else {
        for (name, v) in input::parse_object(text)? {
            let f = lookup(&name)?;
            if inherited.is_some_and(|refs| refs.contains_key(&name))
                && !crate::generate::is_list(f)
            {
                return Err(format!("{name} follows the containing group"));
            }
            if args.contains_key(&name) {
                return Err(format!(
                    "{name} already has a value. Edit its field instead."
                ));
            }
            if !input::matches_type(&v, &f.value_type) {
                return Err(format!("{name} expects {}", f.value_type));
            }
            args.insert(name, v);
        }
    }
    Ok(())
}

/// Names a drawn resource in a list (`text` is its address), or takes it out again.
fn pick(
    r: &Resolution,
    cat: &Catalogue,
    spec: &crate::catalogue::Resource,
    res: &mut TofuResource,
    owner: &str,
    name: &str,
    text: &str,
) -> Result<(), String> {
    let stale = "The OpenTofu selection changed";
    let (field, args) = match name.split_once('/') {
        Some((companion, field)) => {
            // Only a companion this resource really has.
            let held = spec.fields.iter().any(|f| {
                f.parent
                    && f.refs
                        .iter()
                        .any(|t| t.starts_with(&format!("{companion}.")))
            });
            let field = cat
                .get(companion)
                .filter(|c| held && !c.drawable())
                .and_then(|c| c.field(field))
                .filter(|f| f.parent)
                .ok_or(stale)?;
            (field, res.companions.entry(companion.into()).or_default())
        }
        None => (spec.field(name).ok_or(stale)?, &mut res.args),
    };
    if !crate::generate::is_list(field) || field.refs.is_empty() {
        return Err(stale.into());
    }
    let (resource_type, _) = text.split_once('.').ok_or(stale)?;
    let target = r
        .resources
        .iter()
        .find(|m| m.key != owner && m.resource_type == resource_type)
        .and(
            r.resources
                .iter()
                .find(|m| m.key != owner && format!("{}.{}", m.resource_type, m.name) == text),
        )
        .ok_or(stale)?;
    let attribute = field
        .refs
        .iter()
        .find_map(|t| {
            t.split_once('.')
                .filter(|(t, _)| *t == target.resource_type)
                .map(|(_, a)| a)
        })
        .ok_or(stale)?;
    let item = TofuValue::Ref {
        address: text.to_owned(),
        path: attribute.to_owned(),
    };
    let leaf = name.rsplit('/').next().unwrap_or(name);
    let mut items = match args.get(leaf) {
        Some(TofuValue::List { value }) => value.clone(),
        None => Vec::new(),
        Some(_) => return Err("This value is not a list".into()),
    };
    if let Some(at) = items.iter().position(|v| *v == item) {
        items.remove(at);
    } else {
        items.push(item);
    }
    // Typed members first, then the references in a fixed order.
    let (mut named, literal): (Vec<_>, Vec<_>) = items
        .into_iter()
        .partition(|v| matches!(v, TofuValue::Ref { .. }));
    named.sort_by_key(|v| match v {
        TofuValue::Ref { address, .. } => address.clone(),
        _ => String::new(),
    });
    let all: Vec<_> = literal.into_iter().chain(named).collect();
    if all.is_empty() {
        args.shift_remove(leaf);
    } else {
        args.insert(leaf.to_owned(), TofuValue::List { value: all });
    }
    Ok(())
}

/// Work on a private copy so invalid multi-property additions have no side effects.
pub fn edit(
    r: &Resolution,
    mut data: TofuData,
    target: &str,
    key: Option<&str>,
    text: &str,
) -> Result<TofuData, String> {
    let stale = "The OpenTofu selection changed";
    let cloud = r.cloud.as_deref().filter(|_| r.available).ok_or(stale)?;
    let cat = catalogue_for(cloud).ok_or(stale)?;
    let (scope, rest) = target.split_once('/').ok_or(stale)?;
    if cloud != scope {
        return Err(stale.into());
    }
    data.cloud = Some(cloud.into());
    if let Some(k) = rest.strip_prefix("link/") {
        return link_edit(r, data, cat, k, key, text);
    }
    if rest == "provider" && key == Some("@strict") {
        data.strict = text == "true";
        return Ok(data);
    }
    if rest == "provider" {
        set(&mut data.provider, &cat.provider_fields, key, text, None)?;
        return Ok(data);
    }
    let (ty, k) = rest.split_once('/').ok_or(stale)?;
    if !data.resources.contains_key(k) && data.resources.len() >= MAX_TOFU_RESOURCES {
        return Err("OpenTofu resource limit reached".into());
    }
    if ty == "choose" {
        if key != Some("@type")
            || !r
                .choices
                .get(k)
                .is_some_and(|v| v.iter().any(|t| t == text))
        {
            return Err(stale.into());
        }
        let base = hcl_name(k);
        let mut name = base.clone();
        let mut n = 1;
        while r
            .resources
            .iter()
            .any(|m| m.resource_type == text && m.name == name)
            || data
                .resources
                .values()
                .any(|m| m.resource_type == text && m.name == name)
            || data
                .kept
                .iter()
                .any(|v| v.address.as_deref() == Some(&format!("{text}.{name}")))
        {
            n += 1;
            name = format!("{base}_{n}");
        }
        data.resources.insert(
            k.into(),
            TofuResource {
                resource_type: text.into(),
                name,
                ..Default::default()
            },
        );
        return Ok(data);
    }
    if key == Some("@pick:@clientcidr") {
        return client_cidr(r, data, ty, k, text);
    }
    if let Some(field) = key.filter(|k| k.starts_with("@ip_")) {
        return ip_target_edit(r, data, ty, k, field, text);
    }
    if key == Some("@pick:@secretvalue") {
        return secret_value(r, data, cat, ty, k, text);
    }
    if let Some(field) = key.and_then(|k| k.strip_prefix("@secret:")) {
        return secret_edit(r, data, cat, ty, k, field, text);
    }
    let m = r
        .resources
        .iter()
        .find(|m| m.key == k && m.resource_type == ty)
        .ok_or(stale)?;
    let spec = cat.get(ty).ok_or(stale)?;
    let inherited = r.inherited.get(k);
    if key.is_some_and(|path| inherited.is_some_and(|refs| refs.contains_key(path))) {
        let list = key
            .and_then(|name| spec.field(name))
            .is_some_and(crate::generate::is_list);
        if !list {
            return Err("This value follows the containing group".into());
        }
    }
    let res = data
        .resources
        .entry(k.into())
        .or_insert_with(|| TofuResource {
            resource_type: ty.into(),
            name: m.name.clone(),
            ..Default::default()
        });
    if let Some(name) = key.and_then(|k| k.strip_prefix("@pick:")) {
        pick(r, cat, spec, res, k, name, text)?;
        return Ok(data);
    }
    let (mut args, mut blocks) = (&mut res.args, &mut res.blocks);
    let (mut fields, mut children) = (&spec.fields, &spec.blocks);
    let mut path = key;
    while let Some((head, tail)) = path.and_then(|p| p.split_once('.')) {
        let (name, ordinal) = match head.split_once('[') {
            None => (head, 0),
            Some((name, index)) => (
                name,
                index
                    .strip_suffix(']')
                    .and_then(|s| s.parse::<usize>().ok())
                    .ok_or(stale)?,
            ),
        };
        let child = children.iter().find(|s| s.name == name).ok_or(stale)?;
        let mut indices: Vec<_> = blocks
            .iter()
            .enumerate()
            .filter_map(|(i, b)| (b.block_type == name).then_some(i))
            .collect();
        let count = indices.len().max(child.initial_count());
        let adding = tail == "@add";
        let removing = tail == "@remove";
        if adding && head != name {
            return Err(stale.into());
        }
        if !adding && !removing {
            let canonical = if child.max_items == Some(1) {
                name.to_owned()
            } else {
                format!("{name}[{ordinal}]")
            };
            if head != canonical {
                return Err(stale.into());
            }
        }
        if (adding || removing) && text.parse::<usize>().ok() != Some(count) {
            return Err(stale.into());
        }
        if adding && child.max_items.is_some_and(|max| count >= max) {
            return Err(format!("Maximum {name} count reached"));
        }
        if !adding && ordinal >= count {
            return Err(stale.into());
        }
        if removing {
            if count <= child.initial_count() {
                return Err(format!(
                    "At least {} {name} required",
                    child.initial_count()
                ));
            }
            let prefix = key.unwrap_or_default().trim_end_matches("@remove");
            if ordinal == 0
                && inherited.is_some_and(|refs| refs.keys().any(|path| path.starts_with(prefix)))
            {
                return Err("The first block follows the containing group".into());
            }
            blocks.remove(indices[ordinal]);
            return Ok(data);
        }
        // Materialize missing suggested instances in schema order on the first write.
        while indices.len() < count + usize::from(adding) {
            indices.push(blocks.len());
            blocks.push(TofuBlock {
                block_type: name.into(),
                ..Default::default()
            });
        }
        if adding {
            return Ok(data);
        }
        let index = indices[ordinal];
        let block = &mut blocks[index];
        (args, blocks) = (&mut block.args, &mut block.blocks);
        (fields, children) = (&child.fields, &child.blocks);
        path = Some(tail);
    }
    set(args, fields, path, text, inherited)?;
    Ok(data)
}
