//! The Block parser: text to [`Block`] plus a lossless CST.
//!
//! The statement loop is iterative (composite nesting is a scope stack capped at
//! [`MAX_DEPTH`]) and every step consumes at least one byte. A statement that does not scan
//! becomes one `ERROR` node covering the rest of its line. Statements share lines freely, as in
//! Mermaid's lexer, which skips blanks and line breaks between all tokens.

use super::model::{
    nk, Block, ClassAssign, ClassDef, ColStmt, CompSites, Edge, Item, Kind, Mention, Passthrough,
    StyleStmt,
};
use super::stmt::{
    scan_columns, scan_nodes, scan_space, scan_styling, ws_all, MentionP, Nodes, Styling,
};
use super::syntax::is_id_char;
use alp_core::{ElementId, ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::cst::{CstBuilder, NodeKind, TokKind};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::scan::{Scanner, MAX_DEPTH, MAX_INPUT};
use alp_mermaid_common::{Diagnostic, Severity};

struct P<'a> {
    src: &'a str,
    b: CstBuilder,
    m: Block,
    diags: Vec<Diagnostic>,
    passthrough: Vec<Span>,
    /// Open composites, innermost last.
    open: Vec<ElementId>,
    /// Composite headers beyond [`MAX_DEPTH`] whose `end` is still to come.
    overflow: usize,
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
        m: Block::new(),
        diags: Vec::new(),
        passthrough: Vec::new(),
        open: Vec::new(),
        overflow: 0,
        header_seen: false,
    };
    p.emit_to(body);
    p.run(body);
    p.finish();
    let mut diags = p.diags;
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    let cst = p.b.finish();
    p.m.reindex();
    p.m.rebuild_span_map();
    ParseOutcome::Parsed(ParseOutput {
        model: Some(Box::new(p.m)),
        cst: Some(cst),
        diagnostics: diags,
        passthrough: p.passthrough,
    })
}

