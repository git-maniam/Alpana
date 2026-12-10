//! The part of a Mermaid source that precedes the diagram header (spec §6.1–6.3, §6.6–6.7):
//! optional BOM, YAML frontmatter, `%%{init}%%` directives, comments and blank lines.
//!
//! Every diagram parser calls [`parse_preamble`] first and parses the rest from
//! [`Preamble::body_start`]. All spans are byte offsets into the **original** text: a BOM and CRLF
//! line endings are never altered. Input is untrusted: nothing here panics, and sources over
//! [`MAX_INPUT_BYTES`] are refused with a diagnostic.
//!
//! Editing helpers ([`set_frontmatter_value`], [`remove_frontmatter_value`],
//! [`convert_directives_to_frontmatter`]) return [`TextEdit`]s that touch only the affected YAML
//! node, so key order, comments, quoting and anchors elsewhere stay byte-identical.

mod yaml_edit;

use crate::diag::{apply_edits, Diagnostic, QuickFix, Severity, Span, TextEdit};
use serde_json::{Map, Value};
use yaml_edit::{emit_entries, locate_key, plan_remove, plan_set, yaml_to_value};

/// Largest source the parsers accept (spec §15.4): 10 MB.
pub const MAX_INPUT_BYTES: usize = 10 * 1024 * 1024;

/// Keys only `mermaid.initialize()` may set; Mermaid ignores them in frontmatter and directives.
pub const SECURE_KEYS: &[&str] = &[
    "secure",
    "securityLevel",
    "startOnLoad",
    "maxTextSize",
    "suppressErrorRendering",
    "maxEdges",
];

/// Deepest `{`/`[` nesting accepted in a directive payload (the JSON5 parser is recursive).
const MAX_DIRECTIVE_DEPTH: usize = 100;

/// The `--- … ---` block at the very start of the source.
#[derive(Debug, Clone, PartialEq)]
pub struct Frontmatter {
    /// From the opening `---` to the end of the closing `---` (no trailing line break).
    pub span: Span,
    /// The YAML between the fences: starts at the line after the opening fence and ends at the
    /// start of the closing fence line (so it includes the last line break).
    pub yaml_span: Span,
    /// The top-level `title`, if it is a scalar.
    pub title: Option<String>,
    /// The `config` mapping (`{}` when absent or not a mapping, or when the YAML is invalid).
    pub config: Value,
}

/// One `%%{init: …}%%` (or `initialize`, or `wrap`) directive.
#[derive(Debug, Clone, PartialEq)]
pub struct Directive {
    /// From `%%{` to `}%%` inclusive (may span lines).
    pub span: Span,
    /// The parsed payload (`{"wrap": true}` for `%%{wrap}%%`).
    pub payload: Value,
}

/// Which accessibility statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccKind {
    /// `accTitle: …`
    Title,
    /// `accDescr: …` or `accDescr { … }`
    Descr,
}

/// An `accTitle` / `accDescr` statement (spec §6.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccStatement {
    /// Title or description.
    pub kind: AccKind,
    /// From the keyword to the end of the line (or the closing `}` of the block form).
    pub span: Span,
    /// The value: trimmed, and for the block form with the indentation of continuation lines
    /// removed (as Mermaid does).
    pub text: String,
}

/// Everything before the diagram header.
#[derive(Debug, Clone, PartialEq)]
pub struct Preamble {
    /// The frontmatter block, if one is present and terminated.
    pub frontmatter: Option<Frontmatter>,
    /// Directives in source order (malformed ones are reported in `diagnostics` and omitted).
    pub directives: Vec<Directive>,
    /// All directive payloads deep-merged in order (later wins), without secure keys.
    pub directive_config: Value,
    /// Byte offset of the first line that is not frontmatter, directive, comment or blank. It is
    /// a line start, except when a statement follows a `}%%` on the same line (then it is the
    /// offset right after the directive). `src.len()` when nothing follows.
    pub body_start: usize,
    /// The last `accTitle` in the body.
    pub acc_title: Option<AccStatement>,
    /// The last `accDescr` in the body.
    pub acc_descr: Option<AccStatement>,
    /// Problems found, ordered by position.
    pub diagnostics: Vec<Diagnostic>,
}

