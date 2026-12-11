//! The statements of Event Modeling other than frames: `data` blocks, and `note`, `entity` and
//! `gwt` (kept verbatim; the renderer ignores them).
//!
//! A block is `{`, blanks, a line break, any lines, and a line that starts with `}` followed by a
//! blank or the end of the input (Mermaid's `EM_DATA_BLOCK`). An indented `}` does not close it.

use super::model::{nk, DataBlock, DataSpans, Other};
use super::parser::P;
use super::syntax::{is_entity, is_frame_number, is_name, FrameType};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::{Diagnostic, Severity};

fn bad(span: Span, code: &'static str, msg: &str) -> Diagnostic {
    Diagnostic::new(Severity::Error, span, code, msg)
}

/// A scanned block.
struct Block {
    /// The body without the line break before the `}`; empty at the `}` for no body.
    body: Span,
    /// The offset just after the closing `}`.
    end: usize,
}

impl P<'_> {
    /// The block whose `{` is at the cursor.
    fn block(&mut self, start: usize) -> Result<Block, ()> {
        let open = self.pos;
        if !self.rest().starts_with('{') || !self.opens_block(open) {
            let d = bad(
                self.at(open..open),
                "bad-data-block",
                "A data block is `{` alone on its line, the data, and a `}` at the start of a line.",
            );
            self.fail(start, d);
            return Err(());
        }
        let nl = self.rest().find('\n').unwrap_or(self.rest().len());
        let content = (open + nl + 1).min(self.src.len());
        let found = if content >= self.no_close_after {
            None
        } else {
            self.find_close(content)
        };
        let Some(close) = found else {
            self.no_close_after = self.no_close_after.min(content);
            let d = bad(
                self.at(open..open + 1),
                "unterminated-data",
                "This block has no closing `}` at the start of a line.",
            );
            self.fail(start, d);
            return Err(());
        };
        let body_end = if close == content {
            content
        } else if self.src[..close].ends_with("\r\n") {
            close - 2
        } else {
            close - 1
        };
        Ok(Block {
            body: content..body_end.max(content),
            end: close + 1,
        })
    }

    /// The start of the first line from `from` that holds the closing `}`.
    fn find_close(&self, from: usize) -> Option<usize> {
        let b = self.src.as_bytes();
        let mut p = from;
        while p < b.len() {
            if b[p] == b'}' && b.get(p + 1).is_none_or(|c| matches!(c, b' ' | b'\t' | b'\r' | b'\n')) {
                return Some(p);
            }
            p += self.src[p..].find('\n')? + 1;
        }
        None
    }

    /// `data Name [`type`] { … }`.
    pub(super) fn data_stmt(&mut self, start: usize) {
        self.take_word();
        self.skip_trivia();
        let name = self.take_word();
        if !is_name(self.text(&name)) {
            let d = bad(
                self.at(name.start..name.end),
                "bad-data-name",
                "A data name is letters, digits and `_`, and not a keyword.",
            );
            return self.fail(start, d);
        }
        self.skip_trivia();
        let Ok(ty) = self.backtick_type(start) else {
            return;
        };
        self.skip_trivia();
        let Ok(block) = self.block(start) else {
            return;
        };
        self.pos = block.end;
        let id = self.m.fresh_eid();
        let body = self.src[block.body.clone()].replace("\r\n", "\n");
        self.m.data.push(DataBlock {
            eid: id,
            name: self.text(&name).to_owned(),
            ty: ty.as_ref().map(|t| t.1.clone()),
            body,
            spans: DataSpans {
                stmt: start..block.end,
                name,
                ty: ty.map(|t| t.0),
                body: block.body,
            },
        });
        self.leaf(nk::DATA, start, block.end);
    }

    /// `note nn [`type`] { … }`, kept verbatim.
    pub(super) fn note_stmt(&mut self, start: usize) {
        self.take_word();
        self.skip_trivia();
        let n = self.take_digits();
        if !is_frame_number(self.text(&n)) {
            let d = bad(
                self.at(n.start..n.end),
                "bad-frame-number",
                "A note names a frame by its number: one to three digits.",
            );
            return self.fail(start, d);
        }
        self.skip_trivia();
        let Ok(_) = self.backtick_type(start) else {
            return;
        };
        self.skip_trivia();
        let Ok(block) = self.block(start) else {
            return;
        };
        self.pos = block.end;
        let number = self.text(&n).to_owned();
        self.verbatim(Other::Note, start, block.end, Some((number, n)));
    }

    /// `entity Name`, kept verbatim.
    pub(super) fn entity_stmt(&mut self, start: usize) {
        self.take_word();
        self.skip_trivia();
        let from = self.pos;
        let first = self.take_word();
        let mut end = first.end;
        while self.rest().starts_with('.') {
            self.pos += 1;
            end = self.take_word().end;
        }
        if !is_entity(&self.src[from..end]) {
            let d = bad(
                self.at(from..end.max(from)),
                "bad-entity",
                "An entity is a name of letters, digits and `_` (not a keyword), optionally `Namespace.Name`.",
            );
            return self.fail(start, d);
        }
        self.pos = end;
        self.verbatim(Other::Entity, start, end, None);
    }

    /// `gwt nn given … [when …] then …`, kept verbatim (its lines are joined by a blank).
    pub(super) fn gwt_stmt(&mut self, start: usize) {
        self.take_word();
        self.skip_trivia();
        let n = self.take_digits();
        if !is_frame_number(self.text(&n)) {
            let d = bad(
                self.at(n.start..n.end),
                "bad-frame-number",
                "A `gwt` names a frame by its number: one to three digits.",
            );
            return self.fail(start, d);
        }
        let mut end = n.end;
        let mut parts: Vec<String> = vec!["gwt".to_owned(), self.text(&n).to_owned()];
        for (word, optional) in [("given", false), ("when", true), ("then", false)] {
            let save = self.pos;
            self.skip_trivia();
            let w = self.take_word();
            if self.text(&w) != word {
                if optional {
                    self.pos = save;
                    continue;
                }
                let d = bad(self.at(w.start..w.end), "bad-gwt", "Expected `given`, `when` and `then` clauses.");
                return self.fail(start, d);
            }
            parts.push(word.to_owned());
            end = w.end;
            let mut count = 0;
            loop {
                let save = self.pos;
                self.skip_trivia();
                let t = self.take_word();
                let Some(_) = FrameType::parse(self.text(&t)) else {
                    self.pos = save;
                    break;
                };
                self.skip_trivia();
                let e = self.take_word();
                if !is_name(self.text(&e)) {
                    let d = bad(self.at(e.start..e.end), "bad-gwt", "Expected the name of an entity after the type.");
                    return self.fail(start, d);
                }
                parts.push(self.text(&t).to_owned());
                parts.push(self.text(&e).to_owned());
                end = e.end;
                count += 1;
            }
            if count == 0 {
                let d = bad(self.at(end..end), "bad-gwt", "Expected at least one `type Entity` after the keyword.");
                return self.fail(start, d);
            }
        }
        self.pos = end;
        let number = self.text(&n).to_owned();
        self.verbatim(Other::Gwt, start, end, Some((number, n)));
        if let Some(p) = self.m.other.last_mut() {
            p.lines = vec![parts.join(" ")];
        }
    }
}
