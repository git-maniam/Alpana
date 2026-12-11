//! The Architecture model: groups, services, junctions, edges and alignments, with the source
//! span of every statement.

use super::syntax::{AlignDir, Port};
use alp_core::model::{DiagramModel, ElementKind, ElementRef, ModelCommand, ModelError, PropValue, SerializeStyle, SpanMap};
use alp_core::{DiagramTypeId, ElementId};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::Diagnostic;
use std::any::Any;
use std::collections::HashMap;

/// CST node kinds of this diagram type.
pub mod nk {
    use alp_mermaid_common::cst::NodeKind;
    pub const HEADER: NodeKind = NodeKind(1);
    pub const GROUP: NodeKind = NodeKind(2);
    pub const SERVICE: NodeKind = NodeKind(3);
    pub const JUNCTION: NodeKind = NodeKind(4);
    pub const EDGE: NodeKind = NodeKind(5);
    pub const ALIGN: NodeKind = NodeKind(6);
    /// `title`, `accTitle`, `accDescr`: kept verbatim.
    pub const META: NodeKind = NodeKind(7);
    pub const ERROR: NodeKind = NodeKind::ERROR;
}

/// A service's icon: a pack code (`aws:arch-amazon-ec2`, `cloud`) or a text icon (`"λ"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Icon {
    Code(String),
    /// The `STRING` token as written, quotes included.
    Text(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub eid: ElementId,
    pub seq: u32,
    pub id: String,
    pub icon: Option<String>,
    pub title: Option<String>,
    pub parent: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Service {
    pub eid: ElementId,
    pub seq: u32,
    pub id: String,
    pub icon: Option<Icon>,
    pub title: Option<String>,
    pub parent: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Junction {
    pub eid: ElementId,
    pub seq: u32,
    pub id: String,
    pub parent: Option<String>,
    pub span: Span,
}

/// One end of an edge: `id{group}:P`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct End {
    pub id: String,
    pub port: Port,
    /// `{group}`: the edge leaves or enters the end's group boundary.
    pub group: bool,
    /// An arrow head at this end (`<` on the left, `>` on the right).
    pub arrow: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    pub eid: ElementId,
    pub seq: u32,
    pub lhs: End,
    pub rhs: End,
    /// `-[title]-`.
    pub title: Option<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Align {
    pub seq: u32,
    pub dir: AlignDir,
    pub members: Vec<String>,
    pub span: Span,
}

/// `title`, `accTitle` or `accDescr`, verbatim.
#[derive(Debug, Clone, PartialEq)]
pub struct Meta {
    pub seq: u32,
    pub text: String,
}

#[derive(Debug, Clone, Default)]
pub struct Architecture {
    pub meta: Vec<Meta>,
    pub groups: Vec<Group>,
    pub services: Vec<Service>,
    pub junctions: Vec<Junction>,
    pub edges: Vec<Edge>,
    pub aligns: Vec<Align>,
    pub span_map: SpanMap,
}

/// What an id names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    Group(usize),
    Service(usize),
    Junction(usize),
}

impl Architecture {
    pub fn new() -> Self {
        Self::default()
    }

    /// The declaration named `id` (groups, then services, then junctions: the order in which
    /// Mermaid registers them).
    pub fn lookup(&self, id: &str) -> Option<Named> {
        if let Some(i) = self.groups.iter().position(|g| g.id == id) {
            return Some(Named::Group(i));
        }
        if let Some(i) = self.services.iter().position(|s| s.id == id) {
            return Some(Named::Service(i));
        }
        self.junctions
            .iter()
            .position(|j| j.id == id)
            .map(Named::Junction)
    }

    /// The element id of the declaration named `id`.
    pub fn eid_of(&self, id: &str) -> Option<ElementId> {
        Some(match self.lookup(id)? {
            Named::Group(i) => self.groups[i].eid,
            Named::Service(i) => self.services[i].eid,
            Named::Junction(i) => self.junctions[i].eid,
        })
    }

    /// The parent group of the declaration named `id`.
    pub fn parent_of(&self, id: &str) -> Option<&str> {
        match self.lookup(id)? {
            Named::Group(i) => self.groups[i].parent.as_deref(),
            Named::Service(i) => self.services[i].parent.as_deref(),
            Named::Junction(i) => self.junctions[i].parent.as_deref(),
        }
    }

    /// Layout key of edge `i`: `from→to#k`, `k` counting earlier edges with the same written ends.
    pub fn edge_key(&self, i: usize) -> String {
        let e = &self.edges[i];
        let k = self.edges[..i]
            .iter()
            .filter(|o| o.lhs.id == e.lhs.id && o.rhs.id == e.rhs.id)
            .count();
        format!("{}\u{2192}{}#{}", e.lhs.id, e.rhs.id, k)
    }

    /// Element ids from 1 in source order; rebuilds the span map.
    pub fn assign_ids(&mut self) {
        // (seq, family, index)
        let mut order: Vec<(u32, u8, usize)> = Vec::new();
        order.extend(self.groups.iter().enumerate().map(|(i, x)| (x.seq, 0, i)));
        order.extend(self.services.iter().enumerate().map(|(i, x)| (x.seq, 1, i)));
        order.extend(self.junctions.iter().enumerate().map(|(i, x)| (x.seq, 2, i)));
        order.extend(self.edges.iter().enumerate().map(|(i, x)| (x.seq, 3, i)));
        order.sort_unstable();
        for (n, &(_, fam, i)) in order.iter().enumerate() {
            let id = ElementId(n as u64 + 1);
            match fam {
                0 => self.groups[i].eid = id,
                1 => self.services[i].eid = id,
                2 => self.junctions[i].eid = id,
                _ => self.edges[i].eid = id,
            }
        }
        self.rebuild_span_map();
    }

    pub fn rebuild_span_map(&mut self) {
        let mut m = HashMap::new();
        for g in &self.groups {
            m.insert(g.eid, g.span.clone());
        }
        for s in &self.services {
            m.insert(s.eid, s.span.clone());
        }
        for j in &self.junctions {
            m.insert(j.eid, j.span.clone());
        }
        for e in &self.edges {
            m.insert(e.eid, e.span.clone());
        }
        self.span_map = SpanMap { spans: m };
    }

    pub fn service_by_eid(&self, id: ElementId) -> Option<&Service> {
        self.services.iter().find(|s| s.eid == id)
    }

    pub fn group_by_eid(&self, id: ElementId) -> Option<&Group> {
        self.groups.iter().find(|g| g.eid == id)
    }

    pub fn edge_by_eid(&self, id: ElementId) -> Option<&Edge> {
        self.edges.iter().find(|e| e.eid == id)
    }
}

fn s(v: &str) -> PropValue {
    PropValue::Str(v.to_owned())
}

impl DiagramModel for Architecture {
    fn kind_id(&self) -> DiagramTypeId {
        DiagramTypeId("architecture")
    }

    fn serialize(&self, style: &SerializeStyle) -> String {
        super::serialize::serialize(self, style)
    }

    /// Editing commands arrive with the edit planner (M-HLD step 4).
    fn apply(&mut self, _cmd: &ModelCommand) -> Result<(), ModelError> {
        Err(ModelError::Unsupported)
    }

    fn elements(&self) -> Vec<ElementRef> {
        let mut out: Vec<(u32, ElementRef)> = Vec::new();
        let node = |eid, kind: &str, id: &str, label: &Option<String>, parent: &Option<String>, ord: usize, container: bool| ElementRef {
            id: eid,
            kind: ElementKind::new(kind),
            mermaid_id: Some(id.to_owned()),
            label: label.clone().unwrap_or_default(),
            parent: parent.as_deref().and_then(|p| self.eid_of(p)),
            ends: None,
            layout_key: id.to_owned(),
            ordinal: ord as u32,
            is_container: container,
        };
        for (i, g) in self.groups.iter().enumerate() {
            out.push((g.seq, node(g.eid, "group", &g.id, &g.title, &g.parent, i, true)));
        }
        for (i, x) in self.services.iter().enumerate() {
            out.push((x.seq, node(x.eid, "service", &x.id, &x.title, &x.parent, i, false)));
        }
        for (i, j) in self.junctions.iter().enumerate() {
            out.push((j.seq, node(j.eid, "junction", &j.id, &None, &j.parent, i, false)));
        }
        for (i, e) in self.edges.iter().enumerate() {
            let ends = self.eid_of(&e.lhs.id).zip(self.eid_of(&e.rhs.id));
            out.push((
                e.seq,
                ElementRef {
                    id: e.eid,
                    kind: ElementKind::new("edge"),
                    mermaid_id: None,
                    label: e.title.clone().unwrap_or_default(),
                    parent: None,
                    ends,
                    layout_key: self.edge_key(i),
                    ordinal: i as u32,
                    is_container: false,
                },
            ));
        }
        out.sort_by_key(|(seq, _)| *seq);
        out.into_iter().map(|(_, r)| r).collect()
    }

    /// Keys: `label` (the `[title]`), `icon` (code or text icon as written), `parent` (group
    /// id); edges have `label`, `from_port`, `to_port`, `from_arrow`, `to_arrow`.
    fn property(&self, id: ElementId, key: &str) -> Option<PropValue> {
        if let Some(x) = self.service_by_eid(id) {
            return match key {
                "label" => x.title.as_deref().map(s),
                "icon" => x.icon.as_ref().map(|i| match i {
                    Icon::Code(c) | Icon::Text(c) => s(c),
                }),
                "parent" => x.parent.as_deref().map(s),
                _ => None,
            };
        }
        if let Some(g) = self.group_by_eid(id) {
            return match key {
                "label" => g.title.as_deref().map(s),
                "icon" => g.icon.as_deref().map(s),
                "parent" => g.parent.as_deref().map(s),
                _ => None,
            };
        }
        if let Some(j) = self.junctions.iter().find(|j| j.eid == id) {
            return match key {
                "parent" => j.parent.as_deref().map(s),
                _ => None,
            };
        }
        let e = self.edge_by_eid(id)?;
        match key {
            "label" => e.title.as_deref().map(s),
            "from_port" => Some(s(e.lhs.port.as_str())),
            "to_port" => Some(s(e.rhs.port.as_str())),
            "from_arrow" => Some(PropValue::Bool(e.lhs.arrow)),
            "to_arrow" => Some(PropValue::Bool(e.rhs.arrow)),
            _ => None,
        }
    }

    fn diagram_property(&self, _key: &str) -> Option<PropValue> {
        None
    }

    fn validate(&self) -> Vec<Diagnostic> {
        Vec::new()
    }

    fn source_spans(&self) -> &SpanMap {
        &self.span_map
    }

    fn remap_ids(&mut self, choose: &mut dyn FnMut(&ElementRef) -> ElementId) {
        let mut map: HashMap<ElementId, ElementId> = HashMap::new();
        for r in self.elements() {
            map.insert(r.id, choose(&r));
        }
        let m = |e: &mut ElementId| *e = map.get(e).copied().unwrap_or(*e);
        self.groups.iter_mut().for_each(|x| m(&mut x.eid));
        self.services.iter_mut().for_each(|x| m(&mut x.eid));
        self.junctions.iter_mut().for_each(|x| m(&mut x.eid));
        self.edges.iter_mut().for_each(|x| m(&mut x.eid));
        self.rebuild_span_map();
    }

    fn clone_box(&self) -> Box<dyn DiagramModel> {
        Box::new(self.clone())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
