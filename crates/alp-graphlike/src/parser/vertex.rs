//! Vertex statements: nodes, shapes, `@{ }` metadata, `:::class` marks and the `&` / chain driver.

use super::super::dialect::KeywordNode;
use super::super::lexer::{
    id_end, is_text_stop, line_end, scan_block, scan_string, skip_ws, RawBlock,
};
use super::super::model::{
    nk, DataEntry, DataSpans, Label, LabelSite, MentionRole, MetaValue, Node, NodeSpans, ShapeSite,
    MAX_NAME_LEN,
};
use super::super::shapes;
use super::edge::EdgeScan;
use super::Parser;
use alp_core::ElementId;
use alp_mermaid_common::cst::TokKind;
use alp_mermaid_common::diag::Span;
use indexmap::IndexMap;

pub(super) type ScanErr = (usize, String);

/// A classic shape written after an id.
pub(super) struct ShapeScan {
    pub open: Span,
    pub label: Span,
    pub close: Span,
    pub key: &'static str,
}

/// One suffix of a vertex, in source order.
pub(super) enum Suffix {
    Shape(ShapeScan),
    Data(RawBlock, usize),
    Mark(Span),
}

/// A scanned node reference: `A`, `A[text]`, `A@{ … }`, `A:::c`.
pub(super) struct VRef {
    pub id: Span,
    pub suffix: Vec<Suffix>,
    pub end: usize,
    /// Offset of the `&` that precedes this reference in its group.
    pub amp: Option<usize>,
}

/// A scanned vertex statement.
pub(super) struct Stmt {
    pub groups: Vec<Vec<VRef>>,
    /// `ops[i]` joins `groups[i]` and `groups[i + 1]`.
    pub ops: Vec<EdgeScan>,
    pub end: usize,
}

/// A node reference after it was applied to the model.
pub(super) struct Applied {
    pub name: String,
    pub id: Span,
}

