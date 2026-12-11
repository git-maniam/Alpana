//! The Class diagram parser: text to [`ClassDiagram`] plus a lossless CST.
//!
//! Statements are read line by line. A `class X { ... }` block and a `namespace N { ... }` block
//! keep their state in the parser (a class block, and a stack of open namespaces capped at
//! `MAX_DEPTH`), so nothing recurses on the input. A line that does not parse becomes one `ERROR`
//! node kept verbatim, with a diagnostic, and parsing goes on with the next line.

use super::lex::{annotation_text, scan_generic, scan_id, scan_label};
use super::model::{
    Class, ClassDiagram, Direction, Mention, Namespace, Note, Passthrough, Src, SrcKind,
};
use alp_core::{ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::cst::{CstBuilder, NodeKind, TokKind};
use alp_mermaid_common::diag::{Severity, Span};
use alp_mermaid_common::scan::{lines, Scanner, MAX_DEPTH, MAX_INPUT};
use alp_mermaid_common::Diagnostic;

/// CST node kinds.
pub mod nk {
    use alp_mermaid_common::cst::NodeKind;
    /// A one-line statement.
    pub const STMT: NodeKind = NodeKind(1);
    /// A statement with a body (`class X { }`, `namespace N { }`).
    pub const BLOCK: NodeKind = NodeKind(2);
}

/// A statement that did not parse: where, which code, what to tell the user.
pub(super) struct Fail {
    pub at: Span,
    pub code: &'static str,
    pub msg: String,
}

pub(super) fn fail(at: Span, code: &'static str, msg: impl Into<String>) -> Fail {
    Fail {
        at,
        code,
        msg: msg.into(),
    }
}

pub(super) type Res = Result<(), Fail>;

/// A class block that is still open.
struct OpenBlock {
    class: usize,
    /// First declaration of the class: record its spans.
    first: bool,
    stmt_start: usize,
    brace: usize,
}

/// An `accDescr { ... }` block that is still open.
struct AccBlock {
    start: usize,
    lines: Vec<String>,
}

pub(super) struct P<'a> {
    pub src: &'a str,
    pub b: CstBuilder,
    pub m: ClassDiagram,
    pub diags: Vec<Diagnostic>,
    pub passthrough: Vec<Span>,
    seq: u32,
    ns: Vec<usize>,
    block: Option<OpenBlock>,
    acc: Option<AccBlock>,
    header_done: bool,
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
        m: ClassDiagram::new("classDiagram"),
        diags: Vec::new(),
        passthrough: Vec::new(),
        seq: 0,
        ns: Vec::new(),
        block: None,
        acc: None,
        header_done: false,
    };
    p.b.token(TokKind::Other, body);
    for (content, ending) in lines(src, body) {
        p.line(content, ending);
    }
    p.finish();
    let mut diags = std::mem::take(&mut p.diags);
    let mut model = std::mem::replace(&mut p.m, ClassDiagram::new("classDiagram"));
    model.assign_ids();
    diags.extend(model.validate_all());
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    let passthrough = std::mem::take(&mut p.passthrough);
    ParseOutcome::Parsed(ParseOutput {
        model: Some(Box::new(model)),
        cst: Some(p.b.finish()),
        diagnostics: diags,
        passthrough,
    })
}

impl ClassDiagram {
    /// The semantic diagnostics of [`alp_core::DiagramModel::validate`].
    fn validate_all(&self) -> Vec<Diagnostic> {
        alp_core::DiagramModel::validate(self)
    }
}

impl<'a> P<'a> {
    pub fn bump(&mut self) -> u32 {
        self.seq += 1;
        self.seq
    }

