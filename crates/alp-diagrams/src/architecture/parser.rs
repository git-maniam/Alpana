//! The Architecture parser: text to [`Architecture`] plus a lossless CST.
//!
//! One statement per line, as in the Langium grammar (statements end at a newline; blanks and
//! `%%` comments between tokens are hidden). Each statement is read character by character with
//! the grammar's own token shapes ([`super::syntax`]), so `db:L--R:server`, `db{group}:R -[x]-> L:b`
//! and `service s (cloud) [S] in g` all parse as Mermaid parses them. A statement that does not
//! scan becomes one `ERROR` node covering the rest of its line, so hostile input costs linear
//! time. After the statements, the checks Mermaid's database makes (`architectureDb.ts`) report
//! errors with spans: duplicate ids, unknown parents, edges to undeclared or group ids, `{group}`
//! on an edge inside one group, and bad `align` members.

use super::model::{nk, Align, Architecture, Edge, End, Group, Icon, Junction, Meta, Named, Service};
use super::syntax::{
    icon_len, id_len, id_lex_problem, is_word, quoted_len, title_len, title_value, AlignDir, Port, BUILTIN_ICONS, HEADER,
    MAX_VALUE, RESERVED,
};
use alp_core::{ElementId, ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::cst::{CstBuilder, NodeKind, TokKind};
use alp_mermaid_common::diag::{QuickFix, Span, TextEdit};
use alp_mermaid_common::scan::MAX_INPUT;
use alp_mermaid_common::{Diagnostic, Severity};
use std::collections::{HashMap, HashSet};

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
        m: Architecture::new(),
        diags: Vec::new(),
        header_seen: false,
        seq: 0,
    };
    p.emit_to(body);
    p.run(body);
    p.emit_to(src.len());
    p.check();
    p.m.assign_ids();
    let mut diags = p.diags;
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    ParseOutcome::Parsed(ParseOutput {
        model: Some(Box::new(p.m)),
        cst: Some(p.b.finish()),
        diagnostics: diags,
        passthrough: Vec::new(),
    })
}

struct P<'a> {
    src: &'a str,
    b: CstBuilder,
    m: Architecture,
    diags: Vec<Diagnostic>,
    header_seen: bool,
    seq: u32,
}

fn err(span: Span, code: &'static str, msg: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Severity::Error, span, code, msg.into())
}

/// End of the line that contains `pos` (before `\r\n` or `\n`).
fn line_end(src: &str, pos: usize) -> usize {
    let r = &src[pos..];
    match r.find('\n') {
        Some(i) if i > 0 && r.as_bytes()[i - 1] == b'\r' => pos + i - 1,
        Some(i) => pos + i,
        None => src.len(),
    }
}

/// Start of the next line after `pos`'s line.
fn next_line(src: &str, pos: usize) -> usize {
    src[pos..].find('\n').map_or(src.len(), |i| pos + i + 1)
}

/// A cursor over one statement, `pos..end`.
struct Cur<'a> {
    s: &'a str,
    pos: usize,
    end: usize,
}

impl<'a> Cur<'a> {
    fn rest(&self) -> &'a str {
        &self.s[self.pos..self.end]
    }
    fn ws(&mut self) {
        let n = self.rest().bytes().take_while(|b| *b == b' ' || *b == b'\t').count();
        self.pos += n;
    }
    /// True at the end of the statement: only blanks and a `%%` comment remain.
    fn at_end(&mut self) -> bool {
        self.ws();
        let r = self.rest();
        r.is_empty() || r.starts_with("%%")
    }
    fn eat(&mut self, lit: &str) -> bool {
        self.ws();
        if self.rest().starts_with(lit) {
            self.pos += lit.len();
            true
        } else {
            false
        }
    }
    /// A whole word `kw` (not the start of a longer id).
    fn keyword(&mut self, kw: &str) -> bool {
        self.ws();
        let r = self.rest();
        if r.starts_with(kw) && id_len(r) == kw.len() {
            self.pos += kw.len();
            true
        } else {
            false
        }
    }
    fn token(&mut self, len: impl Fn(&str) -> usize) -> Option<(&'a str, Span)> {
        self.ws();
        let n = len(self.rest());
        if n == 0 {
            return None;
        }
        let start = self.pos;
        self.pos += n;
        Some((&self.s[start..self.pos], start..self.pos))
    }
    fn id(&mut self) -> Option<(&'a str, Span)> {
        self.token(id_len)
    }
    /// A port letter that stands alone (`L`, not the start of `Lambda`).
    fn port(&mut self) -> Option<Port> {
        self.ws();
        let b = self.rest().as_bytes();
        let p = Port::parse(*b.first()?)?;
        if b.get(1).is_some_and(|c| is_word(*c)) {
            return None;
        }
        self.pos += 1;
        Some(p)
    }
    fn here(&self) -> Span {
        let e = (self.pos + 1).min(self.end).max(self.pos);
        let mut e = e;
        while !self.s.is_char_boundary(e) {
            e += 1;
        }
        self.pos..e
    }
}

