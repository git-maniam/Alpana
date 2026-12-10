//! Lossless concrete syntax tree shared by every diagram parser (ADR-0005, spec §10.3).
//!
//! A [`Cst`] is the source text, a flat token stream whose concatenation equals the source
//! **exactly**, and an arena of statement [`Node`]s. Nodes refer to token ranges, so the tree
//! never has to be re-printed: an unchanged document is saved from the stored text and is
//! byte-identical by construction. Canvas edits are expressed as [`TextEdit`]s against the token
//! spans (see the `replace_*`, `delete_node` and `insert_line_after_node` helpers).
//!
//! Parsers use [`CstBuilder`]: call [`CstBuilder::token`] for every run of source bytes in order
//! (including whitespace, newlines and comments) and bracket statements with
//! [`CstBuilder::start_node`] / [`CstBuilder::finish_node`].
//!
//! **Leading trivia.** Whitespace, newlines and comments directly before a node (back to the
//! previous sibling, or the parent's first token) form the node's leading trivia. If the trivia
//! run starts in the middle of a line, the rest of that line (a trailing comment and its newline)
//! belongs to the previous statement, so the leading trivia always starts at a line start. Comment
//! blocks therefore move or vanish together with the statement that follows them (spec §6.6).
//!
//! Nothing in this module recurses, so arbitrarily deep trees cannot overflow the stack.

use crate::diag::{Span, TextEdit};
use std::ops::Range;

/// Diagram-specific node kind. Each diagram module defines its own constants; the value has no
/// meaning to this module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeKind(pub u16);

impl NodeKind {
    /// Conventional kind for a run of text a parser could not understand.
    pub const ERROR: NodeKind = NodeKind(u16::MAX);
}

/// Generic token classes every diagram lexer can map onto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokKind {
    /// Spaces and tabs.
    Whitespace,
    /// One line break (`\n` or `\r\n`).
    Newline,
    /// A comment, including its introducer (for example `%% text`), without the newline.
    Comment,
    /// Identifier or keyword.
    Word,
    /// Operator or punctuation.
    Punct,
    /// Quoted string, including its quotes.
    Str,
    /// Numeric literal.
    Number,
    /// Anything else.
    Other,
}

impl TokKind {
    /// True for [`TokKind::Whitespace`], [`TokKind::Newline`] and [`TokKind::Comment`].
    pub fn is_trivia(self) -> bool {
        matches!(
            self,
            TokKind::Whitespace | TokKind::Newline | TokKind::Comment
        )
    }
}

/// One token: a kind and its byte range in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tok {
    /// Token class.
    pub kind: TokKind,
    /// Byte range into [`Cst::text`].
    pub span: Span,
}

/// Index of a [`Node`] in [`Cst::nodes`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u32);

/// A statement or block in the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// Diagram-specific kind.
    pub kind: NodeKind,
    /// Indices into [`Cst::tokens`] of the tokens this node covers (children included).
    pub tokens: Range<usize>,
    /// Index of the first token of the leading trivia; always `<= tokens.start`.
    pub leading_trivia_start: usize,
    /// Enclosing node, `None` for top-level nodes.
    pub parent: Option<NodeId>,
    /// Directly nested nodes, in source order.
    pub children: Vec<NodeId>,
}

/// The lossless tree. Build it with [`CstBuilder`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cst {
    /// The source text. `tokens` concatenated equal it exactly.
    pub text: String,
    /// Contiguous token stream covering the whole text.
    pub tokens: Vec<Tok>,
    /// Node arena, in the order nodes were started (pre-order).
    pub nodes: Vec<Node>,
    /// Top-level nodes in source order.
    pub roots: Vec<NodeId>,
}

impl Cst {
    /// The substring for `span`, or `""` when the range is out of bounds or not on char
    /// boundaries.
    pub fn text_of(&self, span: Span) -> &str {
        self.text.get(span).unwrap_or("")
    }

