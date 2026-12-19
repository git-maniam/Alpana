//! OpenTofu data kept in the layout block (CR-010, `docs/OPENTOFU.md` §7, ADR-0029).
//!
//! The block is untrusted. Anything this build cannot read as version 1 (a newer version, another
//! shape, or more entries than the caps) is kept as [`TofuSidecar::Opaque`], written back
//! unchanged and never edited.

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The sidecar schema version this build writes.
pub const TOFU_VERSION: u32 = 1;
/// Most resource entries read from one block.
pub const MAX_TOFU_RESOURCES: usize = 2000;
/// Most links (resolved and unresolved together) read from one block.
pub const MAX_TOFU_LINKS: usize = 8000;
/// Most kept declarations read from one block.
pub const MAX_TOFU_KEPT: usize = 10_000;

/// The `tofu` member of the layout block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "Value", into = "Value")]
pub enum TofuSidecar {
    /// Data this build understands and may edit.
    V1(Box<TofuData>),
    /// Data kept verbatim and read-only.
    Opaque(Value),
}

impl From<Value> for TofuSidecar {
    fn from(value: Value) -> Self {
        let current = value.get("version").and_then(Value::as_u64) == Some(u64::from(TOFU_VERSION));
        if current {
            if let Ok(data) = TofuData::deserialize(&value) {
                if data.within_caps() {
                    return Self::V1(Box::new(data));
                }
            }
        }
        Self::Opaque(value)
    }
}

impl From<TofuSidecar> for Value {
    fn from(t: TofuSidecar) -> Self {
        match t {
            // Plain data with string keys: serialising cannot fail.
            TofuSidecar::V1(d) => serde_json::to_value(d).unwrap_or(Value::Null),
            TofuSidecar::Opaque(v) => v,
        }
    }
}

impl TofuSidecar {
    /// The data in the order it is written: resources and links in model key order (`keys`),
    /// variables by name, so the output does not depend on the order they were set in.
    #[must_use]
    pub fn ordered(&self, keys: Option<&[String]>) -> Self {
        let Self::V1(d) = self else {
            return self.clone();
        };
        let mut d = d.clone();
        let rank: std::collections::HashMap<&str, usize> = keys
            .unwrap_or_default()
            .iter()
            .enumerate()
            .map(|(i, k)| (k.as_str(), i))
            .collect();
        let at = |k: &String| {
            (
                rank.get(k.as_str()).copied().unwrap_or(usize::MAX),
                k.clone(),
            )
        };
        d.resources.sort_by(|a, _, b, _| at(a).cmp(&at(b)));
        d.links.sort_by(|a, _, b, _| at(a).cmp(&at(b)));
        d.variables.sort_keys();
        Self::V1(d)
    }

    /// The data after layout keys changed. `key` maps an old layout key of a model element to its
    /// new one, or `None` when the element is gone. Opaque data is returned unchanged.
    #[must_use]
    pub fn remapped(&self, key: impl Fn(&str) -> Option<String>) -> Option<Self> {
        match self {
            Self::Opaque(v) => Some(Self::Opaque(v.clone())),
            Self::V1(d) => d.remapped(key).into_sidecar(),
        }
    }
}

/// Version 1 of the OpenTofu data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TofuData {
    /// Schema version, always [`TOFU_VERSION`].
    pub version: u32,
    /// Active cloud (preset id), stored with the first write.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud: Option<String>,
    /// "Strictly align with OpenTofu".
    #[serde(default)]
    pub strict: bool,
    /// Provider block fields.
    #[serde(default)]
    pub provider: IndexMap<String, TofuValue>,
    /// Variables by name.
    #[serde(default)]
    pub variables: IndexMap<String, TofuVariable>,
    /// Resources by layout key.
    #[serde(default)]
    pub resources: IndexMap<String, TofuResource>,
    /// Relations by edge layout key.
    #[serde(default)]
    pub links: IndexMap<String, TofuLink>,
    /// Relations that could not be tied to one edge; they generate nothing.
    #[serde(default)]
    pub unresolved_links: Vec<TofuLink>,
    /// Declarations kept verbatim.
    #[serde(default)]
    pub kept: Vec<TofuKept>,
    /// Files the user added beside the five (`terraform.tfvars`, `extra.tofu`), kept as written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<TofuFile>,
    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A file the user added to the OpenTofu draft.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TofuFile {
    /// Base name, e.g. `terraform.tfvars`; see [`TofuFile::valid_name`].
    pub name: String,
    /// Exact UTF-8 text.
    pub text: String,
}

