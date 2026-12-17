//! The model as infrastructure (CR-010): what OpenTofu generation may know about it.

use super::model::{Architecture, Icon};
use alp_core::{InfraEdge, InfraGraph, InfraNode};

pub fn graph(m: &Architecture, preset: Option<&str>) -> InfraGraph {
    // (source position, node)
    let mut nodes: Vec<(u32, InfraNode)> = Vec::new();
    let node = |key: &str, icon: Option<&str>, group: bool, parent: &Option<String>| InfraNode {
        key: key.to_owned(),
        icon: icon.map(str::to_owned),
        group,
        junction: false,
        parent: parent.clone(),
    };
    for g in &m.groups {
        nodes.push((g.seq, node(&g.id, g.icon.as_deref(), true, &g.parent)));
    }
    for s in &m.services {
        let icon = match &s.icon {
            Some(Icon::Code(c)) => Some(c.as_str()),
            _ => None,
        };
        nodes.push((s.seq, node(&s.id, icon, false, &s.parent)));
    }
    for j in &m.junctions {
        let mut point = node(&j.id, None, false, &j.parent);
        point.junction = true;
        nodes.push((j.seq, point));
    }
    nodes.sort_by_key(|(seq, _)| *seq);

    let junction = |id: &str| m.junctions.iter().any(|j| j.id == id);
    let mut order: Vec<usize> = (0..m.edges.len()).collect();
    order.sort_by_key(|i| m.edges[*i].seq);
    let edges = order
        .into_iter()
        .map(|i| {
            let e = &m.edges[i];
            InfraEdge {
                key: m.edge_key(i),
                from: e.lhs.id.clone(),
                to: e.rhs.id.clone(),
                indirect: e.lhs.group
                    || e.rhs.group
                    || junction(&e.lhs.id)
                    || junction(&e.rhs.id),
            }
        })
        .collect();

    InfraGraph {
        cloud: super::palette::preset_of(m, preset).map(|p| p.id.clone()),
        nodes: nodes.into_iter().map(|(_, n)| n).collect(),
        edges,
    }
}
