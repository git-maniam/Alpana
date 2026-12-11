//! The ZenUML statement grammar. One statement is one line (a `@return` marker may sit on the
//! line before its message). Expressions, arguments and conditions are opaque text between
//! balanced parentheses.

use super::model::{
    Assign, Async, Branch, BranchWord, Create, Decl, Frag, ItemKind, Ret, Sync as SyncMsg,
};
use super::parser::{Family, Frame, P};
use super::syntax::{
    blanks, code_part, comment_start, ident_len, is_fragment, line_end, name_len, needs_cond,
    paren_end, takes_cond, RESERVED,
};
use alp_mermaid_common::scan::MAX_DEPTH;

/// A statement that does not parse: code and message.
type Fail = (&'static str, String);
/// A parsed statement and its end, as a byte offset into the line it was read from.
type Parsed = Result<(ItemKind, usize), Fail>;

fn fail<T>(code: &'static str, msg: impl Into<String>) -> Result<T, Fail> {
    Err((code, msg.into()))
}

/// `Type x =` or `x =` at the start of `line`: the assignment and the offset after the `=` and
/// the blanks that follow it.
fn parse_assign(line: &str) -> Option<(Assign, usize)> {
    let n1 = ident_len(line);
    if n1 == 0 || RESERVED.contains(&&line[..n1]) {
        return None;
    }
    let eq = |s: &str| s.starts_with('=') && !s[1..].starts_with(['=', '>']);
    let j = n1 + blanks(&line[n1..]);
    if eq(&line[j..]) {
        let end = j + 1 + blanks(&line[j + 1..]);
        let var = line[..n1].to_owned();
        return Some((Assign { ty: None, var }, end));
    }
    if j == n1 {
        return None;
    }
    let n2 = ident_len(&line[j..]);
    let k = j + n2 + blanks(&line[j + n2..]);
    if n2 > 0 && !RESERVED.contains(&&line[j..j + n2]) && eq(&line[k..]) {
        let end = k + 1 + blanks(&line[k + 1..]);
        let a = Assign {
            ty: Some(line[..n1].to_owned()),
            var: line[j..j + n2].to_owned(),
        };
        return Some((a, end));
    }
    None
}

/// True when `m` is a method chain this grammar reads back as one: `a`, `a.b`, `"two words"`,
/// `a(1).b`.
pub(super) fn valid_method(m: &str) -> bool {
    let mut pos = 0;
    loop {
        let n = name_len(&m[pos..]);
        if n == 0 || RESERVED.contains(&&m[pos..pos + n]) {
            return false;
        }
        pos += n;
        if m[pos..].starts_with('(') {
            match paren_end(m, pos) {
                Some(c) => pos = c + 1,
                None => return false,
            }
        }
        if m[pos..].starts_with('.') {
            pos += 1;
            continue;
        }
        return pos == m.len();
    }
}

/// Split the text of a message label into the method and the text inside its last
/// parentheses. A method that is not a valid chain (`two words`) is written as a string.
pub(super) fn split_signature(text: &str) -> (String, Option<String>) {
    let t = text.trim();
    if t.ends_with(')') {
        for (i, c) in t.char_indices() {
            if c == '(' && paren_end(t, i) == Some(t.len() - 1) {
                let m = t[..i].trim_end();
                if valid_method(m) {
                    return (m.to_owned(), Some(t[i + 1..t.len() - 1].trim().to_owned()));
                }
            }
        }
    }
    if valid_method(t) {
        (t.to_owned(), None)
    } else {
        (format!("\"{}\"", t.replace(['"', '\n', '\r'], "")), None)
    }
}

/// What follows the main part of a statement: nothing, `;` or `{`. Returns whether a block
/// opens and the statement's end (before a trailing comment and trailing blanks).
fn tail(line: &str, from: usize) -> Result<(bool, usize), Fail> {
    let rest = &line[from..];
    let c = code_part(rest);
    match c.trim() {
        "" | ";" => Ok((false, from + c.len())),
        "{" => Ok((true, from + c.len())),
        other => {
            let shown: String = other.chars().take(24).collect();
            fail("bad-statement", format!("Unexpected `{shown}` here: one statement per line, and a block's `{{` goes at the end of its line."))
        }
    }
}

fn reserved_name(name: &str) -> Result<(), Fail> {
    if RESERVED.contains(&name) {
        return fail("bad-statement", format!("`{name}` is a ZenUML keyword and cannot be used as a name here."));
    }
    Ok(())
}

/// A participant line (see [`Decl`]); `None` when the line is not one.
fn parse_decl(line: &str, in_head: bool) -> Option<Result<(Decl, usize), Fail>> {
    let mut d = Decl::default();
    let mut i = 0;
    if let Some(rest) = line.strip_prefix('@') {
        let w = ident_len(rest);
        if w == 0 {
            return Some(fail("bad-statement", "Expected an annotator name after `@`."));
        }
        d.annot = Some(line[1..=w].to_owned());
        i = 1 + w + blanks(&line[1 + w..]);
    }
    if line[i..].starts_with("<<") {
        let Some(e) = line[i..].find(">>") else {
            return Some(fail("bad-statement", "A stereotype `<<x>>` is not closed."));
        };
        d.stereo = Some(line[i..i + e + 2].to_owned());
        i += e + 2 + blanks(&line[i + e + 2..]);
    }
    let marked = d.annot.is_some() || d.stereo.is_some();
    let n = name_len(&line[i..]);
    if n == 0 {
        return marked.then(|| fail("bad-statement", "Expected a participant name."));
    }
    d.name = line[i..i + n].to_owned();
    i += n;
    let mut mods = false;
    loop {
        let sp = blanks(&line[i..]);
        let r = &line[i + sp..];
        if r.is_empty() || comment_start(r) == Some(0) || sp == 0 {
            break;
        }
        let digits = r.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && d.width.is_none() && d.alias.is_none() && d.color.is_none() {
            d.width = Some(r[..digits].to_owned());
        } else if r.starts_with("as") && blanks(&r[2..]) > 0 && d.alias.is_none() && d.color.is_none() {
            let k = 2 + blanks(&r[2..]);
            let an = name_len(&r[k..]);
            if an == 0 {
                return Some(fail("bad-statement", "Expected a name after `as`."));
            }
            d.alias = Some(r[k..k + an].to_owned());
            i += sp + k + an;
            mods = true;
            continue;
        } else if r.starts_with('#') && d.color.is_none() {
            let hex = r[1..].bytes().take_while(u8::is_ascii_alphanumeric).count();
            if hex == 0 {
                break;
            }
            d.color = Some(r[..=hex].to_owned());
            i += sp + 1 + hex;
            mods = true;
            continue;
        } else {
            break;
        }
        i += sp + digits;
        mods = true;
    }
    if !code_part(&line[i..]).is_empty() {
        return marked.then(|| fail("bad-statement", "Unexpected text after the participant."));
    }
    if marked || mods {
        if !in_head {
            return Some(fail("late-declaration", "Declare participants before the first message."));
        }
    } else if !in_head {
        return None;
    }
    if let Err(e) = reserved_name(&d.name) {
        return Some(Err(e));
    }
    Some(Ok((d, i)))
}

/// An async or sync message in `body` (after any assignment).
fn message(body: &str, assign: Option<Assign>) -> Parsed {
    let n1 = name_len(body);
    if n1 == 0 {
        return fail("bad-statement", "Expected a message, a participant or a block.");
    }
    reserved_name(&body[..n1])?;
    let name1 = body[..n1].to_owned();
    let i = n1 + blanks(&body[n1..]);
    let mut from = None;
    let mut func = 0;
    if body[i..].starts_with("->") {
        let j = i + 2 + blanks(&body[i + 2..]);
        let n2 = name_len(&body[j..]);
        if n2 == 0 {
            return fail("bad-statement", "Expected a participant name after `->`.");
        }
        let k = j + n2 + blanks(&body[j + n2..]);
        if assign.is_none() && body[k..].starts_with(':') {
            reserved_name(&body[j..j + n2])?;
            let a = Async {
                reply: None,
                from: Some(name1),
                to: body[j..j + n2].to_owned(),
                text: body[k + 1..].trim().to_owned(),
            };
            return Ok((ItemKind::Async(a), body.trim_end().len()));
        }
        from = Some(name1);
        func = j;
    } else if assign.is_none() && body[i..].starts_with(':') {
        let a = Async {
            reply: None,
            from: None,
            to: name1,
            text: body[i + 1..].trim().to_owned(),
        };
        return Ok((ItemKind::Async(a), body.trim_end().len()));
    }
    // A synchronous message: a chain of signatures.
    let f = &body[func..];
    let mut segs: Vec<(String, Option<String>)> = Vec::new();
    let mut pos = 0;
    loop {
        let n = name_len(&f[pos..]);
        if n == 0 {
            return fail("bad-statement", "Expected a method name.");
        }
        reserved_name(&f[pos..pos + n])?;
        let name = f[pos..pos + n].to_owned();
        pos += n;
        let mut args = None;
        if f[pos..].starts_with('(') {
            let Some(close) = paren_end(f, pos) else {
                return fail("bad-statement", "The parentheses are not closed on this line.");
            };
            args = Some(f[pos + 1..close].trim().to_owned());
            pos = close + 1;
        }
        segs.push((name, args));
        if f[pos..].starts_with('.') {
            pos += 1;
            continue;
        }
        break;
    }
    let (to, rest) = if segs.len() >= 2 && segs[0].1.is_none() {
        (Some(segs[0].0.clone()), &segs[1..])
    } else {
        (None, &segs[..])
    };
    let Some(((last, args), init)) = rest.split_last() else {
        return fail("bad-statement", "Expected a method name.");
    };
    let mut method = String::new();
    for (name, a) in init {
        method.push_str(name);
        if let Some(a) = a {
            method.push_str(&format!("({a})"));
        }
        method.push('.');
    }
    method.push_str(last);
    let (block, end) = tail(body, func + pos)?;
    let s = SyncMsg { assign, from, to, method, args: args.clone(), block };
    Ok((ItemKind::Sync(s), end))
}

/// A `new` statement in `body` (after any assignment); `None` when it is not one.
fn creation(body: &str, assign: Option<Assign>) -> Option<Parsed> {
    let rest = body.strip_prefix("new")?;
    let sp = blanks(rest);
    if sp == 0 {
        return None;
    }
    let off = 3 + sp;
    let n = name_len(&body[off..]);
    if n == 0 {
        return Some(fail("bad-statement", "Expected a name after `new`."));
    }
    let name = body[off..off + n].to_owned();
    let mut pos = off + n;
    let mut args = None;
    if body[pos..].starts_with('(') {
        let Some(close) = paren_end(body, pos) else {
            return Some(fail("bad-statement", "The parentheses are not closed on this line."));
        };
        args = Some(body[pos + 1..close].trim().to_owned());
        pos = close + 1;
    }
    Some(tail(body, pos).map(|(block, end)| {
        (ItemKind::Create(Create { assign, name, args, block }), end)
    }))
}

/// A fragment line (`while(c) {`, `opt {`); `None` when `line` is not one.
fn fragment(line: &str, word: &str) -> Option<Parsed> {
    if !is_fragment(word) {
        return None;
    }
    let after = word.len() + blanks(&line[word.len()..]);
    let r = &line[after..];
    if !(r.starts_with(['(', '{']) || code_part(r).is_empty()) {
        return None;
    }
    let mut cond = None;
    let mut pos = after;
    if r.starts_with('(') {
        let Some(close) = paren_end(line, after) else {
            return Some(fail("bad-statement", "The parentheses are not closed on this line."));
        };
        cond = Some(line[after + 1..close].trim().to_owned());
        pos = close + 1;
    }
    if needs_cond(word) && cond.as_deref().is_none_or(str::is_empty) {
        return Some(fail("bad-statement", format!("`{word}` needs a condition in parentheses.")));
    }
    if !takes_cond(word) && cond.is_some() {
        return Some(fail("bad-statement", format!("`{word}` takes no condition.")));
    }
    Some(match tail(line, pos) {
        Ok((true, end)) => Ok((ItemKind::Open(Frag { kw: word.to_owned(), cond }), end)),
        Ok(_) => fail("bad-statement", format!("`{word}` opens a block: put the `{{` on the same line.")),
        Err(e) => Err(e),
    })
}

/// A `}` line: a close, or `} else {`, `} else if(c) {`, `} catch(e) {`, `} finally {`.
fn close(line: &str) -> Parsed {
    let after = 1 + blanks(&line[1..]);
    let r = &line[after..];
    if code_part(r).is_empty() {
        return Ok((ItemKind::Close, 1));
    }
    let w = ident_len(r);
    let (word, mut pos) = (&r[..w], after + w);
    let mut cond = None;
    let kind = match word {
        "else" => {
            let p = pos + blanks(&line[pos..]);
            let w2 = ident_len(&line[p..]);
            if &line[p..p + w2] == "if" {
                let open = p + w2 + blanks(&line[p + w2..]);
                if !line[open..].starts_with('(') {
                    return fail("bad-statement", "`else if` needs a condition in parentheses.");
                }
                let Some(c) = paren_end(line, open) else {
                    return fail("bad-statement", "The parentheses are not closed on this line.");
                };
                cond = Some(line[open + 1..c].trim().to_owned());
                pos = c + 1;
                if cond.as_deref().is_some_and(str::is_empty) {
                    return fail("bad-statement", "`else if` needs a condition in parentheses.");
                }
                BranchWord::ElseIf
            } else {
                BranchWord::Else
            }
        }
        "catch" | "finally" => {
            let open = pos + blanks(&line[pos..]);
            if word == "catch" && line[open..].starts_with('(') {
                let Some(c) = paren_end(line, open) else {
                    return fail("bad-statement", "The parentheses are not closed on this line.");
                };
                cond = Some(line[open + 1..c].trim().to_owned());
                pos = c + 1;
            }
            if word == "catch" { BranchWord::Catch } else { BranchWord::Finally }
        }
        _ => return fail("bad-statement", "Only `else`, `catch` or `finally` can follow `}` on its line."),
    };
    match tail(line, pos)? {
        (true, end) => Ok((ItemKind::Branch(Branch { word: kind, cond }), end)),
        _ => fail("bad-statement", "A branch opens a block: put the `{` on the same line."),
    }
}

impl P<'_> {
    /// The statement at `start` (a line start after the indentation): its kind and end.
    fn parse_stmt(&self, start: usize) -> Result<(ItemKind, usize), Fail> {
        let eol = line_end(self.src, start);
        let line = &self.src[start..eol];
        let at = |(k, end): (ItemKind, usize)| (k, start + end);
        if line.starts_with('}') {
            return close(line).map(at);
        }
        let wl = ident_len(line);
        let word = &line[..wl];
        let after = &line[wl..];
        if word == "title" && (after.is_empty() || after.starts_with([' ', '\t'])) {
            let end = line.trim_end().len();
            return Ok((ItemKind::Title(after.trim().to_owned()), start + end));
        }
        if word == "return" {
            let rest = after.trim_start();
            let off = line.len() - rest.len();
            let code = code_part(rest);
            let expr = code.strip_suffix(';').unwrap_or(code).trim_end();
            let end = start + off + code.len();
            return Ok((ItemKind::Return(Ret { expr: expr.to_owned() }), end));
        }
        if let Some(r) = fragment(line, word) {
            return r.map(at);
        }
        if let Some(rest) = line.strip_prefix('@') {
            let w = ident_len(rest);
            let marker = &line[..=w];
            if marker.eq_ignore_ascii_case("@return") || marker.eq_ignore_ascii_case("@reply") {
                return self.reply_message(start, marker);
            }
        }
        let (assign, off) = match parse_assign(line) {
            Some((a, n)) => (Some(a), n),
            None => (None, 0),
        };
        let body = &line[off..];
        if let Some(r) = creation(body, assign.clone()) {
            return r.map(|(k, end)| (k, start + off + end));
        }
        if assign.is_none() {
            if let Some(r) = parse_decl(line, self.in_head) {
                return r.map(|(d, end)| (ItemKind::Decl(d), start + end));
            }
        }
        message(body, assign).map(|(k, end)| (k, start + off + end))
    }

    /// `@return` or `@reply` and the async message that follows (same line or next).
    fn reply_message(&self, start: usize, marker: &str) -> Result<(ItemKind, usize), Fail> {
        let bytes = self.src.as_bytes();
        let mut p = start + marker.len();
        while bytes.get(p).is_some_and(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n')) {
            p += 1;
        }
        let eol = line_end(self.src, p);
        let rest = &self.src[p..eol];
        match message(rest, None) {
            Ok((ItemKind::Async(mut a), n)) => {
                a.reply = Some(marker.to_owned());
                Ok((ItemKind::Async(a), p + n))
            }
            Ok(_) => fail("bad-reply", format!("`{marker}` goes in front of an async message (`A->B: text`).")),
            Err(e) => Err(e),
        }
    }

    /// Parse and record the statement at `start`. Returns the position after it.
    pub(super) fn stmt(&mut self, start: usize) -> usize {
        let eol = line_end(self.src, start);
        match self.parse_stmt(start) {
            Ok((kind, end)) => self.accept(kind, start, end.max(start + 1)),
            Err((code, msg)) => {
                let end = (start + self.src[start..eol].trim_end().len()).max(start + 1);
                let d = Self::err(start..end, code, msg);
                self.error_stmt(start, end, d)
            }
        }
    }

    /// Check what the statement does to the block stack, then add it.
    fn accept(&mut self, kind: ItemKind, start: usize, end: usize) -> usize {
        let bad = |this: &mut Self, code: &'static str, msg: &str| {
            let d = Self::err(start..end, code, msg);
            this.error_stmt(start, end, d)
        };
        match &kind {
            ItemKind::Close => {
                if self.stack.pop().is_none() {
                    return bad(self, "unbalanced-close", "This `}` closes nothing.");
                }
            }
            ItemKind::Branch(b) => {
                let ok = match self.stack.last() {
                    Some(f) => match (f.family, b.word, f.last) {
                        (Family::If, BranchWord::ElseIf | BranchWord::Else, last) => {
                            last != Some(BranchWord::Else)
                        }
                        (Family::Try, BranchWord::Catch, last) => last != Some(BranchWord::Finally),
                        (Family::Try, BranchWord::Finally, last) => last != Some(BranchWord::Finally),
                        _ => false,
                    },
                    None => false,
                };
                if !ok {
                    return bad(
                        self,
                        "bad-branch",
                        "This branch does not belong here: `else` follows `if`, `catch` and `finally` follow `try`, each in its order.",
                    );
                }
                if let Some(f) = self.stack.last_mut() {
                    f.last = Some(b.word);
                }
            }
            k if matches!(k, ItemKind::Sync(_) | ItemKind::Create(_) | ItemKind::Open(_)) => {
                let family = match k {
                    ItemKind::Open(f) if f.kw == "if" => Family::If,
                    ItemKind::Open(f) if f.kw == "try" => Family::Try,
                    ItemKind::Open(_) => Family::Other,
                    _ => Family::Plain,
                };
                let opens = match k {
                    ItemKind::Sync(s) => s.block,
                    ItemKind::Create(c) => c.block,
                    _ => true,
                };
                if opens {
                    if self.stack.len() >= MAX_DEPTH {
                        return bad(self, "nesting-too-deep", "Blocks are nested too deeply (limit 1,000).");
                    }
                    self.stack.push(Frame { at: start..end, family, last: None });
                }
            }
            _ => {}
        }
        self.push_item(kind, start, end)
    }
}
