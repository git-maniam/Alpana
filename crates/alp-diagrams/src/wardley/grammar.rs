//! Statements of a Wardley map: components, anchors, links, evolution, notes, annotations,
//! forces and pipelines. Coordinates are `[visibility, evolution]` in `0..=1`.

use crate::linedoc::ui::{as_num, as_text, field, item, num_text, palette, section, unquote};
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
    /// `component`.
    pub const COMPONENT: &str = "component";
    /// `anchor`.
    pub const ANCHOR: &str = "anchor";
    /// `note`.
    pub const NOTE: &str = "note";
    /// `accelerator`.
    pub const ACCELERATOR: &str = "accelerator";
    /// `deaccelerator`.
    pub const DEACCELERATOR: &str = "deaccelerator";
    /// A link between two components.
    pub const LINK: &str = "link";
    /// `evolve`.
    pub const EVOLVE: &str = "evolve";
    /// `annotation`.
    pub const ANNOTATION: &str = "annotation";
    /// `annotations` (where the numbered legend goes).
    pub const ANNOTATIONS: &str = "annotations";
    /// `pipeline Name {`.
    pub const PIPELINE: &str = "pipeline";
}

/// A statement of a Wardley map.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum WItem {
    /// `wardley-beta`.
    Header(String),
    /// `title text` (as written).
    Title(String),
    /// `size [w, h]` (kept as written).
    Size(String),
    /// `evolution A -> B -> C` (kept as written).
    Evolution(String),
    /// A positioned statement: component, anchor, note, accelerator or deaccelerator.
    Node {
        /// The keyword (`component`, `anchor`, `note`, `accelerator`, `deaccelerator`).
        kw: String,
        /// The name as written (quotes included).
        name: String,
        /// Visibility; `None` for a component inside a pipeline.
        vis: Option<f64>,
        /// Evolution.
        evo: f64,
        /// `label [dx, dy]` offset.
        label: Option<(f64, f64)>,
        /// Decorators as written (`(buy) (inertia)`).
        decos: String,
        /// A trailing `%% comment`, as written.
        comment: String,
    },
    /// `A -> B` and its variants.
    Link {
        /// Source name as written.
        from: String,
        /// Target name as written.
        to: String,
        /// Operator (`->`, `+>`, `-.->`, `+<>`, `+'text'>`).
        op: String,
        /// A trailing comment, as written.
        comment: String,
    },
    /// `evolve Name 0.75`.
    Evolve {
        /// Component name as written.
        name: String,
        /// Target evolution.
        target: f64,
        /// A trailing comment, as written.
        comment: String,
    },
    /// `annotations [x, y]`.
    Annotations {
        /// Visibility.
        vis: f64,
        /// Evolution.
        evo: f64,
    },
    /// `annotation 1,[x, y] "text"`.
    Annotation {
        /// The number.
        n: String,
        /// Visibility.
        vis: f64,
        /// Evolution.
        evo: f64,
        /// Text as written (quoted).
        text: String,
    },
    /// `pipeline Name {`.
    PipeOpen(String),
    /// `}`.
    PipeClose,
}

pub(crate) const NODE_KW: [&str; 5] = ["component", "anchor", "note", "accelerator", "deaccelerator"];

fn coord(vis: Option<f64>, evo: f64) -> String {
    match vis {
        Some(v) => format!("[{}, {}]", num_text(v), num_text(evo)),
        None => format!("[{}]", num_text(evo)),
    }
}

pub(crate) fn clamp01(v: f64) -> f64 {
    ((v.clamp(0.0, 1.0)) * 100.0).round() / 100.0
}

fn elem_kind(kw: &str) -> &'static str {
    match kw {
        "component" => nk::COMPONENT,
        "anchor" => nk::ANCHOR,
        "note" => nk::NOTE,
        "accelerator" => nk::ACCELERATOR,
        _ => nk::DEACCELERATOR,
    }
}

impl WItem {
    /// The plain name of a component, anchor or pipeline.
    pub(crate) fn plain_name(&self) -> Option<String> {
        match self {
            WItem::Node { kw, name, .. } if kw == "component" || kw == "anchor" => Some(unquote(name).to_owned()),
            WItem::PipeOpen(n) => Some(unquote(n).to_owned()),
            _ => None,
        }
    }
}

