//! The state diagram parser: text to [`StateDiagram`] plus a lossless CST.
//!
//! The statement loop is iterative. A composite body is a scope stack capped at
//! [`MAX_DEPTH`]; every scanning step either consumes a byte or ends the loop; a statement that
//! does not scan becomes one `ERROR` node covering the rest of its line, kept verbatim, so hostile
//! input costs linear time. Statements are scanned first (no side effects) and applied to the
//! model and the CST only when they scanned cleanly.
//!
//! The statement grammar follows Mermaid's `stateDiagram.jison` (12.3): keywords are matched
//! case-insensitively, a description runs to the end of its line, and `%%` or `#` start a
//! comment wherever a statement could start.

use super::model::{
    Body, Dir, End, Form, Header, NoteStmt, ScopeId, Side, Src, StateDiagram, StateStmt, Stereo,
    StmtKind, TransStmt, ROOT, STAR,
};
use alp_core::{ElementId, ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::cst::{CstBuilder, NodeKind, TokKind};
use alp_mermaid_common::diag::{Severity, Span};
use alp_mermaid_common::scan::{MAX_DEPTH, MAX_INPUT};
use alp_mermaid_common::styling::{parse_style_statement, StyleKind};
use alp_mermaid_common::Diagnostic;

/// CST node kinds of the state diagram.
pub(super) mod nk {
    use alp_mermaid_common::cst::NodeKind;
    pub const HEADER: NodeKind = NodeKind(1);
    pub const STATE: NodeKind = NodeKind(2);
    pub const COMPOSITE: NodeKind = NodeKind(3);
    pub const TRANS: NodeKind = NodeKind(4);
    pub const NOTE: NodeKind = NodeKind(5);
    pub const DIRECTION: NodeKind = NodeKind(6);
    pub const STYLE: NodeKind = NodeKind(7);
    pub const ACC: NodeKind = NodeKind(8);
    pub const DIVIDER: NodeKind = NodeKind(9);
    pub const ERROR: NodeKind = NodeKind::ERROR;
}

type Parts = Vec<(TokKind, Span)>;
type Failure = (usize, &'static str, String);

/// A statement that scanned cleanly.
struct Scanned {
    node: NodeKind,
    parts: Parts,
    kind: StmtKind,
    span: Span,
    label: Option<Span>,
    label_ext: Option<Span>,
    /// `{` of a composite header, and the header text before it.
    open: Option<(usize, Span)>,
}

/// One open composite.
struct Frame {
    scope: ScopeId,
    parent_scope: ScopeId,
    parent_idx: usize,
    header: Span,
}

struct Parser<'a> {
    src: &'a str,
    b: CstBuilder,
    m: StateDiagram,
    diags: Vec<Diagnostic>,
    passthrough: Vec<Span>,
    stack: Vec<Frame>,
    composites: std::collections::HashSet<String>,
}

/// Entry point used by the `DiagramKind` implementation.
pub(super) fn parse(input: &ParseInput<'_>) -> ParseOutcome {
    let src = input.src;
    if src.len() > MAX_INPUT {
        return ParseOutcome::Parsed(ParseOutput {
            model: None,
            cst: None,
            diagnostics: vec![Diagnostic::new(
                Severity::Error,
                0..0,
                "input-too-large",
                format!("The diagram is larger than the {} MB limit.", MAX_INPUT >> 20),
            )],
            passthrough: Vec::new(),
        });
    }
    let mut body = input.body_start.min(src.len());
    while !src.is_char_boundary(body) {
        body -= 1;
    }
    let mut p = Parser {
        src,
        b: CstBuilder::new(src),
        m: StateDiagram::new(Header::V2),
        diags: Vec::new(),
        passthrough: Vec::new(),
        stack: Vec::new(),
        composites: std::collections::HashSet::new(),
    };
    p.preamble(body);
    p.header();
    p.run();
    p.finish();
    let mut diags = p.diags;
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    let cst = p.b.finish();
    p.m.rebuild();
    ParseOutcome::Parsed(ParseOutput {
        model: Some(Box::new(p.m)),
        cst: Some(cst),
        diagnostics: diags,
        passthrough: p.passthrough,
    })
}

fn line_end(s: &str, from: usize) -> usize {
    let from = from.min(s.len());
    match s[from..].find('\n') {
        Some(i) => {
            let e = from + i;
            if e > from && s.as_bytes()[e - 1] == b'\r' {
                e - 1
            } else {
                e
            }
        }
        None => s.len(),
    }
}

fn is_blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

fn skip_blank(s: &str, from: usize) -> usize {
    let t = &s[from.min(s.len())..];
    from + (t.len() - t.trim_start_matches(is_blank).len())
}

/// The span of `s[from..to]` without blanks at both ends.
fn trim_span(s: &str, from: usize, to: usize) -> Span {
    let to = to.min(s.len());
    let from = from.min(to);
    let t = &s[from..to];
    let lead = t.len() - t.trim_start().len();
    let trimmed = t.trim();
    let start = from + lead;
    start..start + trimmed.len()
}

/// Case-insensitive keyword at `p`, followed by a blank (or the end of the line when
/// `eol_ok`). Returns the offset after the keyword.
fn keyword(s: &str, p: usize, kw: &str, eol_ok: bool) -> Option<usize> {
    let t = s.get(p..)?;
    let head = t.get(..kw.len())?;
    if !head.eq_ignore_ascii_case(kw) {
        return None;
    }
    let after = p + kw.len();
    match s[after..].chars().next() {
        None => eol_ok.then_some(after),
        Some(c) if c == '\n' || c == '\r' => eol_ok.then_some(after),
        Some(c) if c.is_whitespace() => Some(after),
        _ => None,
    }
}

/// An id: up to a blank, `:`, a brace, `;`, a comment, or a `--` (so `a-->b` splits).
fn id_end(s: &str, from: usize) -> usize {
    let t = &s[from..];
    let mut end = from;
    let mut it = t.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        let stop = c.is_whitespace()
            || matches!(c, ':' | '{' | '}' | ';')
            || t[i..].starts_with("%%")
            || (c == '-' && matches!(it.peek(), Some((_, '-'))));
        if stop {
            break;
        }
        end = from + i + c.len_utf8();
    }
    end
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id != STAR
}

