//! The Use Case parser: text to [`Usecase`] plus a lossless CST.
//!
//! The grammar is line oriented: one statement per physical line, with three constructs that may
//! run over several lines (markdown strings, `@{ ... }` metadata and JSON objects) and the
//! `accDescr { ... }` block. Whitespace between the tokens of a statement is free, `%%` starts a
//! comment only at the start of a line.
//!
//! The loop is iterative; the only nesting is one `systemBoundary` level, tracked by one index.
//! A statement that fails to scan becomes one `ERROR` node covering the rest of its line, kept
//! verbatim, with a diagnostic. Statements are scanned first and committed only when they scanned
//! cleanly; `finalize.rs` then merges repeated declarations and checks the semantic rules.

mod check;
mod draft;
mod finalize;
mod names;

use super::json;
use super::model::{ClassAssign, ClassDef, Dir, EKind, StyleStmt};
use alp_core::{ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::cst::{Cst, CstBuilder, NodeKind, TokKind};
use alp_mermaid_common::diag::{Severity, Span};
use alp_mermaid_common::scan::{Scanner, MAX_INPUT};
use alp_mermaid_common::Diagnostic;
use draft::{
    AssignDraft, BoundaryDraft, DeclDraft, Drafts, JsonDraft, NoteDraft, RelDraft,
};

const HEADER: NodeKind = NodeKind(1);
const STMT: NodeKind = NodeKind(2);
const BLOCK: NodeKind = NodeKind(3);

/// A statement-level failure: where, which code, what to tell the user.
pub(super) struct PErr {
    pub at: usize,
    pub code: &'static str,
    pub msg: String,
}

pub(super) fn perr(at: usize, code: &'static str, msg: impl Into<String>) -> PErr {
    PErr {
        at,
        code,
        msg: msg.into(),
    }
}

type R<T> = Result<T, PErr>;

enum Ev {
    Stmt(Span),
    Error(Span),
    Begin(Span),
    End(Span),
}

pub(super) struct Parser<'a> {
    pub src: &'a str,
    pub sc: Scanner<'a>,
    diags: Vec<Diagnostic>,
    d: Drafts,
    evs: Vec<Ev>,
    /// Index into `d.boundaries` of the open block.
    open: Option<usize>,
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
        sc: Scanner::new(src, body),
        diags: Vec::new(),
        d: Drafts::default(),
        evs: Vec::new(),
        open: None,
    };
    let header = p.header();
    p.run();
    p.finish_open();
    let cst = build_cst(src, &header, &p.evs);
    let mut diags = p.diags;
    let model = finalize::finalize(p.d, header, &mut diags);
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    ParseOutcome::Parsed(ParseOutput {
        model: Some(Box::new(model)),
        cst: Some(cst),
        diagnostics: diags,
        passthrough: Vec::new(),
    })
}

fn trivia(b: &mut CstBuilder, src: &str, to: usize) {
    while b.pos() < to {
        let p = b.pos();
        let rest = &src[p..to];
        let line = rest.find('\n').map_or(rest.len(), |i| i + 1);
        let c = rest.as_bytes()[0];
        if c == b' ' || c == b'\t' {
            let n = rest.bytes().take_while(|x| *x == b' ' || *x == b'\t').count();
            b.token(TokKind::Whitespace, n);
        } else if rest.starts_with("\r\n") {
            b.token(TokKind::Newline, 2);
        } else if c == b'\n' {
            b.token(TokKind::Newline, 1);
        } else {
            let eol = rest.find(['\r', '\n']).unwrap_or(rest.len()).min(line).max(1);
            let kind = if rest.starts_with("%%") {
                TokKind::Comment
            } else {
                TokKind::Other
            };
            b.token(kind, eol);
        }
    }
}