fn with_comment(s: String, comment: &str) -> String {
    if comment.is_empty() {
        s
    } else {
        format!("{s}  {comment}")
    }
}

fn quote_name(s: &str) -> String {
    if !s.is_empty() && !s.contains(['[', ']', '"', '\n', '{', '}']) && s == s.trim() && !s.contains("->") && !s.contains("%%") {
        s.to_owned()
    } else {
        format!("\"{s}\"")
    }
}

impl LineItem for WItem {
    fn kind(&self) -> &'static str {
        match self {
            WItem::Header(_) => "header",
            WItem::Title(_) => nk::TITLE,
            WItem::Size(_) | WItem::Evolution(_) | WItem::PipeClose => "raw",
            WItem::Node { kw, .. } => elem_kind(kw),
            WItem::Link { .. } => nk::LINK,
            WItem::Evolve { .. } => nk::EVOLVE,
            WItem::Annotations { .. } => nk::ANNOTATIONS,
            WItem::Annotation { .. } => nk::ANNOTATION,
            WItem::PipeOpen(_) => nk::PIPELINE,
        }
    }
    fn is_header(&self) -> bool {
        matches!(self, WItem::Header(_))
    }
    fn outdent(&self) -> bool {
        matches!(self, WItem::PipeClose)
    }
    fn label(&self) -> String {
        match self {
            WItem::Title(t) => unquote(t).to_owned(),
            WItem::Node { name, .. } | WItem::Evolve { name, .. } => unquote(name).to_owned(),
            WItem::Link { from, to, .. } => format!("{} → {}", unquote(from), unquote(to)),
            WItem::Annotation { n, text, .. } => format!("{n}: {}", unquote(text)),
            WItem::Annotations { .. } => "annotations".to_owned(),
            WItem::PipeOpen(n) => unquote(n).to_owned(),
            _ => String::new(),
        }
    }
    fn mermaid_id(&self) -> Option<String> {
        self.plain_name()
    }
    fn ends(&self) -> Option<(String, String)> {
        match self {
            WItem::Link { from, to, .. } => Some((unquote(from).to_owned(), unquote(to).to_owned())),
            _ => None,
        }
    }
    fn get(&self, key: &str) -> Option<PropValue> {
        match (self, key) {
            (WItem::Title(_) | WItem::Node { .. } | WItem::PipeOpen(_), "label") => Some(PropValue::Str(self.label())),
            (WItem::Node { vis: Some(v), .. } | WItem::Annotation { vis: v, .. } | WItem::Annotations { vis: v, .. }, "vis") => Some(PropValue::Num(*v)),
            (WItem::Node { evo, .. } | WItem::Annotation { evo, .. } | WItem::Annotations { evo, .. }, "evo") => Some(PropValue::Num(*evo)),
            (WItem::Evolve { target, .. }, "evo") => Some(PropValue::Num(*target)),
            (WItem::Annotation { text, .. }, "label") => Some(PropValue::Str(unquote(text).to_owned())),
            (WItem::Node { decos, .. }, "inertia") => Some(PropValue::Bool(decos.contains("(inertia)"))),
            (WItem::Node { decos, .. }, "sourcing") => Some(PropValue::Str(
                ["build", "buy", "outsource", "market"]
                    .iter()
                    .find(|s| decos.contains(&format!("({s})")))
                    .map_or(String::new(), |s| (*s).to_owned()),
            )),
            (WItem::Link { op, .. }, "operator") => Some(PropValue::Str(op.clone())),
            _ => None,
        }
    }
    fn set(&mut self, key: &str, v: &PropValue) -> Result<(), String> {
        let text = || as_text(v).unwrap_or_default().trim().to_owned();
        let pos = || as_num(v).filter(|n| (0.0..=1.0).contains(n)).map(clamp01).ok_or("the value must be between 0 and 1");
        match (self, key) {
            (WItem::Title(t), "label") => {
                let s = text();
                if s.is_empty() || s.contains(['\n']) || s.contains("%%") {
                    return Err("a title needs one line of text without `%%`".to_owned());
                }
                *t = s;
                Ok(())
            }
            (WItem::Node { name, kw, .. }, "label") => {
                let s = text();
                if s.is_empty() || s.contains(['\n', '"']) {
                    return Err("a name needs one line of text without quotes".to_owned());
                }
                *name = if kw == "note" || kw == "accelerator" || kw == "deaccelerator" {
                    format!("\"{s}\"")
                } else {
                    quote_name(&s)
                };
                Ok(())
            }
            (WItem::PipeOpen(n), "label") => {
                let s = text();
                if s.is_empty() || s.contains(['\n', '"']) {
                    return Err("a name needs one line of text without quotes".to_owned());
                }
                *n = quote_name(&s);
                Ok(())
            }
            (WItem::Node { vis: Some(x), .. } | WItem::Annotation { vis: x, .. } | WItem::Annotations { vis: x, .. }, "vis") => {
                *x = pos()?;
                Ok(())
            }
            (WItem::Node { evo, .. } | WItem::Annotation { evo, .. } | WItem::Annotations { evo, .. }, "evo") => {
                *evo = pos()?;
                Ok(())
            }
            (WItem::Evolve { target, .. }, "evo") => {
                *target = pos()?;
                Ok(())
            }
            (WItem::Annotation { text: t, .. }, "label") => {
                let s = text();
                if s.contains(['\n', '"']) {
                    return Err("a label cannot contain quotes".to_owned());
                }
                *t = format!("\"{s}\"");
                Ok(())
            }
            (WItem::Node { decos, .. }, "inertia") => {
                let on = matches!(v, PropValue::Bool(true));
                let has = decos.contains("(inertia)");
                if on && !has {
                    *decos = format!("{decos} (inertia)").trim().to_owned();
                } else if !on && has {
                    *decos = decos.replace("(inertia)", "").split_whitespace().collect::<Vec<_>>().join(" ");
                }
                Ok(())
            }
            (WItem::Node { decos, .. }, "sourcing") => {
                let want = text();
                let mut kept: Vec<String> = decos
                    .split_whitespace()
                    .filter(|d| !["(build)", "(buy)", "(outsource)", "(market)"].contains(d))
                    .map(str::to_owned)
                    .collect();
                if !want.is_empty() {
                    if !["build", "buy", "outsource", "market"].contains(&want.as_str()) {
                        return Err("unknown sourcing".to_owned());
                    }
                    kept.insert(0, format!("({want})"));
                }
                *decos = kept.join(" ");
                Ok(())
            }
            _ => Err("this property does not apply here".to_owned()),
        }
    }
    fn format(&self) -> String {
        match self {
            WItem::Header(h) => h.clone(),
            WItem::Title(t) => format!("title {t}"),
            WItem::Size(s) => format!("size {s}"),
            WItem::Evolution(s) => format!("evolution {s}"),
            WItem::Node { kw, name, vis, evo, label, decos, comment } => {
                let mut s = format!("{kw} {name} {}", coord(*vis, *evo));
                if let Some((dx, dy)) = label {
                    s.push_str(&format!(" label [{}, {}]", num_text(*dx), num_text(*dy)));
                }
                if !decos.is_empty() {
                    s.push(' ');
                    s.push_str(decos);
                }
                with_comment(s, comment)
            }
            WItem::Link { from, to, op, comment } => with_comment(format!("{from} {op} {to}"), comment),
            WItem::Evolve { name, target, comment } => with_comment(format!("evolve {name} {}", num_text(*target)), comment),
            WItem::Annotations { vis, evo } => format!("annotations {}", coord(Some(*vis), *evo)),
            WItem::Annotation { n, vis, evo, text } => format!("annotation {n},{} {text}", coord(Some(*vis), *evo)),
            WItem::PipeOpen(n) => format!("pipeline {n} {{"),
            WItem::PipeClose => "}".to_owned(),
        }
    }
}

