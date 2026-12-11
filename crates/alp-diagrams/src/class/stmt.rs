//! The statements of the Class parser that are not declarations: relations, `X : member`,
//! annotations, styling and interactions.

use super::lex::{annotation_text, scan_card, scan_generic, scan_id, scan_op};
use super::model::{
    ClassDef, CssClass, Interaction, Relation, RelSpans, Src, SrcKind, StyleDecl,
};
use super::parser::{fail, nk, Res, P};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::scan::Scanner;
use alp_mermaid_common::styling::{parse_style_statement, StyleKind};

impl<'a> P<'a> {
    /// `A <|-- B : label`, `A "1" --> "*" B`, or `A : member`.
    pub(super) fn relation_or_member(&mut self, sp: Span, mut sc: Scanner<'a>) -> Res {
        let bad = |at: usize| {
            fail(
                at..sp.end,
                "bad-statement",
                "Expected a relation such as `A <|-- B`, a member such as `A : +x`, or a keyword.",
            )
        };
        let (from, from_span) = scan_id(&mut sc).ok_or_else(|| bad(sc.pos()))?;
        let generic_from = scan_generic(&mut sc);
        let from_end = sc.pos();
        sc.skip_spaces();
        if sc.rest().starts_with(':') && !sc.rest().starts_with(":::") {
            return self.member_stmt(sp, sc, from, from_span);
        }
        let card_from = scan_card(&mut sc);
        sc.skip_spaces();
        let (left, line, right, op) = scan_op(&mut sc).ok_or_else(|| bad(sc.pos()))?;
        sc.skip_spaces();
        let card_to = scan_card(&mut sc);
        sc.skip_spaces();
        let (to, to_span) = scan_id(&mut sc).ok_or_else(|| {
            fail(sc.pos()..sp.end, "bad-relation", "Expected the class this relation points to.")
        })?;
        let generic_to = scan_generic(&mut sc);
        sc.skip_spaces();
        let mut colon = None;
        let mut label = None;
        if sc.rest().starts_with(':') {
            colon = sc.eat(":");
            let rest = sc.rest();
            let text = rest.trim();
            let start = sc.pos() + rest.len() - rest.trim_start().len();
            if text.is_empty() || text.contains(':') {
                return Err(fail(
                    sc.pos()..sp.end,
                    "bad-label",
                    "A relation label is text after one `:`, and cannot contain another colon.",
                ));
            }
            label = Some((text.to_owned(), start..start + text.len()));
            sc.until(|_| false);
        }
        self.end_of(&mut sc, &sp)?;

        let a = self.ensure_class(&from);
        let b = self.ensure_class(&to);
        for (i, g) in [(a, generic_from), (b, generic_to)] {
            if let Some((g, _)) = g {
                let c = &mut self.m.classes[i];
                c.generic = c.generic.take().or(Some(g));
            }
        }
        let seq = self.bump();
        self.m.relations.push(Relation {
            eid: alp_core::ElementId(0),
            from: from.clone(),
            to: to.clone(),
            left,
            line,
            right,
            card_from: card_from.as_ref().map(|(c, _)| c.clone()),
            card_to: card_to.as_ref().map(|(c, _)| c.clone()),
            label: label.as_ref().map(|(l, _)| l.clone()),
            seq,
            sp: RelSpans {
                stmt: sp.clone(),
                op,
                from: from_span.clone(),
                from_end,
                to: to_span.clone(),
                card_from: card_from.map(|(_, s)| s),
                card_to: card_to.map(|(_, s)| s),
                colon,
                label: label.map(|(_, s)| s),
            },
        });
        self.mention(&from, from_span, false);
        self.mention(&to, to_span, false);
        self.node(nk::STMT, sp.end);
        Ok(())
    }

    /// `A : +int age` (the scanner is at the colon).
    fn member_stmt(&mut self, sp: Span, mut sc: Scanner<'a>, id: String, id_span: Span) -> Res {
        sc.eat(":");
        let rest = sc.rest();
        let text = rest.trim();
        let start = sc.pos() + rest.len() - rest.trim_start().len();
        if text.is_empty() || text.contains(':') {
            return Err(fail(
                sc.pos()..sp.end,
                "bad-member",
                "A member after `A :` cannot be empty or contain another colon; use a class block.",
            ));
        }
        let span = start..start + text.len();
        let idx = self.ensure_class(&id);
        let src = Src { stmt: sp.clone(), text: span, kind: SrcKind::Colon };
        let c = &mut self.m.classes[idx];
        match annotation_text(text) {
            Some(a) => {
                c.annotations.push(a.to_owned());
                c.sp.ann.push(src);
            }
            None => {
                c.members.push(text.to_owned());
                c.sp.mem.push(src);
            }
        }
        self.mention(&id, id_span, false);
        self.node(nk::STMT, sp.end);
        Ok(())
    }