fn build_cst(src: &str, header: &Span, evs: &[Ev]) -> Cst {
    let mut b = CstBuilder::new(src);
    trivia(&mut b, src, header.start);
    b.start_node(HEADER);
    b.token(TokKind::Word, header.len());
    b.finish_node();
    for ev in evs {
        match ev {
            Ev::Stmt(s) | Ev::Error(s) => {
                trivia(&mut b, src, s.start);
                b.start_node(if matches!(ev, Ev::Error(_)) {
                    NodeKind::ERROR
                } else {
                    STMT
                });
                b.token(TokKind::Other, s.len());
                b.finish_node();
            }
            Ev::Begin(s) => {
                trivia(&mut b, src, s.start);
                b.start_node(BLOCK);
                b.token(TokKind::Other, s.len());
            }
            Ev::End(s) => {
                trivia(&mut b, src, s.start);
                b.start_node(STMT);
                b.token(TokKind::Word, s.len());
                b.finish_node();
                b.finish_node();
            }
        }
    }
    trivia(&mut b, src, src.len());
    b.finish()
}

/// CSS declarations of `classDef` and `style`: comma-separated `name: value` pairs, `\,` for a
/// comma inside a value, no `;`.
fn css_ok(css: &str) -> Result<(), &'static str> {
    if css.is_empty() {
        return Err("Expected style declarations such as `stroke-width:2px,stroke-dasharray:4 2`.");
    }
    if css.contains([';', '`', '<', '>']) || css.replace("\\,", "").contains('\\') {
        return Err("Style declarations cannot hold `;`, `<`, `>` or backslashes other than `\\,`.");
    }
    let mut part = String::new();
    let mut parts = Vec::new();
    let mut chars = css.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&',') {
            chars.next();
            part.push(',');
        } else if c == ',' {
            parts.push(std::mem::take(&mut part));
        } else {
            part.push(c);
        }
    }
    parts.push(part);
    for p in parts {
        let Some((k, v)) = p.split_once(':') else {
            return Err("Each style declaration is `name: value`.");
        };
        let k = k.trim();
        if k.is_empty() || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || v.trim().is_empty() {
            return Err("Each style declaration is `name: value`.");
        }
    }
    Ok(())
}

/// Index just past the `}` that closes the object starting at `s[0]`, honouring strings.
fn object_end(s: &str) -> Option<usize> {
    let (mut depth, mut quoted, mut escaped) = (0usize, false, false);
    for (i, c) in s.char_indices() {
        if quoted {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = false;
            }
        } else if c == '"' {
            quoted = true;
        } else if c == '{' {
            depth += 1;
        } else if c == '}' {
            depth -= 1;
            if depth == 0 {
                return Some(i + 1);
            }
        }
    }
    None
}

impl<'a> Parser<'a> {
    fn diag(&mut self, span: Span, code: &'static str, msg: impl Into<String>) {
        self.diags.push(Diagnostic::new(Severity::Error, span, code, msg));
    }

    /// A one-character span at `at`.
    fn span_at(&self, at: usize) -> Span {
        let at = at.min(self.src.len());
        let n = self.src[at..].chars().next().map_or(0, char::len_utf8);
        at..at + n
    }

    /// The header line.
    fn header(&mut self) -> Span {
        self.sc.skip_spaces();
        let at = self.sc.pos();
        let Some(kw) = self.sc.eat_keyword("usecase-beta") else {
            let span = self.span_at(at);
            self.diag(span, "missing-header", "Expected `usecase-beta` to start the diagram.");
            let end = self.sc.rest_of_line();
            self.sc.newline();
            return end.start..end.start;
        };
        self.sc.skip_spaces();
        if !self.sc.eof() && self.sc.newline().is_none() {
            let span = self.span_at(self.sc.pos());
            self.diag(span, "unexpected-text", "Nothing may follow the header on its line.");
            self.sc.rest_of_line();
            self.sc.newline();
        }
        kw
    }

    fn run(&mut self) {
        while !self.sc.eof() {
            self.sc.skip_spaces();
            if self.sc.eof() {
                break;
            }
            if self.sc.newline().is_some() {
                continue;
            }
            if self.sc.rest().starts_with("%%") {
                self.sc.rest_of_line();
                self.sc.newline();
                continue;
            }
            let s = self.sc.pos();
            if let Err(e) = self.statement(s) {
                self.recover(s, e);
            }
        }
    }