impl<'a> Parser<'a> {
    fn pos(&self) -> usize {
        self.b.pos()
    }

    fn cur_scope(&self) -> ScopeId {
        self.stack.last().map_or(ROOT, |f| f.scope)
    }

    fn tok(&mut self, kind: TokKind, end: usize) {
        let p = self.pos();
        if end > p {
            self.b.token(kind, end - p);
        }
    }

    fn diag(&mut self, sev: Severity, span: Span, code: &'static str, msg: impl Into<String>) {
        self.diags.push(Diagnostic::new(sev, span, code, msg));
    }

    fn one_char(&self, at: usize) -> Span {
        let at = at.min(self.src.len());
        let n = self.src[at..].chars().next().map_or(0, char::len_utf8);
        at..at + n
    }

    /// Emit scanned parts as tokens, with whitespace tokens in the gaps.
    fn emit(&mut self, parts: &[(TokKind, Span)]) {
        for (kind, span) in parts {
            let gap_end = span.start.min(self.src.len());
            if gap_end > self.pos() {
                let gap = &self.src[self.pos()..gap_end];
                let k = if gap.trim().is_empty() { TokKind::Whitespace } else { TokKind::Other };
                self.tok(k, gap_end);
            }
            self.tok(*kind, span.end);
        }
    }

    fn preamble(&mut self, body: usize) {
        while self.pos() < body {
            let p = self.pos();
            let s = self.src;
            let end = line_end(s, p).min(body);
            let q = skip_blank(s, p).min(end);
            if q > p {
                self.tok(TokKind::Whitespace, q);
            } else if s[p..].starts_with('\n') {
                self.b.token(TokKind::Newline, 1);
            } else if s[p..].starts_with("\r\n") {
                self.b.token(TokKind::Newline, 2);
            } else if s[p..].starts_with("%%") {
                self.tok(TokKind::Comment, end.max(p + 1));
            } else {
                self.tok(TokKind::Other, end.max(p + 1));
            }
        }
    }

