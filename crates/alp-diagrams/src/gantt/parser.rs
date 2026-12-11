//! The Gantt parser: text to [`Gantt`] plus a lossless CST.
//!
//! It follows Mermaid 12.3's lexer (`gantt.jison`), quirks included:
//!
//! - keywords are case-insensitive and must be followed by a whitespace character;
//! - `dateFormat`, `axisFormat`, `tickInterval`, `includes` and `excludes` values stop at `#` or
//!   `;`, `todayMarker` at `;`; the rest of the line is lexed again, so `; B : b, 3d` starts a
//!   task named `; B`, and a stray `# note` is a syntax error;
//! - a task is `name : data`, the name running to the first colon, the data to `#`, `;` or the
//!   end of the line; `%%` after the data is part of the last field;
//! - a line starting with `%` is a comment.
//!
//! The statement loop is iterative and every step consumes at least one byte, so hostile input
//! costs linear time.

use super::model::{nk, Cfg, Field, Gantt, Item, Section, Setting, SettingKind, Task, Verbatim, TAGS};
use alp_core::{ParseInput, ParseOutcome, ParseOutput};
use alp_mermaid_common::config::EffectiveConfig;
use alp_mermaid_common::cst::{CstBuilder, TokKind};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::scan::MAX_INPUT;
use alp_mermaid_common::{Diagnostic, Severity};
use alp_core::ElementId;

struct P<'a> {
    src: &'a str,
    b: CstBuilder,
    g: Gantt,
    diags: Vec<Diagnostic>,
    passthrough: Vec<Span>,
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
    let mut p = P { src, b: CstBuilder::new(src), g: Gantt::new(), diags: Vec::new(), passthrough: Vec::new() };
    p.g.cfg = read_cfg(input.config);
    if frontmatter_display_mode_is_compact(input) {
        p.g.cfg.compact = true;
    }
    p.run(body);
    let mut diags = std::mem::take(&mut p.diags);
    let cst = p.b.finish();
    let mut g = p.g;
    g.assign_ids();
    diags.extend(super::compile::validate(&g));
    diags.sort_by_key(|d| (d.span.start, d.span.end));
    ParseOutcome::Parsed(ParseOutput { model: Some(Box::new(g)), cst: Some(cst), diagnostics: diags, passthrough: p.passthrough })
}

/// Mermaid reads a top-level frontmatter key `displayMode: compact` for Gantt diagrams; the
/// shared preamble only exposes `title` and `config`, so look at the YAML text: the key must sit
/// at the indentation of the first key.
fn frontmatter_display_mode_is_compact(input: &ParseInput<'_>) -> bool {
    let Some(fm) = input.preamble.frontmatter.as_ref() else { return false };
    let Some(yaml) = input.src.get(fm.yaml_span.clone()) else { return false };
    let mut top: Option<usize> = None;
    for line in yaml.lines() {
        let t = line.trim_start();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let indent = line.len() - t.len();
        let top_indent = *top.get_or_insert(indent);
        if indent == top_indent {
            if let Some(v) = t.strip_prefix("displayMode:") {
                let v = v.split('#').next().unwrap_or("").trim().trim_matches(['"', '\'']);
                return v == "compact";
            }
        }
    }
    false
}

fn read_cfg(c: &EffectiveConfig) -> Cfg {
    let mut cfg = Cfg::default();
    let f = |k: &str| c.get_scoped(&[k]).and_then(serde_json::Value::as_f64).filter(|v| v.is_finite() && *v >= 0.0 && *v < 10_000.0);
    let s = |k: &str| c.get_scoped(&[k]).and_then(serde_json::Value::as_str).map(str::to_owned);
    cfg.compact = c.get(&["displayMode"]).and_then(serde_json::Value::as_str) == Some("compact");
    cfg.top_axis = c.get_scoped(&["topAxis"]).and_then(serde_json::Value::as_bool).unwrap_or(false);
    cfg.axis_format = s("axisFormat");
    cfg.tick_interval = s("tickInterval");
    cfg.weekday = s("weekday");
    for (k, slot) in [
        ("barHeight", &mut cfg.bar_height),
        ("barGap", &mut cfg.bar_gap),
        ("topPadding", &mut cfg.top_padding),
        ("leftPadding", &mut cfg.left_padding),
        ("rightPadding", &mut cfg.right_padding),
        ("gridLineStartPadding", &mut cfg.grid_start),
        ("fontSize", &mut cfg.font_size),
    ] {
        if let Some(v) = f(k) {
            *slot = v;
        }
    }
    if let Some(n) = f("numberSectionStyles") {
        cfg.section_styles = (n as usize).clamp(1, 64);
    }
    cfg
}