    fn recover(&mut self, s: usize, e: PErr) {
        let at = e.at.clamp(s, self.src.len());
        let line_end = self.src[at..]
            .find('\n')
            .map_or(self.src.len(), |i| at + i);
        let mut end = line_end;
        while end > s + 1 && self.src.as_bytes()[end - 1].is_ascii_whitespace() {
            end -= 1;
        }
        let end = end.max((s + 1).min(self.src.len()));
        let span = self.span_at(at);
        self.diag(span, e.code, e.msg);
        self.evs.push(Ev::Error(s..end));
        self.sc = Scanner::new(self.src, line_end);
        self.sc.newline();
    }

    /// The end of the statement that just scanned: nothing but spaces may follow on its line.
    fn end_line(&mut self) -> R<usize> {
        let end = self.sc.pos();
        self.sc.skip_spaces();
        if !self.sc.eof() && self.sc.newline().is_none() {
            return Err(perr(
                self.sc.pos(),
                "unexpected-text",
                "Unexpected text: put each statement on its own line.",
            ));
        }
        Ok(end)
    }

    fn finish_open(&mut self) {
        if let Some(i) = self.open.take() {
            let h = self.d.boundaries[i].header.clone();
            self.diag(h.clone(), "unclosed-boundary", "This `systemBoundary` has no matching `end`.");
            let end = self.src.trim_end().len().max(h.end);
            self.d.boundaries[i].block = h.start..end;
        }
    }

    fn statement(&mut self, s: usize) -> R<()> {
        let k = |p: &mut Self, w: &str| p.sc.eat_keyword(w).is_some();
        if self.is_acc("accTitle") {
            return self.acc_title(s);
        }
        if self.is_acc("accDescr") {
            return self.acc_descr(s);
        }
        if k(self, "direction") {
            return self.direction(s);
        }
        if k(self, "actor") {
            return self.actor(s);
        }
        if k(self, "systemBoundary") {
            return self.boundary(s);
        }
        if k(self, "end") {
            return self.end_kw(s);
        }
        if k(self, "note") {
            return self.note(s);
        }
        if k(self, "json") {
            return self.json(s);
        }
        if k(self, "classDef") {
            return self.class_def(s);
        }
        if k(self, "class") {
            return self.class_stmt(s);
        }
        if k(self, "style") {
            return self.style_stmt(s);
        }
        if self.open.is_some() {
            return self.member(s);
        }
        if let Some(r) = self.assignment(s)? {
            return Ok(r);
        }
        self.entity_stmt(s)
    }

    /// `accTitle` or `accDescr` followed by `:` (or `{` for a description block).
    fn is_acc(&mut self, kw: &str) -> bool {
        let save = self.sc.clone();
        let hit = self.sc.eat_keyword(kw).is_some() && {
            self.sc.skip_spaces();
            self.sc.rest().starts_with(':') || (kw == "accDescr" && self.sc.rest().starts_with('{'))
        };
        self.sc = save;
        hit
    }

    fn acc_title(&mut self, s: usize) -> R<()> {
        self.sc.eat_keyword("accTitle");
        self.sc.skip_spaces();
        self.sc.eat(":");
        let line = self.sc.rest_of_line();
        let text = self.text(&line).trim().to_string();
        let end = self.end_line()?;
        self.d.acc_title = Some((text, s..end));
        self.evs.push(Ev::Stmt(s..end));
        Ok(())
    }

