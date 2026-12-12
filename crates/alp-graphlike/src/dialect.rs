//! The [`Dialect`]: everything a kind built on this engine decides for itself.
//!
//! One value per kind (`DIALECT` in `flowchart.rs`, `swimlane.rs`, `agentflow.rs`). The engine
//! reads it while parsing, validating, applying commands and planning text edits, and never
//! names a concrete kind.

use crate::model::{GraphModel, LineStyle, Marker};
use alp_core::DiagramTypeId;
use alp_mermaid_common::Diagnostic;

/// Whether a container keyword takes an id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdRule {
    /// `subgraph` with or without an id (a generated one is used when it is missing).
    Optional,
    /// An id is required: a block without one is an error.
    Required,
    /// No id: the keyword stands alone (`global`).
    None,
}

/// A keyword that opens a container block closed by `end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContainerKw {
    /// The opening keyword.
    pub keyword: &'static str,
    /// Whether it takes an id.
    pub id: IdRule,
    /// True when membership means something: the block's nodes are children of a container
    /// element. False for a pure region marker: its nodes stay at the top level, remember the
    /// region, and the serializer writes the block back around them.
    pub semantic: bool,
    /// The `ElementKind` the container has on the canvas.
    pub element_kind: &'static str,
}

/// A statement that starts with a keyword and declares a node: `connector id["Label"]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeywordNode {
    /// The leading keyword.
    pub keyword: &'static str,
    /// The `ElementKind` of the node it declares.
    pub element_kind: &'static str,
    /// The canonical shape key the node is drawn with.
    pub shape: &'static str,
}

/// Which `@{ key: value }` metadata keys a dialect knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetaPolicy {
    /// A closed list per element class; any other key gets a warning (and is still kept).
    Closed {
        /// Keys of nodes.
        node: &'static [&'static str],
        /// Keys of edges.
        edge: &'static [&'static str],
        /// Keys of containers.
        container: &'static [&'static str],
    },
    /// Any key is allowed and is written back in source order.
    Open {
        /// Keys the app acts on (documentation; they never warn either).
        acted: &'static [&'static str],
        /// Keys that get a warning because they are dangerous in JavaScript objects.
        warn: &'static [&'static str],
    },
}

/// The inline grid placement keys, accepted as node and container metadata when
/// [`Dialect::grid_inline`] is set.
pub const GRID_KEYS: &[&str] = &["row", "column", "horizontalAlign", "verticalAlign"];

/// The keys that mark an `id@{ ... }` block as belonging to an edge when the metadata policy is
/// open.
pub const EDGE_BLOCK_KEYS: &[&str] = &["animate", "animation", "curve", "step"];

/// The decisions that make a kind out of the graph-like engine.
#[derive(Debug)]
pub struct Dialect {
    /// The kind's id.
    pub id: DiagramTypeId,
    /// Header keywords, canonical first. A document keeps the one it was written with.
    pub headers: &'static [&'static str],
    /// The header written for a new document.
    pub new_header: &'static str,
    /// Headers that parse with a warning: `(header, diagnostic code, message)`. They are left
    /// out of the "expected one of" message.
    pub header_warnings: &'static [(&'static str, &'static str, &'static str)],
    /// Block keywords closed by `end`.
    pub containers: &'static [ContainerKw],
    /// Statements that declare a node with a leading keyword.
    pub keyword_nodes: &'static [KeywordNode],
    /// `(alias, canonical shape key)`. The alias is kept as written; new nodes write the alias.
    pub shape_aliases: &'static [(&'static str, &'static str)],
    /// The metadata policy.
    pub meta: MetaPolicy,
    /// Accept and edit `row`, `column`, `horizontalAlign` and `verticalAlign` as metadata of
    /// nodes and containers (Grid Layout cells).
    pub grid_inline: bool,
    /// Words that must not be generated or accepted as ids.
    pub reserved_ids: &'static [&'static str],
    /// Prefix of generated ids `(nodes, containers)`. An empty prefix means the letters
    /// `A`, `B`, ... `Z`, `A1`, ...; otherwise the prefix plus a counter (`n1`, `lane1`).
    pub id_prefix: (&'static str, &'static str),
    /// Extra semantic diagnostics, appended to the engine's own in `DiagramModel::validate`.
    pub validate_extra: Option<fn(&GraphModel) -> Vec<Diagnostic>>,
    /// The only `(line, start marker, end marker)` combinations the grammar has an operator for.
    /// `None`: every combination. A style change that lands outside the list snaps to the entry
    /// that matches the changed part, or is refused.
    pub edge_operators: Option<&'static [(LineStyle, Marker, Marker)]>,
}

impl PartialEq for Dialect {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other) || self.id == other.id
    }
}

impl Dialect {
    /// True when `word` is one of the dialect's headers.
    pub fn is_header(&self, word: &str) -> bool {
        self.headers.contains(&word)
    }

    /// The container keyword definition for `keyword`.
    pub fn container(&self, keyword: &str) -> Option<&ContainerKw> {
        self.containers.iter().find(|c| c.keyword == keyword)
    }

    /// The container keyword that produces elements of `element_kind`.
    pub fn container_of_kind(&self, element_kind: &str) -> Option<&ContainerKw> {
        self.containers
            .iter()
            .find(|c| c.element_kind == element_kind)
    }