/// A statement that scanned, before it joins the model.
enum Stmt {
    Group(Group),
    Service(Service),
    Junction(Junction),
    Edge(Edge),
    Align(Align),
}

type Res<T> = Result<T, Diagnostic>;

fn expect<T>(v: Option<T>, c: &Cur<'_>, what: &str) -> Res<T> {
    v.ok_or_else(|| err(c.here(), "syntax", format!("Expected {what}.")))
}

fn long(span: &Span) -> Res<()> {
    if span.len() > MAX_VALUE {
        return Err(err(span.clone(), "value-too-long", format!("Values are limited to {MAX_VALUE} bytes.")));
    }
    Ok(())
}

fn decl_id<'a>(c: &mut Cur<'a>) -> Res<(&'a str, Span)> {
    let (id, span) = expect(c.id(), c, "an id")?;
    long(&span)?;
    if RESERVED.contains(&id) {
        return Err(err(span, "reserved-id", format!("`{id}` is a keyword and cannot be an id.")));
    }
    if let Some(why) = id_lex_problem(id) {
        return Err(err(span, "id-split", format!("`{id}` cannot be an id: {why}")));
    }
    Ok((id, span))
}

fn title<'a>(c: &mut Cur<'a>) -> Res<Option<String>> {
    match c.token(title_len) {
        Some((t, span)) => {
            long(&span)?;
            Ok(Some(title_value(t)))
        }
        None => Ok(None),
    }
}

fn parent(c: &mut Cur<'_>) -> Res<Option<String>> {
    if c.keyword("in") {
        let (p, _) = expect(c.id(), c, "a group id after `in`")?;
        return Ok(Some(p.to_owned()));
    }
    Ok(None)
}

fn finish(c: &mut Cur<'_>) -> Res<usize> {
    let end = c.pos;
    if c.at_end() {
        Ok(end)
    } else {
        Err(err(c.here(), "syntax", "Unexpected text at the end of the statement."))
    }
}

fn arch_icon(c: &mut Cur<'_>) -> Res<Option<String>> {
    match c.token(icon_len) {
        Some((t, span)) => {
            long(&span)?;
            Ok(Some(t[1..t.len() - 1].to_owned()))
        }
        None => Ok(None),
    }
}

/// One statement starting at `c.pos` (blanks skipped). Returns it and where it ends.
fn statement(c: &mut Cur<'_>) -> Res<(Stmt, usize)> {
    let start = c.pos;
    let span0 = 0..0;
    if c.keyword("group") {
        let (id, _) = decl_id(c)?;
        let icon = arch_icon(c)?;
        let title = title(c)?;
        let parent = parent(c)?;
        let end = finish(c)?;
        return Ok((Stmt::Group(Group { eid: ElementId(0), seq: 0, id: id.into(), icon, title, parent, span: start..end }), end));
    }
    if c.keyword("service") {
        let (id, _) = decl_id(c)?;
        let icon = if let Some((t, span)) = c.token(quoted_len) {
            long(&span)?;
            Some(Icon::Text(t.to_owned()))
        } else {
            arch_icon(c)?.map(Icon::Code)
        };
        let title = title(c)?;
        let parent = parent(c)?;
        let end = finish(c)?;
        return Ok((Stmt::Service(Service { eid: ElementId(0), seq: 0, id: id.into(), icon, title, parent, span: start..end }), end));
    }
    if c.keyword("junction") {
        let (id, _) = decl_id(c)?;
        let parent = parent(c)?;
        let end = finish(c)?;
        return Ok((Stmt::Junction(Junction { eid: ElementId(0), seq: 0, id: id.into(), parent, span: start..end }), end));
    }
    if c.keyword("align") {
        let dir = if c.keyword("row") {
            AlignDir::Row
        } else if c.keyword("column") {
            AlignDir::Column
        } else {
            return Err(err(c.here(), "syntax", "Expected `row` or `column` after `align`."));
        };
        let mut members = Vec::new();
        while let Some((id, _)) = c.id() {
            members.push(id.to_owned());
        }
        if members.len() < 2 {
            return Err(err(c.here(), "syntax", "`align` needs at least two ids."));
        }
        let end = finish(c)?;
        return Ok((Stmt::Align(Align { seq: 0, dir, members, span: start..end }), end));
    }
    let _ = span0;
    edge(c, start)
}