    fn header(&mut self) {
        let s = self.src;
        let p = skip_blank(s, self.pos());
        let found = [("stateDiagram-v2", Header::V2), ("stateDiagram", Header::V1)]
            .into_iter()
            .find(|(k, _)| {
                s[p..].starts_with(k)
                    && s[p + k.len()..]
                        .chars()
                        .next()
                        .is_none_or(|c| c.is_whitespace() || c == ';')
            });
        let Some((kw, h)) = found else {
            if p < s.len() {
                let sp = self.one_char(p);
                self.diag(Severity::Error, sp, "missing-header", "Expected `stateDiagram-v2` or `stateDiagram` to start the diagram.");
            }
            return;
        };
        self.m.header = h;
        self.tok(TokKind::Whitespace, p);
        let node = self.b.start_node(nk::HEADER);
        self.tok(TokKind::Word, p + kw.len());
        self.b.finish_node();
        self.m.header_src = Src {
            node: Some(node),
            span: p..p + kw.len(),
            ..Src::default()
        };
    }

    fn run(&mut self) {
        let s = self.src;
        while self.pos() < s.len() {
            let p = self.pos();
            let q = skip_blank(s, p);
            if q > p {
                self.tok(TokKind::Whitespace, q);
            } else if s[p..].starts_with('\n') {
                self.b.token(TokKind::Newline, 1);
            } else if s[p..].starts_with("\r\n") {
                self.b.token(TokKind::Newline, 2);
            } else if s[p..].starts_with('\r') {
                self.b.token(TokKind::Whitespace, 1);
            } else if s[p..].starts_with(';') {
                self.b.token(TokKind::Punct, 1);
            } else if s[p..].starts_with("%%") || s[p..].starts_with('#') {
                let e = line_end(s, p).max(p + 1);
                self.tok(TokKind::Comment, e);
            } else {
                self.statement(p);
            }
        }
    }

    // ---- dispatch ---------------------------------------------------------------------------

    fn statement(&mut self, p: usize) {
        let s = self.src;
        let rest = &s[p..];
        if rest.starts_with('}') {
            self.close(p);
            return;
        }
        if rest.starts_with("--") && !rest.starts_with("-->") {
            self.divider(p);
            return;
        }
        let scanned = if let Some(a) = keyword(s, p, "direction", false) {
            self.scan_direction(p, a)
        } else if let Some(r) = self.scan_styling(p) {
            r
        } else if let Some(a) = keyword(s, p, "state", false) {
            self.scan_state(p, a)
        } else if let Some(a) = keyword(s, p, "note", false) {
            self.scan_note(p, a)
        } else if let Some(r) = self.scan_acc(p) {
            r
        } else if let Some(r) = self.scan_other(p) {
            r
        } else {
            self.scan_id_stmt(p)
        };
        match scanned {
            Ok(sc) => self.apply(sc),
            Err((at, code, msg)) => {
                let e = line_end(s, p);
                self.error_stmt(p, e, at, code, msg);
            }
        }
    }

    /// `from..to` kept verbatim as an `ERROR` node, with a diagnostic at `at`.
    fn error_stmt(&mut self, from: usize, to: usize, at: usize, code: &'static str, msg: impl Into<String>) {
        let s = self.src;
        let mut to = to.max(from + s[from..].chars().next().map_or(0, char::len_utf8)).min(s.len());
        while to > from + 1 && s.as_bytes()[to - 1].is_ascii_whitespace() {
            to -= 1;
        }
        let sp = self.one_char(at.max(from));
        self.diag(Severity::Error, sp, code, msg);
        self.verbatim(from, to);
    }

