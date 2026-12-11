//! Structural edit plans for Event Modeling: adding, removing, connecting and moving frames and
//! data blocks (the property edits are in [`super::plan`]).
//!
//! A new frame is one line inserted before the frame that follows it on the timeline, or after the
//! last frame; a new data block goes after the last statement; a connection is ` ->> nn` after the
//! entity (or the last `->>`) of the frame that receives it; a removal deletes whole lines and the
//! `->>` and `[[ref]]` tokens that named the removed element; a move cuts a frame's lines and
//! pastes them at the new place. Anything that does not fit these shapes (a statement sharing its
//! line with another) returns `None` and the engine regenerates the body.

use super::model::Other;
use super::plan::{insert, replace, Cx};
use super::serialize::{data_lines, frame_line};
use alp_core::model::EdgeEnd;
use alp_core::ElementId;
use alp_mermaid_common::diag::TextEdit;

impl Cx<'_> {
    pub(super) fn add(&self) -> Option<Vec<TextEdit>> {
        let m = self.m;
        if let Some((idx, nf)) = self
            .after
            .frames
            .iter()
            .enumerate()
            .find(|(_, f)| m.frame_index(f.eid).is_none())
        {
            let line = frame_line(nf);
            if let Some(next) = m.frames.get(idx) {
                if !self.starts_line(next.spans.stmt.start) {
                    return None;
                }
                let at = self.line_start(next.spans.stmt.start);
                let indent = self.indent_at(next.spans.stmt.start);
                return Some(vec![insert(at, format!("{indent}{line}{}", self.eol))]);
            }
            let (anchor, indent) = match m.frames.last() {
                Some(l) => (l.spans.stmt.end, self.indent_at(l.spans.stmt.start)),
                None => {
                    let entities = m
                        .other
                        .iter()
                        .filter(|p| p.kind == Other::Entity)
                        .map(|p| p.span.end)
                        .max();
                    (entities.unwrap_or(m.header_span.end), self.indent_unit())
                }
            };
            return Some(vec![self.insert_lines_after(anchor, &indent, &[line])]);
        }
        let d = self
            .after
            .data
            .iter()
            .find(|d| m.data_index(d.eid).is_none())?;
        let indent = self.indent_unit();
        Some(vec![self.insert_lines_after(
            self.last_statement_end(),
            &indent,
            &data_lines(d),
        )])
    }

    pub(super) fn connect(&self) -> Option<Vec<TextEdit>> {
        let (mf, af) = self
            .m
            .frames
            .iter()
            .zip(&self.after.frames)
            .find(|(m, a)| a.refs.len() == m.refs.len() + 1)?;
        let r = af.refs.last()?;
        Some(vec![insert(mf.arrows_end(), format!(" ->> {}", r.number))])
    }

    pub(super) fn reconnect(
        &self,
        edge: ElementId,
        end: EdgeEnd,
        _to: ElementId,
    ) -> Option<Vec<TextEdit>> {
        let (fi, ri) = self.m.ref_index(edge)?;
        let old = &self.m.frames[fi].refs[ri];
        match end {
            EdgeEnd::From => {
                let new = &self.after.frames.get(fi)?.refs.get(ri)?.number;
                Some(vec![replace(&old.num_span, new.clone())])
            }
            EdgeEnd::To => {
                let ni = self
                    .after
                    .frames
                    .iter()
                    .position(|f| f.refs.iter().any(|r| r.eid == edge))?;
                let target = self.m.frames.get(ni)?;
                (ni != fi).then(|| {
                    vec![
                        self.delete_token(&old.span),
                        insert(target.arrows_end(), format!(" ->> {}", old.number)),
                    ]
                })
            }
        }
    }

    pub(super) fn remove(&self) -> Option<Vec<TextEdit>> {
        let (m, after) = (self.m, self.after);
        let mut edits = Vec::new();
        for f in m.frames.iter().filter(|f| self.after_frame(f.eid).is_none()) {
            edits.push(replace(&self.whole_lines(&f.spans.stmt)?, ""));
        }
        for d in m
            .data
            .iter()
            .filter(|d| !after.data.iter().any(|a| a.eid == d.eid))
        {
            edits.push(replace(&self.whole_lines(&d.spans.stmt)?, ""));
        }
        for f in &m.frames {
            let Some(a) = self.after_frame(f.eid) else {
                continue;
            };
            for r in f.refs.iter().filter(|r| !a.refs.iter().any(|q| q.eid == r.eid)) {
                edits.push(self.delete_token(&r.span));
            }
            if let (Some(d), None) = (&f.data_ref, &a.data_ref) {
                edits.push(self.delete_token(&d.span));
            }
        }
        Some(edits)
    }

    pub(super) fn reorder(&self, id: ElementId) -> Option<Vec<TextEdit>> {
        let (m, after) = (self.m, self.after);
        let i = m.frame_index(id)?;
        let j = after.frames.iter().position(|f| f.eid == id)?;
        if i == j {
            return None;
        }
        let lines = self.whole_lines(&m.frames[i].spans.stmt)?;
        let moved = self.text.get(lines.clone())?;
        if !moved.ends_with('\n') {
            return None;
        }
        let at = if let Some(next) = after.frames.get(j + 1) {
            let next = &m.frames[m.frame_index(next.eid)?];
            if !self.starts_line(next.spans.stmt.start) {
                return None;
            }
            self.line_start(next.spans.stmt.start)
        } else {
            let prev = &m.frames[m.frame_index(after.frames.get(j.checked_sub(1)?)?.eid)?];
            let le = self.line_end(prev.spans.stmt.end);
            if le >= self.text.len() {
                return None;
            }
            le + if self.text[le..].starts_with("\r\n") { 2 } else { 1 }
        };
        Some(vec![replace(&lines, ""), insert(at, moved.to_owned())])
    }
}
