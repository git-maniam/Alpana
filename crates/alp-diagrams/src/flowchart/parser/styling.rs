//! `classDef`, `class`, `style`, `linkStyle`, `click`, `accTitle` and `accDescr`.
//!
//! Every statement is scanned before anything is recorded; on failure the line becomes an
//! `ERROR` node (kept verbatim). `click` targets are only recorded, never executed.

use super::super::lexer::{id_end, line_end, scan_string, skip_ws};
use super::super::model::{
    nk, Acc, ClassAssign, ClassDef, Click, ClickAction, LinkStyle, LinkTarget, MentionRole,
    StyleStmt, MAX_NAME_LEN,
};
use super::Parser;
use alp_mermaid_common::cst::TokKind;
use alp_mermaid_common::diag::Span;

impl Parser<'_> {
    fn fail(&mut self, p: usize, at: usize, code: &'static str, msg: String) -> bool {
        let e = line_end(self.src, p);
        self.error_stmt(p, e, at, code, msg);
        false
    }

    /// Whitespace, commas, quoted strings and words between `from` and `to` as tokens.
    fn emit_list(&mut self, from: usize, to: usize) {
        let s = self.src;
        let mut i = from.max(self.pos());
        while i < to {
            let c = s[i..].chars().next().unwrap_or(' ');
            let mut j = i;
            if c.is_whitespace() {
                while j < to && s[j..].chars().next().is_some_and(char::is_whitespace) {
                    j += s[j..].chars().next().map_or(1, char::len_utf8);
                }
                self.ws_to(j);
            } else if c == ',' {
                self.tok(TokKind::Punct, i + 1);
            } else if c == '"' {
                j = scan_string(s, i).map_or(to, |e| e.min(to));
                self.tok(TokKind::Str, j);
            } else {
                while j < to {
                    let d = s[j..].chars().next().unwrap_or(' ');
                    if d.is_whitespace() || d == ',' || d == '"' {
                        break;
                    }
                    j += d.len_utf8();
                }
                self.tok(TokKind::Word, j);
            }
            i = self.pos().max(i + 1);
        }
    }

    /// Comma-separated ids in `s[from..to]` as `(name, span)`.
    fn id_list(&self, from: usize, to: usize) -> Result<Vec<(String, Span)>, (usize, String)> {
        let s = self.src;
        let mut out = Vec::new();
        let mut i = from;
        while i <= to {
            let seg_end = s[i..to].find(',').map_or(to, |k| i + k);
            let a = skip_ws(s, i).min(seg_end);
            let mut b = seg_end;
            while b > a && s.as_bytes()[b - 1].is_ascii_whitespace() {
                b -= 1;
            }
            if a == b || id_end(s, a) != b || b - a > MAX_NAME_LEN {
                return Err((a, "Expected an id here.".into()));
            }
            out.push((s[a..b].to_string(), a..b));
            if seg_end >= to {
                break;
            }
            i = seg_end + 1;
        }
        Ok(out)
    }

    pub(super) fn classdef_stmt(&mut self, p: usize) -> bool {
        let s = self.src;
        let end = self.header_text_end(p);
        let ns = skip_ws(s, p + 8).min(end);
        let mut ne = ns;
        while ne < end && !s.as_bytes()[ne].is_ascii_whitespace() {
            ne += 1;
        }
        let cs = skip_ws(s, ne).min(end);
        let names = match self.id_list(ns, ne) {
            Ok(n) if cs < end => n,
            Ok(_) => {
                return self.fail(
                    p,
                    end,
                    "bad-classdef",
                    "Expected styles after the class name, for example `classDef a fill:#f9f`."
                        .into(),
                )
            }
            Err((at, m)) => return self.fail(p, at, "bad-classdef", m),
        };
        let stmt = p..end;
        for (n, sp) in &names {
            self.add_mention(n, sp.clone(), Some(stmt.clone()), MentionRole::ClassName);
        }
        self.b.start_node(nk::CLASSDEF);
        self.tok(TokKind::Word, p + 8);
        self.emit_list(p + 8, ne);
        self.ws_to(cs);
        self.tok(TokKind::Other, end);
        self.f.class_defs.push(ClassDef {
            names: names.into_iter().map(|(n, _)| n).collect(),
            css: s[cs..end].to_string(),
            span: stmt,
            css_span: cs..end,
        });
        self.end_stmt(end)
    }

    pub(super) fn class_stmt(&mut self, p: usize) -> bool {
        let s = self.src;
        let end = self.header_text_end(p);
        let from = skip_ws(s, p + 5).min(end);
        let Some(sp) = s[from..end].rfind(char::is_whitespace).map(|k| from + k) else {
            return self.fail(p, from, "bad-class", "Expected `class A,B name`.".into());
        };
        let cls_start = skip_ws(s, sp);
        let ids = match self.id_list(from, sp) {
            Ok(v) => v,
            Err((at, m)) => return self.fail(p, at, "bad-class", m),
        };
        if cls_start >= end || id_end(s, cls_start) != end {
            return self.fail(
                p,
                cls_start,
                "bad-class",
                "Expected a class name at the end of the `class` statement.".into(),
            );
        }
        let stmt = p..end;
        for (n, spn) in &ids {
            self.add_mention(n, spn.clone(), Some(stmt.clone()), MentionRole::ClassTarget);
        }
        self.b.start_node(nk::CLASS);
        self.tok(TokKind::Word, p + 5);
        self.emit_list(p + 5, end);
        self.f.class_assigns.push(ClassAssign {
            targets: ids.into_iter().map(|(n, _)| n).collect(),
            class: s[cls_start..end].to_string(),
            span: stmt,
        });
        self.end_stmt(end)
    }

    pub(super) fn style_stmt(&mut self, p: usize) -> bool {
        let s = self.src;
        let end = self.header_text_end(p);
        let is = skip_ws(s, p + 5).min(end);
        let ie = id_end(s, is).min(end);
        let cs = skip_ws(s, ie).min(end);
        if ie == is || cs >= end {
            return self.fail(
                p,
                ie,
                "bad-style",
                "Expected `style id fill:#f9f,stroke:#333`.".into(),
            );
        }
        let stmt = p..end;
        let name = s[is..ie].to_string();
        self.add_mention(&name, is..ie, Some(stmt.clone()), MentionRole::StyleTarget);
        self.b.start_node(nk::STYLE);
        self.tok(TokKind::Word, p + 5);
        self.ws_to(is);
        self.tok(TokKind::Word, ie);
        self.ws_to(cs);
        self.tok(TokKind::Other, end);
        self.f.styles.push(StyleStmt {
            target: name,
            css: s[cs..end].to_string(),
            span: stmt,
            css_span: cs..end,
        });
        self.end_stmt(end)
    }

    pub(super) fn linkstyle_stmt(&mut self, p: usize) -> bool {
        let s = self.src;
        let end = self.header_text_end(p);
        let ts = skip_ws(s, p + 9).min(end);
        let mut te = ts;
        while te < end && !s.as_bytes()[te].is_ascii_whitespace() {
            te += 1;
        }
        let word = &s[ts..te];
        let target = if word == "default" {
            LinkTarget::Default
        } else {
            let ix: Result<Vec<usize>, _> = word.split(',').map(str::parse::<usize>).collect();
            match ix {
                Ok(v) if !word.is_empty() && v.len() <= 100_000 => LinkTarget::Indices(v),
                _ => {
                    return self.fail(
                        p,
                        ts,
                        "bad-linkstyle",
                        "Expected `default` or edge numbers such as `0,2` after `linkStyle`."
                            .into(),
                    )
                }
            }
        };
        let mut pos = skip_ws(s, te).min(end);
        let mut interp = None;
        let ie = pos + "interpolate".len();
        if s[pos..end].starts_with("interpolate") && s[ie..end].starts_with(char::is_whitespace) {
            let cs = skip_ws(s, ie).min(end);
            let mut ce = cs;
            while ce < end && !s.as_bytes()[ce].is_ascii_whitespace() {
                ce += 1;
            }
            if ce == cs {
                return self.fail(
                    p,
                    cs,
                    "bad-linkstyle",
                    "Expected a curve name after `interpolate`.".into(),
                );
            }
            interp = Some((pos..ie, cs..ce));
            pos = skip_ws(s, ce).min(end);
        }
        let stmt = p..end;
        self.b.start_node(nk::LINKSTYLE);
        self.tok(TokKind::Word, p + 9);
        self.ws_to(ts);
        self.tok(TokKind::Word, te);
        if let Some((kw, cv)) = &interp {
            self.ws_to(kw.start);
            self.tok(TokKind::Word, kw.end);
            self.ws_to(cv.start);
            self.tok(TokKind::Word, cv.end);
        }
        if pos < end {
            self.ws_to(pos);
            self.tok(TokKind::Other, end);
        }
        self.f.link_styles.push(LinkStyle {
            target,
            interpolate: interp.map(|(_, c)| s[c].to_string()),
            css: if pos < end {
                s[pos..end].to_string()
            } else {
                String::new()
            },
            span: stmt,
        });
        self.end_stmt(end)
    }

    /// The word at `i` for `click`: runs to whitespace, but `name(a, b)` stays together.
    fn click_word_end(&self, i: usize, le: usize) -> usize {
        let s = self.src;
        let mut j = i;
        while j < le {
            let c = s[j..].chars().next().unwrap_or(' ');
            if c.is_whitespace() || c == ';' || c == '"' {
                break;
            }
            if c == '(' {
                match s[j..le].find(')') {
                    Some(k) => j += k,
                    None => return le,
                }
            }
            j += c.len_utf8();
        }
        j
    }

    fn scan_click(&self, p: usize) -> Result<(Click, Vec<Span>, Span), (usize, String)> {
        let s = self.src;
        let le = line_end(s, p);
        let is = skip_ws(s, p + 5);
        let ie = id_end(s, is);
        if ie == is {
            return Err((is, "Expected an id after `click`.".into()));
        }
        let mut items: Vec<(Span, bool)> = Vec::new();
        let mut pos = ie;
        loop {
            let q = skip_ws(s, pos);
            if q >= le || s[q..].starts_with(';') || s[q..].starts_with("%%") {
                break;
            }
            if items.len() >= 6 {
                return Err((q, "Too many parts in this `click` statement.".into()));
            }
            if s[q..].starts_with('"') {
                let e = scan_string(s, q).ok_or((q, "Unterminated quoted text.".to_string()))?;
                items.push((q..e, true));
                pos = e;
            } else {
                let e = self.click_word_end(q, le);
                if e == q {
                    return Err((q, "Unexpected character in `click`.".into()));
                }
                items.push((q..e, false));
                pos = e;
            }
        }
        let text = |sp: &Span, quoted: bool| {
            let t = &s[sp.clone()];
            if quoted {
                t[1..t.len() - 1].to_string()
            } else {
                t.to_string()
            }
        };
        let mut it = items.iter().peekable();
        let first = it.next().ok_or((
            ie,
            "Expected a callback or a link after the id.".to_string(),
        ))?;
        let mut tooltip = None;
        let mut link_target = None;
        let split_call = |w: &str| match w.find('(') {
            Some(k) if w.ends_with(')') => {
                (w[..k].to_string(), Some(w[k + 1..w.len() - 1].to_string()))
            }
            _ => (w.to_string(), None),
        };
        let action = match (&s[first.0.clone()], first.1) {
            ("href", false) => {
                let (u, q) = it.next().ok_or((
                    first.0.end,
                    "Expected a quoted url after `href`.".to_string(),
                ))?;
                if !q {
                    return Err((u.start, "Expected a quoted url after `href`.".into()));
                }
                ClickAction::Link {
                    url: text(u, true),
                    href: true,
                }
            }
            ("call", false) => {
                let (w, q) = it.next().ok_or((
                    first.0.end,
                    "Expected a function name after `call`.".to_string(),
                ))?;
                if *q {
                    return Err((w.start, "Expected a function name after `call`.".into()));
                }
                let (name, args) = split_call(&s[w.clone()]);
                ClickAction::Callback { name, args }
            }
            (_, true) => ClickAction::Link {
                url: text(&first.0, true),
                href: false,
            },
            (w, false) => {
                let (name, args) = split_call(w);
                ClickAction::Callback { name, args }
            }
        };
        if let Some((sp, true)) = it.peek() {
            tooltip = Some(text(sp, true));
            it.next();
        }
        if let Some((sp, false)) = it.peek() {
            let t = &s[sp.clone()];
            if !matches!(t, "_blank" | "_self" | "_parent" | "_top") {
                return Err((
                    sp.start,
                    "Expected `_blank`, `_self`, `_parent` or `_top`.".into(),
                ));
            }
            link_target = Some(t.to_string());
            it.next();
        }
        if let Some((sp, _)) = it.next() {
            return Err((
                sp.start,
                "Unexpected text at the end of the `click` statement.".into(),
            ));
        }
        let end = items.last().map_or(ie, |(sp, _)| sp.end);
        let click = Click {
            target: s[is..ie].to_string(),
            action,
            tooltip,
            link_target,
            span: p..end,
        };
        Ok((click, items.into_iter().map(|(sp, _)| sp).collect(), is..ie))
    }

    pub(super) fn click_stmt(&mut self, p: usize) -> bool {
        match self.scan_click(p) {
            Err((at, m)) => self.fail(p, at, "bad-click", m),
            Ok((click, items, id)) => {
                let stmt = click.span.clone();
                self.add_mention(
                    &click.target,
                    id.clone(),
                    Some(stmt.clone()),
                    MentionRole::ClickTarget,
                );
                self.b.start_node(nk::CLICK);
                self.tok(TokKind::Word, p + 5);
                self.ws_to(id.start);
                self.tok(TokKind::Word, id.end);
                for sp in items {
                    self.ws_to(sp.start);
                    let k = if self.src[sp.clone()].starts_with('"') {
                        TokKind::Str
                    } else {
                        TokKind::Word
                    };
                    self.tok(k, sp.end);
                }
                self.f.clicks.push(click);
                self.end_stmt(stmt.end)
            }
        }
    }

    /// True when `p` starts `accTitle:`, `accDescr:` or `accDescr {`.
    pub(super) fn is_acc(&self, p: usize) -> bool {
        let s = self.src;
        let Some(kw) = ["accTitle", "accDescr"]
            .into_iter()
            .find(|k| s[p..].starts_with(k))
        else {
            return false;
        };
        let q = skip_ws(s, p + kw.len());
        matches!(self.byte(q), Some(b':')) || (kw == "accDescr" && self.byte(q) == Some(b'{'))
    }

    fn scan_acc(&self, p: usize) -> Result<(Acc, bool), (usize, String)> {
        let s = self.src;
        let title = s[p..].starts_with("accTitle");
        let q = skip_ws(s, p + 8);
        if self.byte(q) == Some(b'{') {
            let close = s[q..].find('}').map(|k| q + k).ok_or((
                q,
                "Unterminated `accDescr {` block: expected `}`.".to_string(),
            ))?;
            let lines: Vec<&str> = s[q + 1..close].lines().map(str::trim).collect();
            let text = lines.join("\n").trim().to_string();
            return Ok((
                Acc {
                    text,
                    span: p..close + 1,
                },
                false,
            ));
        }
        let ts = skip_ws(s, q + 1);
        let te = line_end(s, ts);
        let text = s[ts..te].trim_end();
        if text.is_empty() {
            let what = if title { "accTitle" } else { "accDescr" };
            return Err((ts, format!("Expected text after `{what}:`.")));
        }
        Ok((
            Acc {
                text: text.to_string(),
                span: p..ts + text.len(),
            },
            title,
        ))
    }

    pub(super) fn acc_stmt(&mut self, p: usize) -> bool {
        let title = self.src[p..].starts_with("accTitle");
        match self.scan_acc(p) {
            Err((at, m)) => self.fail(p, at, "bad-acc", m),
            Ok((acc, _)) => {
                let s = self.src;
                let end = acc.span.end;
                let q = skip_ws(s, p + 8);
                self.b.start_node(nk::ACC);
                self.tok(TokKind::Word, p + 8);
                self.ws_to(q);
                if self.byte(q) == Some(b'{') {
                    self.tok(TokKind::Punct, q + 1);
                    self.tok(TokKind::Other, end - 1);
                    self.tok(TokKind::Punct, end);
                } else {
                    self.tok(TokKind::Punct, q + 1);
                    let ts = skip_ws(s, q + 1);
                    self.ws_to(ts);
                    self.tok(TokKind::Other, end);
                }
                if title {
                    self.f.acc_title = Some(acc);
                } else {
                    self.f.acc_descr = Some(acc);
                }
                self.end_stmt(end)
            }
        }
    }
}