/// The Wardley grammar.
pub(crate) struct Wardley;

/// `[a, b]` or `[a]` at the start of `s`: the numbers and the rest.
fn parse_coord(s: &str) -> Result<(Vec<f64>, &str), String> {
    let s = s.trim_start();
    let inner = s.strip_prefix('[').ok_or("Expected `[visibility, evolution]`.")?;
    let end = inner.find(']').ok_or("Expected `]`.")?;
    let nums = inner[..end]
        .split(',')
        .map(|x| x.trim().parse::<f64>().map_err(|_| format!("`{}` is not a number.", x.trim())))
        .collect::<Result<Vec<_>, _>>()?;
    if nums.iter().any(|n| !n.is_finite()) {
        return Err("Coordinates must be finite.".to_owned());
    }
    Ok((nums, &inner[end + 1..]))
}

/// Splits a trailing `%% comment` (outside quotes) off a statement.
fn split_comment(line: &str) -> (&str, &str) {
    let mut quoted = false;
    let b = line.as_bytes();
    for i in 0..b.len() {
        match b[i] {
            b'"' => quoted = !quoted,
            b'%' if !quoted && b.get(i + 1) == Some(&b'%') => return (line[..i].trim_end(), &line[i..]),
            _ => {}
        }
    }
    (line, "")
}