    /// A scanner over the statement `sp` only, so nothing can read past the line.
    pub fn scanner(&self, sp: &Span, at: usize) -> Scanner<'a> {
        Scanner::new(&self.src[..sp.end], at)
    }

    fn tok_to(&mut self, kind: TokKind, end: usize) {
        let p = self.b.pos();
        if end > p {
            self.b.token(kind, end - p);
        }
    }

    /// One node of kind `kind` holding one token up to `end`.
    pub fn node(&mut self, kind: NodeKind, end: usize) {
        self.b.start_node(kind);
        self.tok_to(TokKind::Other, end);
        self.b.finish_node();
    }

    /// Like [`P::node`] but leaves the node open (a block).
    fn open_node(&mut self, end: usize) {
        self.b.start_node(nk::BLOCK);
        self.tok_to(TokKind::Other, end);
    }

    pub fn diag(&mut self, sev: Severity, span: Span, code: &'static str, msg: impl Into<String>) {
        self.diags.push(Diagnostic::new(sev, span, code, msg));
    }

    /// Record every mention of a class id.
    pub fn mention(&mut self, class: &str, span: Span, bare: bool) {
        self.m.mentions.push(Mention {
            class: class.to_owned(),
            span,
            bare,
        });
    }

    /// The index of class `id`, created (undeclared) when missing.
    pub fn ensure_class(&mut self, id: &str) -> usize {
        if let Some(i) = self.m.classes.iter().position(|c| c.id == id) {
            return i;
        }
        let seq = self.bump();
        self.m.classes.push(Class::implicit(id, seq));
        self.m.classes.len() - 1
    }

    fn cur_ns(&self) -> Option<String> {
        self.ns.last().map(|&i| self.m.namespaces[i].id.clone())
    }

    /// A line that failed: keep it verbatim.
    fn error_stmt(&mut self, sp: Span, f: Fail) {
        self.diag(Severity::Error, f.at, f.code, f.msg);
        self.b.start_node(NodeKind::ERROR);
        self.tok_to(TokKind::Other, sp.end);
        self.b.finish_node();
        self.m.passthrough.push(Passthrough {
            text: self.src[sp.clone()].to_owned(),
            span: sp.clone(),
        });
        self.passthrough.push(sp);
    }

    fn line(&mut self, content: Span, ending: Span) {
        let text = &self.src[content.clone()];
        let lead = text.len() - text.trim_start().len();
        let s = content.start + lead;
        let e = (content.start + text.trim_end().len()).max(s);
        self.tok_to(TokKind::Whitespace, s);
        if s < e {
            self.dispatch(s..e);
        }
        self.tok_to(TokKind::Whitespace, content.end);
        if ending.end > ending.start {
            self.b.token(TokKind::Newline, ending.end - ending.start);
        }
    }

    fn dispatch(&mut self, sp: Span) {
        if self.block.is_some() {
            return self.block_line(sp);
        }
        if self.acc.is_some() {
            return self.acc_line(sp);
        }
        if self.src[sp.clone()].starts_with("%%") {
            return self.tok_to(TokKind::Comment, sp.end);
        }
        if !self.header_done {
            return self.header(sp);
        }
        if let Err(f) = self.statement(sp.clone()) {
            self.error_stmt(sp, f);
        }
    }

    fn header(&mut self, sp: Span) {
        let mut sc = self.scanner(&sp, sp.start);
        let kw = ["classDiagram-v2", "classDiagram"]
            .into_iter()
            .find(|k| sc.eat_keyword(k).is_some());
        let Some(kw) = kw else {
            let f = fail(sp.start..sp.start, "missing-header", "Expected `classDiagram` to start the diagram.");
            self.header_done = true;
            return self.error_stmt(sp, f);
        };
        self.header_done = true;
        self.m.header = kw.to_owned();
        self.m.header_end = sp.start + kw.len();
        sc.skip_spaces();
        if sc.eof() {
            return self.node(nk::STMT, sp.end);
        }
        let f = fail(sc.pos()..sp.end, "unexpected-text", "Unexpected text after the diagram header.");
        self.error_stmt(sp, f);
    }

    fn finish(&mut self) {
        if let Some(blk) = self.block.take() {
            let at = self.m.classes[blk.class].sp.decl.clone().unwrap_or(blk.stmt_start..blk.stmt_start);
            self.diag(Severity::Error, at, "unterminated-block", "This class block has no closing `}`.");
        }
        for i in std::mem::take(&mut self.ns) {
            let sp = self.m.namespaces[i].sp.name.clone();
            self.diag(Severity::Error, sp, "unterminated-namespace", "This namespace has no closing `}`.");
        }
        if let Some(a) = self.acc.take() {
            self.diag(Severity::Error, a.start..a.start + 1, "unterminated-acc", "This `accDescr {` block has no closing `}`.");
        }
    }

    /// The statement must end here (spaces aside).
    pub fn end_of(&self, sc: &mut Scanner<'a>, sp: &Span) -> Res {
        sc.skip_spaces();
        if sc.eof() {
            Ok(())
        } else if sc.rest().starts_with("%%") {
            Err(fail(
                sc.pos()..sp.end,
                "trailing-comment",
                "Mermaid does not accept a comment after a statement here; put it on its own line.",
            ))
        } else {
            Err(fail(
                sc.pos()..sp.end,
                "unexpected-text",
                "Unexpected text at the end of the statement.",
            ))
        }
    }

    fn statement(&mut self, sp: Span) -> Res {
        let src = self.src;
        let t = &src[sp.clone()];
        if t.starts_with('}') {
            return self.close_ns(sp);
        }
        let mut sc = self.scanner(&sp, sp.start);
        if sc.eat_keyword("class").is_some() {
            return self.class_stmt(sp, sc);
        }
        if sc.eat_keyword("namespace").is_some() {
            return self.namespace_stmt(sp, sc);
        }
        if sc.eat_keyword("note").is_some() {
            return self.note_stmt(sp, sc);
        }
        if !self.ns.is_empty() {
            return Err(fail(
                sp,
                "namespace-content",
                "Only classes, notes and namespaces can go inside a namespace.",
            ));
        }
        if sc.eat_keyword("direction").is_some() {
            return self.direction_stmt(sp, sc);
        }
        let first = t.split(|c: char| c.is_whitespace() || c == ':').next().unwrap_or("");
        match first {
            "classDef" | "cssClass" | "style" => self.style_stmt(sp),
            "click" | "link" | "callback" => self.interaction_stmt(sp, first),
            "accTitle" | "accDescr" => self.acc_stmt(sp),
            _ if t.starts_with("<<") => self.annotation_stmt(sp, sc),
            _ => self.relation_or_member(sp, sc),
        }
    }

    fn direction_stmt(&mut self, sp: Span, mut sc: Scanner<'a>) -> Res {
        sc.skip_spaces();
        let word = sc.ident(char::is_alphabetic);
        let d = word.as_ref().and_then(|w| Direction::parse(sc.text(w)));
        let (Some(d), Some(w)) = (d, word) else {
            return Err(fail(
                sc.pos()..sp.end,
                "bad-direction",
                "Expected a direction: TB, BT, LR or RL.",
            ));
        };
        self.end_of(&mut sc, &sp)?;
        self.m.direction = Some(d);
        self.m.direction_stmt = Some(sp.clone());
        self.m.direction_span = Some(w);
        self.node(nk::STMT, sp.end);
        Ok(())
    }

    fn class_stmt(&mut self, sp: Span, mut sc: Scanner<'a>) -> Res {
        let no_name = |at: usize| fail(at..sp.end, "bad-class", "Expected a class name after `class`.");
        if sc.skip_spaces().is_empty() {
            return Err(no_name(sc.pos()));
        }
        let (id, id_span) = scan_id(&mut sc).ok_or_else(|| no_name(sc.pos()))?;
        let generic = scan_generic(&mut sc);
        let label = scan_label(&mut sc);
        let mark = match sc.eat(":::") {
            Some(colons) => {
                let name = sc
                    .ident(|c| c.is_alphanumeric() || c == '_' || c == '-')
                    .ok_or_else(|| fail(colons, "bad-class", "Expected a class name after `:::`."))?;
                Some((sc.text(&name).to_owned(), sc.pos() - name.len() - 3..name.end))
            }
            None => None,
        };
        let header_end = sc.pos();
        sc.skip_spaces();
        let mut ann = None;
        if sc.rest().starts_with("<<") {
            let (start, rest) = (sc.pos(), sc.rest());
            let close = rest.find(">>").ok_or_else(|| {
                fail(start..sp.end, "bad-annotation", "This annotation has no closing `>>`.")
            })?;
            ann = Some((rest[2..close].trim().to_owned(), start..start + close + 2));
            sc.eat(&rest[..close + 2]);
            sc.skip_spaces();
        }
        let mut inline: Option<(String, Span)> = None;
        let mut block: Option<(usize, Option<usize>)> = None;
        if sc.rest().starts_with('{') {
            let brace = sc.pos();
            sc.eat("{");
            let (rest, base) = (sc.rest(), sc.pos());
            let (text, close) = match rest.find('}') {
                Some(c) => (&rest[..c], Some(base + c + 1)),
                None => (rest, None),
            };
            if text.contains('{') {
                return Err(fail(base..sp.end, "bad-member", "A member cannot contain `{`."));
            }
            if let Some(c) = close {
                if !self.src[c..sp.end].trim().is_empty() {
                    return Err(fail(c..sp.end, "unexpected-text", "Unexpected text after `}`."));
                }
            }
            let m = text.trim();
            if !m.is_empty() {
                let s = base + text.len() - text.trim_start().len();
                inline = Some((m.to_owned(), s..s + m.len()));
            }
            block = Some((brace, close));
            sc.until(|_| false);
        }
        self.end_of(&mut sc, &sp)?;

        let ns = self.cur_ns();
        let idx = self.ensure_class(&id);
        let first = !self.m.classes[idx].declared;
        let c = &mut self.m.classes[idx];
        c.declared = true;
        if first {
            c.sp.decl = Some(sp.clone());
            c.sp.name = Some(id_span.clone());
            c.sp.header_end = header_end;
        }
        if let Some((g, s)) = generic {
            c.generic = Some(g);
            c.sp.generic = c.sp.generic.take().or(first.then_some(s));
        }
        if let Some((l, s)) = label {
            c.label = Some(l);
            c.sp.label = c.sp.label.take().or(first.then_some(s));
        }
        if let Some((mk, s)) = mark {
            c.mark = Some(mk);
            c.sp.mark = c.sp.mark.take().or(first.then_some(s));
        }
        if ns.is_some() {
            c.namespace = ns;
        }
        if let Some((a, s)) = ann {
            c.annotations.push(a);
            c.sp.ann.push(Src { stmt: sp.clone(), text: s, kind: SrcKind::Inline });
        }
        if let Some((m, s)) = inline {
            c.members.push(m);
            c.sp.mem.push(Src { stmt: sp.clone(), text: s, kind: SrcKind::Inline });
        }
        match block {
            Some((brace, Some(close))) => {
                if first {
                    c.sp.block = Some(brace..close);
                }
                self.node(nk::STMT, sp.end);
            }
            Some((brace, None)) => {
                if first {
                    c.sp.block = Some(brace..brace + 1);
                }
                self.block = Some(OpenBlock { class: idx, first, stmt_start: sp.start, brace });
                self.open_node(sp.end);
            }
            None => self.node(nk::STMT, sp.end),
        }
        self.mention(&id, id_span, false);
        Ok(())
    }

    /// One line inside `class X { ... }`.
    fn block_line(&mut self, sp: Span) {
        let t = &self.src[sp.clone()];
        if t.starts_with("%%") {
            return self.tok_to(TokKind::Comment, sp.end);
        }
        let close = t.find('}');
        let inner = &t[..close.unwrap_or(t.len())];
        let Some(blk) = self.block.as_ref() else { return };
        let (class, first, stmt_start, brace) = (blk.class, blk.first, blk.stmt_start, blk.brace);
        if inner.contains('{') {
            let at = sp.start..sp.end;
            self.diag(Severity::Error, at, "bad-member", "A member cannot contain `{`.");
        }
        let m = inner.trim();
        if !m.is_empty() {
            let s = sp.start + inner.len() - inner.trim_start().len();
            let text = s..s + m.len();
            let c = &mut self.m.classes[class];
            let src = Src { stmt: sp.clone(), text, kind: SrcKind::Block };
            match annotation_text(m) {
                Some(a) => {
                    c.annotations.push(a.to_owned());
                    c.sp.ann.push(src);
                }
                None => {
                    c.members.push(m.to_owned());
                    c.sp.mem.push(src);
                }
            }
        }
        self.tok_to(TokKind::Other, sp.end);
        let Some(i) = close else { return };
        let after = t[i + 1..].trim();
        if !after.is_empty() {
            let at = sp.start + i + 1..sp.end;
            self.diag(Severity::Error, at, "unexpected-text", "Unexpected text after `}`.");
        }
        if first {
            let c = &mut self.m.classes[class];
            c.sp.block = Some(brace..sp.start + i + 1);
            c.sp.decl = Some(stmt_start..sp.start + i + 1);
        }
        self.block = None;
        self.b.finish_node();
    }

    fn namespace_stmt(&mut self, sp: Span, mut sc: Scanner<'a>) -> Res {
        let bad = |at: usize, what: &str| fail(at..sp.end, "bad-namespace", format!("Expected {what}."));
        if sc.skip_spaces().is_empty() {
            return Err(bad(sc.pos(), "a namespace name after `namespace`"));
        }
        let (id, id_span) = scan_id(&mut sc).ok_or_else(|| bad(sc.pos(), "a namespace name"))?;
        let label = scan_label(&mut sc);
        sc.skip_spaces();
        sc.eat("{").ok_or_else(|| bad(sc.pos(), "`{` after the namespace name"))?;
        self.end_of(&mut sc, &sp)?;
        if self.ns.len() >= MAX_DEPTH {
            return Err(fail(sp, "too-deep", "Namespaces are nested too deeply."));
        }
        if self.m.namespace(&id).is_some() {
            return Err(fail(id_span, "duplicate-namespace", format!("The namespace `{id}` is already defined.")));
        }
        let seq = self.bump();
        let parent = self.cur_ns();
        self.m.namespaces.push(Namespace {
            eid: alp_core::ElementId(0),
            id,
            label: label.as_ref().map(|(l, _)| l.clone()),
            parent,
            seq,
            sp: super::model::NsSpans {
                stmt: sp.clone(),
                name: id_span,
                label: label.map(|(_, s)| s),
            },
        });
        self.ns.push(self.m.namespaces.len() - 1);
        self.open_node(sp.end);
        Ok(())
    }

    fn close_ns(&mut self, sp: Span) -> Res {
        if !self.src[sp.start + 1..sp.end].trim().is_empty() {
            return Err(fail(sp.start + 1..sp.end, "unexpected-text", "Unexpected text after `}`."));
        }
        let Some(i) = self.ns.pop() else {
            return Err(fail(sp, "unexpected-brace", "This `}` closes nothing."));
        };
        self.m.namespaces[i].sp.stmt.end = sp.start + 1;
        self.tok_to(TokKind::Other, sp.end);
        self.b.finish_node();
        let id = &self.m.namespaces[i].id;
        let used = self.m.classes.iter().any(|c| c.namespace.as_ref() == Some(id))
            || self.m.notes.iter().any(|n| n.namespace.as_ref() == Some(id))
            || self.m.namespaces.iter().any(|n| n.parent.as_ref() == Some(id));
        if !used {
            let at = self.m.namespaces[i].sp.name.clone();
            self.diag(Severity::Error, at, "empty-namespace", "Mermaid does not accept an empty namespace.");
        }
        Ok(())
    }

    fn note_stmt(&mut self, sp: Span, mut sc: Scanner<'a>) -> Res {
        sc.skip_spaces();
        let mut target = None;
        if sc.eat_keyword("for").is_some() {
            sc.skip_spaces();
            let t = scan_id(&mut sc)
                .ok_or_else(|| fail(sc.pos()..sp.end, "bad-note", "Expected a class name after `note for`."))?;
            target = Some(t);
            sc.skip_spaces();
        }
        let Some((_, inner)) = sc.quoted() else {
            return Err(fail(
                sc.pos()..sp.end,
                "bad-note",
                "Expected the note text in double quotes, for example `note \"text\"`.",
            ));
        };
        self.end_of(&mut sc, &sp)?;
        let seq = self.bump();
        let namespace = self.cur_ns();
        let text = self.src[inner.clone()].to_owned();
        if let Some((t, s)) = &target {
            self.ensure_class(t);
            self.mention(t, s.clone(), false);
        }
        self.m.notes.push(Note {
            eid: alp_core::ElementId(0),
            text,
            target: target.as_ref().map(|(t, _)| t.clone()),
            namespace,
            seq,
            sp: super::model::NoteSpans {
                stmt: sp.clone(),
                text: inner,
                target: target.map(|(_, s)| s),
            },
        });
        self.node(nk::STMT, sp.end);
        Ok(())
    }

    fn acc_stmt(&mut self, sp: Span) -> Res {
        let t = &self.src[sp.clone()];
        let single = !t.starts_with("accDescr") || !t["accDescr".len()..].trim_start().starts_with('{');
        if single || t.contains('}') {
            self.m.passthrough.push(Passthrough { text: t.to_owned(), span: sp.clone() });
            self.node(nk::STMT, sp.end);
        } else {
            self.acc = Some(AccBlock { start: sp.start, lines: vec![t.to_owned()] });
            self.open_node(sp.end);
        }
        Ok(())
    }

    fn acc_line(&mut self, sp: Span) {
        let t = &self.src[sp.clone()];
        self.tok_to(TokKind::Other, sp.end);
        let Some(a) = self.acc.as_mut() else { return };
        a.lines.push(t.to_owned());
        if t.contains('}') {
            let a = self.acc.take().unwrap_or(AccBlock { start: sp.start, lines: Vec::new() });
            self.m.passthrough.push(Passthrough { text: a.lines.join("\n"), span: a.start..sp.end });
            self.b.finish_node();
        }
    }
}
