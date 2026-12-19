//! The resource catalogue: hand-written choices merged with the provider schema.
//!
//! `resources/tofu/<cloud>.json` holds only choices (icons, field order, asked fields, reference
//! targets). Every provider fact (required, type, sensitive, write-only, nesting) comes from
//! `<cloud>.schema.json`, trimmed from `tofu providers schema` by `tools/tofu-schema/trim.py`.
//! A provider-required argument or block is included even when the catalogue does not mention it,
//! so the generator can never silently leave one out.

use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// An inline check of an inspector value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Check {
    /// An address block such as `10.0.0.0/16`.
    Cidr,
    /// A port, 1 to 65535.
    Port,
    /// A resource name.
    Name,
}

/// The write-only counterpart of a secret argument (D10).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Secret {
    /// Write-only argument, such as `password_wo`.
    pub write_only: String,
    /// Its rotation counter, such as `password_wo_version`.
    pub version: String,
}

/// One argument.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// Provider argument name.
    pub name: String,
    /// The provider's type: `"string"`, `["list","string"]`, ...
    pub value_type: Value,
    /// Required by the provider.
    pub required: bool,
    /// Shown first in the inspector and reported when empty.
    pub asked: bool,
    /// Optional schema argument shown only once supplied.
    pub extra: bool,
    /// Marked sensitive by the provider.
    pub sensitive: bool,
    /// Inline check.
    pub check: Option<Check>,
    /// `type.attribute` addresses this argument may refer to.
    pub refs: Vec<String>,
    /// Filled from the containing group; its first member is the parent.
    pub parent: bool,
    /// Write-only counterpart, for a secret.
    pub secret: Option<Secret>,
    /// Fewest list members; a shorter list is reported as missing.
    pub min: usize,
    /// Arguments set to these flags whenever a connection fills this one.
    pub with: Vec<(String, bool)>,
}

/// One nested block.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// Block type.
    pub name: String,
    /// Required by the provider.
    pub required: bool,
    /// Instance bounds from the provider schema. No maximum means repeatable.
    pub min_items: usize,
    pub max_items: Option<usize>,
    /// Arguments in output order.
    pub fields: Vec<Field>,
    /// Child blocks in output order.
    pub blocks: Vec<Block>,
    /// Either/or rules inside this block, from the documentation.
    pub one_of: Vec<Choice>,
}

impl Block {
    /// Required instances and the first suggested instance appear before any edit.
    pub fn initial_count(&self) -> usize {
        self.min_items
            .max(usize::from(self.fields.iter().any(|f| f.asked)))
    }
}

/// Names of which at least one is needed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// Arguments or blocks.
    pub names: Vec<String>,
    /// True when no two may be given together.
    pub exclusive: bool,
}

/// One resource type.
#[derive(Debug, Clone, PartialEq)]
pub struct Resource {
    /// Full provider type, such as `aws_vpc`.
    pub resource_type: String,
    /// Icons that stand for it. Empty for a companion.
    pub icons: Vec<String>,
    /// Drawn as a group that holds other resources.
    pub container: bool,
    /// Arguments in output order.
    pub fields: Vec<Field>,
    /// Nested blocks in output order.
    pub blocks: Vec<Block>,
    /// Alternatives the provider's documentation states and its schema does not.
    pub one_of: Vec<Choice>,
    /// Attributes other resources can refer to.
    pub attributes: BTreeSet<String>,
    /// Arguments the provider marks sensitive, whether or not the app edits them.
    pub sensitive: BTreeSet<String>,
}

impl Resource {
    /// True when the user can put it on the canvas; false for a companion.
    pub fn drawable(&self) -> bool {
        !self.icons.is_empty()
    }

    /// The argument called `name`.
    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.name == name)
    }
}

/// One cloud's catalogue.
#[derive(Debug, Clone, PartialEq)]
pub struct Catalogue {
    /// Preset id (`aws`).
    pub cloud: String,
    /// Provider source, such as `hashicorp/aws`.
    pub source: String,
    /// Lowest provider version every field was checked against.
    pub version: String,
    /// Provider block arguments the user is asked for.
    pub provider_args: Vec<String>,
    /// Writable settings, including supported optional JSON additions.
    pub provider_fields: Vec<Field>,
    /// Resource types in catalogue order.
    pub resources: Vec<Resource>,
}

