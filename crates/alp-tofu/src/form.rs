//! The same schema drives the two inspector scopes and validates their edits.
use crate::{catalogue_for, hcl_name, input, relations, Block, Field, Resolution};
use alp_core::tofu::{
    TofuBlock, TofuData, TofuLink, TofuResource, TofuValue, MAX_TOFU_LINKS, MAX_TOFU_RESOURCES,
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
    list: bool,
}

#[derive(Clone, Debug)]
pub struct TofuForm {
    pub target: String,
    pub fields: Vec<TofuField>,
    pub choices: Vec<String>,
    pub controls: Vec<BlockControl>,
    /// Set for a connection, which has a relation in place of fields.
    pub relation: Option<RelationForm>,
}

#[derive(Clone, Debug)]
pub struct RelationForm {
    pub current: Option<String>,
    pub source: String,
    pub target: String,
}

#[derive(Clone, Debug)]
pub struct BlockControl {
    pub path: String,
    pub count: usize,
    pub minimum: usize,
    pub can_add: bool,
    pub primary_inherited: bool,
}

fn writable(field: &Field) -> bool {
    !field.sensitive && field.secret.is_none() && input::safe_key(&field.name)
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
        out.push(TofuField {
            name: format!("{prefix}{}", field.name),
            value: display.unwrap_or_default(),
            required: field.required,
            hint: hint.into(),
            editable,
            inherited: None,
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
        return Some(TofuForm {
            target: format!("{cloud}/link/{k}"),
            fields,
            choices,
            controls,
            relation: Some(RelationForm {
                current: link.map(|l| l.relation.clone()),
                source: source.clone(),
                target: target.clone(),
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
        relation: None,
    })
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
        Some("@relation") if relations::OFFERED.contains(&text) => text.to_owned(),
        Some("@reverse") => {
            std::mem::swap(&mut source, &mut target);
            current.ok_or(stale)?.relation
        }
        _ => return Err(stale.into()),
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
    data.links.insert(
        k.into(),
        TofuLink {
            relation,
            source,
            target,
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
        if args.get(name).is_some_and(|v| input::display(v).is_none()) {
            return Err("Cannot replace a managed reference".into());
        }
        if text.is_empty() {
            args.shift_remove(name);
        } else {
            args.insert(
                name.into(),
                input::parse_field(text, &f.value_type).map_err(|e| format!("{name}: {e}"))?,
            );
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
        return link_edit(r, data, k, key, text);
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