    fn verbatim(&mut self, from: usize, to: usize) {
        self.tok(TokKind::Whitespace, from);
        let node = self.b.start_node(nk::ERROR);
        self.tok(TokKind::Other, to);
        self.b.finish_node();
        let text = self.src[from..to].to_string();
        self.passthrough.push(from..to);
        let scope = self.cur_scope();
        let mut st = self.m.new_stmt(StmtKind::Passthrough(text));
        st.src = Src {
            node: Some(node),
            span: from..to,
            ..Src::default()
        };
        self.m.scopes[scope].stmts.push(st);
    }

    // ---- scanning ----------------------------------------------------------------------------

    fn scan_direction(&self, p: usize, after: usize) -> Result<Scanned, Failure> {
        let s = self.src;
        let q = skip_blank(s, after);
        let e = id_end(s, q);
        let Some(d) = Dir::parse(&s[q..e]) else {
            return Err((q, "bad-direction", "Expected TB, BT, RL or LR after `direction`.".into()));
        };
        let end = trim_span(s, p, line_end(s, p)).end;
        Ok(Scanned {
            node: nk::DIRECTION,
            parts: vec![(TokKind::Word, p..after), (TokKind::Word, q..e), (TokKind::Other, e..end.max(e))],
            kind: StmtKind::Direction(d),
            span: p..end.max(e),
            label: None,
            label_ext: None,
            open: None,
        })
    }

    fn scan_styling(&self, p: usize) -> Option<Result<Scanned, Failure>> {
        let s = self.src;
        let le = line_end(s, p);
        let line = &s[p..le];
        let first = line.split_whitespace().next()?;
        if !matches!(first, "classDef" | "class" | "style") {
            return None;
        }
        // Reject `class1 ...`: the keyword must be followed by a blank.
        if !line[first.len()..].starts_with(is_blank) {
            return None;
        }
        let st = match parse_style_statement(line, p)? {
            Ok(st) => st,
            Err(d) => return Some(Err((d.span.start, "bad-style", d.message))),
        };
        let kind = match st.kind {
            StyleKind::ClassDef => StmtKind::ClassDef {
                names: st.names.iter().map(|n| n.text.clone()).collect(),
                css: st.value.text.clone(),
            },
            StyleKind::Class | StyleKind::CssClass => StmtKind::Class {
                targets: st.names.iter().map(|n| n.text.clone()).collect(),
                class: st.value.text.clone(),
            },
            StyleKind::Style => StmtKind::Style {
                target: st.names.first().map(|n| n.text.clone()).unwrap_or_default(),
                css: st.value.text.clone(),
            },
        };
        Some(Ok(Scanned {
            node: nk::STYLE,
            parts: vec![(TokKind::Word, st.span.clone())],
            kind,
            span: st.span,
            label: None,
            label_ext: None,
            open: None,
        }))
    }

    fn scan_acc(&self, p: usize) -> Option<Result<Scanned, Failure>> {
        let s = self.src;
        for (kw, title) in [("accTitle", true), ("accDescr", false)] {
            if !s[p..].starts_with(kw) {
                continue;
            }
            let q = skip_blank(s, p + kw.len());
            if s[q..].starts_with(':') {
                let ts = q + 1;
                let le = line_end(s, ts);
                let text = trim_span(s, ts, le);
                let kind = if title {
                    StmtKind::AccTitle(s[text.clone()].to_string())
                } else {
                    StmtKind::AccDescr(s[text.clone()].to_string())
                };
                let end = text.end.max(q + 1);
                return Some(Ok(Scanned {
                    node: nk::ACC,
                    parts: vec![(TokKind::Word, p..p + kw.len()), (TokKind::Punct, q..q + 1), (TokKind::Other, text)],
                    kind,
                    span: p..end,
                    label: None,
                    label_ext: None,
                    open: None,
                }));
            }
            if !title && s[q..].starts_with('{') {
                let Some(close) = s[q + 1..].find('}') else {
                    return Some(Err((q, "unterminated-acc", "`accDescr {` has no closing `}`.".into())));
                };
                let end = q + 1 + close + 1;
                let inner = &s[q + 1..q + 1 + close];
                let text = inner.lines().map(str::trim).collect::<Vec<_>>().join("\n").trim().to_string();
                return Some(Ok(Scanned {
                    node: nk::ACC,
                    parts: vec![(TokKind::Other, p..end)],
                    kind: StmtKind::AccDescr(text),
                    span: p..end,
                    label: None,
                    label_ext: None,
                    open: None,
                }));
            }
        }
        None
    }