fn edge(c: &mut Cur<'_>, start: usize) -> Res<(Stmt, usize)> {
    let (lid, _) = expect(c.id(), c, "a statement")?;
    let lgroup = c.eat("{group}");
    if !c.eat(":") {
        return Err(err(c.here(), "syntax", "Expected `:` and a side (L, R, T or B) after the id."));
    }
    let lport = expect(c.port(), c, "a side: L, R, T or B")?;
    let larrow = c.eat("<");
    let label = if c.eat("--") {
        None
    } else if c.eat("-") {
        let t = expect(title(c)?, c, "`[label]` after `-`")?;
        if !c.eat("-") {
            return Err(err(c.here(), "syntax", "Expected `-` after the edge label."));
        }
        Some(t)
    } else {
        return Err(err(c.here(), "syntax", "Expected `--` or `-[label]-`."));
    };
    let rarrow = c.eat(">");
    let rport = expect(c.port(), c, "a side: L, R, T or B")?;
    if !c.eat(":") {
        return Err(err(c.here(), "syntax", "Expected `:` after the side."));
    }
    let (rid, _) = expect(c.id(), c, "an id")?;
    let rgroup = c.eat("{group}");
    let end = finish(c)?;
    Ok((
        Stmt::Edge(Edge {
            eid: ElementId(0),
            seq: 0,
            lhs: End { id: lid.into(), port: lport, group: lgroup, arrow: larrow },
            rhs: End { id: rid.into(), port: rport, group: rgroup, arrow: rarrow },
            title: label,
            span: start..end,
        }),
        end,
    ))
}

