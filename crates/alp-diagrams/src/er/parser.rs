//! The ER parser: text to [`Er`] plus a lossless CST.
//!
//! The statement loop is iterative (subgraph nesting is a scope stack capped at
//! [`MAX_DEPTH`]), every step consumes at least one byte, and a statement that does not scan
//! becomes one `ERROR` node covering the rest of its line, so hostile input costs linear time.
//! Several statements may share a line, as in Mermaid's own lexer, which skips blanks between
//! all tokens.

use super::model::{
    nk, AliasSite, AttrBlock, ClassAssign, ClassDef, DirStmt, End, Er, Mention, Passthrough,
    Relationship, StyleStmt as ModelStyle, SubSpans, Subgraph,
};
use super::stmt::{self, EntityStmt, RelStmt, Stmt};
use super::syntax::{eat_name, is_name_char, is_quotable, Dir};
use alp_core::{ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::cst::{CstBuilder, TokKind};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::scan::{Scanner, MAX_DEPTH, MAX_INPUT};
use alp_mermaid_common::styling::{parse_style_statement, StyleKind};
use alp_mermaid_common::{Diagnostic, Severity};
use std::collections::HashMap;

struct P<'a> {
    src: &'a str,
    b: CstBuilder,
    er: Er,
    diags: Vec<Diagnostic>,
    passthrough: Vec<Span>,
    /// Open subgraphs, as indices into `er.subgraphs`.
    open: Vec<usize>,
    /// Subgraph headers beyond [`MAX_DEPTH`] whose `end` is still to come.
    overflow: usize,
    /// Which subgraphs are complete (their `end` was read).
    closed: Vec<bool>,
    /// Subgraphs each entity is mentioned in.
    scopes: HashMap<String, Vec<usize>>,
    header_seen: bool,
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
    let mut p = P {
        src,
        b: CstBuilder::new(src),
        er: Er::new(),
        diags: Vec::new(),
        passthrough: Vec::new(),
        open: Vec::new(),
        overflow: 0,
        closed: Vec::new(),
        scopes: HashMap::new(),
        header_seen: false,
    };
    p.emit_to(body);
    p.run(body);
    p.finish();
    let mut diags = p.diags;
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    let cst = p.b.finish();
    p.er.assign_ids();
    ParseOutcome::Parsed(ParseOutput {
        model: Some(Box::new(p.er)),
        cst: Some(cst),
        diagnostics: diags,
        passthrough: p.passthrough,
    })
}

/// The end of the line that contains `pos` (before `\r\n` or `\n`).
fn line_end(src: &str, pos: usize) -> usize {
    let r = &src[pos.min(src.len())..];
    let n = match r.find('\n') {
        Some(i) if i > 0 && r.as_bytes()[i - 1] == b'\r' => i - 1,
        Some(i) => i,
        None => r.len(),
    };
    pos + n
}

/// Case-insensitive keyword with a word boundary after it.
fn eat_kw(sc: &mut Scanner<'_>, kw: &str) -> Option<Span> {
    let r = sc.rest();
    let head = r.get(..kw.len())?;
    let boundary = r[kw.len()..]
        .chars()
        .next()
        .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
    if head.eq_ignore_ascii_case(kw) && boundary {
        sc.eat(head)
    } else {
        None
    }
}

impl<'a> P<'a> {
    // ---- CST ---------------------------------------------------------------------------

    /// Tokenise `[b.pos(), to)` generically: blanks, line breaks, comments, strings, words and
    /// punctuation. Used for the gaps between statements and for statements themselves.
    fn emit_to(&mut self, to: usize) {
        let to = to.min(self.src.len());
        while self.b.pos() < to {
            let p = self.b.pos();
            let rest = &self.src[p..to];
            let Some(c) = rest.chars().next() else { break };
            let (kind, len) = if rest.starts_with("\r\n") {
                (TokKind::Newline, 2)
            } else if c == '\n' {
                (TokKind::Newline, 1)
            } else if c == ' ' || c == '\t' || c == '\r' {
                let n = rest.bytes().take_while(|b| matches!(b, b' ' | b'\t' | b'\r')).count();
                let n = if rest[..n].ends_with('\r') && rest[n..].starts_with('\n') { n - 1 } else { n };
                (TokKind::Whitespace, n.max(1))
            } else if rest.starts_with("%%") {
                (TokKind::Comment, rest.find(['\r', '\n']).unwrap_or(rest.len()))
            } else if c == '"' {
                match rest[1..].find('"') {
                    Some(i) => (TokKind::Str, i + 2),
                    None => (TokKind::Punct, 1),
                }
            } else if is_name_char(c) {
                let n: usize = rest.chars().take_while(|c| is_name_char(*c)).map(char::len_utf8).sum();
                (TokKind::Word, n)
            } else {
                (TokKind::Punct, c.len_utf8())
            };
            self.b.token(kind, len);
        }
    }

