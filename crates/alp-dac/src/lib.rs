//! A bounded, managed architecture graph and JSON envelope.
//!
//! This crate does not execute code or integrate with the editor. Unsupported fields in the
//! current schema are rejected rather than silently dropped on re-save.

pub mod persistence;

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::{self, Write};

pub const MAGIC: &str = "alpana.managed-diagram";
pub const ENGINE: &str = "diagrams_python_managed";
pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_BYTES: usize = 10 * 1024 * 1024;
pub const MAX_NODES: usize = 2_000;
pub const MAX_EDGES: usize = 5_000;
pub const MAX_CLUSTERS: usize = 2_000;
pub const MAX_CLUSTER_DEPTH: usize = 32;
const MAX_ID_BYTES: usize = 256;
const MAX_TEXT_BYTES: usize = 65_536;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub magic: String,
    pub schema_version: u32,
    pub engine: String,
    pub generator_version: String,
    pub catalog_version: String,
    pub graph: Graph,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    pub id: String,
    pub revision: u64,
    pub layout_revision: u64,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub clusters: Vec<Cluster>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: String,
    pub resource: String,
    pub label: String,
    pub parent: Option<String>,
    pub geometry: Option<Geometry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub id: String,
    pub from: String,
    pub to: String,
    pub label: String,
    pub directed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cluster {
    pub id: String,
    pub label: String,
    pub parent: Option<String>,
    pub geometry: Option<Geometry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Geometry {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, PartialEq)]
pub enum OpenDocument {
    Editable(Document),
    /// Unknown future schemas are never interpreted or written by this version.
    ReadOnlyFuture {
        schema_version: u32,
        original: Vec<u8>,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("document exceeds the size limit")]
    TooLarge,
    #[error("invalid document JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("document is not valid UTF-8")]
    InvalidUtf8,
    #[error("managed document structures must be JSON objects")]
    InvalidShape,
    #[error("not a managed diagram")]
    InvalidMagic,
    #[error("unknown diagram engine")]
    UnknownEngine,
    #[error("unsupported schema version")]
    UnsupportedVersion,
    #[error("invalid graph: {0}")]
    InvalidGraph(&'static str),
}

#[derive(Deserialize)]
struct Header {
    magic: String,
    schema_version: u32,
    engine: String,
}

/// Decode the version discriminator before interpreting the body. Unknown future versions retain
/// exact original bytes and cannot be saved through [`encode`].
pub fn decode(bytes: &[u8]) -> Result<OpenDocument, Error> {
    if bytes.len() > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Error::InvalidUtf8)?;
    if !text
        .trim_start_matches([' ', '\t', '\n', '\r'])
        .starts_with('{')
    {
        return Err(Error::InvalidShape);
    }
    let header: Header = serde_json::from_slice(bytes)?;
    if header.magic != MAGIC {
        return Err(Error::InvalidMagic);
    }
    if header.engine != ENGINE {
        return Err(Error::UnknownEngine);
    }
    if header.schema_version > SCHEMA_VERSION {
        return Ok(OpenDocument::ReadOnlyFuture {
            schema_version: header.schema_version,
            original: bytes.to_vec(),
        });
    }
    if header.schema_version != SCHEMA_VERSION {
        return Err(Error::UnsupportedVersion);
    }
    // Serde's derived structs accept positional arrays as well as objects. Inspect shape before
    // typed deserialization, then deserialize the original bytes to retain duplicate-field checks.
    let value: serde_json::Value = serde_json::from_slice(bytes)?;
    validate_shapes(&value)?;
    let doc: Document = serde_json::from_slice(bytes)?;
    validate(&doc)?;
    Ok(OpenDocument::Editable(doc))
}

fn validate_shapes(value: &serde_json::Value) -> Result<(), Error> {
    let root = value.as_object().ok_or(Error::InvalidShape)?;
    let graph = root
        .get("graph")
        .and_then(serde_json::Value::as_object)
        .ok_or(Error::InvalidShape)?;
    for key in ["nodes", "edges", "clusters"] {
        let elements = graph
            .get(key)
            .and_then(serde_json::Value::as_array)
            .ok_or(Error::InvalidShape)?;
        for element in elements {
            let object = element.as_object().ok_or(Error::InvalidShape)?;
            if let Some(geometry) = object.get("geometry") {
                if !geometry.is_null() && !geometry.is_object() {
                    return Err(Error::InvalidShape);
                }
            }
        }
    }
    Ok(())
}

