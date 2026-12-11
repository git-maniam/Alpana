//! The Requirement parser: text to [`Requirement`] plus a lossless CST.
//!
//! The statement loop is iterative, every step consumes at least one byte, and a statement that
//! does not scan becomes one `ERROR` node covering the rest of its line, so hostile input costs
//! linear time. A requirement or element block is one CST node; a bad line inside it is reported
//! and left out of the model, and the block still ends at its `}`. The grammar follows the pinned
//! `mmdc` (see [`super::syntax`]), including its quirks: a field value runs to the end of the
//! line, `;` and `%%` after a relation become part of the name, and trailing blanks after the
//! `{` are an error.

use super::model::{
    nk, ClassAssign, ClassDef, DirStmt, Node, NodeKind, NodeSpans, Passthrough, RelSpans, Relation,
    Requirement, Site, StyleStmt as ModelStyle,
};
use super::syntax::{
    canon_rel, canon_req_type, canon_risk, canon_verify, is_bare, is_forbidden, Dir, Key,
    MAX_VALUE,
};
use alp_core::{ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::cst::{CstBuilder, TokKind};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::scan::{Scanner, MAX_INPUT};
use alp_mermaid_common::styling::{parse_style_statement, StyleKind};
use alp_mermaid_common::{Diagnostic, Severity};

struct P<'a> {
    src: &'a str,
    b: CstBuilder,
    m: Requirement,
    diags: Vec<Diagnostic>,
    passthrough: Vec<Span>,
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
        m: Requirement::new(),
        diags: Vec::new(),
        passthrough: Vec::new(),
        header_seen: false,
    };
    p.emit_to(body);
    p.run(body);
    p.finish();
    let mut diags = p.diags;
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    let cst = p.b.finish();
    p.m.assign_ids();
    ParseOutcome::Parsed(ParseOutput {
        model: Some(Box::new(p.m)),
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

/// The maximal run of ASCII letters, digits and `_` at the scanner.
fn word_at<'a>(sc: &Scanner<'a>) -> &'a str {
    let r = sc.rest();
    let n = r
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
        .count();
    &r[..n]
}

/// True at the end of a line or the input.
fn at_eol(sc: &Scanner<'_>) -> bool {
    let r = sc.rest();
    r.is_empty() || r.starts_with(['\n', '\r'])
}

fn bad(span: Span, code: &'static str, msg: &str) -> Diagnostic {
    Diagnostic::new(Severity::Error, span, code, msg)
}

/// A name or value token: its text without quotes and the span with quotes.
struct Tok {
    text: String,
    span: Span,
}

impl<'a> P<'a> {
    // ---- CST ---------------------------------------------------------------------------