    /// A leaf CST node of `kind` covering `start..end`.
    fn leaf(&mut self, kind: alp_mermaid_common::cst::NodeKind, start: usize, end: usize) {
        self.emit_to(start);
        self.b.start_node(kind);
        self.emit_to(end);
        self.b.finish_node();
    }

    fn scope_name(&self) -> Option<String> {
        self.open.last().map(|&i| self.er.subgraphs[i].name.clone())
    }

    fn diag(&mut self, span: Span, code: &'static str, msg: impl Into<String>) {
        self.diags.push(Diagnostic::new(Severity::Error, span, code, msg));
    }

    /// Keep `start..` to the end of the line verbatim as an `ERROR` node, after reporting `d`.
    fn error_stmt(&mut self, sc: &mut Scanner<'a>, start: usize, d: Diagnostic) {
        self.diags.push(d);
        sc.rest_of_line();
        let mut end = sc.pos().max(line_end(self.src, start)).max(start + 1).min(self.src.len());
        while end > start + 1 && self.src.as_bytes()[end - 1].is_ascii_whitespace() {
            end -= 1;
        }
        while !self.src.is_char_boundary(end) {
            end += 1;
        }
        self.verbatim(start, end);
        *sc = Scanner::new(self.src, end);
    }

    /// An `ERROR` node and a passthrough entry for `start..end`.
    fn verbatim(&mut self, start: usize, end: usize) {
        self.leaf(nk::ERROR, start, end);
        self.passthrough.push(start..end);
        let lines = self.src[start..end].lines().map(|l| l.trim().to_owned()).collect();
        let scope = self.scope_name();
        self.er.passthrough.push(Passthrough { lines, span: start..end, scope });
    }

    // ---- the statement loop --------------------------------------------------------------

    fn run(&mut self, from: usize) {
        let mut sc = Scanner::new(self.src, from);
        let mut after_stmt = false;
        loop {
            sc.skip_spaces();
            if sc.eof() {
                break;
            }
            if sc.newline().is_some() {
                after_stmt = false;
                continue;
            }
            if sc.rest().starts_with('\r') {
                sc.eat("\r");
                continue;
            }
            if sc.rest().starts_with("%%") {
                // A comment (or a stray `%%{ }%%` directive) is trivia; after a statement it is
                // an error in Mermaid.
                let span = sc.rest_of_line();
                if after_stmt {
                    self.diag(span, "trailing-comment", "Mermaid does not accept a comment after a statement; put it on its own line.");
                }
                continue;
            }
            self.statement(&mut sc);
            after_stmt = true;
        }
    }

    fn statement(&mut self, sc: &mut Scanner<'a>) {
        let start = sc.pos();
        if !self.header_seen {
            self.header(sc, start);
            return;
        }
        if eat_kw(&mut sc.clone(), "subgraph").is_some() {
            return self.subgraph(sc, start);
        }
        if eat_kw(&mut sc.clone(), "end").is_some() {
            return self.end(sc, start);
        }
        if eat_kw(&mut sc.clone(), "direction").is_some() {
            return self.direction(sc, start);
        }
        if self.acc(sc, start) {
            return;
        }
        let line = &self.src[start..line_end(self.src, start)];
        if let Some(parsed) = parse_style_statement(line, start) {
            match parsed {
                Ok(s) if s.kind != StyleKind::CssClass => return self.styling(sc, start, s),
                Ok(_) => {}
                Err(d) => return self.error_stmt(sc, start, d),
            }
        }
        match stmt::scan(sc) {
            Ok(Stmt::Entity(e)) => self.entity_stmt(start, e),
            Ok(Stmt::Rel(r)) => self.rel_stmt(start, r),
            Err(d) => self.error_stmt(sc, start, d),
        }
    }

