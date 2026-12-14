//! Statements of a C4 diagram: elements, boundaries (with `{ … }` bodies), relationships and
//! style updates. Arguments are positional or `$name=` and are kept exactly as written.

use crate::linedoc::tree::drop_command;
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
    /// Person, system, container or component.
    pub const ELEMENT: &str = "element";
    /// A boundary or deployment node.
    pub const BOUNDARY: &str = "boundary";
    /// A relationship.
    pub const REL: &str = "rel";
}

pub(crate) const BOUNDARIES: [&str; 8] = [
    "Boundary",
    "Enterprise_Boundary",
    "System_Boundary",
    "Container_Boundary",
    "Deployment_Node",
    "Node",
    "Node_L",
    "Node_R",
];
pub(crate) const RELS: [&str; 8] = ["Rel", "BiRel", "Rel_U", "Rel_D", "Rel_L", "Rel_R", "Rel_Back", "RelIndex"];
const UPDATES: [&str; 3] = ["UpdateElementStyle", "UpdateRelStyle", "UpdateLayoutConfig"];
const ELEMENTS: [&str; 20] = [
    "Person", "Person_Ext", "System", "System_Ext", "SystemDb", "SystemDb_Ext", "SystemQueue", "SystemQueue_Ext",
    "Container", "Container_Ext", "ContainerDb", "ContainerDb_Ext", "ContainerQueue", "ContainerQueue_Ext",
    "Component", "Component_Ext", "ComponentDb", "ComponentDb_Ext", "ComponentQueue", "ComponentQueue_Ext",
];

/// A statement of a C4 diagram.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum C4Item {
    /// `C4Context`, `C4Container`, …
    Header(String),
    /// `title text` (as written).
    Title(String),
    /// `Func(alias, "label", …)`.
    Elem {
        /// The function.
        func: String,
        /// Arguments as written.
        args: Vec<String>,
    },
    /// `Func(alias, "label", …) {`.
    Open {
        /// The function.
        func: String,
        /// Arguments as written.
        args: Vec<String>,
    },
    /// `}`.
    Close,
    /// `Rel(from, to, "label", "technology")`.
    Rel {
        /// The function.
        func: String,
        /// Arguments as written.
        args: Vec<String>,
    },
    /// `UpdateElementStyle(…)`, `UpdateRelStyle(…)`, `UpdateLayoutConfig(…)`.
    Update {
        /// The function.
        func: String,
        /// Arguments as written.
        args: Vec<String>,
    },
}

/// Index among the positional (non-`$name=`) arguments.
fn positional(args: &[String]) -> Vec<usize> {
    args.iter().enumerate().filter(|(_, a)| !a.starts_with('$')).map(|(i, _)| i).collect()
}

fn arg_text(args: &[String], pos: usize) -> String {
    positional(args).get(pos).map_or(String::new(), |&i| unquote(&args[i]).to_owned())
}

fn set_arg(args: &mut Vec<String>, pos: usize, value: &str) {
    let mut p = positional(args);
    // Pad with empty positional arguments up to `pos`, before any `$name=` ones.
    while p.len() <= pos {
        let at = p.last().map_or(0, |l| l + 1);
        args.insert(at, "\"\"".to_owned());
        p = positional(args);
    }
    args[p[pos]] = if value.is_empty() { "\"\"".to_owned() } else { format!("\"{value}\"") };
}

impl C4Item {
    /// Alias of an element or boundary.
    pub(crate) fn alias(&self) -> Option<String> {
        match self {
            C4Item::Elem { args, .. } | C4Item::Open { args, .. } => Some(arg_text(args, 0)).filter(|a| !a.is_empty()),
            _ => None,
        }
    }
    /// The technology/descr slot positions for this function: (techn, descr).
    fn slots(func: &str) -> (Option<usize>, usize) {
        if func.starts_with("Person") || func.starts_with("System") || func.ends_with("Boundary") || func == "Boundary" {
            (None, 2)
        } else {
            (Some(2), 3)
        }
    }
}

