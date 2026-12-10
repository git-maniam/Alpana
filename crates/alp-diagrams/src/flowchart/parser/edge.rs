//! Edge operators: scanning (ids, complete links, inline and pipe labels) and edge creation.

use super::super::lexer::{
    id_end, match_link, match_start_link, scan_edge_id, scan_edge_text, scan_string, skip_ws,
    LinkTok, StartLink,
};
use super::super::model::{Edge, EdgeSpans, Label, LabelForm};
use super::vertex::{Applied, ScanErr};
use super::Parser;
use alp_core::ElementId;
use alp_mermaid_common::cst::TokKind;
use alp_mermaid_common::diag::Span;
use indexmap::IndexMap;

/// A scanned operator with its optional id and label.
pub(super) struct EdgeScan {
    /// Edge id token and the offset of its `@`.
    pub id: Option<(Span, usize)>,
    /// Inline form: the start link.
    pub start: Option<(Span, StartLink)>,
    /// The inline text, or the pipe content.
    pub text: Option<Span>,
    /// `|text|` with the pipes.
    pub pipes: Option<Span>,
    /// The complete link, or the end link of the inline form.
    pub link: Span,
    pub tok: LinkTok,
    pub end: usize,
    pub hazard: Option<Span>,
}

impl Parser<'_> {
    /// An operator at `q`, `Ok(None)` when none starts there.
    pub(super) fn scan_edge(&self, q: usize) -> Result<Option<EdgeScan>, ScanErr> {
        let s = self.src;
        let (id, at) = match scan_edge_id(s, q) {
            Some((idend, link)) => (Some((q..idend, idend)), link),
            None => (None, q),
        };
        let mut sc = if let Some(tok) = match_link(s, at) {
            EdgeScan {
                id,
                start: None,
                text: None,
                pipes: None,
                link: at..at + tok.len,
                tok,
                end: at + tok.len,
                hazard: None,
            }
        } else if let Some(st) = match_start_link(s, at) {
            let ts = skip_ws(s, at + st.len);
            let Some(et) = scan_edge_text(s, ts, st.family) else {
                return Err((
                    at,
                    "Expected the closing operator of this edge label (for example `-->`).".into(),
                ));
            };
            let text_end = et.text_end.max(ts);
            EdgeScan {
                id,
                start: Some((at..at + st.len, st)),
                text: Some(ts..text_end),
                pipes: None,
                link: et.link_at..et.link_at + et.link.len,
                tok: et.link,
                end: et.link_at + et.link.len,
                hazard: None,
            }
        } else {
            return Ok(None);
        };
        if sc.start.is_none() {
            let b = skip_ws(s, sc.end);
            if self.byte(b) == Some(b'|') {
                let close = self.scan_pipe(b)?;
                sc.text = Some(b + 1..close);
                sc.pipes = Some(b..close + 1);
                sc.end = close + 1;
            }
        }
        if let Some(m) = sc.tok.marker_char_at {
            let at = sc.link.start + m;
            if id_end(s, sc.link.end) > sc.link.end {
                sc.hazard = Some(at..at + 1);
            }
        }
        Ok(Some(sc))
    }

    /// The offset of the `|` that closes the pipe label opened at `b`.
    fn scan_pipe(&self, b: usize) -> Result<usize, ScanErr> {
        let s = self.src;
        let mut i = b + 1;
        while let Some(c) = s[i..].chars().next() {
            match c {
                '|' => return Ok(i),
                '"' => {
                    if self.last_quote.is_none_or(|l| l <= i) {
                        return Err((i, "Unterminated quoted text.".into()));
                    }
                    i = scan_string(s, i).ok_or((i, "Unterminated quoted text.".to_string()))?;
                }
                '\n' => break,
                _ => i += c.len_utf8(),
            }
        }
        Err((b, "Expected `|` to close the edge label.".into()))
    }

    pub(super) fn emit_op(&mut self, op: &EdgeScan) {
        let s = self.src;
        if let Some((id, at)) = &op.id {
            self.ws_to(id.start);
            self.tok(TokKind::Word, id.end);
            self.tok(TokKind::Punct, at + 1);
        }
        let text_kind = |sp: &Span| {
            if s[sp.clone()].starts_with('"') {
                TokKind::Str
            } else {
                TokKind::Word
            }
        };
        if let Some((sp, _)) = &op.start {
            self.ws_to(sp.start);
            self.tok(TokKind::Punct, sp.end);
            if let Some(t) = op.text.as_ref().filter(|t| !t.is_empty()) {
                self.ws_to(t.start);
                self.tok(text_kind(t), t.end);
            }
            self.ws_to(op.link.start);
            self.tok(TokKind::Punct, op.link.end);
        } else {
            self.ws_to(op.link.start);
            self.tok(TokKind::Punct, op.link.end);
            if let (Some(p), Some(t)) = (&op.pipes, &op.text) {
                self.ws_to(p.start);
                self.tok(TokKind::Punct, p.start + 1);
                if !t.is_empty() {
                    self.tok(text_kind(t), t.end);
                }
                self.tok(TokKind::Punct, p.end);
            }
        }
    }

    /// The cross product of `prev` and `cur` joined by `op`.
    pub(super) fn make_edges(&mut self, prev: &[Applied], cur: &[Applied], op: &EdgeScan) {
        let s = self.src;
        let scope = self.scope_name();
        let (op_span, op_start, form) = match &op.start {
            Some((sp, _)) => (sp.start..op.link.end, Some(sp.clone()), LabelForm::Inline),
            None => (
                op.link.clone(),
                None,
                if op.pipes.is_some() {
                    LabelForm::Pipe
                } else {
                    LabelForm::None
                },
            ),
        };
        let start_marker = op.start.as_ref().map_or(op.tok.start, |(_, st)| st.start);
        let label = op.text.as_ref().and_then(|t| {
            let raw = &s[t.clone()];
            (!raw.trim().is_empty()).then(|| Label::from_source(raw))
        });
        let mut first = true;
        for a in prev {
            for b in cur {
                let seq = self.f.bump_seq();
                let spans = EdgeSpans {
                    stmt: 0..0,
                    from: a.id.clone(),
                    to: b.id.clone(),
                    op: op_span.clone(),
                    label_form: form,
                    op_start: op_start.clone(),
                    link: op.link.clone(),
                    label: op.text.clone(),
                    label_with_pipes: op.pipes.clone(),
                    id: if first {
                        op.id.as_ref().map(|(i, _)| i.clone())
                    } else {
                        None
                    },
                    data: Vec::new(),
                    ox_hazard: if first { op.hazard.clone() } else { None },
                };
                let name = if first {
                    op.id.as_ref().map(|(i, _)| s[i.clone()].to_string())
                } else {
                    None
                };
                first = false;
                self.f.edges.push(Edge {
                    eid: ElementId(0),
                    seq,
                    name,
                    from: a.name.clone(),
                    to: b.name.clone(),
                    line: op.tok.line,
                    start: start_marker,
                    end: op.tok.end,
                    label: label.clone(),
                    min_len: op.tok.min_len,
                    meta: IndexMap::new(),
                    scope: scope.clone(),
                    spans,
                });
                self.pend.edges.push(self.f.edges.len() - 1);
            }
        }
    }
}