    fn header(&mut self, sc: &mut Scanner<'a>, start: usize) {
        match eat_kw(sc, "erDiagram") {
            Some(span) => {
                self.header_seen = true;
                self.er.header_span = span.clone();
                self.leaf(nk::HEADER, span.start, span.end);
            }
            None => {
                let d = Diagnostic::new(
                    Severity::Error,
                    start..start + 1,
                    "missing-header",
                    "Expected `erDiagram` to start the diagram.",
                );
                self.header_seen = true;
                self.error_stmt(sc, start, d);
            }
        }
    }

    // ---- entities and relationships ------------------------------------------------------

    fn closed_subgraph(&self, name: &str) -> bool {
        self.er
            .subgraphs
            .iter()
            .zip(&self.closed)
            .any(|(s, c)| *c && s.name == name)
    }

    /// Get or create the entity `name` and note where it was mentioned.
    fn touch(&mut self, name: &str) {
        let scope = self.open.last().copied();
        if !self.er.entities.contains_key(name) {
            let seq = self.er.bump_seq();
            let mut e = super::model::Entity::new(name);
            e.seq = seq;
            self.er.entities.insert(name.to_owned(), e);
        }
        if let Some(i) = scope {
            let v = self.scopes.entry(name.to_owned()).or_default();
            if !v.contains(&i) {
                v.push(i);
            }
        }
    }

    fn add_classes(&mut self, name: &str, classes: &[String]) {
        if let Some(e) = self.er.entities.get_mut(name) {
            for c in classes {
                if !e.classes.contains(c) {
                    e.classes.push(c.clone());
                }
            }
        }
    }

    fn entity_stmt(&mut self, start: usize, st: EntityStmt) {
        self.diags.extend(st.diags);
        let stmt = start..st.end;
        let name = st.name.text.clone();
        self.touch(&name);
        self.add_classes(&name, &st.classes);
        if let Some(e) = self.er.entities.get_mut(&name) {
            e.mentions.push(Mention { span: st.name.span.clone(), stmt: stmt.clone() });
            e.decls.push(stmt.clone());
            if let Some((tok, bracket)) = st.alias {
                if e.alias.is_none() {
                    e.alias = Some(tok.text.clone());
                }
                e.alias_sites.push(AliasSite { bracket, inner: tok.span });
            }
            if let Some(b) = st.block {
                e.attrs.extend(b.attrs);
                e.blocks.push(AttrBlock { stmt: stmt.clone(), open: b.open, close: b.close });
            }
        }
        self.leaf(nk::ENTITY, start, st.end);
    }

    fn rel_stmt(&mut self, start: usize, st: RelStmt) {
        let stmt = start..st.end;
        let scope = self.scope_name();
        let mut ends = Vec::new();
        for (tok, classes) in [(&st.a, &st.a_classes), (&st.b, &st.b_classes)] {
            let sub = self.closed_subgraph(&tok.text);
            if !sub {
                self.touch(&tok.text);
                self.add_classes(&tok.text, classes);
                if let Some(e) = self.er.entities.get_mut(&tok.text) {
                    e.mentions.push(Mention { span: tok.span.clone(), stmt: stmt.clone() });
                }
            }
            ends.push(End { name: tok.text.clone(), sub });
        }
        let seq = self.er.bump_seq();
        let to = ends.pop().unwrap_or(End { name: String::new(), sub: false });
        let from = ends.pop().unwrap_or(End { name: String::new(), sub: false });
        self.er.relationships.push(Relationship {
            eid: alp_core::ElementId(0),
            seq,
            from,
            to,
            op: st.op,
            label: st.label,
            scope,
            spans: super::model::RelSpans {
                stmt,
                from: st.a.span,
                to: st.b.span,
                op: st.op_span,
                label: st.label_span,
            },
        });
        self.leaf(nk::REL, start, st.end);
    }

    // ---- subgraphs and directions --------------------------------------------------------

