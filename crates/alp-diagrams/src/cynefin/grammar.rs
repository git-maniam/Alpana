//! Statements of a Cynefin diagram: domains with items, and transitions between domains.

use crate::linedoc::ui::{as_text, field, item, palette, section, unquote};
use crate::linedoc::{Entry, Grammar, LineItem, LineModel, LineParse};
use alp_core::layout::{ElementBehaviour, Geometry, LayoutOptions, SceneContext};
use alp_core::model::{ModelCommand, PropValue};
use alp_core::schema::{FieldType, InspectorSchema, Palette};
use alp_core::{EditingParadigm, ElementId, GalleryCategory, Since, SyntaxStatus};
use alp_mermaid_common::KindDefaults;
use alp_render::Scene;
use kurbo::{Point, Rect};

/// Element kinds.
pub(super) mod nk {
    /// `title`.
    pub const TITLE: &str = "title";
    /// A domain keyword line.
    pub const DOMAIN: &str = "domain";
    /// A quoted item under a domain.
    pub const ITEM: &str = "item";
    /// `a --> b : "label"`.
    pub const TRANSITION: &str = "transition";
}

/// The five domains, as Mermaid spells them.
pub(crate) const DOMAINS: [&str; 5] = ["complex", "complicated", "chaotic", "clear", "confusion"];

/// A statement of a Cynefin diagram.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CynItem {
    /// `cynefin-beta`.
    Header(String),
    /// `title text` (as written).
    Title(String),
    /// A domain keyword.
    Domain(String),
    /// `"text"`.
    Item(String),
    /// `from --> to : "label"`.
    Transition {
        /// Source domain.
        from: String,
        /// Target domain.
        to: String,
        /// Label (without quotes).
        label: Option<String>,
    },
}

impl LineItem for CynItem {
    fn kind(&self) -> &'static str {
        match self {
            CynItem::Header(_) => "header",
            CynItem::Title(_) => nk::TITLE,
            CynItem::Domain(_) => nk::DOMAIN,
            CynItem::Item(_) => nk::ITEM,
            CynItem::Transition { .. } => nk::TRANSITION,
        }
    }
    fn is_header(&self) -> bool {
        matches!(self, CynItem::Header(_))
    }
    fn label(&self) -> String {
        match self {
            CynItem::Title(t) => unquote(t).to_owned(),
            CynItem::Domain(d) | CynItem::Item(d) => d.clone(),
            CynItem::Transition { from, to, label } => label.clone().unwrap_or_else(|| format!("{from} → {to}")),
            CynItem::Header(_) => String::new(),
        }
    }
    fn mermaid_id(&self) -> Option<String> {
        match self {
            CynItem::Domain(d) => Some(d.clone()),
            _ => None,
        }
    }
    fn ends(&self) -> Option<(String, String)> {
        match self {
            CynItem::Transition { from, to, .. } => Some((from.clone(), to.clone())),
            _ => None,
        }
    }
    fn get(&self, key: &str) -> Option<PropValue> {
        match (self, key) {
            (CynItem::Title(_) | CynItem::Item(_), "label") => Some(PropValue::Str(self.label())),
            (CynItem::Transition { label, .. }, "label") => Some(PropValue::Str(label.clone().unwrap_or_default())),
            _ => None,
        }
    }
    fn set(&mut self, key: &str, v: &PropValue) -> Result<(), String> {
        let text = as_text(v).unwrap_or_default().trim().to_owned();
        match (self, key) {
            (CynItem::Title(t), "label") => {
                if text.is_empty() || text.contains('\n') {
                    return Err("a title needs one line of text".to_owned());
                }
                *t = text;
                Ok(())
            }
            (CynItem::Item(t), "label") => {
                if text.is_empty() || text.contains(['"', '\n']) {
                    return Err("an item needs text without quotes".to_owned());
                }
                *t = text;
                Ok(())
            }
            (CynItem::Transition { label, .. }, "label") => {
                if text.contains(['"', '\n']) {
                    return Err("a label cannot contain quotes".to_owned());
                }
                *label = (!text.is_empty()).then_some(text);
                Ok(())
            }
            _ => Err("this property does not apply here".to_owned()),
        }
    }
    fn format(&self) -> String {
        match self {
            CynItem::Header(h) => h.clone(),
            CynItem::Title(t) => format!("title {t}"),
            CynItem::Domain(d) => d.clone(),
            CynItem::Item(t) => format!("\"{t}\""),
            CynItem::Transition { from, to, label } => match label {
                Some(l) => format!("{from} --> {to} : \"{l}\""),
                None => format!("{from} --> {to}"),
            },
        }
    }
}