/// The end of the line containing `pos`, before `\r\n` or `\n`.
fn line_end(src: &str, pos: usize) -> usize {
    let r = &src[pos.min(src.len())..];
    let n = match r.find('\n') {
        Some(i) if i > 0 && r.as_bytes()[i - 1] == b'\r' => i - 1,
        Some(i) => i,
        None => r.len(),
    };
    pos + n
}

/// Length of keyword `word` at the start of `rest` (ASCII case-insensitive), if present.
fn kw(rest: &str, word: &str) -> Option<usize> {
    let head = rest.as_bytes().get(..word.len())?;
    head.eq_ignore_ascii_case(word.as_bytes()).then_some(word.len())
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `\b` after a keyword: the next character is not a word character.
fn boundary(rest: &str, len: usize) -> bool {
    !rest[len..].chars().next().is_some_and(is_word)
}

fn trim_span(src: &str, mut a: usize, mut b: usize) -> Span {
    while a < b && src.as_bytes()[a].is_ascii_whitespace() {
        a += 1;
    }
    while b > a && src.as_bytes()[b - 1].is_ascii_whitespace() {
        b -= 1;
    }
    a..b
}

/// `\d\d\d\d-\d\d-\d\d\b` at the start of `s`: Mermaid lexes it as a `date` token, which no
/// grammar rule accepts.
fn starts_with_iso_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 10
        && b[..10].iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
        && boundary(s, 10)
}

/// Value terminators of the setting statements: `#` and `;`, or only `;` for `todayMarker`.
fn value_end(src: &str, from: usize, stops: &[char]) -> usize {
    let le = line_end(src, from);
    src[from..le].find(stops).map_or(le, |i| from + i)
}