    /// `click`, `hide empty description` and `scale`: understood, not modelled.
    fn scan_other(&self, p: usize) -> Option<Result<Scanned, Failure>> {
        let s = self.src;
        let hit = ["click", "hide", "scale"]
            .iter()
            .any(|k| keyword(s, p, k, false).is_some());
        if !hit {
            return None;
        }
        let end = trim_span(s, p, line_end(s, p)).end;
        Some(Ok(Scanned {
            node: nk::ERROR,
            parts: vec![(TokKind::Other, p..end)],
            kind: StmtKind::Passthrough(s[p..end].to_string()),
            span: p..end,
            label: None,
            label_ext: None,
            open: None,
        }))
    }

    /// An endpoint: `[*]` or an id, then `:::` classes. Pushes its parts; returns the end and the
    /// offset after it.
    fn scan_end(&self, p: usize, parts: &mut Parts) -> Result<(End, usize), Failure> {
        let s = self.src;
        let mut at = if s[p..].starts_with(STAR) {
            p + STAR.len()
        } else {
            id_end(s, p)
        };
        if at == p {
            return Err((p, "expected-state", "Expected a state name here.".into()));
        }
        let name = s[p..at].to_string();
        parts.push((TokKind::Word, p..at));
        let mut marks = Vec::new();
        while s[at..].starts_with(":::") {
            let c = id_end(s, at + 3);
            if c == at + 3 {
                return Err((at, "bad-class-mark", "Expected a class name after `:::`.".into()));
            }
            parts.push((TokKind::Punct, at..at + 3));
            parts.push((TokKind::Word, at + 3..c));
            marks.push(s[at + 3..c].to_string());
            at = c;
        }
        Ok((End { name, marks }, at))
    }

    fn scan_id_stmt(&self, p: usize) -> Result<Scanned, Failure> {
        let s = self.src;
        let le = line_end(s, p);
        let mut parts: Parts = Vec::new();
        let (a, mut at) = self.scan_end(p, &mut parts)?;
        let q = skip_blank(s, at);
        if s[q..].starts_with("-->") {
            parts.push((TokKind::Punct, q..q + 3));
            let r = skip_blank(s, q + 3);
            let (b, bend) = self.scan_end(r, &mut parts)?;
            at = bend;
            let mut label = None;
            let mut label_ext = None;
            let mut end = at;
            let c = skip_blank(s, at);
            if s[c..].starts_with(':') && !s[c..].starts_with(":::") {
                let text = trim_span(s, c + 1, le);
                parts.push((TokKind::Punct, c..c + 1));
                if !text.is_empty() {
                    parts.push((TokKind::Other, text.clone()));
                    end = text.end;
                    label_ext = Some(at..text.end);
                    label = Some(text);
                } else {
                    end = c + 1;
                }
            }
            let text = label.as_ref().map(|l| s[l.clone()].to_string());
            return Ok(Scanned {
                node: nk::TRANS,
                parts,
                kind: StmtKind::Trans(TransStmt {
                    eid: ElementId(0),
                    from: a,
                    to: b,
                    label: text,
                }),
                span: p..end,
                label,
                label_ext,
                open: None,
            });
        }
        if a.is_star() {
            return Err((p, "bad-start", "`[*]` must be followed by `-->` (or follow a `-->`).".into()));
        }
        if s[q..].starts_with(':') && !s[q..].starts_with(":::") {
            let text = trim_span(s, q + 1, le);
            if text.is_empty() {
                return Err((q, "empty-description", "A description needs text after the colon.".into()));
            }
            parts.push((TokKind::Punct, q..q + 1));
            parts.push((TokKind::Other, text.clone()));
            return Ok(Scanned {
                node: nk::STATE,
                parts,
                kind: StmtKind::State(StateStmt {
                    id: a.name,
                    form: Form::Colon,
                    desc: Some(s[text.clone()].to_string()),
                    stereo: None,
                    marks: a.marks,
                    body: None,
                }),
                span: p..text.end,
                label: Some(text.clone()),
                label_ext: Some(at..text.end),
                open: None,
            });
        }
        Ok(Scanned {
            node: nk::STATE,
            parts,
            kind: StmtKind::State(StateStmt {
                id: a.name,
                form: Form::Bare,
                desc: None,
                stereo: None,
                marks: a.marks,
                body: None,
            }),
            span: p..at,
            label: None,
            label_ext: None,
            open: None,
        })
    }