/// A name at the start of `s`: quoted, or bare up to ` [`. Returns it as written and the rest.
fn parse_name(s: &str) -> Result<(String, &str), String> {
    let s = s.trim_start();
    if let Some(q) = s.strip_prefix('"') {
        let end = q.find('"').ok_or("The name is missing its closing quote.")?;
        return Ok((format!("\"{}\"", &q[..end]), &q[end + 1..]));
    }
    let end = s.find(" [").or_else(|| s.find('[')).unwrap_or(s.len());
    let name = s[..end].trim();
    if name.is_empty() {
        return Err("Expected a name.".to_owned());
    }
    Ok((name.to_owned(), &s[end..]))
}

fn find_op(line: &str) -> Option<(usize, usize)> {
    let mut best: Option<(usize, usize)> = None;
    let mut consider = |start: usize, len: usize| {
        if best.is_none_or(|b| start < b.0) {
            best = Some((start, len));
        }
    };
    for op in [" -.-> ", " +<> ", " +> ", " -> "] {
        if let Some(p) = line.find(op) {
            consider(p, op.len());
        }
    }
    if let Some(p) = line.find(" +'") {
        if let Some(q) = line[p..].find("'> ") {
            consider(p, q + 3);
        }
    }
    best
}

fn parse_statement(line: &str) -> Result<WItem, String> {
    let (code, comment) = split_comment(line);
    let comment = comment.to_owned();
    let word_end = code.find(char::is_whitespace).unwrap_or(code.len());
    let (word, rest) = (&code[..word_end], code[word_end..].trim());
    match word {
        "title" => Ok(WItem::Title(rest.to_owned())),
        "size" => Ok(WItem::Size(rest.to_owned())),
        "evolution" => Ok(WItem::Evolution(rest.to_owned())),
        "}" if rest.is_empty() => Ok(WItem::PipeClose),
        "pipeline" => {
            let body = rest.strip_suffix('{').ok_or("Expected `{` after the pipeline name.")?;
            Ok(WItem::PipeOpen(body.trim().to_owned()))
        }
        "annotations" => {
            let (n, tail) = parse_coord(rest)?;
            if n.len() != 2 || !tail.trim().is_empty() {
                return Err("Expected `annotations [visibility, evolution]`.".to_owned());
            }
            Ok(WItem::Annotations { vis: n[0], evo: n[1] })
        }
        "annotation" => {
            let (num, tail) = rest.split_once(',').ok_or("Expected `annotation N,[v, e] \"text\"`.")?;
            let (c, tail) = parse_coord(tail)?;
            let text = tail.trim();
            if c.len() != 2 || !text.starts_with('"') || !text.ends_with('"') || text.len() < 2 {
                return Err("Expected `annotation N,[v, e] \"text\"`.".to_owned());
            }
            Ok(WItem::Annotation { n: num.trim().to_owned(), vis: c[0], evo: c[1], text: text.to_owned() })
        }
        "evolve" => {
            let (name, num) = rest.rsplit_once(char::is_whitespace).ok_or("Expected `evolve Name 0.75`.")?;
            let target: f64 = num.parse().map_err(|_| format!("`{num}` is not a number."))?;
            Ok(WItem::Evolve { name: name.trim().to_owned(), target, comment })
        }
        kw if NODE_KW.contains(&kw) => {
            let (name, tail) = parse_name(rest)?;
            let (c, tail) = parse_coord(tail)?;
            let (vis, evo) = match c.as_slice() {
                [v, e] => (Some(*v), *e),
                [e] => (None, *e),
                _ => return Err("Expected one or two coordinates.".to_owned()),
            };
            let mut tail = tail.trim();
            let mut label = None;
            if let Some(l) = tail.strip_prefix("label") {
                let (n, rest) = parse_coord(l)?;
                if n.len() != 2 {
                    return Err("Expected `label [dx, dy]`.".to_owned());
                }
                label = Some((n[0], n[1]));
                tail = rest.trim();
            }
            Ok(WItem::Node { kw: kw.to_owned(), name, vis, evo, label, decos: tail.to_owned(), comment })
        }
        _ => {
            let (p, len) = find_op(code).ok_or("Expected a statement (component, anchor, a link, …).")?;
            let (from, to) = (code[..p].trim(), code[p + len..].trim());
            if from.is_empty() || to.is_empty() {
                return Err("A link needs two names.".to_owned());
            }
            Ok(WItem::Link { from: from.to_owned(), to: to.to_owned(), op: code[p + 1..p + len - 1].to_owned(), comment })
        }
    }
}