/// Validate and encode one complete envelope. This function does not write files.
pub fn encode(doc: &Document) -> Result<Vec<u8>, Error> {
    validate(doc)?;
    let mut output = BoundedOutput::default();
    if let Err(error) = serde_json::to_writer(&mut output, doc) {
        return if output.exceeded {
            Err(Error::TooLarge)
        } else {
            Err(Error::Json(error))
        };
    }
    Ok(output.bytes)
}

#[derive(Default)]
struct BoundedOutput {
    bytes: Vec<u8>,
    exceeded: bool,
}

impl Write for BoundedOutput {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.len() > MAX_BYTES.saturating_sub(self.bytes.len()) {
            self.exceeded = true;
            return Err(io::Error::other("document exceeds size limit"));
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn identifier(value: &str) -> bool {
    !value.is_empty() && value.len() <= MAX_ID_BYTES && !value.chars().any(char::is_control)
}

fn valid_text(value: &str) -> bool {
    value.len() <= MAX_TEXT_BYTES && !value.contains('\0')
}

fn valid_geometry(geometry: Option<Geometry>) -> bool {
    geometry.is_none_or(|g| {
        [g.x, g.y, g.width, g.height].iter().all(|v| v.is_finite())
            && g.width >= 0.0
            && g.height >= 0.0
    })
}

/// Validate all references before consumers use the graph. Counts are enforced before traversal.
pub fn validate(doc: &Document) -> Result<(), Error> {
    if doc.magic != MAGIC {
        return Err(Error::InvalidMagic);
    }
    if doc.engine != ENGINE {
        return Err(Error::UnknownEngine);
    }
    if doc.schema_version != SCHEMA_VERSION {
        return Err(Error::UnsupportedVersion);
    }
    if !identifier(&doc.generator_version) || !identifier(&doc.catalog_version) {
        return Err(Error::InvalidGraph("invalid version identifier"));
    }
    let graph = &doc.graph;
    if !identifier(&graph.id) {
        return Err(Error::InvalidGraph("invalid graph identifier"));
    }
    if graph.nodes.len() > MAX_NODES
        || graph.edges.len() > MAX_EDGES
        || graph.clusters.len() > MAX_CLUSTERS
    {
        return Err(Error::InvalidGraph("element count limit exceeded"));
    }
    let mut ids = HashSet::new();
    let mut node_ids = HashSet::new();
    let mut clusters = HashMap::new();
    for node in &graph.nodes {
        if !identifier(&node.id) || !ids.insert(node.id.as_str()) {
            return Err(Error::InvalidGraph(
                "invalid or duplicate element identifier",
            ));
        }
        if !identifier(&node.resource) || !valid_text(&node.label) || !valid_geometry(node.geometry)
        {
            return Err(Error::InvalidGraph("invalid node"));
        }
        node_ids.insert(node.id.as_str());
    }
    for cluster in &graph.clusters {
        if !identifier(&cluster.id) || !ids.insert(cluster.id.as_str()) {
            return Err(Error::InvalidGraph(
                "invalid or duplicate element identifier",
            ));
        }
        if !valid_text(&cluster.label) || !valid_geometry(cluster.geometry) {
            return Err(Error::InvalidGraph("invalid cluster"));
        }
        clusters.insert(cluster.id.as_str(), cluster.parent.as_deref());
    }
    for node in &graph.nodes {
        if node
            .parent
            .as_deref()
            .is_some_and(|id| !clusters.contains_key(id))
        {
            return Err(Error::InvalidGraph("missing node parent"));
        }
    }
    for cluster in &graph.clusters {
        let mut current = Some(cluster.id.as_str());
        let mut seen = HashSet::new();
        while let Some(id) = current {
            if !seen.insert(id) {
                return Err(Error::InvalidGraph("cluster cycle"));
            }
            if seen.len() > MAX_CLUSTER_DEPTH {
                return Err(Error::InvalidGraph("cluster depth limit exceeded"));
            }
            current = *clusters
                .get(id)
                .ok_or(Error::InvalidGraph("missing cluster parent"))?;
        }
    }
    for edge in &graph.edges {
        if !identifier(&edge.id) || !ids.insert(edge.id.as_str()) {
            return Err(Error::InvalidGraph(
                "invalid or duplicate element identifier",
            ));
        }
        if !node_ids.contains(edge.from.as_str()) || !node_ids.contains(edge.to.as_str()) {
            return Err(Error::InvalidGraph("missing edge endpoint"));
        }
        if !valid_text(&edge.label) {
            return Err(Error::InvalidGraph("invalid edge label"));
        }
    }
    Ok(())
}