    /// `<<interface>> Shape`.
    pub(super) fn annotation_stmt(&mut self, sp: Span, mut sc: Scanner<'a>) -> Res {
        let (start, rest) = (sc.pos(), sc.rest());
        let close = rest.find(">>").ok_or_else(|| {
            fail(start..sp.end, "bad-annotation", "This annotation has no closing `>>`.")
        })?;
        let text = rest[2..close].trim().to_owned();
        sc.eat(&rest[..close + 2]);
        sc.skip_spaces();
        let (id, id_span) = scan_id(&mut sc).ok_or_else(|| {
            fail(sc.pos()..sp.end, "bad-annotation", "Expected the class name after the annotation.")
        })?;
        self.end_of(&mut sc, &sp)?;
        let idx = self.ensure_class(&id);
        let c = &mut self.m.classes[idx];
        c.annotations.push(text);
        c.sp.ann.push(Src { stmt: sp.clone(), text: start..start + close + 2, kind: SrcKind::Standalone });
        self.mention(&id, id_span, false);
        self.node(nk::STMT, sp.end);
        Ok(())
    }

    /// `classDef`, `cssClass` and `style`.
    pub(super) fn style_stmt(&mut self, sp: Span) -> Res {
        let text = &self.src[sp.clone()];
        let Some(parsed) = parse_style_statement(text, sp.start) else {
            return Err(fail(sp, "bad-statement", "Unknown statement."));
        };
        let st = parsed.map_err(|d| fail(d.span, d.code, d.message))?;
        let stmt = st.span.clone();
        match st.kind {
            StyleKind::ClassDef => self.m.class_defs.push(ClassDef {
                names: st.names.iter().map(|n| n.text.clone()).collect(),
                css: st.value.text.clone(),
                stmt,
            }),
            StyleKind::CssClass => {
                for n in &st.names {
                    self.mention(&n.text, n.span.clone(), true);
                }
                self.m.css_classes.push(CssClass {
                    targets: st.names.iter().map(|n| n.text.clone()).collect(),
                    class: st.value.text.clone(),
                    stmt,
                });
            }
            StyleKind::Style => {
                let target = st.names.first().map(|n| n.text.clone()).unwrap_or_default();
                if let Some(n) = st.names.first() {
                    self.mention(&n.text, n.span.clone(), false);
                }
                self.m.styles.push(StyleDecl { target, css: st.value.text.clone(), stmt });
            }
            StyleKind::Class => return Err(fail(sp, "bad-class", "Expected a class name.")),
        }
        self.node(nk::STMT, sp.end);
        Ok(())
    }

    /// `link`, `callback` and `click`: recorded, never executed.
    pub(super) fn interaction_stmt(&mut self, sp: Span, keyword: &str) -> Res {
        let mut sc = self.scanner(&sp, sp.start + keyword.len());
        let bad = |at: usize, why: &str| fail(at..sp.end, "bad-interaction", why.to_owned());
        if sc.skip_spaces().is_empty() {
            return Err(bad(sc.pos(), "Expected a class name."));
        }
        let (id, id_span) = scan_id(&mut sc).ok_or_else(|| bad(sc.pos(), "Expected a class name."))?;
        sc.skip_spaces();
        let rest = sc.rest().trim_end();
        let ok = match keyword {
            "click" => {
                let href = rest
                    .strip_prefix("href")
                    .is_some_and(|r| r.trim_start().starts_with('"') && r.starts_with(char::is_whitespace));
                let call = rest.strip_prefix("call").is_some_and(|r| {
                    r.starts_with(char::is_whitespace) && r.contains('(') && r.contains(')')
                });
                href || call
            }
            _ => rest.starts_with('"'),
        };
        if !ok {
            let why = match keyword {
                "click" => "Expected `click A href \"url\"` or `click A call fn()`.",
                _ => "Expected a quoted string after the class name.",
            };
            return Err(bad(sc.pos(), why));
        }
        self.m.interactions.push(Interaction {
            keyword: keyword.to_owned(),
            target: id.clone(),
            rest: rest.to_owned(),
            stmt: sp.clone(),
        });
        self.mention(&id, id_span, false);
        self.node(nk::STMT, sp.end);
        Ok(())
    }
}