impl TofuFile {
    /// Extensions a file may have. `.tofu` and `.tf` hold declarations; `.tfvars` and
    /// `.tfvars.json` hold variable values.
    pub const EXTENSIONS: [&'static str; 4] = [".tofu", ".tf", ".tfvars", ".tfvars.json"];

    /// Whether `name` is a plain file name with a known extension, not one of the five.
    #[must_use]
    pub fn valid_name(name: &str) -> bool {
        let stem = Self::EXTENSIONS.iter().find_map(|e| name.strip_suffix(e));
        stem.is_some_and(|s| {
            !s.is_empty()
                && name.len() <= 64
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
                && !name.starts_with('.')
                && !name.contains("..")
        })
    }

    /// Whether the file holds declarations that join the diagram's text.
    #[must_use]
    pub fn is_declarations(name: &str) -> bool {
        name.ends_with(".tofu") || name.ends_with(".tf")
    }
}

impl Default for TofuData {
    fn default() -> Self {
        Self {
            version: TOFU_VERSION,
            cloud: None,
            strict: false,
            provider: IndexMap::new(),
            variables: IndexMap::new(),
            resources: IndexMap::new(),
            links: IndexMap::new(),
            unresolved_links: Vec::new(),
            kept: Vec::new(),
            files: Vec::new(),
            extra: Map::new(),
        }
    }
}

impl TofuData {
    /// True when there is nothing worth saving. The cloud alone does not count.
    pub fn is_default(&self) -> bool {
        !self.strict
            && self.provider.is_empty()
            && self.variables.is_empty()
            && self.resources.is_empty()
            && self.links.is_empty()
            && self.unresolved_links.is_empty()
            && self.kept.is_empty()
            && self.extra.is_empty()
    }

    /// The sidecar value for this data: `None` when it is all defaults.
    pub fn into_sidecar(self) -> Option<TofuSidecar> {
        (!self.is_default()).then(|| TofuSidecar::V1(Box::new(self)))
    }

    fn within_caps(&self) -> bool {
        self.resources.len() <= MAX_TOFU_RESOURCES
            && self.links.len() + self.unresolved_links.len() <= MAX_TOFU_LINKS
            && self.kept.len() <= MAX_TOFU_KEPT
    }

    fn remapped(&self, key: impl Fn(&str) -> Option<String>) -> Self {
        let mut out = self.clone();
        out.resources = self
            .resources
            .iter()
            .filter_map(|(k, r)| Some((key(k)?, r.clone())))
            .collect();
        out.links = self
            .links
            .iter()
            .filter_map(|(k, l)| {
                let mut link = l.clone();
                link.source = key(&l.source)?;
                link.target = key(&l.target)?;
                Some((key(k)?, link))
            })
            .collect();
        for l in &mut out.unresolved_links {
            for end in [&mut l.source, &mut l.target] {
                if let Some(new) = key(end) {
                    *end = new;
                }
            }
        }
        for k in &mut out.kept {
            k.group = k.group.as_deref().and_then(&key);
        }
        out
    }
}

/// A typed argument value. Inspector strings are never read as expressions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TofuValue {
    /// A literal string.
    String {
        /// The text.
        value: String,
    },
    /// A boolean.
    Bool {
        /// The value.
        value: bool,
    },
    /// A number as decimal text.
    Number {
        /// The digits.
        value: String,
    },
    /// A list or tuple.
    List {
        /// The members.
        value: Vec<TofuValue>,
    },
    /// An object or map.
    Object {
        /// The members in order.
        value: IndexMap<String, TofuValue>,
    },
    /// An explicit `null`.
    Null,
    /// `var.<name>`.
    Var {
        /// Variable name.
        name: String,
    },
    /// A reference such as `aws_vpc.main.id`.
    Ref {
        /// Resource or data address.
        address: String,
        /// Attribute path after the address.
        path: String,
    },
}

/// A nested block.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TofuBlock {
    /// Block type.
    #[serde(rename = "type")]
    pub block_type: String,
    /// Block labels.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// Arguments in order.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub args: IndexMap<String, TofuValue>,
    /// Child blocks in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<TofuBlock>,
    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One resource declaration tied to a canvas element.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TofuResource {
    /// Full provider resource type.
    #[serde(rename = "type")]
    pub resource_type: String,
    /// HCL name, independent of the Mermaid id.
    pub name: String,
    /// Arguments in order.
    #[serde(default)]
    pub args: IndexMap<String, TofuValue>,
    /// Nested blocks in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<TofuBlock>,
    /// Arguments of the companions this resource brings along (its subnet group), by type.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub companions: IndexMap<String, IndexMap<String, TofuValue>>,
    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A typed relation along an edge.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TofuLink {
    /// Relation id (`network`, `iam`, ...).
    pub relation: String,
    /// Layout key of the initiator.
    pub source: String,
    /// Layout key of the destination.
    pub target: String,
    /// Arguments in order.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub args: IndexMap<String, TofuValue>,
    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A variable without a default.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TofuVariable {
    /// Type expression, such as `string`.
    #[serde(rename = "type")]
    pub variable_type: String,
    /// Never stored in state or plan.
    #[serde(default)]
    pub ephemeral: bool,
    /// Hidden in output.
    #[serde(default)]
    pub sensitive: bool,
    /// Description.
    #[serde(default)]
    pub description: String,
    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One declaration kept verbatim.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TofuKept {
    /// Exact UTF-8 text.
    pub text: String,
    /// Position in the original source.
    pub order: u32,
    /// Destination file section (`versions`, `providers`, `variables`, `main`, `outputs`).
    pub section: String,
    /// Declared address, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Layout key of the canvas node that stands for a kept declaration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