impl LineItem for C4Item {
    fn kind(&self) -> &'static str {
        match self {
            C4Item::Header(_) => "header",
            C4Item::Title(_) => nk::TITLE,
            C4Item::Elem { .. } => nk::ELEMENT,
            C4Item::Open { .. } => nk::BOUNDARY,
            C4Item::Rel { .. } => nk::REL,
            C4Item::Close | C4Item::Update { .. } => "raw",
        }
    }
    fn is_header(&self) -> bool {
        matches!(self, C4Item::Header(_))
    }
    fn outdent(&self) -> bool {
        matches!(self, C4Item::Close)
    }
    fn label(&self) -> String {
        match self {
            C4Item::Title(t) => unquote(t).to_owned(),
            C4Item::Elem { args, .. } | C4Item::Open { args, .. } => {
                let l = arg_text(args, 1);
                if l.is_empty() { arg_text(args, 0) } else { l }
            }
            C4Item::Rel { args, .. } => {
                let l = arg_text(args, 2);
                if l.is_empty() { format!("{} → {}", arg_text(args, 0), arg_text(args, 1)) } else { l }
            }
            _ => String::new(),
        }
    }
    fn mermaid_id(&self) -> Option<String> {
        self.alias()
    }
    fn ends(&self) -> Option<(String, String)> {
        match self {
            C4Item::Rel { args, .. } => Some((arg_text(args, 0), arg_text(args, 1))),
            _ => None,
        }
    }
    fn get(&self, key: &str) -> Option<PropValue> {
        match (self, key) {
            (C4Item::Title(_), "label") => Some(PropValue::Str(self.label())),
            (C4Item::Elem { args, func } | C4Item::Open { args, func }, "label") => {
                let _ = func;
                Some(PropValue::Str(arg_text(args, 1)))
            }
            (C4Item::Elem { args, .. } | C4Item::Open { args, .. }, "alias") => Some(PropValue::Str(arg_text(args, 0))),
            (C4Item::Elem { args, func } | C4Item::Open { args, func }, "descr") => Some(PropValue::Str(arg_text(args, Self::slots(func).1))),
            (C4Item::Elem { args, func } | C4Item::Open { args, func }, "techn") => {
                Self::slots(func).0.map(|s| PropValue::Str(arg_text(args, s)))
            }
            (C4Item::Rel { args, .. }, "label") => Some(PropValue::Str(arg_text(args, 2))),
            (C4Item::Rel { args, .. }, "techn") => Some(PropValue::Str(arg_text(args, 3))),
            (C4Item::Rel { func, .. }, "operator") => Some(PropValue::Str(func.clone())),
            _ => None,
        }
    }
    fn set(&mut self, key: &str, v: &PropValue) -> Result<(), String> {
        let text = as_text(v).unwrap_or_default().trim().to_owned();
        if text.contains(['"', '\n']) && key != "operator" {
            return Err("text cannot contain quotes or line breaks".to_owned());
        }
        match (self, key) {
            (C4Item::Title(t), "label") => {
                if text.is_empty() {
                    return Err("a title needs text".to_owned());
                }
                *t = text;
                Ok(())
            }
            (C4Item::Elem { args, .. } | C4Item::Open { args, .. }, "label") => {
                set_arg(args, 1, &text);
                Ok(())
            }
            (C4Item::Elem { args, func } | C4Item::Open { args, func }, "descr") => {
                set_arg(args, Self::slots(func).1, &text);
                Ok(())
            }
            (C4Item::Elem { args, func } | C4Item::Open { args, func }, "techn") => match Self::slots(func).0 {
                Some(s) => {
                    set_arg(args, s, &text);
                    Ok(())
                }
                None => Err("this element has no technology".to_owned()),
            },
            (C4Item::Rel { args, .. }, "label") => {
                set_arg(args, 2, &text);
                Ok(())
            }
            (C4Item::Rel { args, .. }, "techn") => {
                set_arg(args, 3, &text);
                Ok(())
            }
            (C4Item::Rel { func, .. }, "operator") => {
                if !RELS.contains(&text.as_str()) {
                    return Err("unknown relationship".to_owned());
                }
                *func = text;
                Ok(())
            }
            _ => Err("this property does not apply here".to_owned()),
        }
    }
    fn format(&self) -> String {
        let call = |f: &str, a: &[String]| format!("{f}({})", a.join(", "));
        match self {
            C4Item::Header(h) => h.clone(),
            C4Item::Title(t) => format!("title {t}"),
            C4Item::Elem { func, args } | C4Item::Rel { func, args } | C4Item::Update { func, args } => call(func, args),
            C4Item::Open { func, args } => format!("{} {{", call(func, args)),
            C4Item::Close => "}".to_owned(),
        }
    }
}