impl Catalogue {
    /// The entry for a full provider type.
    pub fn get(&self, resource_type: &str) -> Option<&Resource> {
        self.resources
            .iter()
            .find(|r| r.resource_type == resource_type)
    }

    /// The types an icon can stand for, in catalogue order. More than one needs a choice.
    pub fn types_for_icon<'a>(&'a self, icon: &'a str) -> impl Iterator<Item = &'a Resource> {
        self.resources
            .iter()
            .filter(move |r| r.icons.iter().any(|i| i == icon))
    }

    /// Reads and validates a catalogue against its trimmed schema.
    ///
    /// # Errors
    /// Every problem found, one message each.
    pub fn load(catalogue: &str, schema: &str) -> Result<Self, Vec<String>> {
        let file: File = serde_json::from_str(catalogue).map_err(|e| vec![e.to_string()])?;
        let schema: SchemaFile = serde_json::from_str(schema).map_err(|e| vec![e.to_string()])?;
        let mut errors = Vec::new();
        if file.provider.version != schema.version {
            errors.push("catalogue and schema versions differ".to_owned());
        }
        if !schema.source.ends_with(&file.provider.source) {
            errors.push("catalogue and schema providers differ".to_owned());
        }

        let mut seen = BTreeSet::new();
        let mut resources = Vec::new();
        for spec in &file.resources {
            let name = &spec.resource_type;
            if !seen.insert(name.as_str()) {
                errors.push(format!("{name}: listed twice"));
            }
            let Some(block) = schema.resources.get(name) else {
                errors.push(format!("{name}: not in the schema"));
                continue;
            };
            resources.push(resource(spec, block, &file.cloud, &mut errors));
        }
        check_refs(&resources, &mut errors);
        let (provider_fields, _) = members(
            "provider",
            &file.provider.args,
            &[],
            &schema.provider,
            &mut errors,
        );

        if errors.is_empty() {
            Ok(Self {
                provider_fields,
                cloud: file.cloud,
                source: file.provider.source,
                version: file.provider.version,
                provider_args: file.provider.args.into_iter().map(|a| a.name).collect(),
                resources,
            })
        } else {
            Err(errors)
        }
    }
}