/// The Cynefin grammar.
pub(crate) struct Cynefin;

fn parse_statement(line: &str) -> Result<CynItem, String> {
    if let Some(t) = line.strip_prefix("title") {
        if t.is_empty() || t.starts_with(char::is_whitespace) {
            return Ok(CynItem::Title(t.trim().to_owned()));
        }
    }
    if DOMAINS.contains(&line) {
        return Ok(CynItem::Domain(line.to_owned()));
    }
    if let Some(q) = line.strip_prefix('"') {
        let inner = q.strip_suffix('"').ok_or("An item is written in double quotes.")?;
        if inner.contains('"') {
            return Err("An item cannot contain a double quote.".to_owned());
        }
        return Ok(CynItem::Item(inner.to_owned()));
    }
    if let Some((from, rest)) = line.split_once("-->") {
        let (to, label) = match rest.split_once(':') {
            Some((to, l)) => {
                let l = l.trim();
                let inner = l
                    .strip_prefix('"')
                    .and_then(|x| x.strip_suffix('"'))
                    .ok_or("A transition label is written in double quotes.")?;
                (to.trim(), Some(inner.to_owned()))
            }
            None => (rest.trim(), None),
        };
        let from = from.trim();
        if DOMAINS.contains(&from) && DOMAINS.contains(&to) {
            return Ok(CynItem::Transition { from: from.to_owned(), to: to.to_owned(), label });
        }
        return Err("A transition goes between two domains.".to_owned());
    }
    Err("Expected a domain name, a quoted item or a transition.".to_owned())
}

impl Grammar for Cynefin {
    type Item = CynItem;