impl<'a> P<'a> {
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
                let n = rest.bytes().take_while(|b| matches!(b, b' ' | b'\t' | b'\r')).count();
                let n = if rest[..n].ends_with('\r') && rest[n..].starts_with('\n') { n - 1 } else { n };
                (TokKind::Whitespace, n.max(1))
            } else if c == '%' {
                (TokKind::Comment, rest.find(['\r', '\n']).unwrap_or(rest.len()))
            } else {
                let n = rest.find([' ', '\t', '\r', '\n', '%']).unwrap_or(rest.len()).max(c.len_utf8());
                (TokKind::Word, n)
            };
            self.b.token(kind, len);
        }
    }

    fn leaf(&mut self, kind: alp_mermaid_common::cst::NodeKind, start: usize, end: usize) {
        self.emit_to(start);
        self.b.start_node(kind);
        self.emit_to(end);
        self.b.finish_node();
    }

    fn error(&mut self, start: usize, code: &'static str, msg: &str) -> usize {
        let le = line_end(self.src, start);
        let end = trim_span(self.src, start, le).end.max(start + 1).min(self.src.len());
        let mut end = end;
        while !self.src.is_char_boundary(end) {
            end += 1;
        }
        self.diags.push(Diagnostic::new(Severity::Error, start..end, code, msg));
        self.leaf(nk::ERROR, start, end);
        self.passthrough.push(start..end);
        end
    }

    fn run(&mut self, from: usize) {
        let mut pos = from;
        let src = self.src;
        // Header.
        while pos < src.len() && (src.as_bytes()[pos].is_ascii_whitespace() || src[pos..].starts_with('%')) {
            pos = if src[pos..].starts_with('%') { line_end(src, pos) } else { pos + 1 };
        }
        match kw(&src[pos.min(src.len())..], "gantt") {
            Some(n) if boundary(&src[pos..], n) => {
                self.g.header = pos..pos + n;
                self.leaf(nk::HEADER, pos, pos + n);
                pos += n;
            }
            _ => {
                if pos < src.len() {
                    pos = self.error(pos, "gantt-syntax", "A Gantt diagram starts with `gantt`.");
                }
            }
        }
        while pos < src.len() {
            let c = src.as_bytes()[pos];
            if c.is_ascii_whitespace() {
                pos += 1;
                continue;
            }
            if c == b'%' {
                pos = line_end(src, pos);
                continue;
            }
            let next = self.statement(pos);
            pos = next.max(pos + 1).min(src.len());
            while pos < src.len() && !src.is_char_boundary(pos) {
                pos += 1;
            }
        }
        self.emit_to(src.len());
    }

    /// One statement starting at `pos`; returns where scanning resumes.
    fn statement(&mut self, pos: usize) -> usize {
        let src = self.src;
        let rest = &src[pos..];
        // Statements that take the rest of the line.
        if let Some(n) = kw(rest, "title") {
            return self.valued(pos, n, SettingKind::Title, &['\n']);
        }
        if let Some(n) = kw(rest, "section") {
            return self.section(pos, n);
        }
        for (word, kind, stops) in [
            ("dateFormat", SettingKind::DateFormat, &['#', ';', '\n'][..]),
            ("axisFormat", SettingKind::AxisFormat, &['#', ';', '\n'][..]),
            ("tickInterval", SettingKind::TickInterval, &['#', ';', '\n'][..]),
            ("includes", SettingKind::Includes, &['#', ';', '\n'][..]),
            ("excludes", SettingKind::Excludes, &['#', ';', '\n'][..]),
            ("todayMarker", SettingKind::TodayMarker, &[';', '\n'][..]),
        ] {
            if let Some(n) = kw(rest, word) {
                if rest[n..].starts_with([' ', '\t']) {
                    return self.valued(pos, n, kind, stops);
                }
                if rest[n..].starts_with(['\n', '\r']) || rest[n..].is_empty() {
                    return self.error(pos, "gantt-syntax", &format!("`{word}` needs a value on the same line."));
                }
            }
        }
        for (word, kind) in [("weekday", SettingKind::Weekday), ("weekend", SettingKind::Weekend)] {
            if let Some(n) = kw(rest, word) {
                if let Some(end) = self.day_setting(pos, n, kind) {
                    return end;
                }
            }
        }
        for (word, kind) in [("inclusiveEndDates", SettingKind::InclusiveEndDates), ("topAxis", SettingKind::TopAxis)] {
            if let Some(n) = kw(rest, word).filter(|n| boundary(rest, *n)) {
                self.push_setting(kind, String::new(), pos..pos + n, pos + n..pos + n);
                self.leaf(nk::SETTING, pos, pos + n);
                return pos + n;
            }
        }
        if let Some(n) = kw(rest, "accTitle").or_else(|| kw(rest, "accDescr")) {
            if let Some(end) = self.acc(pos, n) {
                return end;
            }
        }
        if let Some(n) = kw(rest, "click") {
            if rest[n..].starts_with(|c: char| c.is_whitespace()) {
                let end = trim_span(src, pos, line_end(src, pos)).end;
                self.g.items.push(Item::Verbatim(Verbatim { lines: vec![src[pos..end].to_owned()], span: pos..end, is_click: true }));
                self.leaf(nk::VERBATIM, pos, end);
                return end;
            }
        }
        self.task(pos)
    }

    fn push_setting(&mut self, kind: SettingKind, value: String, stmt: Span, value_span: Span) {
        let seq = self.g.bump_seq();
        self.g.items.push(Item::Setting(Setting { eid: ElementId(0), seq, kind, value, stmt, value_span }));
    }

    /// `keyword<ws>value` where the value runs to the first of `stops`.
    fn valued(&mut self, pos: usize, kwlen: usize, kind: SettingKind, stops: &[char]) -> usize {
        let src = self.src;
        let after = pos + kwlen;
        let Some(ws) = src[after..].chars().next().filter(|c| c.is_whitespace()) else {
            // `title:` and the like are task names, not statements.
            return self.task(pos);
        };
        if ws == '\n' || ws == '\r' {
            return self.error(pos, "gantt-syntax", &format!("`{}` needs a value on the same line.", kind.keyword()));
        }
        let from = after + ws.len_utf8();
        let end = value_end(src, from, stops);
        let v = trim_span(src, from, end);
        if v.is_empty() {
            return self.error(pos, "gantt-syntax", &format!("`{}` needs a value.", kind.keyword()));
        }
        let stmt = pos..v.end;
        self.push_setting(kind, src[v.clone()].to_owned(), stmt.clone(), v);
        self.leaf(nk::SETTING, stmt.start, stmt.end);
        end
    }

    fn day_setting(&mut self, pos: usize, kwlen: usize, kind: SettingKind) -> Option<usize> {
        let src = self.src;
        let after = pos + kwlen;
        let ws = src[after..].len() - src[after..].trim_start_matches([' ', '\t']).len();
        if ws == 0 {
            return None;
        }
        let from = after + ws;
        let word: String = src[from..].chars().take_while(|c| c.is_ascii_alphabetic()).collect();
        let lower = word.to_ascii_lowercase();
        let ok = match kind {
            SettingKind::Weekday => {
                ["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"].contains(&lower.as_str())
            }
            _ => ["friday", "saturday"].contains(&lower.as_str()),
        };
        if !ok {
            return None;
        }
        let end = from + word.len();
        self.push_setting(kind, lower, pos..end, from..end);
        self.leaf(nk::SETTING, pos, end);
        Some(end)
    }

    fn section(&mut self, pos: usize, kwlen: usize) -> usize {
        let src = self.src;
        let after = pos + kwlen;
        let Some(ws) = src[after..].chars().next().filter(|c| c.is_whitespace()) else {
            return self.task(pos);
        };
        if ws == '\n' || ws == '\r' {
            return self.error(pos, "gantt-syntax", "`section` needs a name on the same line.");
        }
        let from = after + ws.len_utf8();
        let end = line_end(src, from);
        let v = trim_span(src, from, end);
        if v.is_empty() {
            return self.error(pos, "gantt-syntax", "`section` needs a name.");
        }
        let seq = self.g.bump_seq();
        let stmt = pos..v.end;
        self.g.items.push(Item::Section(Section { eid: ElementId(0), seq, name: src[v.clone()].to_owned(), stmt: stmt.clone(), name_span: v }));
        self.leaf(nk::SECTION, stmt.start, stmt.end);
        end
    }

    /// `accTitle: text`, `accDescr: text` and `accDescr { ... }`, kept verbatim.
    fn acc(&mut self, pos: usize, kwlen: usize) -> Option<usize> {
        let src = self.src;
        let mut i = pos + kwlen;
        i += src[i..].len() - src[i..].trim_start_matches([' ', '\t']).len();
        let multi = src[pos..].get(..kwlen).is_some_and(|k| k.eq_ignore_ascii_case("accDescr")) && src[i..].starts_with('{');
        let end = if multi {
            match src[i..].find('}') {
                Some(c) => i + c + 1,
                None => {
                    return Some(self.error(pos, "gantt-syntax", "`accDescr {` has no closing `}`."));
                }
            }
        } else if src[i..].starts_with(':') {
            trim_span(src, pos, line_end(src, pos)).end
        } else {
            return None;
        };
        let lines = src[pos..end].lines().map(|l| l.trim().to_owned()).collect();
        self.g.items.push(Item::Verbatim(Verbatim { lines, span: pos..end, is_click: false }));
        self.leaf(nk::VERBATIM, pos, end);
        Some(end)
    }

    fn task(&mut self, pos: usize) -> usize {
        let src = self.src;
        let le = line_end(src, pos);
        let line = &src[pos..le];
        let Some(ci) = line.find(':') else {
            return self.error(pos, "gantt-syntax", "Expected `name : start, end` (a task needs a colon).");
        };
        if ci == 0 {
            return self.error(pos, "gantt-syntax", "A task needs a name before the colon.");
        }
        if starts_with_iso_date(line) {
            return self.error(pos, "gantt-syntax", "A task name cannot start with a date; Mermaid rejects it.");
        }
        let colon = pos + ci;
        let data_end = value_end(src, colon + 1, &['#', ';', '\n']);
        let data_end = if src[..data_end].ends_with('\r') && data_end > colon + 1 { data_end - 1 } else { data_end };
        if data_end <= colon + 1 && !src[colon + 1..].starts_with([' ', '\t']) {
            return self.error(pos, "gantt-syntax", "Expected the task data after the colon (`: start, end`).");
        }
        let name_span = trim_span(src, pos, colon);
        // Split the data into trimmed fields.
        let mut fields: Vec<Field> = Vec::new();
        let mut at = colon + 1;
        loop {
            let stop = src[at..data_end].find(',').map_or(data_end, |i| at + i);
            let mut sp = trim_span(src, at, stop);
            if sp.is_empty() {
                sp = at..at;
            }
            fields.push(Field { text: src[sp.clone()].to_owned(), span: sp });
            if stop >= data_end {
                break;
            }
            at = stop + 1;
        }
        let mut tags = Vec::new();
        while fields.first().is_some_and(|f| TAGS.contains(&f.text.as_str())) {
            tags.push(fields.remove(0));
        }
        let last = trim_span(src, colon + 1, data_end).end.max(colon + 1);
        let stmt = name_span.start..last;
        let stmt_end = stmt.end;
        let (id, start, end) = match fields.len() {
            1 => (None, None, fields.remove(0)),
            2 => {
                let e = fields.remove(1);
                (None, Some(fields.remove(0)), e)
            }
            3 => {
                let e = fields.remove(2);
                let s = fields.remove(1);
                (Some(fields.remove(0)), Some(s), e)
            }
            n => {
                let why = if n == 0 { "has only tags" } else { "has more than three fields after the tags" };
                self.diags.push(Diagnostic::new(
                    Severity::Error,
                    stmt.clone(),
                    "gantt-task-fields",
                    format!("This task {why}; Mermaid needs `[tags,] [id,] [start,] end`."),
                ));
                self.leaf(nk::ERROR, pos, stmt_end);
                self.passthrough.push(pos..stmt_end);
                return data_end;
            }
        };
        let seq = self.g.bump_seq();
        self.g.items.push(Item::Task(Task {
            eid: ElementId(0),
            seq,
            name: src[name_span.clone()].to_owned(),
            name_span,
            stmt,
            colon,
            data: colon + 1..data_end,
            tags,
            id,
            start,
            end,
        }));
        self.leaf(nk::TASK, pos, stmt_end);
        data_end
    }
}

/// True when `line` would be read as a statement (a keyword, a date) rather than as a task, so
/// it cannot be used as a task name.
pub(super) fn starts_a_statement(line: &str) -> bool {
    let line = line.trim_start();
    if starts_with_iso_date(line) {
        return true;
    }
    let ws = |rest: &str| rest.starts_with(char::is_whitespace);
    for w in [
        "title",
        "section",
        "dateFormat",
        "axisFormat",
        "tickInterval",
        "includes",
        "excludes",
        "todayMarker",
        "click",
        "weekday",
        "weekend",
    ] {
        if kw(line, w).is_some_and(|n| ws(&line[n..])) {
            return true;
        }
    }
    for w in ["inclusiveEndDates", "topAxis"] {
        if kw(line, w).is_some_and(|n| boundary(line, n)) {
            return true;
        }
    }
    for w in ["accTitle", "accDescr"] {
        if let Some(n) = kw(line, w) {
            if line[n..].trim_start_matches([' ', '\t']).starts_with([':', '{']) {
                return true;
            }
        }
    }
    false
}