fn names(doc: &LineModel<Wardley>) -> Vec<String> {
    doc.statements().filter_map(|e| e.item.plain_name()).collect()
}

impl Grammar for Wardley {
    type Item = WItem;

    fn id() -> &'static str {
        "wardley"
    }

    fn display_name() -> &'static str {
        "Wardley Map"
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
        &["wardley-beta"]
    }

    fn synonyms() -> &'static [&'static str] {
        &["wardley", "value chain", "strategy map"]
    }

    fn defaults() -> KindDefaults {
        KindDefaults {
            config_key: "wardley-beta",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }

    fn since() -> Since {
        Since::new(11, 14, 0)
    }

    fn docs_url() -> &'static str {
        "https://mermaid.js.org/syntax/wardley.html"
    }

    fn gallery_art(dark: bool) -> Option<Scene> {
        Some(super::illustration(dark))
    }

    fn templates() -> &'static [alp_core::kind::Template] {
        &[
            alp_core::kind::Template {
                name: "Tea shop",
                source: "wardley-beta\n    title Tea Shop Value Chain\n    anchor Business [0.95, 0.63]\n    component Cup of Tea [0.79, 0.61]\n    component Tea [0.63, 0.81]\n    component Hot Water [0.52, 0.80]\n    component Kettle [0.43, 0.35]\n    component Power [0.10, 0.70]\n    Business -> Cup of Tea\n    Cup of Tea -> Tea\n    Cup of Tea -> Hot Water\n    Hot Water -> Kettle\n    Kettle -> Power\n    evolve Kettle 0.62\n",
            },
            alp_core::kind::Template {
                name: "Blank Wardley map",
                source: "wardley-beta\n    title Map\n    anchor User [0.90, 0.60]\n    component Need [0.60, 0.50]\n    User -> Need\n",
            },
        ]
    }

    fn palette() -> Palette {
        let at = |v: f64, e: f64| vec![("vis", PropValue::Num(v)), ("evo", PropValue::Num(e))];
        palette(vec![
            (
                "Map",
                vec![
                    item("component", "Component", &["need", "capability"], "component Name [0.5, 0.5]", nk::COMPONENT, at(0.5, 0.5)),
                    item("anchor", "Anchor", &["user", "customer"], "anchor Name [0.9, 0.5]", nk::ANCHOR, at(0.9, 0.5)),
                    item("note", "Note", &["comment"], "note \"Text\" [0.5, 0.5]", nk::NOTE, at(0.5, 0.5)),
                    item("evolve", "Evolve arrow", &["movement", "trend"], "evolve Name 0.8", nk::EVOLVE, vec![]),
                    item("pipeline", "Pipeline", &["variants"], "pipeline Name { … }", nk::PIPELINE, vec![]),
                ],
            ),
            (
                "Forces",
                vec![
                    item("accelerator", "Accelerator", &["force"], "accelerator \"Name\" [0.5, 0.5]", nk::ACCELERATOR, at(0.5, 0.5)),
                    item("deaccelerator", "Deaccelerator", &["inertia", "force"], "deaccelerator \"Name\" [0.5, 0.5]", nk::DEACCELERATOR, at(0.5, 0.5)),
                    item("annotation", "Annotation", &["numbered", "callout"], "annotation 1,[0.5, 0.5] \"Text\"", nk::ANNOTATION, at(0.5, 0.5)),
                ],
            ),
            (
                "Chart",
                vec![item("title", "Title", &["heading"], "title Map", nk::TITLE, vec![("label", PropValue::Str("Map".to_owned()))])],
            ),
        ])
    }

    fn inspector() -> InspectorSchema {
        let pos = vec![
            field("label", "Name", FieldType::Text),
            field("vis", "Visibility (0–1)", FieldType::Text),
            field("evo", "Evolution (0–1)", FieldType::Text),
        ];
        let mut component = pos.clone();
        component.push(field(
            "sourcing",
            "Sourcing",
            FieldType::Enum(
                ["", "build", "buy", "outsource", "market"]
                    .iter()
                    .map(|s| ((*s).to_owned(), if s.is_empty() { "none".to_owned() } else { (*s).to_owned() }))
                    .collect(),
            ),
        ));
        component.push(field("inertia", "Inertia", FieldType::Bool));
        InspectorSchema {
            sections: vec![
                section("Component", &[nk::COMPONENT], component),
                section("Anchor", &[nk::ANCHOR, nk::NOTE, nk::ACCELERATOR, nk::DEACCELERATOR], pos),
                section("Evolve", &[nk::EVOLVE], vec![field("evo", "Target (0–1)", FieldType::Text)]),
                section(
                    "Annotation",
                    &[nk::ANNOTATION],
                    vec![
                        field("label", "Text", FieldType::Text),
                        field("vis", "Visibility (0–1)", FieldType::Text),
                        field("evo", "Evolution (0–1)", FieldType::Text),
                    ],
                ),
                section("Pipeline", &[nk::PIPELINE], vec![field("label", "Component", FieldType::Text)]),
                section("Title", &[nk::TITLE], vec![field("label", "Text", FieldType::Text)]),
            ],
        }
    }

    fn parse_header(line: &str) -> Option<WItem> {
        Self::header_keywords()
            .contains(&line)
            .then(|| WItem::Header(line.to_owned()))
    }

    fn empty_header() -> WItem {
        WItem::Header("wardley-beta".to_owned())
    }

    fn parse_line(line: &str, _depth: usize, _prev: &[Entry<WItem>]) -> LineParse<WItem> {
        match parse_statement(line) {
            Ok(i) => LineParse::Item(i),
            Err(e) => LineParse::Error(e),
        }
    }

    fn normalize_depth(item: &WItem, _raw: usize, prev: &[Entry<WItem>]) -> usize {
        // Inside `pipeline … { }` everything, the closing brace included, is one level deeper.
        let open = prev
            .iter()
            .rev()
            .find_map(|e| match e.item {
                WItem::PipeOpen(_) => Some(true),
                WItem::PipeClose => Some(false),
                _ => None,
            })
            .unwrap_or(false);
        match item {
            WItem::PipeClose => 1,
            WItem::PipeOpen(_) => 0,
            WItem::Node { vis: None, .. } if open => 1,
            _ => 0,
        }
    }

    fn build(
        kind: &str,
        props: &[(String, PropValue)],
        doc: &LineModel<Self>,
        parent: Option<usize>,
    ) -> Result<(WItem, usize), String> {
        let prop = |k: &str| props.iter().find(|(n, _)| n == k).map(|(_, v)| v);
        let known = names(doc);
        let fresh = |base: &str| {
            std::iter::once(base.to_owned())
                .chain((2..).map(|i| format!("{base} {i}")))
                .find(|c| !known.contains(c))
                .unwrap_or_default()
        };
        let comp_name = prop("name").and_then(as_text);
        let mut it = match kind {
            nk::COMPONENT | nk::ANCHOR => {
                let in_pipe = parent.is_some_and(|p| matches!(doc.entries[p].item, WItem::PipeOpen(_)));
                let kw = if kind == nk::ANCHOR { "anchor" } else { "component" };
                let base = if kind == nk::ANCHOR { "Anchor" } else { "Component" };
                WItem::Node {
                    kw: kw.to_owned(),
                    name: quote_name(&fresh(base)),
                    vis: (!in_pipe).then_some(0.5),
                    evo: 0.5,
                    label: None,
                    decos: String::new(),
                    comment: String::new(),
                }
            }
            nk::NOTE | nk::ACCELERATOR | nk::DEACCELERATOR => WItem::Node {
                kw: kind.to_owned(),
                name: format!("\"{}\"", if kind == nk::NOTE { "Note" } else { "Force" }),
                vis: Some(0.5),
                evo: 0.5,
                label: None,
                decos: String::new(),
                comment: String::new(),
            },
            nk::EVOLVE => {
                let n = comp_name.ok_or("drop the arrow onto a component")?;
                if !known.contains(&n) {
                    return Err("that component does not exist".to_owned());
                }
                WItem::Evolve { name: quote_name(&n), target: 0.8, comment: String::new() }
            }
            nk::PIPELINE => {
                let n = comp_name.ok_or("drop the pipeline onto a component")?;
                if !known.contains(&n) {
                    return Err("that component does not exist".to_owned());
                }
                WItem::PipeOpen(quote_name(&n))
            }
            nk::ANNOTATION => {
                let next = doc
                    .statements()
                    .filter(|e| matches!(e.item, WItem::Annotation { .. }))
                    .count()
                    + 1;
                WItem::Annotation { n: next.to_string(), vis: 0.5, evo: 0.5, text: "\"Note\"".to_owned() }
            }
            nk::TITLE => {
                if doc.statements().any(|e| matches!(e.item, WItem::Title(_))) {
                    return Err("this map already has a title".to_owned());
                }
                WItem::Title("Map".to_owned())
            }
            _ => return Err("unknown element".to_owned()),
        };
        for (k, v) in props {
            let skip = k == "name" || (k == "vis" && matches!(it, WItem::Node { vis: None, .. }));
            if !skip {
                it.set(k, v)?;
            }
        }
        let depth = match &it {
            WItem::Node { vis: None, .. } => 1,
            _ => 0,
        };
        Ok((it, depth))
    }

    fn insert_index(doc: &LineModel<Self>, item: &WItem, parent: Option<usize>) -> usize {
        let last_of = |pred: &dyn Fn(&WItem) -> bool| doc.entries.iter().rposition(|e| pred(&e.item)).map(|i| doc.subtree_end(i));
        match item {
            WItem::Title(_) => 1,
            // A pipeline member goes before the closing brace.
            WItem::Node { vis: None, .. } => parent.map_or(doc.entries.len(), |p| {
                let end = doc.subtree_end(p);
                if end > p + 1 && matches!(doc.entries[end - 1].item, WItem::PipeClose) {
                    end - 1
                } else {
                    end
                }
            }),
            // Nodes go after the last node; links, evolve and the rest at the end.
            WItem::Node { .. } => last_of(&|i| matches!(i, WItem::Node { vis: Some(_), .. } | WItem::Title(_) | WItem::Header(_) | WItem::Size(_) | WItem::Evolution(_)))
                .unwrap_or(1),
            _ => doc.entries.len(),
        }
    }

    fn trailing(item: &WItem) -> Vec<(WItem, usize)> {
        match item {
            WItem::PipeOpen(_) => vec![(WItem::PipeClose, 1)],
            _ => Vec::new(),
        }
    }

    fn connect(
        doc: &LineModel<Self>,
        from: (usize, Option<usize>),
        to: (usize, Option<usize>),
        props: &[(String, PropValue)],
    ) -> Result<(WItem, usize), String> {
        let name = |i: usize| doc.entries[i].item.plain_name();
        let (a, b) = (name(from.0).ok_or("start from a component")?, name(to.0).ok_or("end on a component")?);
        if a == b {
            return Err("a link needs two different components".to_owned());
        }
        let _ = props;
        Ok((WItem::Link { from: quote_name(&a), to: quote_name(&b), op: "->".to_owned(), comment: String::new() }, 0))
    }

    fn set_hook(
        doc: &mut LineModel<Self>,
        entry: usize,
        key: &str,
        value: &PropValue,
    ) -> Option<Result<(), String>> {
        if key != "label" {
            return None;
        }
        let old = doc.entries[entry].item.plain_name()?;
        let new = as_text(value)?.trim().to_owned();
        if new.is_empty() || new.contains(['\n', '"']) {
            return Some(Err("a name needs one line of text without quotes".to_owned()));
        }
        if new != old && names(doc).contains(&new) {
            return Some(Err(format!("`{new}` is already used")));
        }
        let q = quote_name(&new);
        for (i, e) in doc.entries.iter_mut().enumerate() {
            let same = |s: &String| unquote(s) == old;
            match &mut e.item {
                WItem::Link { from, to, .. } => {
                    if same(from) {
                        from.clone_from(&q);
                    }
                    if same(to) {
                        to.clone_from(&q);
                    }
                }
                WItem::Evolve { name, .. } | WItem::PipeOpen(name) => {
                    if same(name) {
                        name.clone_from(&q);
                    }
                }
                WItem::Node { name, kw, .. } if i == entry && (kw == "component" || kw == "anchor") => name.clone_from(&q),
                _ => {}
            }
        }
        Some(Ok(()))
    }

    fn normalize(doc: &mut LineModel<Self>) {
        // A pipeline whose component is gone goes with its members and its closing brace.
        let mut i = 1;
        while i < doc.entries.len() {
            let gone = matches!(&doc.entries[i].item, WItem::PipeOpen(n)
                if !doc.statements().any(|e| matches!(&e.item, WItem::Node { vis: Some(_), name, kw, .. }
                    if (kw == "component" || kw == "anchor") && unquote(name) == unquote(n))));
            if gone {
                let end = doc.subtree_end(i);
                doc.entries.drain(i..end);
            } else {
                i += 1;
            }
        }
        // Links and arrows that lost an end go with it.
        let known = names(doc);
        doc.entries.retain(|e| match &e.item {
            WItem::Link { from, to, .. } => known.iter().any(|k| k == unquote(from)) && known.iter().any(|k| k == unquote(to)),
            WItem::Evolve { name, .. } => known.iter().any(|k| k == unquote(name)),
            _ => true,
        });
    }

    fn check(doc: &LineModel<Self>) -> Result<(), String> {
        let mut seen: Vec<String> = Vec::new();
        for n in names(doc) {
            // A pipeline repeats the name of its component on purpose.
            if seen.contains(&n) && !doc.statements().any(|e| matches!(&e.item, WItem::PipeOpen(p) if unquote(p) == n)) {
                return Err(format!("`{n}` is used twice"));
            }
            seen.push(n);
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
        let drag = match doc.entry(id).map(|e| &e.item) {
            Some(WItem::Node { vis: None, .. } | WItem::Evolve { .. }) => DragAxis::Horizontal,
            Some(WItem::Node { .. } | WItem::Annotation { .. } | WItem::Annotations { .. }) => DragAxis::Free,
            _ => DragAxis::Locked,
        };
        ElementBehaviour { drag, resize: ResizeEdges::NONE }
    }

    fn placement_command(
        doc: &LineModel<Self>,
        geometry: &Geometry,
        moved: &[(ElementId, Rect)],
    ) -> Option<ModelCommand> {
        super::scene::placement_command(doc, geometry, moved)
    }

    fn slot_command(
        doc: &LineModel<Self>,
        geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
    ) -> Option<ModelCommand> {
        super::scene::slot_command(doc, geometry, cmd, at)
    }
}