/// The C4 grammar.
pub(crate) struct C4;

/// Splits the arguments of `Func(…)` at top-level commas, keeping quotes and `$name=` forms.
fn split_args(inner: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut depth = 0i32;
    for c in inner.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                cur.push(c);
            }
            '(' | '[' if !quoted => {
                depth += 1;
                cur.push(c);
            }
            ')' | ']' if !quoted => {
                depth -= 1;
                cur.push(c);
            }
            ',' if !quoted && depth == 0 => {
                out.push(cur.trim().to_owned());
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() || !out.is_empty() {
        out.push(cur.trim().to_owned());
    }
    out
}

fn parse_statement(line: &str) -> Result<C4Item, String> {
    if line == "}" {
        return Ok(C4Item::Close);
    }
    if let Some(t) = line.strip_prefix("title") {
        if t.is_empty() || t.starts_with(char::is_whitespace) {
            return Ok(C4Item::Title(t.trim().to_owned()));
        }
    }
    let open = line.find('(').ok_or("Expected a function call like Person(alias, \"Label\").")?;
    let func = line[..open].trim();
    let (body, brace) = match line.strip_suffix('{') {
        Some(b) => (b.trim_end(), true),
        None => (line, false),
    };
    let inner = body[open + 1..].strip_suffix(')').ok_or("Expected `)` at the end.")?;
    let args = split_args(inner);
    let func = func.to_owned();
    if BOUNDARIES.contains(&func.as_str()) {
        if !brace {
            return Err("A boundary is followed by `{`.".to_owned());
        }
        return Ok(C4Item::Open { func, args });
    }
    if brace {
        return Err("Only boundaries and deployment nodes have a body.".to_owned());
    }
    if ELEMENTS.contains(&func.as_str()) {
        Ok(C4Item::Elem { func, args })
    } else if RELS.contains(&func.as_str()) {
        Ok(C4Item::Rel { func, args })
    } else if UPDATES.contains(&func.as_str()) {
        Ok(C4Item::Update { func, args })
    } else {
        Err(format!("`{func}` is not a C4 function."))
    }
}

fn aliases(doc: &LineModel<C4>) -> Vec<String> {
    doc.statements().filter_map(|e| e.item.alias()).collect()
}

impl Grammar for C4 {
    type Item = C4Item;