    /// The keyword-node definition for `keyword`.
    pub fn keyword_node(&self, keyword: &str) -> Option<&KeywordNode> {
        self.keyword_nodes.iter().find(|k| k.keyword == keyword)
    }

    /// The canonical shape key for `name`: an alias is resolved, anything else is returned as is.
    pub fn resolve_alias<'a>(&self, name: &'a str) -> &'a str {
        self.shape_aliases
            .iter()
            .find(|(alias, _)| *alias == name)
            .map_or(name, |(_, canonical)| canonical)
    }

    /// The alias written for the canonical shape key `canonical`, if the dialect has one.
    pub fn alias_for(&self, canonical: &str) -> Option<&'static str> {
        self.shape_aliases
            .iter()
            .find(|(_, c)| *c == canonical)
            .map(|(alias, _)| *alias)
    }

    /// True when `key` is a metadata key the dialect knows for `class` (no warning).
    pub fn known_meta(&self, class: MetaClass, key: &str) -> bool {
        if self.grid_inline && GRID_KEYS.contains(&key) {
            return true;
        }
        match self.meta {
            MetaPolicy::Closed {
                node,
                edge,
                container,
            } => match class {
                MetaClass::Node => node.contains(&key),
                MetaClass::Edge => edge.contains(&key),
                MetaClass::Container => container.contains(&key),
            },
            MetaPolicy::Open { warn, .. } => !warn.contains(&key),
        }
    }

    /// The keys that make an `id@{ ... }` block an edge's rather than a node's.
    pub fn edge_keys(&self) -> &'static [&'static str] {
        match self.meta {
            MetaPolicy::Closed { edge, .. } => edge,
            MetaPolicy::Open { .. } => EDGE_BLOCK_KEYS,
        }
    }

    /// True when metadata keys outside every list are accepted and edited.
    pub fn open_meta(&self) -> bool {
        matches!(self.meta, MetaPolicy::Open { .. })
    }
}

/// The kind of element a metadata block belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetaClass {
    /// A node.
    Node,
    /// An edge.
    Edge,
    /// A container (subgraph, lane, flow).
    Container,
}

#[cfg(test)]
pub(crate) mod test_dialect {
    //! The dialect the unit tests run on: the Flowchart grammar.

    use super::*;

    /// Flowchart's reserved words.
    pub const RESERVED: &[&str] = &[
        "end",
        "graph",
        "flowchart",
        "flowchart-elk",
        "subgraph",
        "style",
        "class",
        "classDef",
        "click",
        "linkStyle",
        "direction",
        "default",
        "call",
        "href",
        "interpolate",
    ];

    /// The test dialect.
    pub static TEST: Dialect = Dialect {
        id: DiagramTypeId("test-graph"),
        headers: &["flowchart", "graph", "flowchart-elk"],
        new_header: "flowchart",
        header_warnings: &[(
            "flowchart-elk",
            "flowchart-elk-deprecated",
            "`flowchart-elk` is deprecated; use `flowchart` with the ELK layout in the config.",
        )],
        containers: &[ContainerKw {
            keyword: "subgraph",
            id: IdRule::Optional,
            semantic: true,
            element_kind: "subgraph",
        }],
        keyword_nodes: &[],
        shape_aliases: &[],
        meta: MetaPolicy::Closed {
            node: &[
                "shape",
                "label",
                "icon",
                "form",
                "pos",
                "h",
                "w",
                "img",
                "constraint",
            ],
            edge: &["animate", "animation", "curve", "step"],
            container: &["view"],
        },
        grid_inline: false,
        reserved_ids: RESERVED,
        id_prefix: ("", ""),
        validate_extra: None,
        edge_operators: None,
    };

    /// An agent-flow-like dialect: open metadata, a required-id container, a region marker, a
    /// keyword node, shape aliases and grid keys.
    pub static AGENT: Dialect = Dialect {
        id: DiagramTypeId("test-agent"),
        headers: &["agentflow-beta", "agentflow"],
        new_header: "agentflow-beta",
        header_warnings: &[],
        containers: &[
            ContainerKw {
                keyword: "flow",
                id: IdRule::Required,
                semantic: true,
                element_kind: "flow",
            },
            ContainerKw {
                keyword: "global",
                id: IdRule::None,
                semantic: false,
                element_kind: "global",
            },
        ],
        keyword_nodes: &[KeywordNode {
            keyword: "connector",
            element_kind: "connector",
            shape: "cyl",
        }],
        shape_aliases: &[
            ("task", "rounded"),
            ("tool", "subroutine"),
            ("input", "lean-r"),
            ("decision", "diam"),
            ("refdoc", "lin-doc"),
            ("action", "hex"),
        ],
        meta: MetaPolicy::Open {
            acted: &[
                "shape",
                "label",
                "labelType",
                "view",
                "algorithm",
                "curve",
                "animate",
            ],
            warn: &["__proto__", "constructor", "prototype"],
        },
        grid_inline: true,
        reserved_ids: &[
            "end",
            "flow",
            "global",
            "connector",
            "style",
            "class",
            "classDef",
        ],
        id_prefix: ("n", "flow"),
        validate_extra: None,
        edge_operators: None,
    };
}