macro_rules! embedded {
    ($cloud:ident) => {
        #[doc = concat!("The embedded ", stringify!($cloud), " catalogue.")]
        pub fn $cloud() -> &'static Catalogue {
            static C: OnceLock<Catalogue> = OnceLock::new();
            C.get_or_init(|| {
                Catalogue::load(
                    include_str!(concat!(
                        "../../../resources/tofu/",
                        stringify!($cloud),
                        ".json"
                    )),
                    include_str!(concat!(
                        "../../../resources/tofu/",
                        stringify!($cloud),
                        ".schema.json"
                    )),
                )
                .unwrap_or_else(|errors| {
                    panic!(
                        "broken {} catalogue: {}",
                        stringify!($cloud),
                        errors.join("; ")
                    )
                })
            })
        }
    };
}
embedded!(aws);
embedded!(azure);
embedded!(gcp);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    cloud: String,
    provider: ProviderSpec,
    resources: Vec<ResourceSpec>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProviderSpec {
    source: String,
    version: String,
    args: Vec<ArgSpec>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ResourceSpec {
    #[serde(rename = "type")]
    resource_type: String,
    #[serde(default)]
    icons: Vec<String>,
    #[serde(default)]
    container: bool,
    #[serde(default)]
    args: Vec<ArgSpec>,
    #[serde(default)]
    blocks: Vec<BlockSpec>,
    #[serde(default)]
    one_of: Vec<OneOf>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ArgSpec {
    name: String,
    #[serde(default)]
    asked: bool,
    #[serde(default)]
    check: Option<Check>,
    #[serde(default, rename = "ref")]
    refs: Vec<String>,
    #[serde(default)]
    parent: bool,
    #[serde(default)]
    secret: Option<Secret>,
    /// Fewest list members OpenTofu documents as usable (a spec rule, `docs/OPENTOFU.md` A20).
    #[serde(default)]
    min: usize,
    /// Arguments a connection to this one sets with it (a key needs `storage_encrypted`).
    #[serde(default)]
    with: std::collections::BTreeMap<String, bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BlockSpec {
    name: String,
    #[serde(default)]
    args: Vec<ArgSpec>,
    #[serde(default)]
    blocks: Vec<BlockSpec>,
    #[serde(default)]
    one_of: Vec<OneOf>,
}

/// A rule the schema cannot express; `evidence` is the documentation that states it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OneOf {
    names: Vec<String>,
    evidence: String,
    #[serde(default)]
    exclusive: bool,
}

#[derive(Deserialize)]
struct SchemaFile {
    provider: SchemaBlock,
    source: String,
    version: String,
    resources: BTreeMap<String, SchemaBlock>,
}

#[derive(Deserialize)]
struct SchemaBlock {
    attributes: BTreeMap<String, Attribute>,
    #[serde(default)]
    blocks: BTreeMap<String, SchemaBlock>,
    #[serde(default)]
    min_items: usize,
    max_items: Option<usize>,
}

#[derive(Deserialize)]
struct Attribute {
    #[serde(rename = "type")]
    value_type: Value,
    #[serde(default)]
    required: bool,
    #[serde(default)]
    optional: bool,
    #[serde(default)]
    sensitive: bool,
    #[serde(default)]
    write_only: bool,
}

/// Arguments and blocks of one schema block: the listed ones first, in catalogue order, then
/// whatever else the provider requires.
fn members(
    path: &str,
    args: &[ArgSpec],
    blocks: &[BlockSpec],
    schema: &SchemaBlock,
    errors: &mut Vec<String>,
) -> (Vec<Field>, Vec<Block>) {
    let mut fields: Vec<Field> = Vec::new();
    for arg in args {
        let at = format!("{path}.{}", arg.name);
        let Some(attr) = schema.attributes.get(&arg.name) else {
            errors.push(format!("{at}: no such argument"));
            continue;
        };
        if !(attr.required || attr.optional) {
            errors.push(format!("{at}: read-only"));
        }
        if fields.iter().any(|f| f.name == arg.name) {
            errors.push(format!("{at}: listed twice"));
        }
        if let Some(secret) = &arg.secret {
            let write_only = schema.attributes.get(&secret.write_only);
            if !attr.sensitive || !write_only.is_some_and(|a| a.write_only) {
                errors.push(format!("{at}: not a secret with a write-only argument"));
            }
            if !schema.attributes.contains_key(&secret.version) {
                errors.push(format!("{at}: no rotation counter {}", secret.version));
            }
        }
        fields.push(field(arg, attr));
    }
    for (name, attr) in &schema.attributes {
        let extra = attr.optional
            && !attr.sensitive
            && !attr.write_only
            && crate::input::safe_key(name)
            && !name.ends_with("_wo_version");
        if (attr.required || extra) && !fields.iter().any(|f| &f.name == name) {
            let plain = ArgSpec {
                name: name.clone(),
                asked: false,
                check: None,
                refs: Vec::new(),
                parent: false,
                secret: None,
                min: 0,
                with: Default::default(),
            };
            let mut f = field(&plain, attr);
            f.extra = !attr.required;
            fields.push(f);
        }
        // Azure subnet association IDs have non-secret write-only variants.
        // Do not expose them as ordinary writable properties.
        if attr.write_only
            && !covered(args, name)
            && !(path == "azurerm_subnet"
                && matches!(
                    name.as_str(),
                    "network_security_group_id_wo" | "route_table_id_wo"
                ))
        {
            errors.push(format!(
                "{path}.{name}: write-only argument without a secret"
            ));
        }
    }

    let mut out: Vec<Block> = Vec::new();
    for spec in blocks {
        let at = format!("{path}.{}", spec.name);
        let Some(child) = schema.blocks.get(&spec.name) else {
            errors.push(format!("{at}: no such block"));
            continue;
        };
        let (fields, blocks) = members(&at, &spec.args, &spec.blocks, child, errors);
        out.push(Block {
            name: spec.name.clone(),
            required: child.min_items > 0,
            min_items: child.min_items,
            max_items: child.max_items,
            fields,
            blocks,
            one_of: choices(&at, &spec.one_of, child, errors),
        });
    }
    for (name, child) in &schema.blocks {
        if child.min_items > 0 && !out.iter().any(|b| &b.name == name) {
            let at = format!("{path}.{name}");
            let (fields, blocks) = members(&at, &[], &[], child, errors);
            out.push(Block {
                name: name.clone(),
                required: true,
                min_items: child.min_items,
                max_items: child.max_items,
                fields,
                blocks,
                one_of: Vec::new(),
            });
        }
    }
    (fields, out)
}

/// Checks either/or rules against the schema and turns them into choices.
fn choices(
    at: &str,
    rules: &[OneOf],
    schema: &SchemaBlock,
    errors: &mut Vec<String>,
) -> Vec<Choice> {
    let known = |n: &String| schema.attributes.contains_key(n) || schema.blocks.contains_key(n);
    rules
        .iter()
        .map(|rule| {
            if !rule.names.iter().all(known) || !rule.evidence.starts_with("https://") {
                errors.push(format!("{at}: bad one_of rule"));
            }
            Choice {
                names: rule.names.clone(),
                exclusive: rule.exclusive,
            }
        })
        .collect()
}

fn covered(args: &[ArgSpec], write_only: &str) -> bool {
    args.iter().any(|a| {
        a.secret
            .as_ref()
            .is_some_and(|s| s.write_only == write_only)
    })
}

fn field(arg: &ArgSpec, attr: &Attribute) -> Field {
    Field {
        name: arg.name.clone(),
        value_type: attr.value_type.clone(),
        required: attr.required,
        asked: arg.asked,
        extra: false,
        sensitive: attr.sensitive,
        check: arg.check,
        refs: arg.refs.clone(),
        parent: arg.parent,
        secret: arg.secret.clone(),
        min: arg.min,
        with: arg.with.iter().map(|(k, v)| (k.clone(), *v)).collect(),
    }
}

fn resource(
    spec: &ResourceSpec,
    schema: &SchemaBlock,
    cloud: &str,
    errors: &mut Vec<String>,
) -> Resource {
    let name = &spec.resource_type;
    let (fields, blocks) = members(name, &spec.args, &spec.blocks, schema, errors);
    for icon in &spec.icons {
        if !icon.strip_prefix(cloud).is_some_and(|r| r.starts_with(':')) {
            errors.push(format!("{name}: icon {icon} is not of this cloud"));
        }
    }
    Resource {
        resource_type: name.clone(),
        icons: spec.icons.clone(),
        container: spec.container,
        fields,
        blocks,
        one_of: choices(name, &spec.one_of, schema, errors),
        attributes: schema.attributes.keys().cloned().collect(),
        sensitive: schema
            .attributes
            .iter()
            .filter(|(_, a)| a.sensitive)
            .map(|(n, _)| n.clone())
            .collect(),
    }
}

/// Every reference must name a catalogue type and one of its attributes. An argument filled from
/// containment must refer to a container, or to a companion that itself takes the parent (a
/// subnet group).
fn check_refs(resources: &[Resource], errors: &mut Vec<String>) {
    let target = |address: &str| {
        let (t, attr) = address.split_once('.')?;
        let r = resources.iter().find(|r| r.resource_type == t)?;
        r.attributes.contains(attr).then_some(r)
    };
    for r in resources {
        let mut queue: Vec<(&[Field], &[Block])> = vec![(&r.fields, &r.blocks)];
        while let Some((fields, blocks)) = queue.pop() {
            queue.extend(blocks.iter().map(|b| (&b.fields[..], &b.blocks[..])));
            for f in fields {
                let at = format!("{}.{}", r.resource_type, f.name);
                for address in &f.refs {
                    match target(address) {
                        None => errors.push(format!("{at}: unknown reference {address}")),
                        Some(t) if f.parent && !t.container && !takes_parent(t) => {
                            errors.push(format!("{at}: parent {address} cannot hold it"));
                        }
                        Some(_) => {}
                    }
                }
                if f.parent && f.refs.is_empty() {
                    errors.push(format!("{at}: parent without a reference"));
                }
            }
        }
    }
}

/// A companion with an argument filled from containment.
fn takes_parent(r: &Resource) -> bool {
    !r.drawable() && r.fields.iter().any(|f| f.parent)
}