    fn acc_descr(&mut self, s: usize) -> R<()> {
        self.sc.eat_keyword("accDescr");
        self.sc.skip_spaces();
        let (text, block) = if self.sc.eat(":").is_some() {
            let line = self.sc.rest_of_line();
            (self.text(&line).trim().to_string(), false)
        } else {
            self.sc.eat("{");
            let at = self.sc.pos();
            let Some(i) = self.sc.rest().find('}') else {
                return Err(perr(s, "unclosed-acc", "This `accDescr {` block has no closing `}`."));
            };
            let text = self.src[at..at + i].trim().to_string();
            self.sc = Scanner::new(self.src, at + i + 1);
            (text, true)
        };
        let end = self.end_line()?;
        self.d.acc_descr = Some((text, block, s..end));
        self.evs.push(Ev::Stmt(s..end));
        Ok(())
    }

    fn direction(&mut self, s: usize) -> R<()> {
        self.sc.skip_spaces();
        let at = self.sc.pos();
        let dir = self
            .word()
            .and_then(|w| Dir::parse(self.text(&w)))
            .ok_or_else(|| perr(at, "bad-direction", "Expected a direction: TB, TD, BT, LR or RL."))?;
        let end = self.end_line()?;
        self.d.direction = Some((dir, s..end));
        self.evs.push(Ev::Stmt(s..end));
        Ok(())
    }

    fn decl(&self, kind: EKind, name: draft::Name, stmt: Span, solo: bool) -> DeclDraft {
        DeclDraft {
            kind,
            name,
            parent: self.open.map(|i| self.d.boundaries[i].id.clone()),
            stmt,
            solo,
        }
    }

    fn actor(&mut self, s: usize) -> R<()> {
        let mut items = Vec::new();
        self.sc.skip_spaces();
        items.push(self.name(false, true)?);
        let mut rel = None;
        loop {
            let save = self.sc.clone();
            self.sc.skip_spaces();
            if self.sc.eat(",").is_some() {
                self.sc.skip_spaces();
                items.push(self.name(false, true)?);
                continue;
            }
            self.sc = save;
            if items.len() == 1 {
                let end = items[0].whole.end;
                rel = self.rel_tail(end)?;
            }
            break;
        }
        let end = self.end_line()?;
        let stmt = s..end;
        if rel.is_some() && self.open.is_some() {
            return Err(perr(s, "boundary-content", "A system boundary holds declarations only, not relationships."));
        }
        let solo = items.len() == 1 && rel.is_none();
        match rel {
            None => {
                for it in items {
                    let d = self.decl(EKind::Actor, it, stmt.clone(), solo);
                    self.d.decls.push(d);
                }
            }
            Some(tail) => {
                let src = items.remove(0);
                let d = self.decl(EKind::Actor, src.clone(), stmt.clone(), false);
                self.d.decls.push(d);
                self.push_rel(src, true, tail, stmt.clone());
            }
        }
        self.evs.push(Ev::Stmt(stmt));
        Ok(())
    }

    fn push_rel(&mut self, src: draft::Name, src_decl: bool, tail: draft::Tail, stmt: Span) {
        if tail.target.explicit() {
            let d = self.decl(EKind::UseCase, tail.target.clone(), stmt.clone(), false);
            self.d.decls.push(d);
        }
        self.d.rels.push(RelDraft {
            src,
            src_decl,
            tail,
            stmt,
        });
    }

    fn entity_stmt(&mut self, s: usize) -> R<()> {
        let src = self.name(true, true)?;
        let tail = self.rel_tail(src.whole.end)?;
        let end = self.end_line()?;
        let stmt = s..end;
        match tail {
            None => {
                let d = self.decl(EKind::UseCase, src, stmt.clone(), true);
                self.d.decls.push(d);
            }
            Some(tail) => {
                if src.explicit() {
                    let d = self.decl(EKind::UseCase, src.clone(), stmt.clone(), false);
                    self.d.decls.push(d);
                }
                let decl = src.explicit();
                self.push_rel(src, decl, tail, stmt.clone());
            }
        }
        self.evs.push(Ev::Stmt(stmt));
        Ok(())
    }

    /// A line inside a system boundary: an actor or use case declaration.
    fn member(&mut self, s: usize) -> R<()> {
        let name = self.name(true, true)?;
        let end = self.end_line()?;
        let stmt = s..end;
        let d = self.decl(EKind::UseCase, name, stmt.clone(), true);
        self.d.decls.push(d);
        self.evs.push(Ev::Stmt(stmt));
        Ok(())
    }