    /// `subgraph id`, `subgraph id [title words]`, optionally ended by `;`.
    fn subgraph(&mut self, sc: &mut Scanner<'a>, start: usize) {
        let kw = eat_kw(sc, "subgraph").unwrap_or(start..start);
        sc.skip_spaces();
        let id = match eat_name(sc) {
            Ok(t) => t,
            Err(_) => {
                let d = Diagnostic::new(Severity::Error, kw, "bad-subgraph", "Expected a subgraph id after `subgraph`; put ids with spaces in quotes.");
                return self.error_stmt(sc, start, d);
            }
        };
        sc.skip_spaces();
        let mut bracket = None;
        let mut title = None;
        if let Some(open) = sc.eat("[") {
            let mut parts: Vec<String> = Vec::new();
            let inner_start = sc.pos();
            loop {
                sc.skip_spaces();
                if let Some(close) = sc.eat("]") {
                    bracket = Some((open.start..close.end, inner_start..close.start));
                    break;
                }
                if sc.rest().starts_with('"') {
                    match sc.quoted() {
                        Some((_, inner)) if is_quotable(sc.text(&inner)) => parts.push(sc.text(&inner).to_owned()),
                        _ => break,
                    }
                } else if let Some(w) = sc.ident(is_name_char) {
                    parts.push(sc.text(&w).to_owned());
                } else {
                    break;
                }
            }
            if bracket.is_none() || parts.is_empty() {
                let d = Diagnostic::new(Severity::Error, open, "bad-subgraph", "Expected a title and a closing `]`.");
                return self.error_stmt(sc, start, d);
            }
            title = Some(parts.join(" "));
        }
        let header_end = sc.pos();
        sc.skip_spaces();
        let semi = sc.eat(";");
        sc.skip_spaces();
        let rest = sc.rest();
        if !(rest.is_empty() || rest.starts_with(['\n', '\r']) || rest.starts_with("%%")) {
            let at = sc.pos();
            let d = Diagnostic::new(Severity::Error, at..at + 1, "bad-subgraph", "A subgraph header takes one id and an optional `[title]`.");
            return self.error_stmt(sc, start, d);
        }
        let header_end = semi.map_or(header_end, |s| s.end);
        if self.open.len() >= MAX_DEPTH {
            self.overflow += 1;
            let d = Diagnostic::new(Severity::Error, start..header_end, "nesting-too-deep", "Subgraphs are nested too deeply.");
            return self.error_stmt(sc, start, d);
        }
        if self.er.subgraph(&id.text).is_some() {
            self.diag(id.span.clone(), "duplicate-subgraph", format!("There is already a subgraph `{}`.", id.text));
        }
        let seq = self.er.bump_seq();
        let mut sg = Subgraph::new(&id.text);
        sg.seq = seq;
        sg.title = title;
        sg.parent = self.scope_name();
        sg.spans = SubSpans {
            header: start..header_end,
            id: id.span,
            bracket: bracket.as_ref().map(|b| b.0.clone()),
            title_inner: bracket.map(|b| b.1),
            end_kw: 0..0,
            block: start..header_end,
        };
        self.er.subgraphs.push(sg);
        self.closed.push(false);
        self.open.push(self.er.subgraphs.len() - 1);
        self.emit_to(start);
        self.b.start_node(nk::SUBGRAPH);
        self.emit_to(header_end);
    }

    fn end(&mut self, sc: &mut Scanner<'a>, start: usize) {
        let kw = eat_kw(sc, "end").unwrap_or(start..start);
        if self.overflow > 0 {
            self.overflow -= 1;
            return self.verbatim(start, kw.end);
        }
        let Some(idx) = self.open.pop() else {
            let d = Diagnostic::new(Severity::Error, kw.clone(), "stray-end", "This `end` has no matching `subgraph`.");
            self.diags.push(d);
            return self.verbatim(start, kw.end);
        };
        let sg = &mut self.er.subgraphs[idx];
        sg.spans.end_kw = kw.clone();
        sg.spans.block = sg.spans.header.start..kw.end;
        self.closed[idx] = true;
        self.emit_to(kw.end);
        self.b.finish_node();
    }

    fn direction(&mut self, sc: &mut Scanner<'a>, start: usize) {
        let kw = eat_kw(sc, "direction").unwrap_or(start..start);
        sc.skip_spaces();
        let value = sc.ident(|c| c.is_ascii_alphabetic());
        let Some((v, dir)) = value.and_then(|v| Dir::parse(sc.text(&v)).map(|d| (v, d))) else {
            let d = Diagnostic::new(Severity::Error, kw, "bad-direction", "Expected a direction after `direction`: TB, BT, RL or LR.");
            return self.error_stmt(sc, start, d);
        };
        let scope = self.scope_name();
        self.er.dirs.push(DirStmt { stmt: start..v.end, value: v.clone(), scope, dir });
        self.leaf(nk::DIRECTION, start, v.end);
    }