    /// Tokenise `[b.pos(), to)` generically: blanks, line breaks, comments, strings, words and
    /// punctuation.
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
            } else if rest.starts_with("%%") || c == '#' {
                (TokKind::Comment, rest.find(['\r', '\n']).unwrap_or(rest.len()))
            } else if c == '"' {
                match rest[1..].find('"') {
                    Some(i) => (TokKind::Str, i + 2),
                    None => (TokKind::Punct, 1),
                }
            } else if c.is_alphanumeric() || c == '_' {
                let n: usize = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .map(char::len_utf8)
                    .sum();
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

    fn diag(&mut self, d: Diagnostic) {
        self.diags.push(d);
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
        self.m.passthrough.push(Passthrough { lines, span: start..end, after_nodes: false });
    }

    // ---- the statement loop --------------------------------------------------------------

    fn run(&mut self, from: usize) {
        let mut sc = Scanner::new(self.src, from);
        loop {
            sc.skip_spaces();
            if sc.eof() {
                break;
            }
            if sc.newline().is_some() {
                continue;
            }
            if sc.rest().starts_with('\r') {
                sc.eat("\r");
                continue;
            }
            if sc.rest().starts_with("%%") || sc.rest().starts_with('#') {
                sc.rest_of_line();
                continue;
            }
            self.statement(&mut sc);
        }
    }

    fn statement(&mut self, sc: &mut Scanner<'a>) {
        let start = sc.pos();
        if !self.header_seen {
            return self.header(sc, start);
        }
        let word = word_at(sc);
        if word.eq_ignore_ascii_case("direction") {
            let mut probe = sc.clone();
            probe.eat(word);
            let gap = probe.skip_spaces();
            if !gap.is_empty() && probe.rest().starts_with(|c: char| c.is_ascii_alphabetic()) {
                return self.direction(sc, start);
            }
        }
        if self.acc(sc, start) {
            return;
        }
        let line = &self.src[start..line_end(self.src, start)];
        if let Some(parsed) = parse_style_statement(line, start) {
            return match parsed {
                Ok(s) if s.kind != StyleKind::CssClass => self.styling(sc, start, s),
                Ok(s) => {
                    let d = bad(s.keyword, "bad-statement", "`cssClass` is not part of the Requirement diagram; use `class`.");
                    self.error_stmt(sc, start, d);
                }
                Err(d) => self.error_stmt(sc, start, d),
            };
        }
        let is_block = (canon_req_type(word).is_some() || word.eq_ignore_ascii_case("element"))
            && sc.rest()[word.len()..].starts_with([' ', '\t', '"']);
        if is_block {
            self.block(sc, start, word.len());
        } else {
            self.relation(sc, start);
        }
    }

    fn header(&mut self, sc: &mut Scanner<'a>, start: usize) {
        self.header_seen = true;
        let word = word_at(sc);
        if word.eq_ignore_ascii_case("requirementDiagram") {
            let span = sc.eat(word).unwrap_or(start..start);
            self.m.header_span = span.clone();
            self.leaf(nk::HEADER, span.start, span.end);
        } else {
            let d = bad(start..start + 1, "missing-header", "Expected `requirementDiagram` to start the diagram.");
            self.error_stmt(sc, start, d);
        }
    }

    // ---- names and values ------------------------------------------------------------------

    /// A name: quoted (not empty) or bare (up to the next forbidden character, trimmed).
    fn name_tok(&self, sc: &mut Scanner<'a>) -> Result<Tok, Diagnostic> {
        let at = sc.pos();
        if sc.rest().starts_with('"') {
            return match sc.quoted() {
                Some((whole, inner)) if !inner.is_empty() && inner.len() <= MAX_VALUE => {
                    Ok(Tok { text: sc.text(&inner).to_owned(), span: whole })
                }
                Some((whole, _)) => Err(bad(whole, "bad-name", "A quoted name must not be empty.")),
                None => Err(bad(at..at + 1, "unterminated-string", "This string has no closing quote.")),
            };
        }
        let raw = sc.until(is_forbidden);
        let text = sc.text(&raw).trim_end();
        let span = raw.start..raw.start + text.len();
        if !is_bare(text) {
            let msg = "A name starts with an ASCII letter, digit or `_`, has no `{ < > - = , :`, and is not a keyword; put anything else in quotes.";
            return Err(bad(if span.is_empty() { at..at + 1 } else { span }, "bad-name", msg));
        }
        Ok(Tok { text: text.to_owned(), span })
    }

    /// The value of a field: quoted (not empty) or bare to the end of the line.
    fn value_tok(&self, sc: &mut Scanner<'a>) -> Result<Tok, Diagnostic> {
        let at = sc.pos();
        if sc.rest().starts_with('"') {
            return match sc.quoted() {
                Some((whole, inner)) if !inner.is_empty() && inner.len() <= MAX_VALUE => {
                    Ok(Tok { text: sc.text(&inner).to_owned(), span: whole })
                }
                Some((whole, _)) => Err(bad(whole, "bad-value", "A quoted value must not be empty.")),
                None => Err(bad(at..at + 1, "unterminated-string", "This string has no closing quote.")),
            };
        }
        let raw = sc.until(is_forbidden);
        let text = sc.text(&raw).trim_end();
        let span = raw.start..raw.start + text.len();
        if !is_bare(text) || !at_eol(sc) {
            let msg = "A bare value starts with an ASCII letter, digit or `_`, has no `{ < > - = , :`, and does not start with a keyword; put anything else in quotes.";
            let at_span = if span.is_empty() { at..at + 1 } else { span };
            return Err(bad(at_span, "bad-value", msg));
        }
        Ok(Tok { text: text.to_owned(), span })
    }

    /// The word of `risk:` or `verifymethod:`: unquoted, one of the fixed words in any case. (They
    /// are keywords, so the bare-value rule does not apply.)
    fn enum_tok(&self, sc: &mut Scanner<'a>, key: Key) -> Result<Tok, Diagnostic> {
        let raw = sc.until(is_forbidden);
        let text = sc.text(&raw).trim_end();
        let span = raw.start..raw.start + text.len();
        let ok = match key {
            Key::Risk => canon_risk(text).is_some(),
            _ => canon_verify(text).is_some(),
        };
        if ok && at_eol(sc) {
            return Ok(Tok { text: text.to_owned(), span });
        }
        let at = if span.is_empty() { raw.start..raw.start + 1 } else { span };
        Err(if key == Key::Risk {
            bad(at, "bad-risk", "The risk is low, medium or high.")
        } else {
            bad(at, "bad-verifymethod", "The verification method is analysis, demonstration, inspection or test.")
        })
    }

    // ---- blocks --------------------------------------------------------------------------

    fn block(&mut self, sc: &mut Scanner<'a>, start: usize, kw_len: usize) {
        let kw = sc.eat(&self.src[start..start + kw_len]).unwrap_or(start..start);
        let kw_text = self.src[kw.clone()].to_owned();
        let kind = if kw_text.eq_ignore_ascii_case("element") { NodeKind::Element } else { NodeKind::Requirement };
        sc.skip_spaces();
        let name = match self.name_tok(sc) {
            Ok(t) => t,
            Err(d) => return self.error_stmt(sc, start, d),
        };
        let mut class = None;
        let mut mark = None;
        if sc.rest().starts_with(":::") {
            let from = sc.pos();
            sc.eat(":::");
            let c = sc.until(|c| c.is_whitespace() || matches!(c, '{' | ':'));
            if c.is_empty() || sc.rest().starts_with(':') {
                let d = bad(from..sc.pos().max(from + 3), "bad-mark", "Expected one class name after `:::`.");
                return self.error_stmt(sc, start, d);
            }
            class = Some(sc.text(&c).to_owned());
            mark = Some(from..c.end);
        }
        sc.skip_spaces();
        let Some(open) = sc.eat("{") else {
            let at = sc.pos();
            let d = bad(at..at + 1, "bad-block", "Expected `{` after the name, on the same line.");
            return self.error_stmt(sc, start, d);
        };
        let gap = sc.skip_spaces();
        if at_eol(sc) && !gap.is_empty() {
            self.diag(bad(gap, "trailing-space", "Mermaid fails on blanks after the `{`; remove them."));
        } else if !at_eol(sc) && !sc.rest().starts_with("%%") {
            let at = sc.pos();
            let d = bad(at..at + 1, "bad-block", "Put each field on its own line.");
            return self.error_stmt(sc, start, d);
        }
        let mut node = Node::new(kind, &kw_text, &name.text);
        node.class = class;
        let close = self.fields(sc, &mut node, &kw);
        node.spans = NodeSpans {
            stmt: start..close.end,
            kw,
            name: name.span,
            mark,
            open,
            close: close.clone(),
        };
        self.add_node(node, start, close.end);
    }

    /// The field lines up to the closing `}` (or the end of the input); returns the `}` span.
    fn fields(&mut self, sc: &mut Scanner<'a>, node: &mut Node, kw: &Span) -> Span {
        loop {
            sc.skip_spaces();
            if sc.eof() {
                self.diag(bad(kw.clone(), "unterminated-block", "This block has no closing `}`."));
                let end = self.src.trim_end().len().max(kw.end);
                return end..end;
            }
            if sc.newline().is_some() || sc.eat("\r").is_some() {
                continue;
            }
            if sc.rest().starts_with("%%") || sc.rest().starts_with('#') {
                sc.rest_of_line();
                continue;
            }
            if let Some(close) = sc.eat("}") {
                return close;
            }
            let at = sc.pos();
            match self.field(sc, node.kind) {
                Ok(site) => node.sites.push(site),
                Err(d) => {
                    self.diag(d);
                    sc.rest_of_line();
                    self.passthrough.push(at..sc.pos());
                }
            }
        }
    }

    fn field(&self, sc: &mut Scanner<'a>, kind: NodeKind) -> Result<Site, Diagnostic> {
        let at = sc.pos();
        let word = word_at(sc);
        let Some(key) = Key::parse(word) else {
            let span = at..at + word.len().max(1);
            return Err(bad(span, "unknown-field", "Expected a field: id, text, risk, verifymethod (requirement) or type, docref (element)."));
        };
        let allowed = match kind {
            NodeKind::Requirement => Key::REQUIREMENT.contains(&key),
            NodeKind::Element => Key::ELEMENT.contains(&key),
        };
        if !allowed {
            return Err(bad(at..at + word.len(), "wrong-field", "This field does not belong in this block."));
        }
        sc.eat(word);
        sc.skip_spaces();
        if sc.eat(":").is_none() {
            let p = sc.pos();
            return Err(bad(p..p + 1, "bad-field", "Expected `:` after the field name."));
        }
        sc.skip_spaces();
        let tok = if key.is_enum() { self.enum_tok(sc, key)? } else { self.value_tok(sc)? };
        // Only blanks and a comment may follow a quoted value.
        sc.skip_spaces();
        if !at_eol(sc) && !sc.rest().starts_with("%%") {
            let p = sc.pos();
            return Err(bad(p..p + 1, "bad-field", "Nothing may follow the value on its line."));
        }
        Ok(Site { key, value: tok.text, stmt: at..tok.span.end, value_span: tok.span })
    }

    fn add_node(&mut self, node: Node, start: usize, end: usize) {
        if self.m.nodes.contains_key(&node.name) {
            let d = Diagnostic::new(
                Severity::Warning,
                node.spans.name.clone(),
                "duplicate-name",
                format!("`{}` is already defined; this block is kept as written and not drawn.", node.name),
            );
            self.diag(d);
            let lines = self.src[start..end].lines().map(|l| l.trim().to_owned()).collect();
            self.m.passthrough.push(Passthrough { lines, span: start..end, after_nodes: true });
        } else {
            let mut node = node;
            node.seq = self.m.bump_seq();
            self.m.nodes.insert(node.name.clone(), node);
        }
        self.leaf(nk::BLOCK, start, end);
    }

    // ---- relations -------------------------------------------------------------------------

    fn relation(&mut self, sc: &mut Scanner<'a>, start: usize) {
        match self.relation_parts(sc) {
            Ok((first, second, rel, backward, end)) => {
                let seq = self.m.bump_seq();
                let (from, to) = if backward {
                    (second.text.clone(), first.text.clone())
                } else {
                    (first.text.clone(), second.text.clone())
                };
                self.m.relations.push(Relation {
                    eid: alp_core::ElementId(0),
                    seq,
                    from,
                    to,
                    backward,
                    rel: rel.text,
                    spans: RelSpans { stmt: start..end, first: first.span, second: second.span, rel: rel.span },
                });
                self.leaf(nk::REL, start, end);
            }
            Err(d) => self.error_stmt(sc, start, d),
        }
    }

    fn relation_parts(&self, sc: &mut Scanner<'a>) -> Result<(Tok, Tok, Tok, bool, usize), Diagnostic> {
        let first = self.name_tok(sc)?;
        sc.skip_spaces();
        let backward = if sc.eat("<-").is_some() {
            true
        } else if sc.eat("-").is_some() {
            false
        } else {
            let p = sc.pos();
            return Err(bad(p..p + 1, "bad-statement", "Expected a requirement or element block, or a relation `a - contains -> b`."));
        };
        sc.skip_spaces();
        let w = word_at(sc);
        let at = sc.pos();
        if canon_rel(w).is_none() {
            return Err(bad(at..at + w.len().max(1), "bad-relation", "The relation is contains, copies, derives, satisfies, verifies, refines or traces."));
        }
        let rel = Tok { text: w.to_owned(), span: at..at + w.len() };
        sc.eat(w);
        sc.skip_spaces();
        let closer = if backward { "-" } else { "->" };
        if sc.eat(closer).is_none() {
            let p = sc.pos();
            return Err(bad(p..p + 1, "bad-statement", if backward { "Expected `-` after the relation." } else { "Expected `->` after the relation." }));
        }
        sc.skip_spaces();
        let second = self.name_tok(sc)?;
        let end = second.span.end;
        sc.skip_spaces();
        if !at_eol(sc) {
            let p = sc.pos();
            return Err(bad(p..p + 1, "bad-statement", "Nothing may follow the relation on its line."));
        }
        Ok((first, second, rel, backward, end))
    }

    // ---- directions, accessibility and styling -------------------------------------------

    fn direction(&mut self, sc: &mut Scanner<'a>, start: usize) {
        let kw = sc.eat(word_at(sc)).unwrap_or(start..start);
        sc.skip_spaces();
        let value = sc.ident(|c| c.is_ascii_alphabetic());
        let Some((v, dir)) = value.and_then(|v| Dir::parse(sc.text(&v)).map(|d| (v, d))) else {
            let d = bad(kw, "bad-direction", "Expected a direction after `direction`: TB, BT, RL or LR.");
            return self.error_stmt(sc, start, d);
        };
        self.m.dirs.push(DirStmt { stmt: start..v.end, value: v.clone(), dir });
        self.leaf(nk::DIRECTION, start, v.end);
    }

    /// `accTitle: …`, `accDescr: …` and `accDescr { … }`, kept verbatim. False when the line does
    /// not start with one of them.
    fn acc(&mut self, sc: &mut Scanner<'a>, start: usize) -> bool {
        let word = word_at(sc);
        let is_title = word.eq_ignore_ascii_case("accTitle");
        if !is_title && !word.eq_ignore_ascii_case("accDescr") {
            return false;
        }
        let mut probe = sc.clone();
        probe.eat(word);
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
                    let d = bad(start..start + 8, "unterminated-block", "This `accDescr {` block has no closing `}`.");
                    self.error_stmt(sc, start, d);
                    return true;
                }
            }
        } else {
            return false;
        };
        *sc = Scanner::new(self.src, end);
        let lines = self.src[start..end].lines().map(|l| l.trim().to_owned()).collect();
        self.m.passthrough.push(Passthrough { lines, span: start..end, after_nodes: false });
        self.leaf(nk::ACC, start, end);
        true
    }

    fn styling(&mut self, sc: &mut Scanner<'a>, start: usize, s: alp_mermaid_common::styling::StyleStmt) {
        let span = s.span.clone();
        match s.kind {
            StyleKind::ClassDef => self.m.class_defs.push(ClassDef {
                names: s.names.iter().map(|n| n.text.clone()).collect(),
                css: s.value.text.clone(),
                span: span.clone(),
            }),
            StyleKind::Class | StyleKind::CssClass => self.m.class_assigns.push(ClassAssign {
                targets: s.names.iter().map(|n| (n.text.clone(), n.span.clone())).collect(),
                class: s.value.text.clone(),
                span: span.clone(),
            }),
            StyleKind::Style => {
                if let Some(t) = s.names.first() {
                    self.m.styles.push(ModelStyle {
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
        if let Some(last) = self.m.dirs.last() {
            self.m.direction = Some(last.dir);
        }
        let mut errs = Vec::new();
        for r in &self.m.relations {
            for (name, span) in [(&r.from, r.source_span()), (&r.to, r.target_span())] {
                if !self.m.nodes.contains_key(name) {
                    errs.push(bad(
                        span.clone(),
                        "undeclared-name",
                        &format!("`{name}` is not a requirement or element of this diagram."),
                    ));
                }
            }
        }
        self.diags.extend(errs);
    }
}