    fn scan_state(&self, p: usize, after: usize) -> Result<Scanned, Failure> {
        let s = self.src;
        let le = line_end(s, p);
        let mut parts: Parts = vec![(TokKind::Word, p..p + 5)];
        let q = skip_blank(s, after);
        let (id, desc, form, mut at, label) = if s[q..].starts_with('"') {
            let Some(close) = s[q + 1..].find('"') else {
                return Err((q, "unterminated-string", "This description has no closing quote.".into()));
            };
            let inner = q + 1..q + 1 + close;
            let e = q + close + 2;
            if e > le {
                return Err((q, "unterminated-string", "This description has no closing quote.".into()));
            }
            parts.push((TokKind::Str, q..e));
            let r = skip_blank(s, e);
            let Some(a) = keyword(s, r, "as", false) else {
                return Err((r, "expected-as", "Expected `as` and a state id after the description.".into()));
            };
            parts.push((TokKind::Word, r..a));
            let i0 = skip_blank(s, a);
            let ie = id_end(s, i0);
            if ie == i0 {
                return Err((i0, "expected-state", "Expected a state id after `as`.".into()));
            }
            parts.push((TokKind::Word, i0..ie));
            (s[i0..ie].to_string(), Some(s[inner.clone()].to_string()), Form::Alias, ie, Some(inner))
        } else {
            let ie = id_end(s, q);
            if ie == q {
                return Err((q, "expected-state", "Expected a state id after `state`.".into()));
            }
            parts.push((TokKind::Word, q..ie));
            (s[q..ie].to_string(), None, Form::Keyword, ie, None)
        };
        if !valid_id(&id) {
            return Err((q, "bad-state-id", "`[*]` cannot be declared as a state.".into()));
        }
        let r = skip_blank(s, at);
        let mut stereo = None;
        let mut form = form;
        let mut open = None;
        if form == Form::Keyword && (s[r..].starts_with("<<") || s[r..].starts_with("[[")) {
            let (close, word_start) = if s[r..].starts_with("<<") { (">>", r + 2) } else { ("]]", r + 2) };
            let Some(ci) = s[word_start..].find(close) else {
                return Err((r, "bad-stereotype", "Expected `<<choice>>`, `<<fork>>` or `<<join>>`.".into()));
            };
            let Some(st) = Stereo::parse(s[word_start..word_start + ci].trim()) else {
                return Err((r, "bad-stereotype", "Expected `<<choice>>`, `<<fork>>` or `<<join>>`.".into()));
            };
            let e = word_start + ci + 2;
            parts.push((TokKind::Punct, r..e));
            stereo = Some(st);
            form = Form::Stereo;
            at = e;
        } else if s[r..].starts_with('{') {
            parts.push((TokKind::Punct, r..r + 1));
            open = Some((r, p..at));
            at = r + 1;
        } else if r < le && !s[r..].starts_with("%%") && !s[r..].starts_with('#') && !s[r..].starts_with(';') {
            return Err((r, "bad-state-name", "A state name must be a single word: use `state \"long name\" as id`.".into()));
        }
        Ok(Scanned {
            node: if open.is_some() { nk::COMPOSITE } else { nk::STATE },
            parts,
            kind: StmtKind::State(StateStmt {
                id,
                form,
                desc,
                stereo,
                marks: Vec::new(),
                body: None,
            }),
            span: p..at,
            label,
            label_ext: None,
            open,
        })
    }