impl<'a> P<'a> {
    /// Tokenise `[b.pos(), to)` for the CST: blanks, line breaks, comments, titles, icons,
    /// strings, words and punctuation.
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
                let n = rest.bytes().take_while(|b| matches!(b, b' ' | b'\t')).count();
                (TokKind::Whitespace, n.max(1))
            } else if rest.starts_with("%%") {
                (TokKind::Comment, rest.find(['\r', '\n']).unwrap_or(rest.len()))
            } else if title_len(rest) > 0 {
                (TokKind::Str, title_len(rest))
            } else if quoted_len(rest) > 0 {
                (TokKind::Str, quoted_len(rest))
            } else if icon_len(rest) > 0 {
                (TokKind::Word, icon_len(rest))
            } else if id_len(rest) > 0 {
                (TokKind::Word, id_len(rest))
            } else {
                (TokKind::Punct, c.len_utf8())
            };
            self.b.token(kind, len.min(rest.len()).max(c.len_utf8().min(rest.len())));
        }
    }

    fn leaf(&mut self, kind: NodeKind, start: usize, end: usize) {
        self.emit_to(start);
        self.b.start_node(kind);
        self.emit_to(end);
        self.b.finish_node();
    }

    fn error_line(&mut self, start: usize, d: Diagnostic) {
        self.diags.push(d);
        let mut end = line_end(self.src, start);
        while end > start && matches!(self.src.as_bytes()[end - 1], b' ' | b'\t') {
            end -= 1;
        }
        self.leaf(nk::ERROR, start, end.max(start));
    }

    fn run(&mut self, body: usize) {
        let src = self.src;
        let mut ls = body;
        while ls < src.len() {
            let le = line_end(src, ls);
            let mut c = Cur { s: src, pos: ls, end: le };
            c.ws();
            let start = c.pos;
            let rest = c.rest();
            if rest.is_empty() || rest.starts_with("%%") {
                ls = next_line(src, ls);
                continue;
            }
            if !self.header_seen {
                self.header_seen = true;
                if c.keyword(HEADER) {
                    let end = c.pos;
                    if c.at_end() {
                        self.leaf(nk::HEADER, start, end);
                    } else {
                        let d = err(c.here(), "syntax", "The header must stand on its own line.");
                        self.error_line(start, d);
                    }
                } else {
                    let d = err(start..le, "missing-header", format!("Expected `{HEADER}`."));
                    self.error_line(start, d);
                }
                ls = next_line(src, ls);
                continue;
            }
            if let Some(end) = meta_end(src, start, le) {
                self.leaf(nk::META, start, end);
                self.seq += 1;
                self.m.meta.push(Meta { seq: self.seq, text: src[start..end].to_owned() });
                ls = next_line(src, end.saturating_sub(1).max(start));
                continue;
            }
            match statement(&mut c) {
                Ok((stmt, end)) => {
                    self.seq += 1;
                    let seq = self.seq;
                    let kind = match stmt {
                        Stmt::Group(mut g) => {
                            g.seq = seq;
                            self.m.groups.push(g);
                            nk::GROUP
                        }
                        Stmt::Service(mut s) => {
                            s.seq = seq;
                            self.m.services.push(s);
                            nk::SERVICE
                        }
                        Stmt::Junction(mut j) => {
                            j.seq = seq;
                            self.m.junctions.push(j);
                            nk::JUNCTION
                        }
                        Stmt::Edge(mut e) => {
                            e.seq = seq;
                            self.m.edges.push(e);
                            nk::EDGE
                        }
                        Stmt::Align(mut a) => {
                            a.seq = seq;
                            self.m.aligns.push(a);
                            nk::ALIGN
                        }
                    };
                    self.leaf(kind, start, end);
                }
                Err(d) => self.error_line(start, d),
            }
            ls = next_line(src, ls);
        }
        if !self.header_seen {
            self.diags.push(err(0..0, "missing-header", format!("Expected `{HEADER}`.")));
        }
    }

    /// The checks of Mermaid's architecture database, in its order: groups, services,
    /// junctions, edges, alignments. Also icon warnings.
    fn check(&mut self) {
        let m = &self.m;
        let mut d = Vec::new();
        // registeredIds: id -> "group" | "node", filled in Mermaid's order.
        let mut reg: HashMap<&str, bool> = HashMap::new(); // true = group
        for g in &m.groups {
            if reg.contains_key(g.id.as_str()) {
                d.push(err(g.span.clone(), "duplicate-id", format!("The id `{}` is already in use.", g.id)));
            }
            if let Some(p) = &g.parent {
                if *p == g.id {
                    d.push(err(g.span.clone(), "bad-parent", format!("The group `{}` cannot be inside itself.", g.id)));
                } else if !reg.contains_key(p.as_str()) {
                    d.push(err(g.span.clone(), "unknown-parent", format!("The group `{p}` must be declared before `{}`.", g.id)));
                }
            }
            reg.insert(&g.id, true);
        }
        let node_parent = |id: &str, parent: &Option<String>, span: &Span, reg: &mut HashMap<&str, bool>, d: &mut Vec<Diagnostic>| {
            if reg.contains_key(id) {
                d.push(err(span.clone(), "duplicate-id", format!("The id `{id}` is already in use.")));
            }
            if let Some(p) = parent {
                match reg.get(p.as_str()) {
                    None if p == id => d.push(err(span.clone(), "bad-parent", format!("`{id}` cannot be inside itself."))),
                    None => d.push(err(span.clone(), "unknown-parent", format!("There is no group `{p}`."))),
                    Some(false) => d.push(err(span.clone(), "bad-parent", format!("`{p}` is not a group."))),
                    Some(true) => {}
                }
            }
        };
        for s in &m.services {
            node_parent(&s.id, &s.parent, &s.span, &mut reg, &mut d);
            reg.insert(&s.id, false);
        }
        for j in &m.junctions {
            node_parent(&j.id, &j.parent, &j.span, &mut reg, &mut d);
            reg.insert(&j.id, false);
        }
        for e in &m.edges {
            for end in [&e.lhs, &e.rhs] {
                match m.lookup(&end.id) {
                    Some(Named::Service(_)) | Some(Named::Junction(_)) => {}
                    Some(Named::Group(_)) => d.push(err(e.span.clone(), "edge-to-group", format!("`{}` is a group; connect a service or junction inside it and add `{{group}}`.", end.id))),
                    None => d.push(err(e.span.clone(), "unknown-id", format!("There is no service or junction `{}`.", end.id))),
                }
            }
            let (lp, rp) = (m.parent_of(&e.lhs.id), m.parent_of(&e.rhs.id));
            if (e.lhs.group || e.rhs.group) && lp.is_some() && lp == rp {
                d.push(err(e.span.clone(), "group-modifier", "`{group}` needs an edge between two different groups."));
            }
        }
        for a in &m.aligns {
            let mut seen = HashSet::new();
            for id in &a.members {
                if !matches!(m.lookup(id), Some(Named::Service(_)) | Some(Named::Junction(_))) {
                    d.push(err(a.span.clone(), "bad-align", format!("`align` names `{id}`, which is not a service or junction.")));
                }
                if !seen.insert(id) {
                    d.push(err(a.span.clone(), "bad-align", format!("`align` lists `{id}` twice.")));
                }
            }
        }
        // Icons: an unknown code is drawn as Mermaid's "?" placeholder (a warning, not an error).
        // An icon from a pack Alpana does not bundle is only information. Fixes rewrite the code
        // to the preferred one or the closest known one.
        let reg_icons = alp_icons::registry();
        let src = self.src;
        let icon = |code: &str, span: &Span, d: &mut Vec<Diagnostic>| {
            let at = icon_span(src, span, code);
            let with_fix = |mut diag: Diagnostic, title: String, new: &str| {
                if let Some(range) = at.clone() {
                    diag.fixes.push(QuickFix { title, edits: vec![TextEdit { range, new_text: new.to_owned() }] });
                }
                diag
            };
            if !code.contains(':') {
                if !BUILTIN_ICONS.contains(&code) {
                    let diag = Diagnostic::new(Severity::Warning, span.clone(), "unknown-icon", format!("`{code}` is not a built-in icon; Mermaid draws a placeholder."));
                    let near = closest(code, BUILTIN_ICONS.iter().map(|s| (*s).to_owned()));
                    d.push(match near {
                        Some(n) => with_fix(diag, format!("Replace with `{n}`"), &n),
                        None => diag,
                    });
                }
                return;
            }
            match reg_icons.resolve(code) {
                Some(r) if r.aliased => {
                    let diag = Diagnostic::new(Severity::Info, span.clone(), "icon-alias", format!("`{code}` is an older code for `{}`.", r.code));
                    d.push(with_fix(diag, format!("Use the preferred code `{}`", r.code), &r.code));
                }
                Some(_) => {}
                None => {
                    let (prefix, name) = code.split_once(':').unwrap_or((code, ""));
                    if reg_icons.prefixes().contains(&prefix) {
                        let diag = Diagnostic::new(Severity::Warning, span.clone(), "unknown-icon", format!("`{code}` is not in the bundled `{prefix}` pack; Mermaid draws a placeholder."));
                        d.push(match closest(name, reg_icons.names(prefix)) {
                            Some(n) => with_fix(diag, format!("Replace with `{prefix}:{n}`"), &format!("{prefix}:{n}")),
                            None => diag,
                        });
                    } else {
                        d.push(Diagnostic::new(Severity::Info, span.clone(), "unregistered-pack", format!("`{code}` uses icon pack \"{prefix}\", which Alpana does not bundle; the canvas shows a placeholder and other renderers need the pack registered.")));
                    }
                }
            }
        };
        for g in &m.groups {
            if let Some(c) = &g.icon {
                icon(c, &g.span, &mut d);
            }
        }
        for s in &m.services {
            if let Some(Icon::Code(c)) = &s.icon {
                icon(c, &s.span, &mut d);
            }
        }
        self.diags.extend(d);
    }
}