    /// The text of token `index` (`""` when out of range).
    pub fn tok_text(&self, index: usize) -> &str {
        self.tokens
            .get(index)
            .map_or("", |t| self.text_of(t.span.clone()))
    }

    /// Concatenation of all token texts. Equal to [`Cst::text`] by construction.
    pub fn to_text(&self) -> String {
        let mut out = String::with_capacity(self.text.len());
        for t in &self.tokens {
            out.push_str(self.text_of(t.span.clone()));
        }
        out
    }

    /// The node with this id. Panics on a foreign id, like slice indexing.
    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.0 as usize]
    }

    /// Byte offset where token index `tok` starts (`text.len()` past the end).
    fn tok_start(&self, tok: usize) -> usize {
        self.tokens
            .get(tok)
            .map_or(self.text.len(), |t| t.span.start)
    }

    /// Byte range of the node without its leading trivia. Empty (at the right position) when the
    /// node has no tokens.
    pub fn node_span(&self, id: NodeId) -> Span {
        let n = self.node(id);
        if n.tokens.is_empty() {
            let at = self.tok_start(n.tokens.start);
            return at..at;
        }
        self.tokens[n.tokens.start].span.start..self.tokens[n.tokens.end - 1].span.end
    }

    /// Byte range of the node including its leading trivia.
    pub fn node_span_with_trivia(&self, id: NodeId) -> Span {
        let n = self.node(id);
        let s = self.node_span(id);
        self.tok_start(n.leading_trivia_start).min(s.start)..s.end
    }

    /// The leading trivia tokens (whitespace, newlines, comments) of the node.
    pub fn leading_trivia(&self, id: NodeId) -> &[Tok] {
        let n = self.node(id);
        &self.tokens[n.leading_trivia_start.min(n.tokens.start)..n.tokens.start]
    }

    /// The tokens the node covers.
    pub fn node_tokens(&self, id: NodeId) -> &[Tok] {
        &self.tokens[self.node(id).tokens.clone()]
    }

    /// Source text of the node (no leading trivia).
    pub fn node_text(&self, id: NodeId) -> &str {
        self.text_of(self.node_span(id))
    }

    /// The enclosing node.
    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.node(id).parent
    }

    /// Directly nested nodes.
    pub fn children(&self, id: NodeId) -> &[NodeId] {
        &self.node(id).children
    }

    /// Siblings of `id` (the children of its parent, or the roots), including `id` itself.
    pub fn siblings(&self, id: NodeId) -> &[NodeId] {
        match self.node(id).parent {
            Some(p) => &self.node(p).children,
            None => &self.roots,
        }
    }

    /// The sibling after `id`.
    pub fn next_sibling(&self, id: NodeId) -> Option<NodeId> {
        let sib = self.siblings(id);
        let i = sib.iter().position(|&s| s == id)?;
        sib.get(i + 1).copied()
    }

    /// The sibling before `id`.
    pub fn prev_sibling(&self, id: NodeId) -> Option<NodeId> {
        let sib = self.siblings(id);
        let i = sib.iter().position(|&s| s == id)?;
        i.checked_sub(1).map(|j| sib[j])
    }

    /// `id`'s ancestors, nearest first.
    pub fn ancestors(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut cur = self.node(id).parent;
        while let Some(p) = cur {
            out.push(p);
            cur = self.node(p).parent;
        }
        out
    }

    /// All nodes below `id` in pre-order (not including `id`).
    pub fn descendants(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut stack: Vec<NodeId> = self.node(id).children.iter().rev().copied().collect();
        while let Some(n) = stack.pop() {
            out.push(n);
            stack.extend(self.node(n).children.iter().rev().copied());
        }
        out
    }

    /// The deepest node whose [`node_span`](Cst::node_span) contains `offset`.
    pub fn node_at_offset(&self, offset: usize) -> Option<NodeId> {
        let mut cur: Option<NodeId> = None;
        let mut level: &[NodeId] = &self.roots;
        loop {
            let hit = level.iter().copied().find(|&n| {
                let s = self.node_span(n);
                s.start <= offset && offset < s.end
            });
            match hit {
                Some(n) => {
                    cur = Some(n);
                    level = &self.node(n).children;
                }
                None => return cur,
            }
        }
    }

    /// Line terminator the document uses: `"\r\n"` if the first line break is CRLF, else `"\n"`.
    pub fn eol(&self) -> &'static str {
        match self.text.find('\n') {
            Some(i) if i > 0 && self.text.as_bytes()[i - 1] == b'\r' => "\r\n",
            _ => "\n",
        }
    }

    /// The whitespace between the start of the node's line and its first token.
    pub fn indent_of(&self, id: NodeId) -> &str {
        let start = self.node_span(id).start;
        let line_start = self.text[..start].rfind('\n').map_or(0, |i| i + 1);
        let prefix = &self.text[line_start..start];
        let ws = prefix.len() - prefix.trim_start_matches([' ', '\t']).len();
        &prefix[..ws]
    }

    /// Check the structural invariants (contiguous tokens covering the text, nodes nested and
    /// ordered, leading trivia before the node). Returns a description of the first violation.
    pub fn verify(&self) -> Result<(), String> {
        let mut pos = 0;
        for (i, t) in self.tokens.iter().enumerate() {
            if t.span.start != pos || t.span.end <= t.span.start {
                return Err(format!("token {i} is not contiguous at byte {pos}"));
            }
            if self.text.get(t.span.clone()).is_none() {
                return Err(format!("token {i} splits a UTF-8 character"));
            }
            pos = t.span.end;
        }
        if pos != self.text.len() {
            return Err(format!(
                "tokens end at {pos}, text has {} bytes",
                self.text.len()
            ));
        }
        for (i, n) in self.nodes.iter().enumerate() {
            let ok = n.tokens.start <= n.tokens.end
                && n.tokens.end <= self.tokens.len()
                && n.leading_trivia_start <= n.tokens.start;
            if !ok {
                return Err(format!("node {i} has an invalid token range"));
            }
            let mut last_end = n.tokens.start;
            for &c in &n.children {
                let cn = self.nodes.get(c.0 as usize).ok_or("dangling child")?;
                if cn.parent != Some(NodeId(i as u32)) {
                    return Err(format!("node {} has the wrong parent", c.0));
                }
                if cn.tokens.start < last_end || cn.tokens.end > n.tokens.end {
                    return Err(format!("child {} escapes or overlaps in node {i}", c.0));
                }
                last_end = cn.tokens.end;
            }
        }
        Ok(())
    }

    // ---- edit helpers -------------------------------------------------------------------

    /// Replace the node's own text (leading trivia stays).
    pub fn replace_node_text(&self, id: NodeId, new_text: impl Into<String>) -> TextEdit {
        TextEdit {
            range: self.node_span(id),
            new_text: new_text.into(),
        }
    }

    /// Replace one token's text (a label, a shape, an operator).
    pub fn replace_token_text(&self, token: usize, new_text: impl Into<String>) -> TextEdit {
        let at = self.tok_start(token);
        let range = self.tokens.get(token).map_or(at..at, |t| t.span.clone());
        TextEdit {
            range,
            new_text: new_text.into(),
        }
    }

    /// Replace the tokens in `tokens` (a half-open range of token indices) with `new_text`.
    pub fn replace_token_range(
        &self,
        tokens: Range<usize>,
        new_text: impl Into<String>,
    ) -> TextEdit {
        let start = self.tok_start(tokens.start);
        let end = if tokens.end > tokens.start {
            self.tok_start(tokens.end)
        } else {
            start
        };
        TextEdit {
            range: start..end,
            new_text: new_text.into(),
        }
    }

    /// Delete the node together with its leading trivia (its comment block). When the node owns
    /// its lines (starts at a line start and ends at a line end) the trailing line break goes too,
    /// so no blank line is left behind.
    pub fn delete_node(&self, id: NodeId) -> TextEdit {
        let n = self.node(id);
        let span = self.node_span_with_trivia(id);
        let mut end = span.end;
        let starts_line = span.start == 0 || self.text.as_bytes()[span.start - 1] == b'\n';
        if starts_line {
            let mut i = n.tokens.end;
            while let Some(t) = self.tokens.get(i) {
                match t.kind {
                    TokKind::Whitespace | TokKind::Comment => i += 1,
                    TokKind::Newline => {
                        end = t.span.end;
                        break;
                    }
                    _ => break,
                }
            }
            if i >= self.tokens.len() && end == span.end {
                // Last line without a line break: take the trailing blanks/comment.
                end = self.text.len();
            }
        }
        TextEdit {
            range: span.start..end,
            new_text: String::new(),
        }
    }

    /// Insert `line` (no line break, include the indentation you want) as a new line after the
    /// line that contains the end of the node. Uses the document's line terminator.
    pub fn insert_line_after_node(&self, id: NodeId, line: &str) -> TextEdit {
        let end = self.node_span(id).end;
        let eol = self.eol();
        match self.text[end..].find('\n') {
            Some(i) => {
                let at = end + i + 1;
                TextEdit {
                    range: at..at,
                    new_text: format!("{line}{eol}"),
                }
            }
            None => {
                let at = self.text.len();
                TextEdit {
                    range: at..at,
                    new_text: format!("{eol}{line}"),
                }
            }
        }
    }
}

