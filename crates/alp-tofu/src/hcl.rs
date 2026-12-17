//! A safe-subset reader of HCL (`docs/OPENTOFU.md` §9). Nothing is evaluated.
//!
//! It finds the exact bytes of every top-level declaration and reads literal values, simple
//! references and nested blocks. Anything richer (templates, heredocs, operators, `for`
//! expressions) is kept as its source text in [`Expr::Other`], so a caller can keep the whole
//! declaration instead of rewriting it. The input is untrusted: sizes and depth are capped.

use std::ops::Range;

/// Largest input accepted.
pub const MAX_BYTES: usize = 10 * 1024 * 1024;
/// Deepest nesting of blocks and values.
pub const MAX_DEPTH: usize = 64;
/// Most `resource` declarations.
pub const MAX_RESOURCES: usize = 2000;

/// A value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    /// A string without templates, unescaped.
    Str(String),
    /// A number as written.
    Num(String),
    /// `true` or `false`.
    Bool(bool),
    /// `null`.
    Null,
    /// `[a, b]`.
    List(Vec<Expr>),
    /// `{ k = v }`.
    Object(Vec<(String, Expr)>),
    /// `a.b[0].c`.
    Ref(String),
    /// `name(a, b)`.
    Call(String, Vec<Expr>),
    /// Anything else, as written.
    Other(String),
}

/// The contents of a block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Body {
    /// Arguments in order.
    pub attrs: Vec<(String, Expr)>,
    /// Nested blocks in order.
    pub blocks: Vec<Block>,
}

impl Body {
    /// The value of the argument `name`.
    pub fn get(&self, name: &str) -> Option<&Expr> {
        self.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }
}

/// A block and its labels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// Block type.
    pub kind: String,
    /// Labels, such as a resource type and name.
    pub labels: Vec<String>,
    /// Contents.
    pub body: Body,
}

/// One top-level declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decl {
    /// The block; `kind` is empty for comments that belong to no block.
    pub block: Block,
    /// Its bytes, with the comments before it and the rest of its last line.
    pub span: Range<usize>,
    /// It has comments that the generator did not write.
    pub commented: bool,
}

/// Why the text could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// Line, from 1.
    pub line: usize,
    /// What is wrong.
    pub message: String,
    /// A cap was exceeded (`tofu.limit`), not a syntax error (`tofu.parse`).
    pub limit: bool,
}

/// Comments the generator writes, which carry no information.
fn generated_comment(text: &str) -> bool {
    let t = text.trim_start_matches('#').trim();
    t.starts_with("TODO:") || t.starts_with("No client can connect yet")
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
    depth: usize,
    /// A comment the generator did not write was passed.
    commented: bool,
}

type Result<T> = std::result::Result<T, ParseError>;

fn ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