    fn boundary(&mut self, s: usize) -> R<()> {
        if self.open.is_some() {
            return Err(perr(s, "nested-boundary", "System boundaries do not nest."));
        }
        self.sc.skip_spaces();
        let n = self.name(true, false)?;
        let mut meta = None;
        let save = self.sc.clone();
        self.sc.skip_spaces();
        if self.sc.rest().starts_with("@{") {
            meta = Some(self.meta()?);
        } else {
            self.sc = save;
        }
        let mut marks = Vec::new();
        let save = self.sc.clone();
        self.sc.skip_spaces();
        if self.sc.rest().starts_with(":::") {
            marks = self.marks()?;
        } else {
            self.sc = save;
        }
        let end = self.end_line()?;
        self.d.boundaries.push(BoundaryDraft {
            id: n.id,
            label: n.label,
            generated: n.string_form,
            id_span: n.id_span,
            name: n.whole,
            meta,
            marks,
            header: s..end,
            block: s..end,
        });
        self.open = Some(self.d.boundaries.len() - 1);
        self.evs.push(Ev::Begin(s..end));
        Ok(())
    }

    fn end_kw(&mut self, s: usize) -> R<()> {
        let end = self.end_line()?;
        let Some(i) = self.open.take() else {
            return Err(perr(s, "unexpected-end", "`end` has no open `systemBoundary`."));
        };
        let b = &mut self.d.boundaries[i];
        b.block = b.header.start..end;
        self.evs.push(Ev::End(s..end));
        Ok(())
    }

    fn note(&mut self, s: usize) -> R<()> {
        self.sc.skip_spaces();
        if self.sc.eat_keyword("for").is_none() {
            return Err(perr(self.sc.pos(), "bad-note", "Expected `note for <id> \"text\"`."));
        }
        self.sc.skip_spaces();
        let at = self.sc.pos();
        let Some(w) = self.word() else {
            return Err(perr(at, "bad-note", "Expected the id of an actor or use case."));
        };
        self.sc.skip_spaces();
        let (label, label_span) = match self.string_lit()? {
            Some(x) => x,
            None => self.bare_to_eol()?,
        };
        let end = self.end_line()?;
        self.d.notes.push(NoteDraft {
            target: self.text(&w).to_string(),
            target_span: w,
            label,
            label_span,
            stmt: s..end,
        });
        self.evs.push(Ev::Stmt(s..end));
        Ok(())
    }

    fn json(&mut self, s: usize) -> R<()> {
        let usage = || perr(s, "bad-json", "Expected `json <id>@{ ... }`.");
        let before = self.sc.pos();
        self.sc.skip_spaces();
        if self.sc.pos() == before {
            return Err(usage());
        }
        let id = self.word().ok_or_else(usage)?;
        self.sc.skip_spaces();
        self.sc.eat("@").ok_or_else(usage)?;
        self.sc.skip_spaces();
        let at = self.sc.pos();
        if !self.sc.rest().starts_with('{') {
            return Err(usage());
        }
        let Some(n) = object_end(self.sc.rest()) else {
            return Err(perr(at, "bad-json", "This JSON object is not closed."));
        };
        let raw = &self.src[at..at + n];
        json::parse_object(raw).map_err(|e| perr(at, "bad-json", format!("Invalid JSON: {e}")))?;
        self.sc = Scanner::new(self.src, at + n);
        let save = self.sc.clone();
        self.sc.skip_spaces();
        let mut marks = Vec::new();
        if self.sc.rest().starts_with(":::") {
            marks = self.marks()?;
        } else {
            self.sc = save;
        }
        let end = self.end_line()?;
        self.d.jsons.push(JsonDraft {
            id: self.text(&id).to_string(),
            id_span: id,
            raw: raw.to_string(),
            raw_span: at..at + n,
            marks,
            stmt: s..end,
        });
        self.evs.push(Ev::Stmt(s..end));
        Ok(())
    }