impl Parser<'_> {
    /// `connector id["Label"]`: a vertex statement behind a leading keyword.
    pub(super) fn keyword_node_stmt(&mut self, p: usize, kn: &'static KeywordNode) -> bool {
        let kw_end = p + kn.keyword.len();
        let q = skip_ws(self.src, kw_end);
        match self.scan_vertex(q) {
            Err((at, msg)) => {
                let e = line_end(self.src, p);
                self.error_stmt(p, e, at, "syntax-error", msg);
                false
            }
            Ok(ast) => {
                self.b.start_node(nk::VERTEX);
                self.tok(TokKind::Word, kw_end);
                self.emit_vertex(&ast);
                if let Some(v) = ast.groups.first().and_then(|g| g.first()) {
                    let name = self.src[v.id.clone()].to_string();
                    if let Some(n) = self.f.nodes.get_mut(&name) {
                        n.keyword = Some(kn.keyword);
                        if !matches!(n.spans.shape, ShapeSite::Data { .. }) {
                            n.shape = kn.shape.to_string();
                        }
                    }
                }
                self.patch(&(p..ast.end));
                self.end_stmt(ast.end)
            }
        }
    }

    pub(super) fn vertex_stmt(&mut self, p: usize) -> bool {
        match self.scan_vertex(p) {
            Err((at, msg)) => {
                let e = line_end(self.src, p);
                self.error_stmt(p, e, at, "syntax-error", msg);
                false
            }
            Ok(ast) => {
                self.b.start_node(nk::VERTEX);
                self.emit_vertex(&ast);
                self.patch(&(p..ast.end));
                self.end_stmt(ast.end)
            }
        }
    }

    fn scan_vertex(&self, start: usize) -> Result<Stmt, ScanErr> {
        let s = self.src;
        let mut pos = start;
        let mut end: usize;
        let (mut groups, mut ops) = (Vec::new(), Vec::new());
        loop {
            let mut group: Vec<super::vertex::VRef> = Vec::new();
            let mut amp = None;
            loop {
                let mut v = self.scan_vref(pos)?;
                v.amp = amp;
                end = v.end;
                group.push(v);
                let q = skip_ws(s, end);
                if self.byte(q) == Some(b'&') {
                    amp = Some(q);
                    pos = skip_ws(s, q + 1);
                } else {
                    break;
                }
            }
            groups.push(group);
            let q = skip_ws(s, end);
            match self.scan_edge(q)? {
                Some(op) => {
                    pos = skip_ws(s, op.end);
                    ops.push(op);
                }
                None => return Ok(Stmt { groups, ops, end }),
            }
        }
    }

    fn scan_vref(&self, pos: usize) -> Result<VRef, ScanErr> {
        let s = self.src;
        let e = id_end(s, pos);
        if e == pos {
            return Err((pos, "Expected a node id here.".into()));
        }
        if e - pos > MAX_NAME_LEN {
            return Err((pos, "This id is too long.".into()));
        }
        let mut end = e;
        let mut suffix = Vec::new();
        let mut has_shape = false;
        loop {
            let q = skip_ws(s, end);
            if s[q..].starts_with("@{") {
                let blk = scan_block(s, q).map_err(|er| (er.at, er.message))?;
                end = blk.end;
                suffix.push(Suffix::Data(blk, q));
            } else if q == end && s[q..].starts_with(":::") {
                let n = id_end(s, q + 3);
                if n == q + 3 {
                    return Err((q + 3, "Expected a class name after `:::`.".into()));
                }
                suffix.push(Suffix::Mark(q..n));
                end = n;
            } else if !has_shape && (q == end || matches!(self.byte(q), Some(b'(' | b'[' | b'{'))) {
                match self.scan_shape(q)? {
                    Some(sh) => {
                        end = sh.close.end;
                        has_shape = true;
                        suffix.push(Suffix::Shape(sh));
                    }
                    None => break,
                }
            } else {
                break;
            }
        }
        Ok(VRef {
            id: pos..e,
            suffix,
            end,
            amp: None,
        })
    }

    /// A classic shape at `q`, or `None` when no opener is there.
    fn scan_shape(&self, q: usize) -> Result<Option<ShapeScan>, ScanErr> {
        let s = self.src;
        let Some(open) = shapes::CLASSIC_OPENERS
            .iter()
            .find(|o| s[q..].starts_with(**o))
        else {
            return Ok(None);
        };
        let start = q + open.len();
        let closers = shapes::closers_for(open);
        let mut i = start;
        loop {
            if i >= s.len() {
                return Err((q, format!("Unterminated shape: expected `{}`.", closers[0])));
            }
            if closers.iter().any(|c| s[i..].starts_with(c)) {
                break;
            }
            let c = s[i..].chars().next().unwrap_or(' ');
            if c == '"' {
                if self.last_quote.is_none_or(|l| l <= i) {
                    return Err((i, "Unterminated quoted text.".into()));
                }
                i = scan_string(s, i).ok_or((i, "Unterminated quoted text.".to_string()))?;
                continue;
            }
            if c == '\n' || c == '\r' || is_text_stop(c) {
                return Err((i, format!("Expected `{}` to close the shape; wrap text containing brackets in quotes.", closers[0])));
            }
            i += c.len_utf8();
        }
        let closer = closers
            .iter()
            .find(|c| s[i..].starts_with(**c))
            .copied()
            .unwrap_or("");
        let Some(def) = shapes::from_classic(open, closer) else {
            return Err((
                q,
                format!("`{open}` and `{closer}` do not form a known shape."),
            ));
        };
        if i - start > MAX_NAME_LEN * 16 {
            return Err((start, "This label is too long.".into()));
        }
        Ok(Some(ShapeScan {
            open: q..start,
            label: start..i,
            close: i..i + closer.len(),
            key: def.key,
        }))
    }

    fn emit_vertex(&mut self, ast: &Stmt) {
        let mut prev: Vec<Applied> = Vec::new();
        for (gi, group) in ast.groups.iter().enumerate() {
            if gi > 0 {
                self.emit_op(&ast.ops[gi - 1]);
            }
            let mut cur = Vec::new();
            for v in group {
                if let Some(a) = v.amp {
                    self.ws_to(a);
                    self.tok(TokKind::Punct, a + 1);
                }
                cur.push(self.emit_vref(v));
            }
            if gi > 0 {
                self.make_edges(&prev, &cur, &ast.ops[gi - 1]);
            }
            prev = cur;
        }
    }

    fn emit_vref(&mut self, v: &VRef) -> Applied {
        let s = self.src;
        let name = s[v.id.clone()].to_string();
        self.ws_to(v.id.start);
        self.tok(TokKind::Word, v.id.end);
        let as_subgraph = self.f.is_subgraph(&name) && v.suffix.is_empty();
        self.add_mention(&name, v.id.clone(), None, MentionRole::Vertex);
        if !as_subgraph {
            self.touch_node(&name, &v.id);
        }
        for sfx in &v.suffix {
            match sfx {
                Suffix::Shape(sh) => {
                    self.ws_to(sh.open.start);
                    self.tok(TokKind::Punct, sh.open.end);
                    let kind = if s[sh.label.clone()].starts_with('"') {
                        TokKind::Str
                    } else {
                        TokKind::Word
                    };
                    self.tok(kind, sh.label.end);
                    self.tok(TokKind::Punct, sh.close.end);
                    self.apply_shape(&name, sh);
                }
                Suffix::Data(blk, at) => {
                    self.ws_to(*at);
                    self.tok(TokKind::Other, blk.end);
                    self.apply_data(&name, blk, *at);
                }
                Suffix::Mark(sp) => {
                    self.ws_to(sp.start);
                    self.tok(TokKind::Punct, sp.start + 3);
                    self.tok(TokKind::Word, sp.end);
                    let cls = s[sp.start + 3..sp.end].to_string();
                    if let Some(n) = self.f.nodes.get_mut(&name) {
                        if !n.classes.contains(&cls) {
                            n.classes.push(cls);
                        }
                        n.spans.class_marks.push(sp.clone());
                    }
                }
            }
        }
        Applied {
            name,
            id: v.id.clone(),
        }
    }

    /// Create the node on first mention; later mentions inside a subgraph adopt a parentless node.
    fn touch_node(&mut self, name: &str, id: &Span) {
        let scope = self.scope_name();
        let region = self.region_name();
        if !self.f.nodes.contains_key(name) {
            let seq = self.f.bump_seq();
            self.f.nodes.insert(
                name.to_string(),
                Node {
                    eid: ElementId(0),
                    seq,
                    name: name.to_string(),
                    label: None,
                    shape: shapes::DEFAULT_SHAPE.to_string(),
                    meta: IndexMap::new(),
                    classes: Vec::new(),
                    parent: region.as_ref().and(scope.clone()),
                    region: region.clone(),
                    alias: None,
                    keyword: None,
                    spans: NodeSpans {
                        id: id.clone(),
                        ..NodeSpans::default()
                    },
                },
            );
            self.pend.nodes.push(name.to_string());
        }
        if let Some(n) = self.f.nodes.get_mut(name) {
            if n.parent.is_none() && n.region.is_none() {
                n.parent = scope;
            }
        }
    }

    fn apply_shape(&mut self, name: &str, sh: &ShapeScan) {
        let raw = &self.src[sh.label.clone()];
        let label = (!raw.trim().is_empty()).then(|| Label::from_source(raw));
        if let Some(n) = self.f.nodes.get_mut(name) {
            n.shape = sh.key.to_string();
            n.alias = None;
            n.spans.shape = ShapeSite::Classic {
                open: sh.open.clone(),
                close: sh.close.clone(),
            };
            n.label = label;
            n.spans.label = LabelSite::Classic(sh.label.clone());
            self.pend.nodes.push(name.to_string());
        }
    }

    fn apply_data(&mut self, name: &str, blk: &RawBlock, at: usize) {
        let s = self.src;
        let dialect = self.f.dialect;
        let Some(n) = self.f.nodes.get_mut(name) else {
            return;
        };
        let mut entries = Vec::new();
        for e in &blk.entries {
            entries.push(DataEntry {
                key: e.key.clone(),
                key_span: e.key_span.clone(),
                value_span: e.value_span.clone(),
            });
            match e.key.as_str() {
                "shape" => {
                    let resolved = dialect.resolve_alias(&e.value);
                    n.alias = (resolved != e.value).then(|| e.value.clone());
                    n.shape = shapes::canonical_key(resolved)
                        .map_or_else(|| resolved.to_string(), str::to_string);
                    n.spans.shape = ShapeSite::Data {
                        value: e.value_span.clone(),
                    };
                    self.pend.nodes.push(name.to_string());
                }
                "label" => {
                    let raw = &s[e.value_span.clone()];
                    n.label = Some(if e.quoted {
                        Label::from_quoted_inner(raw, &e.value)
                    } else {
                        Label::from_source(raw)
                    });
                    n.spans.label = LabelSite::Data(e.value_span.clone());
                    self.pend.nodes.push(name.to_string());
                }
                k => {
                    n.meta.insert(
                        k.to_string(),
                        MetaValue {
                            text: e.value.clone(),
                            quoted: e.quoted,
                        },
                    );
                }
            }
        }
        if matches!(n.spans.shape, ShapeSite::None) && n.shape == shapes::DEFAULT_SHAPE {
            if n.meta.contains_key("icon") {
                n.shape = "icon".into();
            } else if n.meta.contains_key("img") {
                n.shape = "img".into();
            }
        }
        n.spans.data.push(DataSpans {
            block: at..blk.end,
            stmt: 0..0,
            entries,
        });
        self.pend
            .node_data
            .push((name.to_string(), n.spans.data.len() - 1));
    }
}