fn line_end(src: &str, pos: usize) -> usize {
    let r = &src[pos.min(src.len())..];
    let n = match r.find('\n') {
        Some(i) if i > 0 && r.as_bytes()[i - 1] == b'\r' => i - 1,
        Some(i) => i,
        None => r.len(),
    };
    pos + n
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
                let n = rest
                    .bytes()
                    .take_while(|b| matches!(b, b' ' | b'\t' | b'\r'))
                    .count();
                let n = if rest[..n].ends_with('\r') && rest[n..].starts_with('\n') {
                    n - 1
                } else {
                    n
                };
                (TokKind::Whitespace, n.max(1))
            } else if rest.starts_with("%%") && self.at_line_start(p) {
                (TokKind::Comment, rest.find(['\r', '\n']).unwrap_or(rest.len()))
            } else if c == '"' {
                match rest[1..].find('"') {
                    Some(i) => (TokKind::Str, i + 2),
                    None => (TokKind::Punct, 1),
                }
            } else if is_id_char(c) {
                let n: usize = rest
                    .chars()
                    .take_while(|c| is_id_char(*c))
                    .map(char::len_utf8)
                    .sum();
                (TokKind::Word, n)
            } else {
                (TokKind::Punct, c.len_utf8())
            };
            self.b.token(kind, len);
        }
    }

    /// True when only blanks precede `pos` on its line.
    fn at_line_start(&self, pos: usize) -> bool {
        let ls = self.src[..pos].rfind('\n').map_or(0, |i| i + 1);
        self.src[ls..pos].chars().all(|c| matches!(c, ' ' | '\t' | '\r'))
    }

    fn leaf(&mut self, kind: NodeKind, start: usize, end: usize) {
        self.emit_to(start);
        self.b.start_node(kind);
        self.emit_to(end);
        self.b.finish_node();
    }

    fn diag(&mut self, sev: Severity, span: Span, code: &'static str, msg: impl Into<String>) {
        self.diags.push(Diagnostic::new(sev, span, code, msg));
    }

    /// Keep `start..` to the end of the line verbatim as an `ERROR` node, after reporting `d`.
    fn error_stmt(&mut self, sc: &mut Scanner<'a>, start: usize, d: Diagnostic) {
        self.diags.push(d);
        let mut end = line_end(self.src, start.max(sc.pos().min(start)))
            .max(start + 1)
            .min(self.src.len());
        while end > start + 1 && self.src.as_bytes()[end - 1].is_ascii_whitespace() {
            end -= 1;
        }
        while !self.src.is_char_boundary(end) {
            end += 1;
        }
        self.verbatim(start, end, nk::ERROR);
        *sc = Scanner::new(self.src, end);
    }

    fn verbatim(&mut self, start: usize, end: usize, kind: NodeKind) {
        self.leaf(kind, start, end);
        self.passthrough.push(start..end);
    }

    fn scope_parent(&self) -> Option<ElementId> {
        self.open.last().copied()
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
            if sc.rest().starts_with("%%") && self.at_line_start(sc.pos()) {
                sc.rest_of_line();
                continue;
            }
            let before = sc.pos();
            self.statement(&mut sc);
            if sc.pos() == before {
                // Never stall: skip one character.
                let n = sc.rest().chars().next().map_or(1, char::len_utf8);
                sc = Scanner::new(self.src, before + n);
            }
        }
    }

    fn statement(&mut self, sc: &mut Scanner<'a>) {
        let start = sc.pos();
        if !self.header_seen {
            return self.header(sc, start);
        }
        if sc.rest().starts_with("end") && sc.clone().eat_keyword("end").is_some() {
            return self.end(sc, start);
        }
        if sc.rest().starts_with("block:") || sc.clone().eat_keyword("block").is_some() {
            return self.composite(sc, start);
        }
        let mut probe = sc.clone();
        if let Some(r) = scan_columns(&mut probe) {
            *sc = probe;
            return match r {
                Ok((stmt, value, cols)) => self.columns(stmt, value, cols),
                Err(d) => self.error_stmt(sc, start, d),
            };
        }
        let mut probe = sc.clone();
        if let Some((site, span)) = scan_space(&mut probe) {
            *sc = probe;
            return self.space(site, span);
        }
        let line = &self.src[start..line_end(self.src, start)];
        if let Some(r) = scan_styling(line, start) {
            return match r {
                Ok(s) => self.styling(sc, start, s),
                Err(d) => self.error_stmt(sc, start, d),
            };
        }
        for kw in ["default", "linkStyle", "interpolate"] {
            if sc.clone().eat_keyword(kw).is_some() {
                let end = line.trim_end().len() + start;
                self.diag(
                    Severity::Warning,
                    start..end,
                    "unsupported-statement",
                    format!("`{kw}` is kept as written; Alpana does not draw it."),
                );
                let text = self.src[start..end].to_owned();
                self.m.passthrough.push(Passthrough { text, span: start..end });
                *sc = Scanner::new(self.src, end);
                return self.verbatim(start, end, nk::PASSTHROUGH);
            }
        }
        match scan_nodes(sc) {
            Ok(n) => self.nodes(start, sc.pos(), n),
            Err(d) => {
                let at = d.span.start.max(start);
                let _ = at;
                self.error_stmt(sc, start, d)
            }
        }
    }

    fn header(&mut self, sc: &mut Scanner<'a>, start: usize) {
        let kw = ["block-beta", "block"]
            .into_iter()
            .find_map(|k| sc.rest().strip_prefix(k).map(|r| (k, r)))
            .filter(|(_, r)| r.chars().next().is_none_or(|c| !super::syntax::is_word(c)));
        match kw {
            Some((k, _)) => {
                let span = sc.eat(k).unwrap_or(start..start);
                self.header_seen = true;
                self.m.header = k.to_owned();
                self.m.header_span = span.clone();
                self.leaf(nk::HEADER, span.start, span.end);
            }
            None => {
                let d = Diagnostic::new(
                    Severity::Error,
                    start..start + 1,
                    "missing-header",
                    "Expected `block` to start the diagram.",
                );
                self.header_seen = true;
                self.error_stmt(sc, start, d);
            }
        }
    }

    // ---- items ---------------------------------------------------------------------------

    fn new_item(&mut self, kind: Kind) -> ElementId {
        let seq = self.m.bump_seq();
        let eid = ElementId(u64::from(seq) + 1);
        let mut it = Item::new(kind);
        it.eid = eid;
        it.seq = seq;
        it.parent = self.scope_parent();
        let parent = it.parent;
        self.m.items.insert(eid, it);
        if let Some(s) = self.m.scope_mut(parent) {
            s.children.push(eid);
        }
        eid
    }

    fn columns(&mut self, stmt: Span, value: Span, cols: super::syntax::Cols) {
        let parent = self.scope_parent();
        if let Some(s) = self.m.scope_mut(parent) {
            s.columns = Some(cols);
            s.col_stmts.push(ColStmt { stmt: stmt.clone(), value });
        }
        self.leaf(nk::COLUMNS, stmt.start, stmt.end);
    }

    fn space(&mut self, site: Span, span: Option<u32>) {
        let eid = self.new_item(Kind::Space);
        if let Some(it) = self.m.items.get_mut(&eid) {
            it.site = site.clone();
            it.span = span;
        }
        self.leaf(nk::SPACE, site.start, site.end);
    }

    fn mention(&mut self, mp: &MentionP, in_link: bool) -> (ElementId, usize) {
        if mp.id_text.starts_with("%%") {
            self.diag(
                Severity::Warning,
                mp.id.clone(),
                "trailing-comment",
                "Mermaid only treats a `%%` at the start of a line as a comment; here it is drawn as a block.",
            );
        }
        let site = Mention {
            span: mp.span.clone(),
            id: mp.id.clone(),
            shape: mp.shape.as_ref().map(|s| s.0.clone()),
            arrow: mp.arrow.as_ref().map(|a| a.0.clone()),
            colon: mp.colon.as_ref().map(|c| c.0.clone()),
            in_link,
        };
        if let Some(&eid) = self.m.by_id.get(&mp.id_text) {
            if let Some(it) = self.m.items.get_mut(&eid) {
                // A later mention refines the shape and label of a block (Mermaid's database).
                if it.kind == Kind::Node {
                    if let Some((_, key, label)) = &mp.shape {
                        it.shape = (*key).to_owned();
                        it.bracketed = *key == "rect";
                        if *label != mp.id_text {
                            it.label = Some(label.clone());
                        }
                    }
                }
                it.mentions.push(site);
                return (eid, it.mentions.len() - 1);
            }
        }
        let kind = if mp.arrow.is_some() { Kind::Arrow } else { Kind::Node };
        let eid = self.new_item(kind);
        self.m.by_id.insert(mp.id_text.clone(), eid);
        if let Some(it) = self.m.items.get_mut(&eid) {
            it.id = Some(mp.id_text.clone());
            it.span = mp.colon.as_ref().map(|c| c.1);
            if let Some((_, key, label)) = &mp.shape {
                it.shape = (*key).to_owned();
                it.bracketed = *key == "rect";
                it.label = Some(label.clone());
            }
            if let Some((_, label, dirs)) = &mp.arrow {
                it.label = Some(label.clone());
                it.dirs = dirs.clone();
            }
            it.mentions.push(site);
        }
        (eid, 0)
    }

    fn nodes(&mut self, start: usize, end: usize, n: Nodes) {
        let in_link = !n.links.is_empty();
        let refs: Vec<(ElementId, usize)> = n.mentions.iter().map(|m| self.mention(m, in_link)).collect();
        let chained = n.links.len() > 1;
        for (i, l) in n.links.iter().enumerate() {
            let seq = self.m.bump_seq();
            self.m.edges.push(Edge {
                eid: ElementId(u64::from(seq) + 1),
                seq,
                from: refs[i].0,
                to: refs[i + 1].0,
                style: l.style,
                label: l.label.clone(),
                left: refs[i],
                right: refs[i + 1],
                chained,
                op: l.op.clone(),
                label_span: l.label_span.clone(),
            });
        }
        self.leaf(nk::NODES, start, end);
    }

    // ---- composites ----------------------------------------------------------------------

    fn composite(&mut self, sc: &mut Scanner<'a>, start: usize) {
        let kw = sc.eat("block").unwrap_or(start..start);
        let mut id = None;
        let mut span = None;
        let mut colon = None;
        let mut header_end = kw.end;
        if sc.rest().starts_with(':') {
            sc.eat(":");
            let Some(idspan) = sc.ident(is_id_char) else {
                let d = Diagnostic::new(
                    Severity::Error,
                    kw,
                    "bad-block",
                    "Expected an id after `block:`.",
                );
                return self.error_stmt(sc, start, d);
            };
            header_end = idspan.end;
            id = Some(idspan);
            if sc.rest().starts_with(':') {
                let digits = sc.rest()[1..].bytes().take_while(u8::is_ascii_digit).count();
                if digits > 0 {
                    let whole = sc.eat(&sc.rest()[..digits + 1]).unwrap_or(0..0);
                    span = sc.text(&whole).trim_start_matches(':').parse::<u32>().ok().or(Some(u32::MAX));
                    header_end = whole.end;
                    colon = Some(whole);
                }
            }
        }
        if self.open.len() >= MAX_DEPTH {
            self.overflow += 1;
            let d = Diagnostic::new(
                Severity::Error,
                start..header_end,
                "nesting-too-deep",
                "Blocks are nested too deeply.",
            );
            return self.error_stmt(sc, start, d);
        }
        let id_text = id.as_ref().map(|s| self.src[s.clone()].to_owned());
        let dup = id_text.as_ref().is_some_and(|t| self.m.by_id.contains_key(t));
        if dup {
            if let Some(s) = &id {
                self.diag(Severity::Warning, s.clone(), "duplicate-id", "This id is already used; the block is kept without an id.");
            }
        }
        let eid = self.new_item(Kind::Composite);
        if let Some(it) = self.m.items.get_mut(&eid) {
            it.id = if dup { None } else { id_text.clone() };
            it.span = span;
            it.comp = Some(CompSites {
                kw: kw.clone(),
                id: id.clone(),
                colon,
                header: start..header_end,
                end_kw: 0..0,
                block: start..header_end,
            });
        }
        if let (false, Some(t)) = (dup, id_text) {
            self.m.by_id.insert(t, eid);
        }
        self.open.push(eid);
        self.emit_to(start);
        self.b.start_node(nk::COMPOSITE);
        self.emit_to(header_end);
        *sc = Scanner::new(self.src, header_end);
    }

    fn end(&mut self, sc: &mut Scanner<'a>, start: usize) {
        let kw = sc.eat("end").unwrap_or(start..start);
        if self.overflow > 0 {
            self.overflow -= 1;
            return self.verbatim(start, kw.end, nk::ERROR);
        }
        let Some(eid) = self.open.pop() else {
            let d = Diagnostic::new(Severity::Error, kw.clone(), "stray-end", "This `end` has no matching `block`.");
            self.diags.push(d);
            return self.verbatim(start, kw.end, nk::ERROR);
        };
        let mut empty_at = None;
        if let Some(it) = self.m.items.get_mut(&eid) {
            if let Some(c) = it.comp.as_mut() {
                c.end_kw = kw.clone();
                c.block = c.header.start..kw.end;
                if it.scope.children.is_empty() {
                    empty_at = Some(c.header.clone());
                }
            }
        }
        if let Some(h) = empty_at {
            self.diag(Severity::Error, h, "empty-block", "Mermaid needs at least one block inside `block … end`.");
        }
        self.emit_to(kw.end);
        self.b.finish_node();
    }

    // ---- styling -------------------------------------------------------------------------

    fn css_warning(&mut self, css: &str, span: &Span) {
        let bad = css
            .split(',')
            .map(|p| p.trim().trim_end_matches(';').trim())
            .any(|p| !p.is_empty() && !p.contains(':'));
        if bad {
            self.diag(
                Severity::Warning,
                span.clone(),
                "bad-style-value",
                "Styles are `property:value` pairs separated by commas, for example `fill:#f9f,stroke:#333`.",
            );
        }
    }

    fn styling(&mut self, sc: &mut Scanner<'a>, start: usize, s: Styling) {
        let end = match s {
            Styling::ClassDef { name, css, css_span, span } => {
                self.css_warning(&css, &css_span);
                self.m.class_defs.push(ClassDef { name, css, span: span.clone() });
                span.end
            }
            Styling::Class { targets, class, span } => {
                self.m.class_assigns.push(ClassAssign { targets, class, span: span.clone() });
                span.end
            }
            Styling::Style { targets, css, css_span, span } => {
                self.css_warning(&css, &css_span);
                self.m.styles.push(StyleStmt { targets, css, span: span.clone() });
                span.end
            }
        };
        *sc = Scanner::new(self.src, end);
        self.leaf(nk::STYLING, start, end);
    }

    // ---- end of input --------------------------------------------------------------------

    fn finish(&mut self) {
        let eof = self.src.trim_end().len();
        for eid in std::mem::take(&mut self.open) {
            let h = self.m.items.get(&eid).and_then(|i| i.comp.as_ref()).map(|c| c.header.clone());
            if let Some(h) = h {
                self.diag(Severity::Error, h.clone(), "unterminated-block", "This `block` has no matching `end`.");
                if let Some(c) = self.m.items.get_mut(&eid).and_then(|i| i.comp.as_mut()) {
                    c.block = h.start..eof.max(h.end);
                }
            }
        }
        // Keep the whitespace helper referenced for statements that peek across lines.
        let _ = ws_all;
    }
}
