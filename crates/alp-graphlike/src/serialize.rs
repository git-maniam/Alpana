//! Canonical serializer (spec §10.2): the same model always gives the same text.
//!
//! Layout of the output, per scope (top level, then each subgraph body):
//! `direction`, declarations of the nodes that need one, nested subgraphs, edges written in that
//! scope (each edge on its own line, `from op to`), then `@{ }` metadata of edges. After the
//! last scope: `classDef`, `class`, `style`, `linkStyle`, `click`, then verbatim passthrough
//! statements. `accTitle`/`accDescr` come right after the header.
//!
//! The formatting helpers are `pub(super)` so the edit planner writes new statements with the
//! same code.

use super::dialect::{Dialect, IdRule};
use super::model::{
    ClickAction, Edge, GraphModel, Label, LineStyle, LinkTarget, Marker, MetaValue, Node, Subgraph,
};
use super::shapes;
use alp_core::model::SerializeStyle;
use indexmap::IndexMap;
use std::collections::HashSet;
use std::fmt::Write as _;

/// Canonical Mermaid for the body (header line first, trailing newline).
pub fn serialize(f: &GraphModel, style: &SerializeStyle) -> String {
    let mut w = Writer {
        f,
        style,
        out: String::new(),
        edge_endpoints: edge_endpoint_set(f),
    };
    w.header();
    w.scope(None, 1);
    w.tail();
    w.out
}

/// Ids that appear as an edge end (such nodes need no declaration of their own).
fn edge_endpoint_set(f: &GraphModel) -> HashSet<&str> {
    let mut s = HashSet::new();
    for e in &f.edges {
        s.insert(e.from.as_str());
        s.insert(e.to.as_str());
    }
    s
}

struct Writer<'a> {
    f: &'a GraphModel,
    style: &'a SerializeStyle,
    out: String,
    edge_endpoints: HashSet<&'a str>,
}