impl<'a> Parser<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, s: &str) -> bool {
        let found = self.rest().starts_with(s);
        if found {
            self.at += s.len();
        }
        found
    }

    fn error_at(&self, at: usize, message: &str, limit: bool) -> ParseError {
        ParseError {
            line: self.text[..at].matches('\n').count() + 1,
            message: message.to_owned(),
            limit,
        }
    }

    fn error(&self, message: &str) -> ParseError {
        self.error_at(self.at, message, false)
    }

    fn deeper(&mut self) -> Result<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.error_at(self.at, "nested too deeply", true));
        }
        Ok(())
    }

    /// Skips one comment, if one starts here.
    fn comment(&mut self) -> Result<bool> {
        let start = self.at;
        if self.rest().starts_with('#') || self.rest().starts_with("//") {
            let end = self.rest().find('\n').unwrap_or(self.rest().len());
            self.at += end;
        } else if self.eat("/*") {
            let end = self
                .rest()
                .find("*/")
                .ok_or_else(|| self.error_at(start, "unterminated comment", false))?;
            self.at += end + 2;
        } else {
            return Ok(false);
        }
        if !generated_comment(self.text[start..self.at].trim_end()) {
            self.commented = true;
        }
        Ok(true)
    }

    /// Skips blanks and comments; `lines` also skips line ends.
    fn space(&mut self, lines: bool) -> Result<()> {
        loop {
            match self.peek() {
                Some(' ' | '\t' | '\r') => self.at += 1,
                Some('\n') if lines => self.at += 1,
                _ => {
                    if !self.comment()? {
                        return Ok(());
                    }
                }
            }
        }
    }

    fn ident(&mut self) -> Option<&'a str> {
        let start = self.at;
        if !self.peek().is_some_and(ident_start) {
            return None;
        }
        while self.peek().is_some_and(ident_char) {
            self.bump();
        }
        Some(&self.text[start..self.at])
    }

    /// A quoted string: its value, or `None` if it holds a template.
    fn string(&mut self) -> Result<Option<String>> {
        let start = self.at;
        let unterminated = |p: &Self| p.error_at(start, "unterminated string", false);
        self.at += 1;
        let mut out = String::new();
        let mut plain = true;
        loop {
            if self.eat("$${") {
                out.push_str("${");
                continue;
            }
            if self.eat("%%{") {
                out.push_str("%{");
                continue;
            }
            if self.eat("${") || self.eat("%{") {
                plain = false;
                self.template()?;
                continue;
            }
            match self.bump().ok_or_else(|| unterminated(self))? {
                '"' => return Ok(plain.then_some(out)),
                '\n' => return Err(unterminated(self)),
                '\\' => match self.bump().ok_or_else(|| unterminated(self))? {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    u @ ('u' | 'U') => {
                        let digits = if u == 'u' { 4 } else { 8 };
                        let c = self
                            .rest()
                            .get(..digits)
                            .filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()))
                            .and_then(|h| u32::from_str_radix(h, 16).ok())
                            .and_then(char::from_u32)
                            .ok_or_else(|| self.error("bad unicode escape"))?;
                        self.at += digits;
                        out.push(c);
                    }
                    _ => return Err(self.error("unknown escape")),
                },
                c => out.push(c),
            }
        }
    }

    /// The rest of a `${…}` or `%{…}`, with its own strings and braces.
    fn template(&mut self) -> Result<()> {
        self.deeper()?;
        let start = self.at;
        let mut braces = 1;
        while braces > 0 {
            self.space(true)?;
            match self.peek() {
                None => return Err(self.error_at(start, "unterminated template", false)),
                Some('"') => {
                    self.string()?;
                }
                Some(c) => {
                    self.bump();
                    match c {
                        '{' => braces += 1,
                        '}' => braces -= 1,
                        _ => {}
                    }
                }
            }
        }
        self.depth -= 1;
        Ok(())
    }

    /// `<<EOT` or `<<-EOT` up to its closing line.
    fn heredoc(&mut self) -> Result<()> {
        let start = self.at;
        self.at += 2;
        self.eat("-");
        let tag = self.ident().ok_or_else(|| self.error("bad heredoc"))?;
        loop {
            let Some(end) = self.rest().find('\n') else {
                return Err(self.error_at(start, "unterminated heredoc", false));
            };
            self.at += end + 1;
            let line = self.rest().split('\n').next().unwrap_or("");
            if line.trim() == tag {
                self.at += line.trim_end_matches('\r').len();
                return Ok(());
            }
        }
    }

    /// An expression ends at a line end, a separator, a closing bracket or a comment.
    fn ended(&mut self) -> Result<bool> {
        let (at, commented) = (self.at, self.commented);
        self.space(false)?;
        let ended = matches!(self.peek(), None | Some('\n' | ',' | ']' | '}' | ')'));
        self.at = at;
        self.commented = commented;
        Ok(ended)
    }

    fn expr(&mut self) -> Result<Expr> {
        let start = self.at;
        if let Some(value) = self.simple()? {
            if self.ended()? {
                return Ok(value);
            }
        }
        // Not a shape that is modelled: take the whole expression as text.
        self.at = start;
        self.skip()?;
        Ok(Expr::Other(self.text[start..self.at].trim_end().to_owned()))
    }

    /// Consumes an expression of any shape: to a line end or comma outside all brackets.
    fn skip(&mut self) -> Result<()> {
        let start = self.at;
        let mut open: Vec<char> = Vec::new();
        loop {
            if open.is_empty() {
                let (at, commented) = (self.at, self.commented);
                self.space(false)?;
                if matches!(self.peek(), None | Some('\n' | ',' | ']' | '}' | ')')) {
                    self.at = at;
                    self.commented = commented;
                    return Ok(());
                }
            } else {
                self.space(true)?;
            }
            match self.peek() {
                None => return Err(self.error_at(start, "unterminated expression", false)),
                Some('"') => {
                    self.string()?;
                }
                Some('<') if self.rest().starts_with("<<") => self.heredoc()?,
                Some(c @ ('{' | '[' | '(')) => {
                    self.bump();
                    open.push(match c {
                        '{' => '}',
                        '[' => ']',
                        _ => ')',
                    });
                    if open.len() + self.depth > MAX_DEPTH {
                        return Err(self.error_at(self.at, "nested too deeply", true));
                    }
                }
                Some(c @ ('}' | ']' | ')')) => {
                    if open.pop() != Some(c) {
                        return Err(self.error("unbalanced brackets"));
                    }
                    self.bump();
                }
                Some(_) => {
                    self.bump();
                }
            }
        }
    }

    /// A modelled value, or `None` when the text is something else.
    fn simple(&mut self) -> Result<Option<Expr>> {
        match self.peek() {
            Some('"') => Ok(self.string()?.map(Expr::Str)),
            Some('[') => {
                self.deeper()?;
                self.bump();
                let mut items = Vec::new();
                let out = loop {
                    self.space(true)?;
                    if self.eat("]") {
                        break Some(Expr::List(items));
                    }
                    let item = self.expr()?;
                    // A `for` expression or an unreadable item: give up on the list.
                    if matches!(&item, Expr::Other(s) if s.is_empty() || s.starts_with("for ")) {
                        break None;
                    }
                    items.push(item);
                    self.space(true)?;
                    if !self.eat(",") && !self.rest().starts_with(']') {
                        break None;
                    }
                };
                self.depth -= 1;
                Ok(out)
            }
            Some('{') => {
                self.deeper()?;
                self.bump();
                let mut members = Vec::new();
                let out = loop {
                    self.space(true)?;
                    if self.eat("}") {
                        break Some(Expr::Object(members));
                    }
                    let key = if self.peek() == Some('"') {
                        self.string()?
                    } else {
                        self.ident().map(str::to_owned)
                    };
                    let Some(key) = key else { break None };
                    self.space(false)?;
                    if !self.eat("=") && !self.eat(":") {
                        break None;
                    }
                    self.space(false)?;
                    let value = self.expr()?;
                    members.push((key, value));
                    self.space(false)?;
                    self.eat(",");
                };
                self.depth -= 1;
                Ok(out)
            }
            Some(c) if c.is_ascii_digit() || c == '-' => {
                let start = self.at;
                self.bump();
                while self
                    .peek()
                    .is_some_and(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
                {
                    self.bump();
                }
                let text = &self.text[start..self.at];
                let ok = text
                    .trim_start_matches('-')
                    .starts_with(|c: char| c.is_ascii_digit())
                    && text.parse::<f64>().is_ok();
                Ok(ok.then(|| Expr::Num(text.to_owned())))
            }
            Some(c) if ident_start(c) => {
                let start = self.at;
                let Some(name) = self.ident() else {
                    return Ok(None);
                };
                if self.rest().starts_with('(') {
                    self.deeper()?;
                    self.bump();
                    let mut args = Vec::new();
                    let out = loop {
                        self.space(true)?;
                        if self.eat(")") {
                            break Some(Expr::Call(name.to_owned(), args));
                        }
                        args.push(self.expr()?);
                        self.space(true)?;
                        if !self.eat(",") && !self.rest().starts_with(')') {
                            break None;
                        }
                    };
                    self.depth -= 1;
                    return Ok(out);
                }
                loop {
                    if self.rest().starts_with('.') {
                        self.bump();
                        if self.ident().is_none() {
                            return Ok(None);
                        }
                    } else if self.rest().starts_with('[') {
                        self.bump();
                        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
                            self.bump();
                        }
                        if !self.eat("]") {
                            return Ok(None);
                        }
                    } else {
                        break;
                    }
                }
                Ok(Some(match &self.text[start..self.at] {
                    "true" => Expr::Bool(true),
                    "false" => Expr::Bool(false),
                    "null" => Expr::Null,
                    path => Expr::Ref(path.to_owned()),
                }))
            }
            _ => Ok(None),
        }
    }

    /// The contents of a block, up to and including its `}`.
    fn body(&mut self) -> Result<Body> {
        let start = self.at;
        self.deeper()?;
        let mut body = Body::default();
        loop {
            self.space(true)?;
            if self.eat("}") {
                self.depth -= 1;
                return Ok(body);
            }
            let name = match self.peek() {
                None => return Err(self.error_at(start, "unterminated block", false)),
                Some('"') => self.string()?,
                _ => self.ident().map(str::to_owned),
            };
            let name = name.ok_or_else(|| self.error("expected a name"))?;
            self.space(false)?;
            if self.eat("=") {
                self.space(false)?;
                let value = self.expr()?;
                if matches!(&value, Expr::Other(s) if s.is_empty()) {
                    return Err(self.error("missing value"));
                }
                body.attrs.push((name, value));
                self.space(false)?;
                self.eat(",");
            } else {
                let labels = self.labels()?;
                let inner = self.body()?;
                body.blocks.push(Block {
                    kind: name,
                    labels,
                    body: inner,
                });
            }
        }
    }

    /// Labels and the opening brace.
    fn labels(&mut self) -> Result<Vec<String>> {
        let mut labels = Vec::new();
        loop {
            self.space(false)?;
            match self.peek() {
                Some('{') => {
                    self.bump();
                    return Ok(labels);
                }
                Some('"') => {
                    labels.push(
                        self.string()?
                            .ok_or_else(|| self.error("template in a label"))?,
                    );
                }
                _ => {
                    let label = self.ident().ok_or_else(|| self.error("expected `{`"))?;
                    labels.push(label.to_owned());
                }
            }
        }
    }
}