    fn scan_note(&self, p: usize, after: usize) -> Result<Scanned, Failure> {
        let s = self.src;
        let le = line_end(s, p);
        let q = skip_blank(s, after);
        let (side, sa) = if let Some(a) = keyword(s, q, "left", false) {
            (Side::Left, a)
        } else if let Some(a) = keyword(s, q, "right", false) {
            (Side::Right, a)
        } else {
            // A floating note (`note "text" as id`): kept verbatim.
            let end = trim_span(s, p, le).end;
            return Ok(Scanned {
                node: nk::ERROR,
                parts: vec![(TokKind::Other, p..end)],
                kind: StmtKind::Passthrough(s[p..end].to_string()),
                span: p..end,
                label: None,
                label_ext: None,
                open: None,
            });
        };
        let of = skip_blank(s, sa);
        let Some(oa) = keyword(s, of, "of", false) else {
            return Err((of, "bad-note", "Expected `left of` or `right of`.".into()));
        };
        let t0 = skip_blank(s, oa);
        let te = id_end(s, t0);
        if te == t0 {
            return Err((t0, "bad-note", "Expected the state the note belongs to.".into()));
        }
        let target = s[t0..te].to_string();
        let mut parts: Parts = vec![(TokKind::Word, p..p + 4), (TokKind::Word, q..sa), (TokKind::Word, of..oa), (TokKind::Word, t0..te)];
        let r = skip_blank(s, te);
        let note = |text: String, side, target: String| StmtKind::Note(NoteStmt { eid: ElementId(0), target, side, text });
        if s[r..].starts_with(':') {
            let text = trim_span(s, r + 1, le);
            if text.is_empty() {
                return Err((r, "bad-note", "A note needs text after the colon.".into()));
            }
            parts.push((TokKind::Punct, r..r + 1));
            parts.push((TokKind::Other, text.clone()));
            return Ok(Scanned {
                node: nk::NOTE,
                parts,
                kind: note(s[text.clone()].to_string(), side, target),
                span: p..text.end,
                label: Some(text),
                label_ext: None,
                open: None,
            });
        }
        // Block form: text up to a line that starts with `end note`.
        let mut lines: Vec<String> = Vec::new();
        let first = trim_span(s, r, le);
        if !first.is_empty() {
            lines.push(s[first].to_string());
        }
        let mut at = le;
        loop {
            let Some(i) = s[at..].find('\n') else {
                return Err((p, "unterminated-note", "This note block has no closing `end note`.".into()));
            };
            let ls_raw = at + i + 1;
            let le2 = line_end(s, ls_raw);
            let ls = skip_blank(s, ls_raw);
            let is_end = s.get(ls..ls + 8).is_some_and(|t| t.eq_ignore_ascii_case("end note"))
                && s[ls + 8..].chars().next().is_none_or(|c| !c.is_alphanumeric() && c != '_');
            if is_end {
                let end = ls + 8;
                parts.push((TokKind::Other, r..end));
                while lines.last().is_some_and(String::is_empty) {
                    lines.pop();
                }
                let start = lines.iter().take_while(|l| l.is_empty()).count();
                return Ok(Scanned {
                    node: nk::NOTE,
                    parts,
                    kind: note(lines[start..].join("\n"), side, target),
                    span: p..end,
                    label: None,
                    label_ext: None,
                    open: None,
                });
            }
            lines.push(s[trim_span(s, ls_raw, le2)].to_string());
            at = le2;
        }
    }

    // ---- applying ---------------------------------------------------------------------------