impl Writer<'_> {
    fn line(&mut self, level: usize, text: &str) {
        for _ in 0..level * self.style.indent {
            self.out.push(' ');
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn header(&mut self) {
        let mut h = self.f.header.to_string();
        if let Some(d) = self.f.direction {
            h.push(' ');
            h.push_str(d.as_str());
        }
        self.line(0, &h);
        if let Some(a) = &self.f.acc_title {
            self.line(1, &format!("accTitle: {}", a.text.trim()));
        }
        if let Some(a) = &self.f.acc_descr {
            if a.text.contains('\n') {
                self.line(1, "accDescr {");
                for l in a.text.lines() {
                    self.line(2, l.trim());
                }
                self.line(1, "}");
            } else {
                self.line(1, &format!("accDescr: {}", a.text.trim()));
            }
        }
    }

    /// One scope: `None` is the top level, `Some(name)` a subgraph body.
    fn scope(&mut self, parent: Option<&str>, level: usize) {
        let f = self.f;
        for s in f
            .subgraphs
            .iter()
            .filter(|s| !s.semantic && s.parent.as_deref() == parent)
        {
            self.region(s, level);
        }
        for n in f
            .nodes
            .values()
            .filter(|n| n.parent.as_deref() == parent && n.region.is_none())
        {
            if self.needs_declaration(n) {
                let text = node_decl(n, self.style, f.dialect);
                self.line(level, &text);
            }
        }
        for s in f
            .subgraphs
            .iter()
            .filter(|s| s.semantic && s.parent.as_deref() == parent)
        {
            self.subgraph(s, level);
        }
        for e in f.edges.iter().filter(|e| e.scope.as_deref() == parent) {
            let text = edge_line(e);
            self.line(level, &text);
        }
        for e in f.edges.iter().filter(|e| e.scope.as_deref() == parent) {
            if let (Some(id), false) = (&e.name, e.meta.is_empty()) {
                let text = format!("{id}@{}", meta_block(&e.meta));
                self.line(level, &text);
            }
        }
    }

    fn needs_declaration(&self, n: &Node) -> bool {
        n.label.is_some()
            || n.shape != shapes::DEFAULT_SHAPE
            || !n.meta.is_empty()
            || !n.classes.is_empty()
            || n.parent.is_some()
            || n.keyword.is_some()
            || !self.edge_endpoints.contains(n.name.as_str())
    }

    /// A region block (`global`): its keyword, the nodes declared in it, `end`.
    fn region(&mut self, s: &Subgraph, level: usize) {
        let f = self.f;
        self.line(level, s.keyword);
        for n in f
            .nodes
            .values()
            .filter(|n| n.region.as_deref() == Some(s.name.as_str()))
        {
            let text = node_decl(n, self.style, f.dialect);
            self.line(level + 1, &text);
        }
        self.line(level, "end");
    }

    fn subgraph(&mut self, s: &Subgraph, level: usize) {
        self.line(level, &subgraph_header(s, self.f.dialect));
        if let Some(d) = s.direction {
            self.line(level + 1, &format!("direction {}", d.as_str()));
        }
        self.scope(Some(&s.name), level + 1);
        self.line(level, "end");
        if !s.meta.is_empty() {
            self.line(level, &format!("{}@{}", s.name, meta_block(&s.meta)));
        }
    }

    fn tail(&mut self) {
        let f = self.f;
        for c in &f.class_defs {
            self.line(1, &format!("classDef {} {}", c.names.join(","), c.css));
        }
        // Extra classes beyond the first `:::` one are written as `class` statements.
        for n in f.nodes.values() {
            for c in n.classes.iter().skip(1) {
                self.line(1, &format!("class {} {}", n.name, c));
            }
        }
        for a in &f.class_assigns {
            self.line(1, &format!("class {} {}", a.targets.join(","), a.class));
        }
        for s in &f.styles {
            self.line(1, &format!("style {} {}", s.target, s.css));
        }
        for l in &f.link_styles {
            let target = match &l.target {
                LinkTarget::Default => "default".to_string(),
                LinkTarget::Indices(ix) => ix
                    .iter()
                    .map(usize::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
            };
            let mut t = format!("linkStyle {target}");
            if let Some(i) = &l.interpolate {
                let _ = write!(t, " interpolate {i}");
            }
            if !l.css.is_empty() {
                let _ = write!(t, " {}", l.css);
            }
            self.line(1, &t);
        }
        for c in &f.clicks {
            self.line(1, &click_line(c));
        }
        for p in &f.passthrough {
            self.line(1, p.text.trim());
        }
    }
}

// ---- formatting helpers (shared with the edit planner) ---------------------------------------

/// How an empty label is written. Mermaid 12.3 rejects `""` (a parse error), and `" "` renders
/// an empty label rather than the id; the parser reads blank quoted text back as empty.
pub(super) const EMPTY_LABEL: &str = "\" \"";

/// True when `text` cannot be written bare inside shape delimiters or pipes.
pub(super) fn needs_quotes(text: &str) -> bool {
    text.is_empty()
        || text != text.trim()
        || text == "end"
        || text.contains(['"', '(', ')', '[', ']', '{', '}', '|', ';', '\n', '\r', '`'])
        || text.contains("%%")
        || text.contains(":::")
        || text.starts_with(['/', '\\'])
        || text.ends_with(['/', '\\'])
}

/// A label as written between shape delimiters or pipes (quoted only when required). A label
/// read from source keeps its written form.
pub(super) fn fmt_label(l: &Label, in_pipes: bool) -> String {
    if !l.raw.is_empty() {
        let raw = l.raw.trim();
        let ok = !raw.is_empty() && !(in_pipes && raw.contains('|') && !raw.starts_with('"'));
        if ok {
            return raw.to_string();
        }
    }
    quote_if_needed(&l.text, l.markdown)
}

/// Quote `text` when required (always for markdown).
pub(super) fn quote_if_needed(text: &str, markdown: bool) -> String {
    if text.is_empty() {
        return EMPTY_LABEL.to_string();
    }
    if markdown {
        return format!("\"`{}`\"", text.replace('"', "#quot;"));
    }
    if needs_quotes(text) {
        format!("\"{}\"", text.replace('"', "#quot;"))
    } else {
        text.to_string()
    }
}

/// `"text"` with embedded quotes encoded.
pub(super) fn quote_always(text: &str) -> String {
    if text.is_empty() {
        return EMPTY_LABEL.to_string();
    }
    format!("\"{}\"", text.replace('"', "#quot;"))
}

pub(super) fn meta_value(v: &MetaValue) -> String {
    if v.quoted {
        format!("\"{}\"", v.text.replace('"', "#quot;"))
    } else {
        v.text.clone()
    }
}

/// `{ key: value, … }`.
pub(super) fn meta_block(meta: &IndexMap<String, MetaValue>) -> String {
    let items: Vec<String> = meta
        .iter()
        .map(|(k, v)| format!("{k}: {}", meta_value(v)))
        .collect();
    format!("{{ {} }}", items.join(", "))
}

/// A node declaration: `id`, `id[label]`, `id@{ … }`, with a `:::class` suffix.
pub(super) fn node_decl(n: &Node, style: &SerializeStyle, d: &Dialect) -> String {
    let shape = shapes::canonical_key(&n.shape).unwrap_or(n.shape.as_str());
    let keyword = n.keyword.and_then(|k| d.keyword_node(k));
    // The shape a keyword implies is not written.
    let default_shape = keyword.map_or(shapes::DEFAULT_SHAPE, |k| k.shape);
    let classic = if style.prefer_classic_shapes && n.meta.is_empty() && keyword.is_none() {
        shapes::classic_for(shape)
    } else {
        None
    };
    let mut out = match keyword {
        Some(k) => format!("{} {}", k.keyword, n.name),
        None => n.name.clone(),
    };
    if shape == default_shape && n.label.is_none() && n.meta.is_empty() {
        // bare id
    } else if let Some((open, close)) = classic {
        let text = n
            .label
            .as_ref()
            .map_or_else(|| quote_if_needed(&n.name, false), |l| fmt_label(l, false));
        let _ = write!(out, "{open}{text}{close}");
    } else if shape == default_shape && n.meta.is_empty() {
        let text = n
            .label
            .as_ref()
            .map_or_else(|| n.name.clone(), |l| fmt_label(l, false));
        let _ = write!(out, "[{text}]");
    } else {
        let mut meta: IndexMap<String, MetaValue> = IndexMap::new();
        // Icons and images are selected by their own keys, not by `shape:`.
        if shape != default_shape && !matches!(shape, "icon" | "img") {
            let written = n
                .alias
                .as_deref()
                .filter(|a| shapes::canonical_key(d.resolve_alias(a)) == Some(shape))
                .unwrap_or(shape);
            meta.insert("shape".into(), MetaValue::bare(written));
        }
        if let Some(l) = &n.label {
            let text = if l.markdown {
                format!("`{}`", l.text)
            } else if l.text.is_empty() {
                " ".to_string()
            } else {
                l.text.clone()
            };
            meta.insert("label".into(), MetaValue::quoted(text));
        }
        for (k, v) in &n.meta {
            meta.insert(k.clone(), v.clone());
        }
        let _ = write!(out, "@{}", meta_block(&meta));
    }
    if let Some(c) = n.classes.first() {
        let _ = write!(out, ":::{c}");
    }
    out
}

/// The operator for an edge (`-->`, `-.->`, `==>`, `~~~`, `<-->`, …) with its minimum length.
pub(super) fn edge_op(line: LineStyle, start: Marker, end: Marker, min_len: u32) -> String {
    let extra = min_len.saturating_sub(1).min(64) as usize;
    let mut s = String::new();
    match start {
        Marker::Arrow => s.push('<'),
        Marker::Circle => s.push('o'),
        Marker::Cross => s.push('x'),
        Marker::None => {}
    }
    let end_ch = |m: Marker| match m {
        Marker::Arrow => Some('>'),
        Marker::Circle => Some('o'),
        Marker::Cross => Some('x'),
        Marker::None => None,
    };
    match line {
        LineStyle::Invisible => s.push_str(&"~".repeat(3 + extra)),
        LineStyle::Solid | LineStyle::Thick => {
            let c = if line == LineStyle::Solid { '-' } else { '=' };
            let n = if end == Marker::None { 3 } else { 2 } + extra;
            for _ in 0..n {
                s.push(c);
            }
            if let Some(e) = end_ch(end) {
                s.push(e);
            }
        }
        LineStyle::Dotted => {
            s.push('-');
            for _ in 0..=extra {
                s.push('.');
            }
            s.push('-');
            if let Some(e) = end_ch(end) {
                s.push(e);
            }
        }
    }
    s
}

/// The two links of an edge with an inline label (`A -- text --> B`): `(start link, end link)`.
/// A longer minimum length lengthens the end link only. `None` for an invisible edge, which has
/// no inline form (it is written `A ~~~|text| B`).
pub(super) fn inline_links(
    line: LineStyle,
    start: Marker,
    end: Marker,
    min_len: u32,
) -> Option<(String, String)> {
    if line == LineStyle::Invisible {
        return None;
    }
    let extra = min_len.saturating_sub(1).min(64) as usize;
    let prefix = match start {
        Marker::Arrow => "<",
        Marker::Circle => "o",
        Marker::Cross => "x",
        Marker::None => "",
    };
    let head = match end {
        Marker::Arrow => ">",
        Marker::Circle => "o",
        Marker::Cross => "x",
        Marker::None => "",
    };
    let bar = |c: &str| {
        let n = if head.is_empty() { 3 } else { 2 } + extra;
        (
            format!("{prefix}{}", c.repeat(2)),
            format!("{}{head}", c.repeat(n)),
        )
    };
    Some(match line {
        LineStyle::Solid => bar("-"),
        LineStyle::Thick => bar("="),
        LineStyle::Dotted => (
            format!("{prefix}-."),
            format!("{}-{head}", ".".repeat(1 + extra)),
        ),
        LineStyle::Invisible => return None,
    })
}

/// One edge as a statement: `from [id@]op[|label|] to`.
pub(super) fn edge_line(e: &Edge) -> String {
    let mut op = edge_op(e.line, e.start, e.end, e.min_len);
    if let Some(id) = &e.name {
        op = format!("{id}@{op}");
    }
    let label = e
        .label
        .as_ref()
        .filter(|l| !l.text.is_empty())
        .map(|l| format!("|{}|", fmt_label(l, true)))
        .unwrap_or_default();
    format!("{} {op}{label} {}", e.from, e.to)
}

/// `subgraph id [Title]` (or `subgraph "Title"` when the id was generated); `kw id["Title"]`
/// for a container keyword that needs an id; the bare keyword when it takes none.
pub(super) fn subgraph_header(s: &Subgraph, d: &Dialect) -> String {
    let kw = s.keyword;
    match d.container(kw).map(|c| c.id) {
        Some(IdRule::None) => return kw.to_string(),
        Some(IdRule::Required) => {
            if s.title.text == s.name && !s.title.quoted && !s.title.markdown {
                return format!("{kw} {}", s.name);
            }
            return format!("{kw} {}[{}]", s.name, fmt_label(&s.title, false));
        }
        _ => {}
    }
    if !s.explicit_id {
        return format!("{kw} {}", quote_forced(&s.title));
    }
    if s.title.text == s.name && !s.title.quoted && !s.title.markdown {
        return format!("{kw} {}", s.name);
    }
    format!("{kw} {} [{}]", s.name, fmt_label(&s.title, false))
}

pub(super) fn quote_forced(l: &Label) -> String {
    if l.markdown || l.text.is_empty() {
        quote_if_needed(&l.text, l.markdown)
    } else {
        format!("\"{}\"", l.text.replace('"', "#quot;"))
    }
}

fn click_line(c: &super::model::Click) -> String {
    let mut t = format!("click {}", c.target);
    match &c.action {
        ClickAction::Callback { name, args } => match args {
            Some(a) => {
                let _ = write!(t, " call {name}({a})");
            }
            None => {
                let _ = write!(t, " {name}");
            }
        },
        ClickAction::Link { url, href } => {
            if *href {
                t.push_str(" href");
            }
            let _ = write!(t, " \"{url}\"");
        }
    }
    if let Some(tip) = &c.tooltip {
        let _ = write!(t, " \"{tip}\"");
    }
    if let Some(l) = &c.link_target {
        let _ = write!(t, " {l}");
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::test_dialect::TEST;
    use crate::model::{Direction, Label};

    #[test]
    fn operators() {
        assert_eq!(
            edge_op(LineStyle::Solid, Marker::None, Marker::Arrow, 1),
            "-->"
        );
        assert_eq!(
            edge_op(LineStyle::Solid, Marker::None, Marker::None, 1),
            "---"
        );
        assert_eq!(
            edge_op(LineStyle::Solid, Marker::None, Marker::Arrow, 3),
            "---->"
        );
        assert_eq!(
            edge_op(LineStyle::Dotted, Marker::None, Marker::Arrow, 1),
            "-.->"
        );
        assert_eq!(
            edge_op(LineStyle::Dotted, Marker::None, Marker::None, 2),
            "-..-"
        );
        assert_eq!(
            edge_op(LineStyle::Thick, Marker::None, Marker::Arrow, 1),
            "==>"
        );
        assert_eq!(
            edge_op(LineStyle::Thick, Marker::Arrow, Marker::Arrow, 1),
            "<==>"
        );
        assert_eq!(
            edge_op(LineStyle::Solid, Marker::Circle, Marker::Circle, 1),
            "o--o"
        );
        assert_eq!(
            edge_op(LineStyle::Invisible, Marker::None, Marker::None, 1),
            "~~~"
        );
    }

    #[test]
    fn quoting() {
        assert_eq!(quote_if_needed("Plain text", false), "Plain text");
        assert_eq!(quote_if_needed("In stock?", false), "In stock?");
        assert_eq!(quote_if_needed("a (b)", false), "\"a (b)\"");
        assert_eq!(
            quote_if_needed("say \"hi\"", false),
            "\"say #quot;hi#quot;\""
        );
        assert_eq!(quote_if_needed("md", true), "\"`md`\"");
        assert_eq!(quote_if_needed("end", false), "\"end\"");
    }

    #[test]
    fn empty_chart() {
        let f = GraphModel::new(&TEST, Some(Direction::LR));
        assert_eq!(serialize(&f, &SerializeStyle::default()), "flowchart LR\n");
        let _ = Label::plain("x");
    }
}
