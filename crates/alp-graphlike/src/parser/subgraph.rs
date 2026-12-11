//! `subgraph … end`, `direction`, and the post-pass that turns node-looking ids into subgraph or
//! edge references.

use super::super::dialect::{ContainerKw, IdRule};
use super::super::lexer::{id_end, line_end, scan_string, skip_ws};
use super::super::model::{nk, Direction, Label, MentionRole, ShapeSite, Subgraph, SubgraphSpans};
use super::{Parser, MAX_DEPTH};
use alp_core::ElementId;
use alp_mermaid_common::cst::TokKind;
use alp_mermaid_common::diag::{Severity, Span};
use indexmap::IndexMap;

/// The scanned header of a subgraph.
struct Header {
    id: Option<Span>,
    /// Content of the title (quotes included).
    title: Option<Span>,
    /// True for `[title]`, false for a bare quoted title.
    bracket: bool,
    end: usize,
}

impl Parser<'_> {
    /// End of the header text: before `;`, a comment or the line end.
    pub(super) fn header_text_end(&self, from: usize) -> usize {
        let s = self.src;
        let le = line_end(s, from);
        let mut e = le;
        for (i, c) in s[from..le].char_indices() {
            if c == ';' || s[from + i..].starts_with("%%") {
                e = from + i;
                break;
            }
        }
        while e > from && s.as_bytes()[e - 1].is_ascii_whitespace() {
            e -= 1;
        }
        e
    }

    fn scan_sub_header(&self, hs: usize) -> Result<Header, (usize, String)> {
        let s = self.src;
        let text_end = self.header_text_end(hs);
        if hs >= text_end {
            return Ok(Header {
                id: None,
                title: None,
                bracket: false,
                end: hs,
            });
        }
        let unterminated = |at| (at, "Unterminated quoted title.".to_string());
        if s[hs..].starts_with('"') {
            let e = scan_string(s, hs).ok_or_else(|| unterminated(hs))?;
            return Ok(Header {
                id: None,
                title: Some(hs..e),
                bracket: false,
                end: e,
            });
        }
        let ie = id_end(s, hs).min(text_end);
        let after = skip_ws(s, ie);
        if ie > hs && after < text_end && self.byte(after) == Some(b'[') {
            let t0 = after + 1;
            let mut i = t0;
            loop {
                match s[i..].chars().next() {
                    None | Some('\n') => {
                        return Err((after, "Expected `]` to close the subgraph title.".into()))
                    }
                    Some(']') => break,
                    Some('"') => i = scan_string(s, i).ok_or_else(|| unterminated(i))?,
                    Some(c) => i += c.len_utf8(),
                }
            }
            return Ok(Header {
                id: Some(hs..ie),
                title: Some(t0..i),
                bracket: true,
                end: i + 1,
            });
        }
        // Mermaid reads `subgraph My Title` as an id with spaces.
        Ok(Header {
            id: Some(hs..text_end),
            title: None,
            bracket: false,
            end: text_end,
        })
    }

    /// A container block opened by `kw` (`subgraph`, `flow`, `global`).
    pub(super) fn container_stmt(&mut self, p: usize, kw: &ContainerKw) -> bool {
        let s = self.src;
        let kw_end = p + kw.keyword.len();
        if self.scope.len() >= MAX_DEPTH {
            self.overflow += 1;
            let e = line_end(s, p);
            self.error_stmt(
                p,
                e,
                p,
                "subgraph-too-deep",
                "Subgraphs are nested more than 1000 levels deep.",
            );
            return false;
        }
        let hs = skip_ws(s, kw_end);
        let scanned = if kw.id == IdRule::None {
            Ok(Header {
                id: None,
                title: None,
                bracket: false,
                end: kw_end,
            })
        } else {
            self.scan_sub_header(hs)
        };
        let h = match scanned {
            Ok(h) if kw.id == IdRule::Required && h.id.is_none() => {
                self.error(
                    hs.min(s.len()),
                    "container-needs-id",
                    format!(
                        "`{}` needs an id: `{} name[\"Title\"]`.",
                        kw.keyword, kw.keyword
                    ),
                );
                Header {
                    end: h.end.max(kw_end),
                    ..h
                }
            }
            Ok(h) => h,
            Err((at, msg)) => {
                // Keep the block structure: the header becomes an empty subgraph.
                self.error(at, "bad-subgraph-header", msg);
                Header {
                    id: None,
                    title: None,
                    bracket: false,
                    end: hs.min(line_end(s, p)),
                }
            }
        };
        let (name, explicit) = match &h.id {
            Some(i) => (s[i.clone()].to_string(), true),
            None => {
                let n = if kw.semantic {
                    format!("subGraph{}", self.generated)
                } else {
                    format!("{}{}", kw.keyword, self.generated)
                };
                self.generated += 1;
                (n, false)
            }
        };
        let title = match &h.title {
            Some(t) => Label::from_source(&s[t.clone()]),
            None => Label::plain(name.clone()),
        };
        if self.f.is_subgraph(&name) {
            let sp = h.id.clone().unwrap_or(p..kw_end);
            self.diag(
                Severity::Warning,
                sp,
                "duplicate-subgraph",
                format!("The subgraph id `{name}` is already used."),
            );
        }
        let header = p..h.end.max(kw_end);
        let seq = self.f.bump_seq();
        let parent = self.scope_name();
        self.f.subgraphs.push(Subgraph {
            eid: ElementId(0),
            seq,
            name: name.clone(),
            keyword: kw.keyword,
            semantic: kw.semantic,
            explicit_id: explicit,
            title,
            direction: None,
            parent,
            meta: IndexMap::new(),
            classes: Vec::new(),
            spans: SubgraphSpans {
                block: header.clone(),
                header: header.clone(),
                keyword: p..kw_end,
                id: h.id.clone(),
                title: h.title.clone(),
                ..SubgraphSpans::default()
            },
        });
        self.scope.push(self.f.subgraphs.len() - 1);
        if let Some(i) = &h.id {
            self.add_mention(
                &name,
                i.clone(),
                Some(header.clone()),
                MentionRole::SubgraphHeader,
            );
        }
        self.b.start_node(nk::SUBGRAPH);
        self.tok(TokKind::Word, kw_end);
        if let Some(i) = &h.id {
            self.ws_to(i.start);
            self.tok(TokKind::Word, i.end);
        }
        if let Some(t) = &h.title {
            let kind = if s[t.clone()].starts_with('"') {
                TokKind::Str
            } else {
                TokKind::Word
            };
            if h.bracket {
                self.ws_to(t.start - 1);
                self.tok(TokKind::Punct, t.start);
                self.tok(kind, t.end);
                self.tok(TokKind::Punct, t.end + 1);
            } else {
                self.ws_to(t.start);
                self.tok(kind, t.end);
            }
        }
        let q = skip_ws(s, h.end.max(self.pos()));
        let semi = self.byte(q) == Some(b';');
        if semi {
            self.ws_to(q);
            self.tok(TokKind::Punct, q + 1);
        }
        semi
    }

    /// The `end` keyword.
    pub(super) fn end_kw(&mut self, p: usize) -> bool {
        if self.overflow > 0 {
            self.overflow -= 1;
            self.keep_verbatim(p, p + 3);
            return false;
        }
        let Some(i) = self.scope.pop() else {
            self.error_stmt(
                p,
                p + 3,
                p,
                "unmatched-end",
                "`end` without a matching `subgraph`.",
            );
            return false;
        };
        self.tok(TokKind::Whitespace, p);
        self.tok(TokKind::Word, p + 3);
        let sg = &mut self.f.subgraphs[i];
        sg.spans.end = Some(p..p + 3);
        sg.spans.block = sg.spans.block.start..p + 3;
        self.end_stmt(p + 3)
    }

    pub(super) fn direction_stmt(&mut self, p: usize) -> bool {
        let s = self.src;
        let vs = skip_ws(s, p + "direction".len());
        let mut ve = vs;
        while let Some(c) = s[ve..].chars().next() {
            if c.is_whitespace() || c == ';' || s[ve..].starts_with("%%") {
                break;
            }
            ve += c.len_utf8();
        }
        let Some(d) = Direction::parse(&s[vs..ve]) else {
            let e = line_end(s, p);
            self.error_stmt(
                p,
                e,
                vs,
                "bad-direction",
                "Expected a direction after `direction`: TB, TD, BT, RL or LR.",
            );
            return false;
        };
        let Some(&i) = self.scope.last() else {
            self.diag(
                Severity::Warning,
                p..ve,
                "direction-outside-subgraph",
                "`direction` only has an effect inside a subgraph.",
            );
            self.keep_verbatim(p, ve);
            return false;
        };
        self.b.start_node(nk::DIRECTION);
        self.tok(TokKind::Word, p + "direction".len());
        self.ws_to(vs);
        self.tok(TokKind::Word, ve);
        let sg = &mut self.f.subgraphs[i];
        if sg.spans.direction.is_none() {
            sg.spans.direction = Some((p..ve, vs..ve));
            sg.direction = Some(d);
        }
        self.end_stmt(ve)
    }

    /// Ids that were written like nodes but are subgraphs or edge ids (`sg@{ view: collapsed }`,
    /// `e1@{ animate: true }`, an edge to a subgraph id that was declared later).
    pub(super) fn reclassify(&mut self) {
        let names: Vec<String> = self.f.subgraphs.iter().map(|s| s.name.clone()).collect();
        for (si, name) in names.iter().enumerate() {
            let plain = self
                .f
                .nodes
                .get(name)
                .is_some_and(|n| n.label.is_none() && matches!(n.spans.shape, ShapeSite::None));
            if !plain {
                continue;
            }
            if let Some(n) = self.f.nodes.shift_remove(name) {
                let sg = &mut self.f.subgraphs[si];
                sg.spans.data.extend(n.spans.data);
                sg.meta.extend(n.meta);
            }
        }
        let edge_keys = self.f.dialect.edge_keys();
        for ei in 0..self.f.edges.len() {
            let Some(name) = self.f.edges[ei].name.clone() else {
                continue;
            };
            let movable = self.f.nodes.get(&name).is_some_and(|n| {
                n.label.is_none()
                    && matches!(n.spans.shape, ShapeSite::None)
                    && !n.spans.data.is_empty()
                    && n.meta.keys().all(|k| edge_keys.contains(&k.as_str()))
            });
            if movable {
                if let Some(n) = self.f.nodes.shift_remove(&name) {
                    let e = &mut self.f.edges[ei];
                    e.spans.data.extend(n.spans.data);
                    e.meta.extend(n.meta);
                }
            }
        }
    }
}