    fn id() -> &'static str {
        "cynefin"
    }

    fn display_name() -> &'static str {
        "Cynefin"
    }

    fn category() -> GalleryCategory {
        GalleryCategory::ThinkingAndStrategy
    }

    fn status() -> SyntaxStatus {
        SyntaxStatus::Beta
    }

    fn paradigm() -> EditingParadigm {
        EditingParadigm::DataChart
    }

    fn header_keywords() -> &'static [&'static str] {
        &["cynefin-beta"]
    }

    fn synonyms() -> &'static [&'static str] {
        &["complexity", "sense making", "domains"]
    }

    fn defaults() -> KindDefaults {
        KindDefaults {
            config_key: "cynefin",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }

    fn since() -> Since {
        Since::new(11, 16, 0)
    }

    fn docs_url() -> &'static str {
        "https://mermaid.js.org/syntax/cynefin.html"
    }

    fn gallery_art(dark: bool) -> Option<Scene> {
        Some(super::illustration(dark))
    }

    fn templates() -> &'static [alp_core::kind::Template] {
        &[
            alp_core::kind::Template {
                name: "Incident response",
                source: "cynefin-beta\n    title Incident Response\n    complex\n        \"Investigate root cause\"\n    complicated\n        \"Analyze performance data\"\n    clear\n        \"Restart service\"\n    chaotic\n        \"Page on-call immediately\"\n    confusion\n        \"Unknown failure mode\"\n",
            },
            alp_core::kind::Template {
                name: "Blank Cynefin",
                source: "cynefin-beta\n    complex\n    complicated\n    clear\n    chaotic\n",
            },
        ]
    }

    fn palette() -> Palette {
        let mut domains: Vec<_> = DOMAINS
            .iter()
            .map(|d| item(&format!("domain:{d}"), d, &["domain", "region"], d, nk::DOMAIN, vec![("name", PropValue::Str((*d).to_owned()))]))
            .collect();
        domains.push(item("transition", "Transition", &["arrow", "shift"], "complex --> complicated : \"label\"", nk::TRANSITION, vec![]));
        palette(vec![
            ("Domains", domains),
            (
                "Content",
                vec![
                    item("item", "Item", &["note", "card", "case"], "\"Item\"", nk::ITEM, vec![]),
                    item("title", "Title", &["heading"], "title Cynefin", nk::TITLE, vec![("label", PropValue::Str("Cynefin".to_owned()))]),
                ],
            ),
        ])
    }

    fn inspector() -> InspectorSchema {
        InspectorSchema {
            sections: vec![
                section("Item", &[nk::ITEM], vec![field("label", "Text", FieldType::Text)]),
                section("Transition", &[nk::TRANSITION], vec![field("label", "Label", FieldType::Text)]),
                section("Title", &[nk::TITLE], vec![field("label", "Text", FieldType::Text)]),
            ],
        }
    }

    fn parse_header(line: &str) -> Option<CynItem> {
        Self::header_keywords()
            .contains(&line)
            .then(|| CynItem::Header(line.to_owned()))
    }

    fn empty_header() -> CynItem {
        CynItem::Header("cynefin-beta".to_owned())
    }

    fn parse_line(line: &str, _depth: usize, _prev: &[Entry<CynItem>]) -> LineParse<CynItem> {
        match parse_statement(line) {
            Ok(i) => LineParse::Item(i),
            Err(e) => LineParse::Error(e),
        }
    }

    fn normalize_depth(item: &CynItem, _raw: usize, prev: &[Entry<CynItem>]) -> usize {
        // An item sits under the domain above it.
        match item {
            CynItem::Item(_) if prev.iter().any(|e| matches!(e.item, CynItem::Domain(_))) => 1,
            _ => 0,
        }
    }

    fn build(
        kind: &str,
        props: &[(String, PropValue)],
        doc: &LineModel<Self>,
        parent: Option<usize>,
    ) -> Result<(CynItem, usize), String> {
        let have: Vec<String> = doc
            .statements()
            .filter_map(|e| match &e.item {
                CynItem::Domain(d) => Some(d.clone()),
                _ => None,
            })
            .collect();
        let (mut it, depth) = match kind {
            nk::DOMAIN => {
                let want = props.iter().find(|(k, _)| k == "name").and_then(|(_, v)| as_text(v));
                let name = want
                    .filter(|n| DOMAINS.contains(&n.as_str()))
                    .or_else(|| DOMAINS.iter().find(|d| !have.iter().any(|h| h == *d)).map(|d| (*d).to_owned()))
                    .ok_or("all five domains are already there")?;
                if have.contains(&name) {
                    return Err(format!("`{name}` is already there"));
                }
                (CynItem::Domain(name), 0)
            }
            nk::ITEM => {
                parent
                    .filter(|p| matches!(doc.entries[*p].item, CynItem::Domain(_)))
                    .ok_or("drop the item onto a domain")?;
                (CynItem::Item("Item".to_owned()), 1)
            }
            nk::TITLE => {
                if doc.statements().any(|e| matches!(e.item, CynItem::Title(_))) {
                    return Err("this diagram already has a title".to_owned());
                }
                (CynItem::Title("Cynefin".to_owned()), 0)
            }
            nk::TRANSITION => {
                let a = have.first().ok_or("add two domains first")?.clone();
                let b = have.get(1).ok_or("add two domains first")?.clone();
                (CynItem::Transition { from: a, to: b, label: None }, 0)
            }
            _ => return Err("unknown element".to_owned()),
        };
        for (k, v) in props {
            if k != "name" {
                it.set(k, v)?;
            }
        }
        Ok((it, depth))
    }

    fn connect(
        doc: &LineModel<Self>,
        from: (usize, Option<usize>),
        to: (usize, Option<usize>),
        props: &[(String, PropValue)],
    ) -> Result<(CynItem, usize), String> {
        let name = |i: usize| match &doc.entries[i].item {
            CynItem::Domain(d) => Some(d.clone()),
            _ => None,
        };
        let (a, b) = (name(from.0).ok_or("start from a domain")?, name(to.0).ok_or("end on a domain")?);
        if a == b {
            return Err("a transition needs two different domains".to_owned());
        }
        let mut it = CynItem::Transition { from: a, to: b, label: None };
        for (k, v) in props {
            it.set(k, v)?;
        }
        Ok((it, 0))
    }

    fn insert_index(doc: &LineModel<Self>, item: &CynItem, parent: Option<usize>) -> usize {
        match item {
            CynItem::Title(_) => 1,
            CynItem::Item(_) => parent.map_or(doc.entries.len(), |p| doc.subtree_end(p)),
            CynItem::Domain(_) => doc
                .entries
                .iter()
                .rposition(|e| !matches!(e.item, CynItem::Transition { .. }))
                .map_or(1, |i| i + 1),
            _ => doc.entries.len(),
        }
    }

    fn normalize(doc: &mut LineModel<Self>) {
        // A transition whose domain was removed goes with it.
        let have: Vec<String> = doc
            .statements()
            .filter_map(|e| match &e.item {
                CynItem::Domain(d) => Some(d.clone()),
                _ => None,
            })
            .collect();
        doc.entries.retain(|e| match &e.item {
            CynItem::Transition { from, to, .. } => have.contains(from) && have.contains(to),
            _ => true,
        });
    }

    fn check(doc: &LineModel<Self>) -> Result<(), String> {
        for (i, e) in doc.entries.iter().enumerate().skip(1) {
            if matches!(e.item, CynItem::Item(_)) {
                let ok = doc.parent_of(i).is_some_and(|p| matches!(doc.entries[p].item, CynItem::Domain(_)));
                if !ok {
                    return Err("an item belongs under a domain".to_owned());
                }
            }
        }
        Ok(())
    }

    fn auto_layout(doc: &LineModel<Self>, opts: &LayoutOptions<'_>) -> Geometry {
        super::scene::layout(doc, opts)
    }

    fn build_scene(doc: &LineModel<Self>, geo: &Geometry, cx: &SceneContext<'_>) -> Scene {
        super::scene::build_scene(doc, geo, cx)
    }

    fn element_behaviour(doc: &LineModel<Self>, id: ElementId) -> ElementBehaviour {
        use alp_core::layout::{DragAxis, ResizeEdges};
        let item = doc.entry(id).is_some_and(|e| matches!(e.item, CynItem::Item(_)));
        ElementBehaviour {
            drag: if item { DragAxis::Free } else { DragAxis::Locked },
            resize: ResizeEdges::NONE,
        }
    }

    fn placement_command(
        doc: &LineModel<Self>,
        geometry: &Geometry,
        moved: &[(ElementId, Rect)],
    ) -> Option<ModelCommand> {
        let &(id, rect) = moved.first()?;
        let i = doc.index_of(id)?;
        if !matches!(doc.entries[i].item, CynItem::Item(_)) {
            return None;
        }
        let c = rect.center();
        let target = super::scene::domain_at(doc, geometry, c)?;
        let cur = doc.parent_of(i).map(|p| doc.entries[p].id);
        (Some(target) != cur).then(|| ModelCommand::Reparent {
            ids: vec![id],
            parent: Some(target),
        })
    }

    fn slot_command(
        doc: &LineModel<Self>,
        geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
    ) -> Option<ModelCommand> {
        let ModelCommand::AddElement { kind, id_hint, props, .. } = cmd else { return None };
        if kind.0 != nk::ITEM {
            return None;
        }
        let target = super::scene::domain_at(doc, geometry, at)?;
        Some(ModelCommand::AddElement {
            kind: kind.clone(),
            id_hint: id_hint.clone(),
            props: props.clone(),
            parent: Some(target),
        })
    }
}