/// The end of a `title`, `accTitle` or `accDescr` statement starting at `start`, or `None` when
/// the line is not one. A block `accDescr { … }` may span lines.
fn meta_end(src: &str, start: usize, le: usize) -> Option<usize> {
    let line = &src[start..le];
    let word = id_len(line);
    let w = &line[..word];
    let after = line[word..].trim_start_matches([' ', '\t']);
    let trim_end = |e: usize| {
        let mut e = e;
        while e > start && matches!(src.as_bytes()[e - 1], b' ' | b'\t') {
            e -= 1;
        }
        e
    };
    match w {
        "title" if word == line.len() || line[word..].starts_with([' ', '\t']) => Some(trim_end(le)),
        "accTitle" if after.starts_with(':') => Some(trim_end(le)),
        "accDescr" if after.starts_with(':') => Some(trim_end(le)),
        "accDescr" if after.starts_with('{') => {
            let open = start + (line.len() - after.len());
            src[open..].find('}').map(|i| open + i + 1)
        }
        _ => None,
    }
}

/// Where the icon code `code` is written inside the statement `span` (after `(`).
fn icon_span(src: &str, span: &Span, code: &str) -> Option<Span> {
    let stmt = src.get(span.clone())?;
    let i = stmt.find(&format!("({code}"))? + 1;
    Some(span.start + i..span.start + i + code.len())
}

/// The candidate closest to `name` by edit distance, when it is close enough to be a typo.
fn closest(name: &str, candidates: impl IntoIterator<Item = String>) -> Option<String> {
    let limit = (name.chars().count() / 3).max(2);
    candidates
        .into_iter()
        .map(|c| (edit_distance(name, &c), c))
        .filter(|(dist, _)| *dist <= limit)
        .min_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)))
        .map(|(_, c)| c)
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != *cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}