/// Incremental constructor for a [`Cst`].
///
/// Tokens must be reported in source order and cover the whole text; `finish` appends any
/// unreported tail as one [`TokKind::Other`] token so the stream is always lossless.
#[derive(Debug)]
pub struct CstBuilder {
    text: String,
    pos: usize,
    tokens: Vec<Tok>,
    nodes: Vec<Node>,
    open: Vec<NodeId>,
    roots: Vec<NodeId>,
}

impl CstBuilder {
    /// Start building over `text`.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            pos: 0,
            tokens: Vec::new(),
            nodes: Vec::new(),
            open: Vec::new(),
            roots: Vec::new(),
        }
    }

    /// Byte offset of the next token (how much of the text has been tokenised).
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// The not yet tokenised remainder.
    pub fn rest(&self) -> &str {
        &self.text[self.pos..]
    }

    /// Append a token of `len` bytes. A zero length adds nothing. A length that would split a
    /// UTF-8 character is rounded up to the next boundary and one past the end is clamped, so the
    /// builder can never produce an invalid or lossy stream.
    pub fn token(&mut self, kind: TokKind, len: usize) {
        let mut end = self.pos.saturating_add(len).min(self.text.len());
        while !self.text.is_char_boundary(end) {
            end += 1;
        }
        if end == self.pos {
            return;
        }
        self.tokens.push(Tok {
            kind,
            span: self.pos..end,
        });
        self.pos = end;
    }

    /// Open a node whose first token is the next one reported.
    pub fn start_node(&mut self, kind: NodeKind) -> NodeId {
        let id = NodeId(self.nodes.len() as u32);
        let parent = self.open.last().copied();
        let start = self.tokens.len();
        let lower = {
            let siblings: &[NodeId] = match parent {
                Some(p) => &self.nodes[p.0 as usize].children,
                None => &self.roots,
            };
            match (siblings.last(), parent) {
                (Some(&s), _) => self.nodes[s.0 as usize].tokens.end,
                (None, Some(p)) => self.nodes[p.0 as usize].tokens.start,
                (None, None) => 0,
            }
        };
        let leading = self.leading_start(lower, start);
        self.nodes.push(Node {
            kind,
            tokens: start..start,
            leading_trivia_start: leading,
            parent,
            children: Vec::new(),
        });
        match parent {
            Some(p) => self.nodes[p.0 as usize].children.push(id),
            None => self.roots.push(id),
        }
        self.open.push(id);
        id
    }

    /// Where the leading trivia of a node starting at token `start` begins.
    fn leading_start(&self, lower: usize, start: usize) -> usize {
        let mut r = start;
        while r > lower && self.tokens[r - 1].kind.is_trivia() {
            r -= 1;
        }
        let mid_line = r > 0 && self.tokens[r - 1].kind != TokKind::Newline;
        if mid_line {
            match self.tokens[r..start]
                .iter()
                .position(|t| t.kind == TokKind::Newline)
            {
                Some(i) => r + i + 1,
                None => start,
            }
        } else {
            r
        }
    }

    /// Close the innermost open node. Extra calls are ignored.
    pub fn finish_node(&mut self) {
        if let Some(id) = self.open.pop() {
            self.nodes[id.0 as usize].tokens.end = self.tokens.len();
        }
    }

    /// Close every open node, cover any untokenised tail, and return the tree.
    pub fn finish(mut self) -> Cst {
        while !self.open.is_empty() {
            self.finish_node();
        }
        let rest = self.text.len() - self.pos;
        if rest > 0 {
            self.token(TokKind::Other, rest);
        }
        let cst = Cst {
            text: self.text,
            tokens: self.tokens,
            nodes: self.nodes,
            roots: self.roots,
        };
        debug_assert!(cst.verify().is_ok(), "{:?}", cst.verify());
        debug_assert_eq!(cst.to_text(), cst.text);
        cst
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const STMT: NodeKind = NodeKind(1);
    const BLOCK: NodeKind = NodeKind(2);

    /// `flowchart` style fixture:
    /// ```text
    /// graph TD
    ///     %% first
    ///     A --> B
    ///     subgraph S
    ///         %% inner
    ///         C --> D
    ///     end
    /// ```
    fn sample() -> (Cst, Vec<NodeId>) {
        let src = "graph TD\n    %% first\n    A --> B\n    subgraph S\n        %% inner\n        C --> D\n    end\n";
        let mut b = CstBuilder::new(src);
        let mut ids = Vec::new();
        let lines: Vec<&str> = src.split_inclusive('\n').collect();
        // header
        ids.push(b.start_node(STMT));
        b.token(TokKind::Word, 5);
        b.token(TokKind::Whitespace, 1);
        b.token(TokKind::Word, 2);
        b.finish_node();
        b.token(TokKind::Newline, 1);
        // comment line
        b.token(TokKind::Whitespace, 4);
        b.token(TokKind::Comment, "%% first".len());
        b.token(TokKind::Newline, 1);
        // A --> B
        b.token(TokKind::Whitespace, 4);
        ids.push(b.start_node(STMT));
        b.token(TokKind::Word, 1);
        b.token(TokKind::Whitespace, 1);
        b.token(TokKind::Punct, 3);
        b.token(TokKind::Whitespace, 1);
        b.token(TokKind::Word, 1);
        b.finish_node();
        b.token(TokKind::Newline, 1);
        // subgraph
        b.token(TokKind::Whitespace, 4);
        ids.push(b.start_node(BLOCK));
        b.token(TokKind::Word, 8);
        b.token(TokKind::Whitespace, 1);
        b.token(TokKind::Word, 1);
        b.token(TokKind::Newline, 1);
        b.token(TokKind::Whitespace, 8);
        b.token(TokKind::Comment, "%% inner".len());
        b.token(TokKind::Newline, 1);
        b.token(TokKind::Whitespace, 8);
        ids.push(b.start_node(STMT));
        b.token(TokKind::Word, 1);
        b.token(TokKind::Whitespace, 1);
        b.token(TokKind::Punct, 3);
        b.token(TokKind::Whitespace, 1);
        b.token(TokKind::Word, 1);
        b.finish_node();
        b.token(TokKind::Newline, 1);
        b.token(TokKind::Whitespace, 4);
        b.token(TokKind::Word, 3);
        b.finish_node();
        b.token(TokKind::Newline, 1);
        let _ = lines;
        (b.finish(), ids)
    }

    #[test]
    fn builds_lossless_tree() {
        let (cst, ids) = sample();
        assert_eq!(cst.to_text(), cst.text);
        assert!(cst.verify().is_ok());
        assert_eq!(cst.roots, vec![ids[0], ids[1], ids[2]]);
        assert_eq!(cst.children(ids[2]), &[ids[3]]);
        assert_eq!(cst.parent(ids[3]), Some(ids[2]));
        assert_eq!(cst.ancestors(ids[3]), vec![ids[2]]);
        assert_eq!(cst.descendants(ids[2]), vec![ids[3]]);
        assert_eq!(cst.node_text(ids[1]), "A --> B");
        assert_eq!(cst.node_text(ids[3]), "C --> D");
        assert_eq!(cst.next_sibling(ids[1]), Some(ids[2]));
        assert_eq!(cst.prev_sibling(ids[1]), Some(ids[0]));
        assert_eq!(cst.indent_of(ids[3]), "        ");
        let off = cst.text.find("C --> D").unwrap() + 2;
        assert_eq!(cst.node_at_offset(off), Some(ids[3]));
        assert_eq!(
            cst.node_at_offset(cst.text.find("subgraph").unwrap()),
            Some(ids[2])
        );
    }

    #[test]
    fn leading_trivia_starts_at_line_start_and_holds_comment() {
        let (cst, ids) = sample();
        let trivia = cst.leading_trivia(ids[1]);
        let kinds: Vec<TokKind> = trivia.iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            vec![
                TokKind::Whitespace,
                TokKind::Comment,
                TokKind::Newline,
                TokKind::Whitespace
            ]
        );
        // The newline ending the header line is NOT part of the next node's trivia.
        let span = cst.node_span_with_trivia(ids[1]);
        assert_eq!(cst.text_of(span), "    %% first\n    A --> B");
    }

    #[test]
    fn delete_node_takes_comment_block_and_line() {
        let (cst, ids) = sample();
        let e = cst.delete_node(ids[1]);
        let out = crate::diag::apply_edits(&cst.text, &[e]).unwrap();
        assert_eq!(
            out,
            "graph TD\n    subgraph S\n        %% inner\n        C --> D\n    end\n"
        );
        let e = cst.delete_node(ids[3]);
        let out = crate::diag::apply_edits(&cst.text, &[e]).unwrap();
        assert_eq!(
            out,
            "graph TD\n    %% first\n    A --> B\n    subgraph S\n    end\n"
        );
    }

    #[test]
    fn replace_and_insert_helpers() {
        let (cst, ids) = sample();
        let e = cst.replace_node_text(ids[1], "A --- B");
        let out = crate::diag::apply_edits(&cst.text, &[e]).unwrap();
        assert!(out.contains("    %% first\n    A --- B\n"));
        let e = cst.insert_line_after_node(ids[1], "    X --> Y");
        let out = crate::diag::apply_edits(&cst.text, &[e]).unwrap();
        assert!(out.contains("    A --> B\n    X --> Y\n    subgraph S"));
        // Replacing token 0 (the "graph" word).
        let e = cst.replace_token_text(0, "flowchart");
        assert_eq!(
            crate::diag::apply_edits(&cst.text, &[e])
                .unwrap()
                .lines()
                .next(),
            Some("flowchart TD")
        );
    }

    #[test]
    fn insert_after_last_line_without_newline() {
        let mut b = CstBuilder::new("a\r\nb");
        let n0 = b.start_node(STMT);
        b.token(TokKind::Word, 1);
        b.finish_node();
        b.token(TokKind::Newline, 2);
        let n1 = b.start_node(STMT);
        b.token(TokKind::Word, 1);
        b.finish_node();
        let cst = b.finish();
        assert_eq!(cst.eol(), "\r\n");
        let e = cst.insert_line_after_node(n1, "c");
        assert_eq!(
            crate::diag::apply_edits(&cst.text, &[e]).unwrap(),
            "a\r\nb\r\nc"
        );
        let e = cst.insert_line_after_node(n0, "x");
        assert_eq!(
            crate::diag::apply_edits(&cst.text, &[e]).unwrap(),
            "a\r\nx\r\nb"
        );
        let e = cst.delete_node(n1);
        assert_eq!(crate::diag::apply_edits(&cst.text, &[e]).unwrap(), "a\r\n");
    }

    #[test]
    fn builder_never_splits_chars_or_overruns() {
        let mut b = CstBuilder::new("é→x");
        b.token(TokKind::Word, 1); // splits 'é' -> rounded to 2
        b.token(TokKind::Word, 1); // splits '→' -> rounded to 3
        b.token(TokKind::Word, 0);
        b.token(TokKind::Word, 99);
        let cst = b.finish();
        assert_eq!(cst.tokens.len(), 3);
        assert_eq!(cst.to_text(), "é→x");
        assert!(cst.verify().is_ok());
    }

    #[test]
    fn finish_covers_untokenised_tail_and_closes_nodes() {
        let mut b = CstBuilder::new("abc def");
        b.start_node(STMT);
        b.token(TokKind::Word, 3);
        let cst = b.finish();
        assert_eq!(cst.to_text(), "abc def");
        assert_eq!(cst.tokens.last().map(|t| t.kind), Some(TokKind::Other));
        assert_eq!(cst.node(NodeId(0)).tokens, 0..1);
    }

    #[test]
    fn empty_text() {
        let cst = CstBuilder::new("").finish();
        assert_eq!(cst.to_text(), "");
        assert!(cst.tokens.is_empty() && cst.roots.is_empty());
        assert_eq!(cst.node_at_offset(0), None);
    }

    #[derive(Debug, Clone)]
    enum Op {
        Tok(u8, usize),
        Start,
        Finish,
    }

    fn kind_of(i: u8) -> TokKind {
        [
            TokKind::Whitespace,
            TokKind::Newline,
            TokKind::Comment,
            TokKind::Word,
            TokKind::Punct,
            TokKind::Str,
            TokKind::Number,
            TokKind::Other,
        ][(i % 8) as usize]
    }

    proptest! {
        #[test]
        fn arbitrary_tokenisation_is_lossless(
            src in "\\PC{0,200}|[a-z \\n\\r%é→😀]{0,200}",
            ops in proptest::collection::vec(
                prop_oneof![
                    (any::<u8>(), 0usize..9).prop_map(|(k, l)| Op::Tok(k, l)),
                    Just(Op::Start),
                    Just(Op::Finish),
                ],
                0..120,
            ),
        ) {
            let mut b = CstBuilder::new(src.clone());
            for op in ops {
                match op {
                    Op::Tok(k, l) => b.token(kind_of(k), l),
                    Op::Start => { b.start_node(STMT); }
                    Op::Finish => b.finish_node(),
                }
            }
            let cst = b.finish();
            prop_assert_eq!(cst.to_text(), src.clone());
            prop_assert_eq!(&cst.text, &src);
            prop_assert!(cst.verify().is_ok(), "{:?}", cst.verify());
            // Zero edits are the identity; any node can be deleted/replaced without panicking.
            prop_assert_eq!(crate::diag::apply_edits(&src, &[]).unwrap(), src.clone());
            for i in 0..cst.nodes.len() {
                let id = NodeId(i as u32);
                let _ = cst.node_span(id);
                let _ = cst.leading_trivia(id);
                let e = cst.delete_node(id);
                prop_assert!(crate::diag::apply_edits(&src, &[e]).is_some());
                let e = cst.insert_line_after_node(id, "x");
                prop_assert!(crate::diag::apply_edits(&src, &[e]).is_some());
                let _ = cst.descendants(id);
                let _ = cst.indent_of(id);
            }
            for o in 0..src.len().min(40) {
                let _ = cst.node_at_offset(o);
            }
        }
    }
}