impl Default for Preamble {
    fn default() -> Self {
        Self {
            frontmatter: None,
            directives: Vec::new(),
            directive_config: Value::Object(Map::new()),
            body_start: 0,
            acc_title: None,
            acc_descr: None,
            diagnostics: Vec::new(),
        }
    }
}

// ---- helpers ------------------------------------------------------------------------------

fn bom_len(src: &str) -> usize {
    if src.starts_with('\u{feff}') {
        3
    } else {
        0
    }
}

/// (content_end without CR/LF, start of next line) for the line starting at `start`.
fn line_at(src: &str, start: usize) -> (usize, usize) {
    match src[start..].find('\n') {
        Some(i) => {
            let nl = start + i;
            let ce = if nl > start && src.as_bytes()[nl - 1] == b'\r' {
                nl - 1
            } else {
                nl
            };
            (ce, nl + 1)
        }
        None => (src.len(), src.len()),
    }
}

fn detect_eol(src: &str) -> &'static str {
    match src.find('\n') {
        Some(i) if i > 0 && src.as_bytes()[i - 1] == b'\r' => "\r\n",
        _ => "\n",
    }
}

fn empty_object() -> Value {
    Value::Object(Map::new())
}

/// Deep-merge `src` into `dst`: objects merge key by key, everything else is replaced.
fn merge(dst: &mut Value, src: &Value) {
    match (dst, src) {
        (Value::Object(d), Value::Object(s)) => {
            for (k, v) in s {
                match d.get_mut(k) {
                    Some(existing) => merge(existing, v),
                    None => {
                        d.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (d, s) => *d = s.clone(),
    }
}

/// `edit` that turns `old` into `new` by replacing only the differing middle.
fn diff_edit(old: &str, new: &str) -> Vec<TextEdit> {
    if old == new {
        return Vec::new();
    }
    let (ob, nb) = (old.as_bytes(), new.as_bytes());
    let mut p = ob.iter().zip(nb).take_while(|(a, b)| a == b).count();
    while !old.is_char_boundary(p) || !new.is_char_boundary(p) {
        p -= 1;
    }
    let max_s = ob.len().min(nb.len()) - p;
    let mut s = ob
        .iter()
        .rev()
        .zip(nb.iter().rev())
        .take(max_s)
        .take_while(|(a, b)| a == b)
        .count();
    while !old.is_char_boundary(ob.len() - s) || !new.is_char_boundary(nb.len() - s) {
        s -= 1;
    }
    vec![TextEdit {
        range: p..ob.len() - s,
        new_text: new[p..nb.len() - s].to_string(),
    }]
}

// ---- frontmatter --------------------------------------------------------------------------

struct Loc {
    span: Span,
    yaml: Span,
}

enum Located {
    Absent,
    Unterminated,
    Found(Loc),
}

fn is_fence(line: &str) -> bool {
    line.trim_end_matches([' ', '\t']) == "---"
}

fn locate_frontmatter(src: &str) -> Located {
    let start = bom_len(src);
    let (ce, mut pos) = line_at(src, start);
    if start >= src.len() || !is_fence(&src[start..ce]) {
        return Located::Absent;
    }
    let yaml_start = pos;
    while pos < src.len() {
        let (ce, next) = line_at(src, pos);
        if is_fence(&src[pos..ce]) {
            let _ = next;
            return Located::Found(Loc {
                span: start..pos + 3,
                yaml: yaml_start..pos,
            });
        }
        pos = next;
    }
    Located::Unterminated
}

fn yaml_text(src: &str, yaml: &Span) -> String {
    src[yaml.clone()].replace("\r\n", "\n")
}

/// Set the YAML node at `path` (relative to the frontmatter root, for example
/// `["config", "flowchart", "curve"]` or `["title"]`) to `value`.
///
/// Only that node changes; key order, comments, quoting style and anchors of everything else stay.
/// Missing keys are appended to their parent. Without a frontmatter block, one is created at the
/// start of the file (after a BOM). Setting an object over an existing mapping merges key by key.
/// Returns `None` when the frontmatter is unterminated or invalid YAML, uses YAML structure the
/// editor does not handle, or `path` is empty.
pub fn set_frontmatter_value(src: &str, path: &[&str], value: Value) -> Option<Vec<TextEdit>> {
    if path.is_empty() || src.len() > MAX_INPUT_BYTES {
        return None;
    }
    match locate_frontmatter(src) {
        Located::Unterminated => None,
        Located::Found(loc) => {
            yaml_to_value(&yaml_text(src, &loc.yaml)).ok()?;
            plan_set(src, loc.yaml, path, &value)
        }
        Located::Absent => {
            let eol = detect_eol(src);
            let mut root = Map::new();
            let nested = path.iter().rev().fold(value, |acc, k| {
                let mut m = Map::new();
                m.insert((*k).to_string(), acc);
                Value::Object(m)
            });
            if let Value::Object(m) = nested {
                root = m;
            }
            let text = format!("---{eol}{}---{eol}", emit_entries(&root, 0, 2, eol));
            let at = bom_len(src);
            Some(vec![TextEdit {
                range: at..at,
                new_text: text,
            }])
        }
    }
}

/// Remove the YAML node at `path` (relative to the frontmatter root). Parents left empty by the
/// removal are removed too. Comments next to the node are kept. `None` when there is no
/// frontmatter, the node does not exist, or the YAML is not editable (see
/// [`set_frontmatter_value`]).
pub fn remove_frontmatter_value(src: &str, path: &[&str]) -> Option<Vec<TextEdit>> {
    if path.is_empty() || src.len() > MAX_INPUT_BYTES {
        return None;
    }
    let Located::Found(loc) = locate_frontmatter(src) else {
        return None;
    };
    yaml_to_value(&yaml_text(src, &loc.yaml)).ok()?;
    plan_remove(src, loc.yaml, path)
}

/// [`set_frontmatter_value`] for a key below `config:` (for example `["flowchart", "curve"]`).
pub fn set_config_value(src: &str, path: &[&str], value: Value) -> Option<Vec<TextEdit>> {
    let mut full = vec!["config"];
    full.extend_from_slice(path);
    set_frontmatter_value(src, &full, value)
}

/// [`remove_frontmatter_value`] for a key below `config:`.
pub fn remove_config_value(src: &str, path: &[&str]) -> Option<Vec<TextEdit>> {
    let mut full = vec!["config"];
    full.extend_from_slice(path);
    remove_frontmatter_value(src, &full)
}

// ---- directives ---------------------------------------------------------------------------

fn bracket_depth_ok(s: &str) -> bool {
    let mut depth = 0usize;
    for c in s.bytes() {
        match c {
            b'{' | b'[' => {
                depth += 1;
                if depth > MAX_DIRECTIVE_DEPTH {
                    return false;
                }
            }
            b'}' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    true
}

enum DirectiveParse {
    Ok(Value),
    Unknown(String),
    Invalid(String),
}

/// Parse the text between `%%{` and `}%%`.
fn parse_directive_inner(inner: &str) -> DirectiveParse {
    let t = inner.trim_start();
    let name_len = t
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(t.len());
    let name = &t[..name_len];
    let rest = t[name_len..].trim_start();
    match name {
        "init" | "initialize" => {
            let Some(payload) = rest.strip_prefix(':') else {
                return DirectiveParse::Invalid(format!("expected `:` after `{name}`"));
            };
            if !bracket_depth_ok(payload) {
                return DirectiveParse::Invalid("directive payload is nested too deeply".into());
            }
            match json5::from_str::<Value>(payload.trim()) {
                Ok(v @ Value::Object(_)) => DirectiveParse::Ok(v),
                Ok(_) => DirectiveParse::Invalid(format!(
                    "the payload of `{name}` must be an object `{{ … }}`"
                )),
                Err(e) => DirectiveParse::Invalid(format!("invalid directive payload: {e}")),
            }
        }
        "wrap" if rest.is_empty() => {
            let mut m = Map::new();
            m.insert("wrap".into(), Value::Bool(true));
            DirectiveParse::Ok(Value::Object(m))
        }
        "" => DirectiveParse::Invalid("empty directive".into()),
        other => DirectiveParse::Unknown(other.to_string()),
    }
}

// ---- accessibility statements -------------------------------------------------------------

/// Find `accTitle` / `accDescr` statements in `body` (single-line and block forms) and return them
/// in source order with spans relative to `body`. Comment lines are skipped; an unterminated
/// `accDescr {` block is ignored.
pub fn parse_acc_statements(body: &str) -> Vec<AccStatement> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < body.len() {
        let (ce, next) = line_at(body, pos);
        let indent = body[pos..ce].len() - body[pos..ce].trim_start_matches([' ', '\t']).len();
        let ks = pos + indent;
        let line = &body[ks..ce];
        let mut advance = next;
        for (kw, kind) in [("accTitle", AccKind::Title), ("accDescr", AccKind::Descr)] {
            let Some(after) = line.strip_prefix(kw) else {
                continue;
            };
            let trimmed = after.trim_start_matches([' ', '\t']);
            if !(after.is_empty() || after.starts_with([' ', '\t', ':', '{'])) {
                break;
            }
            let off = ks + kw.len() + (after.len() - trimmed.len());
            if let Some(v) = trimmed.strip_prefix(':') {
                let text = v.trim().to_string();
                out.push(AccStatement {
                    kind,
                    span: ks..ks + line.trim_end().len(),
                    text,
                });
            } else if kind == AccKind::Descr && trimmed.starts_with('{') {
                if let Some(close) = body[off + 1..].find('}') {
                    let end = off + 1 + close;
                    let raw = body[off + 1..end].trim().replace("\r\n", "\n");
                    out.push(AccStatement {
                        kind,
                        span: ks..end + 1,
                        text: collapse_continuation(&raw),
                    });
                    advance = line_at(body, end).1.max(next);
                }
            }
            break;
        }
        pos = advance;
    }
    out
}

/// Mermaid's `replace(/\n\s+/g, '\n')`.
fn collapse_continuation(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        if c == '\n' {
            while chars.peek().is_some_and(|n| n.is_whitespace()) {
                chars.next();
            }
        }
    }
    out
}

// ---- parse_preamble -----------------------------------------------------------------------

/// Parse the preamble of `src`. Never panics; see the module docs for the span conventions.
///
/// Diagnostics: `input-too-large`, `frontmatter-unterminated`, `frontmatter-yaml`,
/// `frontmatter-not-mapping`, `frontmatter-config-type`, `secure-key-ignored`,
/// `deprecated-html-labels` (with a quick fix), `deprecated-default-renderer`,
/// `directive-unterminated`, `directive-invalid`, `directive-unknown`, and `directive-deprecated`
/// (with the "Convert directives to frontmatter" quick fix).
pub fn parse_preamble(src: &str) -> Preamble {
    parse_core(src, true)
}

fn parse_core(src: &str, with_fixes: bool) -> Preamble {
    let mut pre = Preamble::default();
    if src.len() > MAX_INPUT_BYTES {
        pre.diagnostics.push(Diagnostic::new(
            Severity::Error,
            0..0,
            "input-too-large",
            format!(
                "Source is {} bytes; the limit is {MAX_INPUT_BYTES} (10 MB)",
                src.len()
            ),
        ));
        return pre;
    }
    let mut cursor = bom_len(src);
    match locate_frontmatter(src) {
        Located::Absent => {}
        Located::Unterminated => {
            let start = bom_len(src);
            pre.diagnostics.push(Diagnostic::new(
                Severity::Error,
                start..line_at(src, start).0,
                "frontmatter-unterminated",
                "Frontmatter starts with `---` but has no closing `---` line",
            ));
            pre.body_start = 0;
            return pre;
        }
        Located::Found(loc) => {
            cursor = line_at(src, loc.span.end).1;
            pre.frontmatter = Some(read_frontmatter(
                src,
                &loc,
                &mut pre.diagnostics,
                with_fixes,
            ));
        }
    }

    // Directives, comments, blank lines.
    pre.body_start = src.len();
    let mut good_directives = false;
    let mut directive_diags = Vec::new();
    while cursor < src.len() {
        let (ce, next) = line_at(src, cursor);
        let line = &src[cursor..ce];
        let t = line.trim_start_matches([' ', '\t']);
        let ts = cursor + (line.len() - t.len());
        if t.is_empty() || (t.starts_with("%%") && !t.starts_with("%%{")) {
            cursor = next;
            continue;
        }
        if !t.starts_with("%%{") {
            pre.body_start = cursor;
            break;
        }
        let Some(rel) = src[ts + 3..].find("}%%") else {
            pre.diagnostics.push(Diagnostic::new(
                Severity::Error,
                ts..ce,
                "directive-unterminated",
                "Directive `%%{` has no closing `}%%`",
            ));
            pre.body_start = cursor;
            break;
        };
        let inner_end = ts + 3 + rel;
        let span = ts..inner_end + 3;
        match parse_directive_inner(&src[ts + 3..inner_end]) {
            DirectiveParse::Ok(payload) => {
                good_directives = true;
                let mut clean = payload.clone();
                if let Value::Object(m) = &mut clean {
                    for k in SECURE_KEYS {
                        if m.remove(*k).is_some() {
                            pre.diagnostics.push(Diagnostic::new(
                                Severity::Warning,
                                span.clone(),
                                "secure-key-ignored",
                                format!("`{k}` can only be set by mermaid.initialize(); it is ignored by Mermaid in a directive"),
                            ));
                        }
                    }
                }
                merge(&mut pre.directive_config, &clean);
                directive_diags.push(Diagnostic::new(
                    Severity::Warning,
                    span.clone(),
                    "directive-deprecated",
                    "`%%{init}%%` directives are deprecated; use frontmatter `config:`",
                ));
                pre.directives.push(Directive {
                    span: span.clone(),
                    payload,
                });
            }
            DirectiveParse::Unknown(name) => pre.diagnostics.push(Diagnostic::new(
                Severity::Warning,
                span.clone(),
                "directive-unknown",
                format!("Unknown directive `{name}`; supported: init, initialize, wrap"),
            )),
            DirectiveParse::Invalid(msg) => {
                pre.diagnostics.push(Diagnostic::new(
                    Severity::Error,
                    span.clone(),
                    "directive-invalid",
                    msg,
                ));
            }
        }
        // Rest of the line after the directive.
        let (rest_end, rest_next) = line_at(src, span.end);
        if !src[span.end..rest_end].trim().is_empty() {
            pre.body_start = span.end;
            break;
        }
        cursor = rest_next;
    }

    if with_fixes && good_directives {
        if let Some(edits) = convert_directives_to_frontmatter(src) {
            for d in &mut directive_diags {
                d.fixes.push(QuickFix {
                    title: "Convert directives to frontmatter".into(),
                    edits: edits.clone(),
                });
            }
        }
    }
    pre.diagnostics.extend(directive_diags);

    // Accessibility statements live in the body.
    if pre.body_start < src.len() {
        let base = pre.body_start;
        for mut s in parse_acc_statements(&src[base..]) {
            s.span = s.span.start + base..s.span.end + base;
            match s.kind {
                AccKind::Title => pre.acc_title = Some(s),
                AccKind::Descr => pre.acc_descr = Some(s),
            }
        }
    }
    pre.diagnostics.sort_by_key(|d| (d.span.start, d.span.end));
    pre
}

fn read_frontmatter(
    src: &str,
    loc: &Loc,
    diags: &mut Vec<Diagnostic>,
    with_fixes: bool,
) -> Frontmatter {
    let mut fm = Frontmatter {
        span: loc.span.clone(),
        yaml_span: loc.yaml.clone(),
        title: None,
        config: empty_object(),
    };
    let root = match yaml_to_value(&yaml_text(src, &loc.yaml)) {
        Ok(v) => v,
        Err(e) => {
            // A warning, not an error: Mermaid's YAML reader (js-yaml) accepts some documents that
            // this stricter reader rejects (for example multi-line quoted scalars indented less
            // than their key, as in the official Gantt docs). Blocking the canvas on a false
            // positive would be worse than missing a real error; Mermaid and `mmdc` are the judge.
            diags.push(Diagnostic::new(
                Severity::Warning,
                loc.yaml.clone(),
                "frontmatter-yaml",
                format!("Alpana could not read the frontmatter YAML, so its settings are not applied on the canvas (Mermaid may still accept it): {e}"),
            ));
            return fm;
        }
    };
    let obj = match root {
        Value::Object(m) => m,
        Value::Null => return fm,
        _ => {
            diags.push(Diagnostic::new(
                Severity::Error,
                loc.yaml.clone(),
                "frontmatter-not-mapping",
                "Frontmatter must be a YAML mapping such as `title: …` and `config: …`",
            ));
            return fm;
        }
    };
    fm.title = match obj.get("title") {
        Some(Value::String(s)) => Some(s.clone()),
        Some(v @ (Value::Number(_) | Value::Bool(_))) => Some(v.to_string()),
        _ => None,
    };
    let key_span =
        |path: &[&str]| locate_key(src, loc.yaml.clone(), path).unwrap_or_else(|| loc.yaml.clone());
    match obj.get("config") {
        Some(Value::Object(cfg)) => {
            fm.config = Value::Object(cfg.clone());
            for k in SECURE_KEYS {
                if cfg.contains_key(*k) {
                    diags.push(Diagnostic::new(
                        Severity::Warning,
                        key_span(&["config", k]),
                        "secure-key-ignored",
                        format!("`{k}` can only be set by mermaid.initialize(); it is ignored by Mermaid in frontmatter"),
                    ));
                }
            }
            if let Some(Value::Object(fc)) = cfg.get("flowchart") {
                if let Some(v) = fc.get("htmlLabels") {
                    let mut d = Diagnostic::new(
                        Severity::Warning,
                        key_span(&["config", "flowchart", "htmlLabels"]),
                        "deprecated-html-labels",
                        "`flowchart.htmlLabels` is deprecated; use the root `htmlLabels`",
                    );
                    if with_fixes {
                        if let Some(edits) = fix_html_labels(src, cfg, v) {
                            d.fixes.push(QuickFix {
                                title: "Move to root `htmlLabels`".into(),
                                edits,
                            });
                        }
                    }
                    diags.push(d);
                }
            }
            if cfg.contains_key("defaultRenderer") {
                diags.push(deprecated_renderer(
                    key_span(&["config", "defaultRenderer"]),
                    "defaultRenderer",
                ));
            }
            for (section, v) in cfg {
                if v.as_object()
                    .is_some_and(|o| o.contains_key("defaultRenderer"))
                {
                    diags.push(deprecated_renderer(
                        key_span(&["config", section, "defaultRenderer"]),
                        &format!("{section}.defaultRenderer"),
                    ));
                }
            }
        }
        Some(Value::Null) | None => {}
        Some(_) => diags.push(Diagnostic::new(
            Severity::Warning,
            key_span(&["config"]),
            "frontmatter-config-type",
            "`config` must be a YAML mapping; it is ignored",
        )),
    }
    fm
}

fn deprecated_renderer(span: Span, name: &str) -> Diagnostic {
    Diagnostic::new(
        Severity::Warning,
        span,
        "deprecated-default-renderer",
        format!(
            "`{name}` is deprecated; select the engine with `layout` (for example `layout: elk`)"
        ),
    )
}

/// Edits moving `config.flowchart.htmlLabels` to `config.htmlLabels`.
fn fix_html_labels(src: &str, cfg: &Map<String, Value>, value: &Value) -> Option<Vec<TextEdit>> {
    let mut text = src.to_string();
    if !cfg.contains_key("htmlLabels") {
        let e = set_config_value(&text, &["htmlLabels"], value.clone())?;
        text = apply_edits(&text, &e)?;
    }
    let e = remove_config_value(&text, &["flowchart", "htmlLabels"])?;
    text = apply_edits(&text, &e)?;
    Some(diff_edit(src, &text))
}

// ---- directives -> frontmatter ------------------------------------------------------------

fn leaves(v: &Value, prefix: &mut Vec<String>, out: &mut Vec<(Vec<String>, Value)>) {
    match v {
        Value::Object(m) if !m.is_empty() => {
            for (k, c) in m {
                prefix.push(k.clone());
                leaves(c, prefix, out);
                prefix.pop();
            }
        }
        other => out.push((prefix.clone(), other.clone())),
    }
}

/// True if `path` is already decided by `cfg` (present, or below a non-object value).
fn shadowed(cfg: &Value, path: &[String]) -> bool {
    let mut cur = cfg;
    for k in path {
        match cur {
            Value::Object(m) => match m.get(k) {
                Some(n) => cur = n,
                None => return false,
            },
            _ => return true,
        }
    }
    true
}

/// Merge every `%%{init}%%` directive into the frontmatter `config:` and delete the directives
/// (the "Convert directives to frontmatter" action, spec §6.3).
///
/// Frontmatter wins over directives (§6.4), so keys the frontmatter already sets are skipped and
/// the effective configuration does not change. Key order inside the new entries is alphabetical.
/// `None` when there is no well-formed directive or the frontmatter cannot be edited.
pub fn convert_directives_to_frontmatter(src: &str) -> Option<Vec<TextEdit>> {
    let pre = parse_core(src, false);
    if pre.directives.is_empty() {
        return None;
    }
    let mut merged = empty_object();
    for d in &pre.directives {
        merge(&mut merged, &d.payload);
    }
    let existing = pre
        .frontmatter
        .as_ref()
        .map_or_else(empty_object, |f| f.config.clone());

    // Directive deletions: whole lines when the directive owns them.
    let mut deletions = Vec::new();
    for d in &pre.directives {
        let line_start = src[..d.span.start]
            .rfind('\n')
            .map_or(bom_len(src), |i| i + 1);
        let (ce, next) = line_at(src, d.span.end);
        let owns = src[line_start..d.span.start].trim().is_empty()
            && src[d.span.end..ce].trim().is_empty();
        let range = if owns {
            line_start..next
        } else {
            d.span.clone()
        };
        deletions.push(TextEdit {
            range,
            new_text: String::new(),
        });
    }
    let front_end = deletions.iter().map(|e| e.range.start).min()?;

    let mut all = Vec::new();
    leaves(&merged, &mut Vec::new(), &mut all);
    let mut text = src.to_string();
    for (path, value) in all {
        if shadowed(&existing, &path) {
            continue;
        }
        let mut full = vec!["config"];
        full.extend(path.iter().map(String::as_str));
        let e = set_frontmatter_value(&text, &full, value)?;
        text = apply_edits(&text, &e)?;
    }
    let new_front_end = (front_end + text.len()).checked_sub(src.len())?;
    let mut edits = diff_edit(&src[..front_end], text.get(..new_front_end)?);
    edits.extend(deletions);
    Some(edits)
}

#[cfg(test)]
mod tests;