/// Reads the whole text.
///
/// # Errors
/// The first thing that cannot be delimited, or a cap that is exceeded.
pub fn parse(text: &str) -> std::result::Result<Vec<Decl>, ParseError> {
    let mut p = Parser {
        text,
        at: 0,
        depth: 0,
        commented: false,
    };
    if text.len() > MAX_BYTES {
        return Err(p.error_at(0, "larger than 10 MiB", true));
    }
    if text.starts_with('\u{feff}') {
        p.at = '\u{feff}'.len_utf8();
    }
    let mut out: Vec<Decl> = Vec::new();
    let mut resources = 0;
    loop {
        // Blank lines belong to nothing.
        loop {
            let line = p.rest().split('\n').next().unwrap_or("");
            if p.rest().is_empty() || !line.trim().is_empty() {
                break;
            }
            p.at += (line.len() + 1).min(p.rest().len());
        }
        let start = p.at;
        p.commented = false;
        p.space(true)?;
        if p.peek().is_none() {
            if p.commented {
                out.push(Decl {
                    block: Block {
                        kind: String::new(),
                        labels: Vec::new(),
                        body: Body::default(),
                    },
                    span: start..text.len(),
                    commented: true,
                });
            }
            return Ok(out);
        }
        let kind = p.ident().ok_or_else(|| p.error("expected a block"))?;
        let labels = p.labels()?;
        let body = p.body()?;
        p.space(false)?;
        p.eat("\n");
        if kind == "resource" {
            resources += 1;
            if resources > MAX_RESOURCES {
                return Err(p.error_at(start, "more than 2000 resources", true));
            }
        }
        out.push(Decl {
            block: Block {
                kind: kind.to_owned(),
                labels,
                body,
            },
            span: start..p.at,
            commented: p.commented,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(text: &str) -> Decl {
        let mut all = parse(text).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(all.len(), 1, "{all:?}");
        all.remove(0)
    }

    #[test]
    fn braces_inside_strings_heredocs_and_comments_do_not_close_a_block() {
        for value in [
            "\"}\"",
            "\"${format(\"}\")}\"",
            "\"%{ if x }}%{ endif }\"",
            "<<EOT\n} // \"\nEOT",
            "<<-END\n    } # data\n    END",
        ] {
            let text = format!(
                "resource \"t\" \"n\" {{\n  a = {value}\n  b = 1 # }}\n  /* }} */\n  // }}\n}}\n"
            );
            let decl = one(&text);
            assert_eq!(decl.span, 0..text.len(), "{value}");
            assert_eq!(decl.block.body.attrs.len(), 2, "{value}");
            assert!(decl.commented);
        }
    }

    #[test]
    fn values_are_read_and_escapes_come_back_as_written_text() {
        let decl = one(r#"x {
  s = "$${var.name} %%{ if x } é 😀 \u202E \"q\""
  n = -2E+3
  big = 12345678901234567890123
  l = [a.b.id, "c", true, null]
  o = { k = "v", "a-b": 2 }
  j = jsonencode({ A = [x.y.arn, "${x.y.arn}/*"] })
  e = var.a == 1 ? "x" : "y"
  nested {
    r = azurerm_vm.v.identity[0].principal_id
  }
}
"#);
        let get = |k| decl.block.body.get(k).unwrap().clone();
        assert_eq!(
            get("s"),
            Expr::Str("${var.name} %{ if x } é 😀 \u{202E} \"q\"".into())
        );
        assert_eq!(get("n"), Expr::Num("-2E+3".into()));
        assert_eq!(get("big"), Expr::Num("12345678901234567890123".into()));
        assert!(matches!(get("l"), Expr::List(v) if v.len() == 4));
        assert!(matches!(get("o"), Expr::Object(v) if v.len() == 2));
        assert!(matches!(get("j"), Expr::Call(n, _) if n == "jsonencode"));
        assert!(matches!(get("e"), Expr::Other(_)));
        assert_eq!(
            decl.block.body.blocks[0].body.get("r"),
            Some(&Expr::Ref("azurerm_vm.v.identity[0].principal_id".into()))
        );
        assert!(!decl.commented);
    }

    #[test]
    fn spans_keep_comments_and_crlf_bytes() {
        let text = "a {\r\n}\r\n\r\n# about b\r\nb { x = 1 } # after\r\n\r\n# tail\r\n";
        let all = parse(text).unwrap();
        let spans: Vec<_> = all.iter().map(|d| &text[d.span.clone()]).collect();
        assert_eq!(
            spans,
            [
                "a {\r\n}\r\n",
                "# about b\r\nb { x = 1 } # after\r\n",
                "# tail\r\n"
            ]
        );
        assert!(!all[0].commented && all[1].commented);
        assert!(!one("# TODO: ami\na {}\n").commented);
    }

    #[test]
    fn unfinished_text_and_caps_are_errors_with_a_line() {
        for (text, line) in [
            ("a {\n  s = \"x\n}\n", 2),
            ("a {\n", 1),
            ("a {\n x = <<E\n}\n", 2),
            ("a { x = [1 }\n", 1),
            ("x = 1\n", 1),
        ] {
            let e = parse(text).unwrap_err();
            assert_eq!(e.line, line, "{text:?}: {e:?}");
            assert!(!e.limit);
        }
        let deep = |n: usize| format!("a {{ x = {}{} }}", "[".repeat(n), "]".repeat(n));
        assert!(parse(&deep(MAX_DEPTH - 1)).is_ok());
        assert!(parse(&deep(MAX_DEPTH)).unwrap_err().limit);
        let many = |n| "resource \"t\" \"n\" {}\n".repeat(n);
        assert!(parse(&many(MAX_RESOURCES)).is_ok());
        assert!(parse(&many(MAX_RESOURCES + 1)).unwrap_err().limit);
        let big = |n| format!("{}a {{}}", "\n".repeat(n - 4));
        assert!(parse(&big(MAX_BYTES)).is_ok());
        assert!(parse(&big(MAX_BYTES + 1)).unwrap_err().limit);
    }

    /// Stands in for a fuzz run: seeded damage to real text must never panic or lose a byte
    /// order.
    #[test]
    fn damaged_text_never_panics() {
        let seed = "# c\nresource \"a\" \"b\" {\n  x = \"${y}\"\n  z = <<-E\n  }\n  E\n  l = [1, { k = f(\"é\") }]\n}\n";
        let pieces = [
            "{", "}", "\"", "${", "<<E\n", "/*", "#", "[", "(", "\\", "é", "\r", "=",
        ];
        let mut state: u64 = 0x2545_F491_4F6C_DD1D;
        let mut next = |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % n as u64) as usize
        };
        for _ in 0..30_000 {
            let mut text = seed.to_owned();
            for _ in 0..1 + next(5) {
                let mut at = next(text.len() + 1);
                while !text.is_char_boundary(at) {
                    at -= 1;
                }
                match next(3) {
                    0 => text.insert_str(at, pieces[next(pieces.len())]),
                    1 => text.truncate(at),
                    _ => {
                        if at < text.len() {
                            text.remove(at);
                        }
                    }
                }
            }
            if let Ok(all) = parse(&text) {
                let mut end = 0;
                for d in all {
                    assert!(d.span.start >= end && d.span.end <= text.len(), "{text:?}");
                    assert!(text.get(d.span.clone()).is_some(), "{text:?}");
                    end = d.span.end;
                }
            }
        }
    }
}