    fn id() -> &'static str {
        "c4"
    }

    fn display_name() -> &'static str {
        "C4"
    }

    fn category() -> GalleryCategory {
        GalleryCategory::Architecture
    }

    fn status() -> SyntaxStatus {
        SyntaxStatus::Stable
    }

    fn paradigm() -> EditingParadigm {
        EditingParadigm::FreeGraph
    }

    fn python_target() -> alp_core::PythonTarget {
        alp_core::PythonTarget::Graphviz
    }

    fn header_keywords() -> &'static [&'static str] {
        &["C4Context", "C4Container", "C4Component", "C4Dynamic", "C4Deployment"]
    }

    fn keywords() -> &'static [&'static str] {
        &["Person", "Person_Ext", "System", "System_Ext", "SystemDb", "SystemDb_Ext", "SystemQueue", "Container", "ContainerDb", "ContainerQueue", "Component", "ComponentDb", "ComponentQueue", "Boundary", "Enterprise_Boundary", "System_Boundary", "Container_Boundary", "Deployment_Node", "Node", "Rel", "BiRel", "Rel_U", "Rel_D", "Rel_L", "Rel_R", "Rel_Back", "RelIndex", "UpdateElementStyle", "UpdateRelStyle", "UpdateLayoutConfig", "title"]
    }

    fn synonyms() -> &'static [&'static str] {
        &["c4 model", "context", "container", "component", "deployment", "system context"]
    }

    fn defaults() -> KindDefaults {
        KindDefaults {
            config_key: "c4",
            theme: "default",
            look: "classic",
            layout: "dagre",
        }
    }

    fn since() -> Since {
        Since::UNSPECIFIED
    }

    fn docs_url() -> &'static str {
        "https://mermaid.js.org/syntax/c4.html"
    }

    fn gallery_art(dark: bool) -> Option<Scene> {
        Some(super::art(dark))
    }

    fn templates() -> &'static [alp_core::kind::Template] {
        &[
            alp_core::kind::Template {
                name: "System context",
                source: "C4Context\n    title System Context diagram\n    Person(customer, \"Customer\", \"A customer of the bank.\")\n    System(bank, \"Internet Banking System\", \"Lets customers view accounts and make payments.\")\n    System_Ext(mail, \"E-mail system\", \"The internal mail system.\")\n    Rel(customer, bank, \"Uses\")\n    Rel(bank, mail, \"Sends e-mails\", \"SMTP\")\n",
            },
            alp_core::kind::Template {
                name: "Blank C4 context",
                source: "C4Context\n    title System Context\n    Person(user, \"User\")\n    System(app, \"System\")\n    Rel(user, app, \"Uses\")\n",
            },
        ]
    }

    fn palette() -> Palette {
        let el = |id: &str, name: &str, func: &str, aliases: &[&str]| {
            item(id, name, aliases, &format!("{func}(alias, \"Label\")"), nk::ELEMENT, vec![("func", PropValue::Str(func.to_owned()))])
        };
        palette(vec![
            (
                "People & systems",
                vec![
                    el("person", "Person", "Person", &["user", "actor"]),
                    el("person_ext", "External person", "Person_Ext", &["external user"]),
                    el("system", "System", "System", &["software system"]),
                    el("system_ext", "External system", "System_Ext", &["third party"]),
                    el("system_db", "System database", "SystemDb", &["store"]),
                    el("system_queue", "System queue", "SystemQueue", &["bus"]),
                ],
            ),
            (
                "Containers & components",
                vec![
                    el("container", "Container", "Container", &["app", "service"]),
                    el("container_db", "Container database", "ContainerDb", &["database"]),
                    el("container_queue", "Container queue", "ContainerQueue", &["message queue"]),
                    el("component", "Component", "Component", &["module", "class"]),
                    el("component_db", "Component database", "ComponentDb", &[]),
                ],
            ),
            (
                "Structure",
                vec![
                    item("boundary", "Boundary", &["group", "scope"], "Boundary(alias, \"Label\") { … }", nk::BOUNDARY, vec![("func", PropValue::Str("Boundary".to_owned()))]),
                    item("system_boundary", "System boundary", &["scope"], "System_Boundary(alias, \"Label\") { … }", nk::BOUNDARY, vec![("func", PropValue::Str("System_Boundary".to_owned()))]),
                    item("container_boundary", "Container boundary", &["scope"], "Container_Boundary(alias, \"Label\") { … }", nk::BOUNDARY, vec![("func", PropValue::Str("Container_Boundary".to_owned()))]),
                    item("node", "Deployment node", &["server", "host"], "Deployment_Node(alias, \"Label\") { … }", nk::BOUNDARY, vec![("func", PropValue::Str("Deployment_Node".to_owned()))]),
                    item("title", "Title", &["heading"], "title Diagram", nk::TITLE, vec![("label", PropValue::Str("Diagram".to_owned()))]),
                ],
            ),
        ])
    }

    fn inspector() -> InspectorSchema {
        InspectorSchema {
            sections: vec![
                section(
                    "Element",
                    &[nk::ELEMENT, nk::BOUNDARY],
                    vec![
                        field("label", "Label", FieldType::Text),
                        field("techn", "Technology", FieldType::Text),
                        field("descr", "Description", FieldType::MultilineText),
                    ],
                ),
                section(
                    "Relationship",
                    &[nk::REL],
                    vec![
                        field("label", "Label", FieldType::Text),
                        field("techn", "Technology", FieldType::Text),
                        field(
                            "operator",
                            "Kind",
                            FieldType::Enum(RELS.iter().map(|r| ((*r).to_owned(), (*r).to_owned())).collect()),
                        ),
                    ],
                ),
                section("Title", &[nk::TITLE], vec![field("label", "Text", FieldType::Text)]),
            ],
        }
    }

    fn parse_header(line: &str) -> Option<C4Item> {
        Self::header_keywords()
            .contains(&line)
            .then(|| C4Item::Header(line.to_owned()))
    }

    fn empty_header() -> C4Item {
        C4Item::Header("C4Context".to_owned())
    }

    fn parse_line(line: &str, _depth: usize, _prev: &[Entry<C4Item>]) -> LineParse<C4Item> {
        match parse_statement(line) {
            Ok(i) => LineParse::Item(i),
            Err(e) => LineParse::Error(e),
        }
    }

    fn normalize_depth(item: &C4Item, _raw: usize, prev: &[Entry<C4Item>]) -> usize {
        // Nesting by the braces, whatever the indentation.
        let open = prev.iter().filter(|e| matches!(e.item, C4Item::Open { .. })).count();
        let close = prev.iter().filter(|e| matches!(e.item, C4Item::Close)).count();
        let n = open.saturating_sub(close);
        match item {
            C4Item::Close => n.max(1),
            _ => n,
        }
    }

    fn build(
        kind: &str,
        props: &[(String, PropValue)],
        doc: &LineModel<Self>,
        parent: Option<usize>,
    ) -> Result<(C4Item, usize), String> {
        let prop = |k: &str| props.iter().find(|(n, _)| n == k).and_then(|(_, v)| as_text(v));
        let known = aliases(doc);
        let fresh = |base: &str| {
            (1..)
                .map(|i| format!("{base}{i}"))
                .find(|c| !known.contains(c))
                .unwrap_or_default()
        };
        let depth = match parent {
            Some(p) => {
                if !matches!(doc.entries[p].item, C4Item::Open { .. }) {
                    return Err("only a boundary can hold elements".to_owned());
                }
                doc.entries[p].depth + 1
            }
            None => 0,
        };
        let mut it = match kind {
            nk::ELEMENT => {
                let func = prop("func").unwrap_or_else(|| "System".to_owned());
                if !ELEMENTS.contains(&func.as_str()) {
                    return Err("unknown element type".to_owned());
                }
                C4Item::Elem { args: vec![fresh("e"), format!("\"{}\"", func.replace('_', " "))], func }
            }
            nk::BOUNDARY => {
                let func = prop("func").unwrap_or_else(|| "Boundary".to_owned());
                if !BOUNDARIES.contains(&func.as_str()) {
                    return Err("unknown boundary type".to_owned());
                }
                let mut args = vec![fresh("b"), "\"Boundary\"".to_owned()];
                if func == "Boundary" {
                    args.push("\"boundary\"".to_owned());
                }
                C4Item::Open { func, args }
            }
            nk::TITLE => {
                if doc.statements().any(|e| matches!(e.item, C4Item::Title(_))) {
                    return Err("this diagram already has a title".to_owned());
                }
                C4Item::Title("Diagram".to_owned())
            }
            _ => return Err("unknown element".to_owned()),
        };
        for (k, v) in props {
            if k != "func" {
                it.set(k, v)?;
            }
        }
        Ok((it, depth))
    }

    fn insert_index(doc: &LineModel<Self>, item: &C4Item, parent: Option<usize>) -> usize {
        match item {
            C4Item::Title(_) => 1,
            // Inside a boundary: before its closing brace.
            C4Item::Elem { .. } | C4Item::Open { .. } => match parent {
                Some(p) => {
                    let end = doc.subtree_end(p);
                    if end > p + 1 && matches!(doc.entries[end - 1].item, C4Item::Close) { end - 1 } else { end }
                }
                // Top level: before the first relationship or style line.
                None => doc
                    .entries
                    .iter()
                    .position(|e| matches!(e.item, C4Item::Rel { .. } | C4Item::Update { .. }))
                    .unwrap_or(doc.entries.len()),
            },
            _ => doc.entries.len(),
        }
    }

    fn trailing(item: &C4Item) -> Vec<(C4Item, usize)> {
        match item {
            C4Item::Open { .. } => vec![(C4Item::Close, 1)],
            _ => Vec::new(),
        }
    }

    fn connect(
        doc: &LineModel<Self>,
        from: (usize, Option<usize>),
        to: (usize, Option<usize>),
        props: &[(String, PropValue)],
    ) -> Result<(C4Item, usize), String> {
        let a = doc.entries[from.0].item.alias().ok_or("start from an element")?;
        let b = doc.entries[to.0].item.alias().ok_or("end on an element")?;
        if a == b {
            return Err("a relationship needs two different elements".to_owned());
        }
        let mut it = C4Item::Rel { func: "Rel".to_owned(), args: vec![a, b, "\"Uses\"".to_owned()] };
        for (k, v) in props {
            it.set(k, v)?;
        }
        Ok((it, 0))
    }

    fn set_hook(
        doc: &mut LineModel<Self>,
        entry: usize,
        key: &str,
        value: &PropValue,
    ) -> Option<Result<(), String>> {
        // The alias is the identity: renaming it rewrites every relationship and style line.
        if key != "alias" {
            return None;
        }
        let old = doc.entries[entry].item.alias()?;
        let new = as_text(value)?.trim().to_owned();
        if new.is_empty() || !new.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return Some(Err("an alias is letters, digits and `_`".to_owned()));
        }
        if new != old && aliases(doc).contains(&new) {
            return Some(Err(format!("`{new}` is already used")));
        }
        for e in &mut doc.entries {
            match &mut e.item {
                C4Item::Elem { args, .. } | C4Item::Open { args, .. } => {
                    if arg_text(args, 0) == old {
                        set_alias(args, &new);
                    }
                }
                C4Item::Rel { args, .. } | C4Item::Update { args, .. } => {
                    for pos in 0..2 {
                        let p = positional(args);
                        if let Some(&i) = p.get(pos) {
                            if args[i] == old {
                                args[i].clone_from(&new);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        Some(Ok(()))
    }

    fn normalize(doc: &mut LineModel<Self>) {
        // Relationships and style lines that lost an element go with it.
        let known = aliases(doc);
        doc.entries.retain(|e| match &e.item {
            C4Item::Rel { args, .. } => (0..2).all(|p| known.contains(&arg_text(args, p))),
            C4Item::Update { func, args } if func == "UpdateRelStyle" => (0..2).all(|p| known.contains(&arg_text(args, p))),
            C4Item::Update { func, args } if func == "UpdateElementStyle" => known.contains(&arg_text(args, 0)),
            _ => true,
        });
    }

    fn check(doc: &LineModel<Self>) -> Result<(), String> {
        let mut seen: Vec<String> = Vec::new();
        for a in aliases(doc) {
            if seen.contains(&a) {
                return Err(format!("`{a}` is used twice"));
            }
            seen.push(a);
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
        let movable = doc.entry(id).is_some_and(|e| matches!(e.item, C4Item::Elem { .. } | C4Item::Open { .. }));
        ElementBehaviour {
            drag: if movable { DragAxis::Free } else { DragAxis::Locked },
            resize: ResizeEdges::NONE,
        }
    }

    fn placement_command(
        doc: &LineModel<Self>,
        geometry: &Geometry,
        moved: &[(ElementId, Rect)],
    ) -> Option<ModelCommand> {
        let &(id, rect) = moved.first()?;
        // Only the statement order changes (Mermaid has no free positions for C4).
        drop_command(doc, &geometry.rects, id, rect.center(), |e| matches!(e.item, C4Item::Open { .. }))
    }

    fn slot_command(
        doc: &LineModel<Self>,
        geometry: &Geometry,
        cmd: &ModelCommand,
        at: Point,
    ) -> Option<ModelCommand> {
        let ModelCommand::AddElement { kind, id_hint, props, .. } = cmd else { return None };
        if kind.0 != nk::ELEMENT && kind.0 != nk::BOUNDARY {
            return None;
        }
        let target = doc
            .entries
            .iter()
            .skip(1)
            .filter(|e| matches!(e.item, C4Item::Open { .. }) && geometry.rects.get(&e.id).is_some_and(|r| r.contains(at)))
            .min_by(|a, b| {
                let ar = |e: &Entry<C4Item>| geometry.rects.get(&e.id).map_or(f64::MAX, Rect::area);
                ar(a).total_cmp(&ar(b))
            })?;
        Some(ModelCommand::AddElement {
            kind: kind.clone(),
            id_hint: id_hint.clone(),
            props: props.clone(),
            parent: Some(target.id),
        })
    }
}

fn set_alias(args: &mut [String], new: &str) {
    let p = positional(args);
    if let Some(&i) = p.first() {
        args[i] = new.to_owned();
    }
}