    // ---- accessibility and styling -------------------------------------------------------

    /// `accTitle: …`, `accDescr: …` and `accDescr { … }`, kept verbatim. False when the line
    /// does not start with one of them.
    fn acc(&mut self, sc: &mut Scanner<'a>, start: usize) -> bool {
        let mut probe = sc.clone();
        let is_title = eat_kw(&mut probe, "accTitle").is_some();
        if !is_title {
            probe = sc.clone();
            if eat_kw(&mut probe, "accDescr").is_none() {
                return false;
            }
        }
        probe.skip_spaces();
        let end = if probe.eat(":").is_some() {
            let mut e = line_end(self.src, probe.pos());
            while e > start && self.src.as_bytes()[e - 1].is_ascii_whitespace() {
                e -= 1;
            }
            e
        } else if !is_title && probe.rest().starts_with('{') {
            match probe.rest().find('}') {
                Some(i) => probe.pos() + i + 1,
                None => {
                    let d = Diagnostic::new(Severity::Error, start..start + 8, "unterminated-block", "This `accDescr {` block has no closing `}`.");
                    self.error_stmt(sc, start, d);
                    return true;
                }
            }
        } else {
            return false;
        };
        *sc = Scanner::new(self.src, end);
        let lines = self.src[start..end].lines().map(|l| l.trim().to_owned()).collect();
        let scope = self.scope_name();
        self.er.passthrough.push(Passthrough { lines, span: start..end, scope });
        self.leaf(nk::ACC, start, end);
        true
    }

    fn styling(&mut self, sc: &mut Scanner<'a>, start: usize, s: alp_mermaid_common::styling::StyleStmt) {
        let span = s.span.clone();
        match s.kind {
            StyleKind::ClassDef => self.er.class_defs.push(ClassDef {
                names: s.names.iter().map(|n| n.text.clone()).collect(),
                css: s.value.text.clone(),
                span: span.clone(),
            }),
            StyleKind::Class | StyleKind::CssClass => self.er.class_assigns.push(ClassAssign {
                targets: s.names.iter().map(|n| (n.text.clone(), n.span.clone())).collect(),
                class: s.value.text.clone(),
                span: span.clone(),
            }),
            StyleKind::Style => {
                if let Some(t) = s.names.first() {
                    self.er.styles.push(ModelStyle {
                        target: (t.text.clone(), t.span.clone()),
                        css: s.value.text.clone(),
                        span: span.clone(),
                    });
                }
            }
        }
        let mut end = span.end;
        let mut after = Scanner::new(self.src, end);
        after.skip_spaces();
        if let Some(semi) = after.eat(";") {
            end = semi.end;
        }
        *sc = Scanner::new(self.src, end);
        self.leaf(nk::STYLING, start, end);
    }

    // ---- end of input --------------------------------------------------------------------

    fn finish(&mut self) {
        let eof = self.src.trim_end().len();
        for i in std::mem::take(&mut self.open) {
            let h = self.er.subgraphs[i].spans.header.clone();
            self.diag(h.clone(), "unterminated-subgraph", "This `subgraph` has no matching `end`.");
            self.er.subgraphs[i].spans.block = h.start..eof.max(h.end);
        }
        // An entity belongs to the first subgraph, in the order they end, that mentions it.
        let completes = |er: &Er, i: usize| er.subgraphs[i].spans.block.end;
        for (name, idxs) in &self.scopes {
            let best = idxs.iter().copied().min_by_key(|&i| completes(&self.er, i));
            if let (Some(i), Some(e)) = (best, self.er.entities.get_mut(name)) {
                e.parent = Some(self.er.subgraphs[i].name.clone());
            }
        }
        let dirs = self.er.dirs.clone();
        for d in &dirs {
            match &d.scope {
                None => self.er.direction = Some(d.dir),
                Some(name) => {
                    if let Some(sg) = self.er.subgraphs.iter_mut().find(|s| &s.name == name) {
                        sg.direction = Some(d.dir);
                    }
                }
            }
        }
    }
}