    /// `Id@{ ... }` (or `"String"@{ ... }`) at the start of a statement.
    fn assignment(&mut self, s: usize) -> R<Option<()>> {
        let save = self.sc.clone();
        let target = match self.string_lit() {
            Ok(Some((l, span))) => Some((super::serialize::derive_id(&l.text), span)),
            Ok(None) => self.word().map(|w| (self.text(&w).to_string(), w)),
            Err(_) => None,
        };
        let Some((id, span)) = target else {
            self.sc = save;
            return Ok(None);
        };
        self.sc.skip_spaces();
        if !self.sc.rest().starts_with("@{") {
            self.sc = save;
            return Ok(None);
        }
        let meta = self.meta()?;
        let end = self.end_line()?;
        self.d.assigns.push(AssignDraft {
            target: id,
            target_span: span,
            meta,
            stmt: s..end,
        });
        self.evs.push(Ev::Stmt(s..end));
        Ok(Some(()))
    }

    fn class_def(&mut self, s: usize) -> R<()> {
        let mut names = Vec::new();
        loop {
            self.sc.skip_spaces();
            let at = self.sc.pos();
            let Some(w) = self.word() else {
                return Err(perr(at, "bad-classdef", "Expected a class name."));
            };
            names.push(self.text(&w).to_string());
            let save = self.sc.clone();
            self.sc.skip_spaces();
            if self.sc.eat(",").is_none() {
                self.sc = save;
                break;
            }
        }
        self.sc.skip_spaces();
        let at = self.sc.pos();
        let css_span = self.sc.rest_of_line();
        let css = self.text(&css_span).trim().to_string();
        css_ok(&css).map_err(|m| perr(at, "bad-classdef", m))?;
        let end = self.end_line()?;
        let end = end.min(css_span.start + self.text(&css_span).trim_end().len());
        self.d.class_defs.push(ClassDef {
            names,
            css,
            stmt: s..end,
        });
        self.evs.push(Ev::Stmt(s..end));
        Ok(())
    }

    fn word_list(&mut self) -> R<Vec<String>> {
        let mut out = Vec::new();
        loop {
            self.sc.skip_spaces();
            let at = self.sc.pos();
            let Some(w) = self.word() else {
                return Err(perr(at, "bad-class", "Expected a name."));
            };
            out.push(self.text(&w).to_string());
            let save = self.sc.clone();
            self.sc.skip_spaces();
            if self.sc.eat(",").is_none() {
                self.sc = save;
                return Ok(out);
            }
        }
    }

    fn class_stmt(&mut self, s: usize) -> R<()> {
        let targets = self.word_list()?;
        let gap = self.sc.pos();
        self.sc.skip_spaces();
        if self.sc.pos() == gap {
            return Err(perr(gap, "bad-class", "Expected `class <ids> <classes>`."));
        }
        let classes = self.word_list()?;
        let end = self.end_line()?;
        self.d.class_assigns.push(ClassAssign {
            targets,
            classes,
            stmt: s..end,
        });
        self.evs.push(Ev::Stmt(s..end));
        Ok(())
    }

    fn style_stmt(&mut self, s: usize) -> R<()> {
        self.sc.skip_spaces();
        let at = self.sc.pos();
        let Some(w) = self.word() else {
            return Err(perr(at, "bad-style", "Expected the id to style."));
        };
        self.sc.skip_spaces();
        let at = self.sc.pos();
        let css_span = self.sc.rest_of_line();
        let css = self.text(&css_span).trim().to_string();
        css_ok(&css).map_err(|m| perr(at, "bad-style", m))?;
        let end = self.end_line()?;
        let end = end.min(css_span.start + self.text(&css_span).trim_end().len());
        self.d.styles.push(StyleStmt {
            target: self.text(&w).to_string(),
            css,
            stmt: s..end,
        });
        self.evs.push(Ev::Stmt(s..end));
        Ok(())
    }
}