    fn apply(&mut self, sc: Scanned) {
        let p = sc.span.start;
        if sc.open.is_some() && self.stack.len() >= MAX_DEPTH {
            let e = line_end(self.src, p);
            self.error_stmt(p, e, p, "nesting-too-deep", format!("Composite states nest at most {MAX_DEPTH} deep."));
            return;
        }
        self.tok(TokKind::Whitespace, p);
        let node = self.b.start_node(sc.node);
        self.emit(&sc.parts);
        let scope = self.cur_scope();
        let mut kind = sc.kind;
        let is_comp = sc.open.is_some();
        if matches!(kind, StmtKind::Passthrough(_)) {
            self.passthrough.push(sc.span.clone());
        }
        let mut new_scope = None;
        if let (StmtKind::State(st), Some((open, header))) = (&mut kind, &sc.open) {
            if !self.composites.insert(st.id.clone()) {
                self.diag(Severity::Warning, header.clone(), "duplicate-composite", format!("`{}` already has a body; this one is kept verbatim.", st.id));
            }
            let sid = self.m.new_scope();
            new_scope = Some(sid);
            st.body = Some(Body {
                scopes: vec![sid],
                header: header.clone(),
                open: *open,
                close: 0,
            });
        }
        let mut stmt = self.m.new_stmt(kind);
        stmt.src = Src {
            node: Some(node),
            span: sc.span,
            label: sc.label,
            label_ext: sc.label_ext,
        };
        let idx = self.m.scopes[scope].stmts.len();
        let header = sc.open.map(|(_, h)| h);
        self.m.scopes[scope].stmts.push(stmt);
        if is_comp {
            if let (Some(sid), Some(header)) = (new_scope, header) {
                self.stack.push(Frame {
                    scope: sid,
                    parent_scope: scope,
                    parent_idx: idx,
                    header,
                });
            }
        } else {
            self.b.finish_node();
        }
    }

    fn close(&mut self, p: usize) {
        let Some(f) = self.stack.pop() else {
            self.error_stmt(p, p + 1, p, "unexpected-brace", "This `}` closes nothing.");
            return;
        };
        self.tok(TokKind::Whitespace, p);
        self.tok(TokKind::Punct, p + 1);
        self.b.finish_node();
        self.close_frame(&f, Some(p));
    }

    fn close_frame(&mut self, f: &Frame, close: Option<usize>) {
        let end = close.map_or_else(|| trim_span(self.src, 0, self.src.len()).end, |c| c + 1);
        let last_empty = {
            let StmtKind::State(st) = &self.m.scopes[f.parent_scope].stmts[f.parent_idx].kind else { return };
            st.body.as_ref().is_some_and(|b| b.scopes.len() > 1 && b.scopes.last().is_some_and(|&l| self.m.scopes[l].stmts.is_empty()))
        };
        if last_empty {
            let sp = f.header.clone();
            self.diag(Severity::Error, sp, "empty-region", "The last region of a concurrent state needs a statement after `--`.");
        }
        let stmt = &mut self.m.scopes[f.parent_scope].stmts[f.parent_idx];
        stmt.src.span.end = end.max(stmt.src.span.start);
        if let StmtKind::State(st) = &mut stmt.kind {
            if let (Some(b), Some(c)) = (&mut st.body, close) {
                b.close = c;
            }
        }
    }

    fn divider(&mut self, p: usize) {
        let Some(f) = self.stack.last() else {
            let e = line_end(self.src, p);
            self.error_stmt(p, e, p, "divider-outside-composite", "`--` separates regions inside a composite state.");
            return;
        };
        let (parent_scope, parent_idx) = (f.parent_scope, f.parent_idx);
        self.tok(TokKind::Whitespace, p);
        let node = self.b.start_node(nk::DIVIDER);
        self.tok(TokKind::Punct, p + 2);
        self.b.finish_node();
        let sid = self.m.new_scope();
        self.m.scopes[sid].divider = Src {
            node: Some(node),
            span: p..p + 2,
            ..Src::default()
        };
        if let StmtKind::State(st) = &mut self.m.scopes[parent_scope].stmts[parent_idx].kind {
            if let Some(b) = &mut st.body {
                b.scopes.push(sid);
            }
        }
        if let Some(f) = self.stack.last_mut() {
            f.scope = sid;
        }
    }

    fn finish(&mut self) {
        while let Some(f) = self.stack.pop() {
            let sp = f.header.clone();
            self.diag(Severity::Error, sp, "unterminated-composite", "This composite state has no closing `}`.");
            self.close_frame(&f, None);
        }
    }
}
