//! Strict JSON for `json Id@{ ... }` tables: validation and the rows Mermaid draws.
//!
//! Own parser because the rows follow the order of the keys in the source, which `serde_json`
//! does not keep. Nesting is capped at [`MAX_DEPTH`] levels, so hostile input cannot overflow the
//! stack.

/// Deepest accepted nesting.
pub const MAX_DEPTH: usize = 64;

/// A parsed value; objects keep source order (a repeated key keeps its first position and its
/// last value, like `JSON.parse` plus Mermaid's order walk).
#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    /// `null`.
    Null,
    /// `true` / `false`.
    Bool(bool),
    /// A number as written.
    Num(String),
    /// A string, escapes decoded.
    Str(String),
    /// An array.
    Arr(Vec<Val>),
    /// An object.
    Obj(Vec<(String, Val)>),
}

struct P<'a> {
    b: &'a [u8],
    s: &'a str,
    at: usize,
}

impl<'a> P<'a> {
    fn ws(&mut self) {
        while matches!(self.b.get(self.at), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn eat(&mut self, c: u8) -> bool {
        (self.b.get(self.at) == Some(&c)).then(|| self.at += 1).is_some()
    }

    fn lit(&mut self, word: &str, v: Val) -> Result<Val, String> {
        if self.s[self.at..].starts_with(word) {
            self.at += word.len();
            Ok(v)
        } else {
            Err(format!("unexpected character at {}", self.at))
        }
    }

    fn value(&mut self, depth: usize) -> Result<Val, String> {
        if depth > MAX_DEPTH {
            return Err("JSON is nested too deeply".to_string());
        }
        self.ws();
        match self.b.get(self.at) {
            Some(b'{') => self.object(depth),
            Some(b'[') => self.array(depth),
            Some(b'"') => self.string().map(Val::Str),
            Some(b't') => self.lit("true", Val::Bool(true)),
            Some(b'f') => self.lit("false", Val::Bool(false)),
            Some(b'n') => self.lit("null", Val::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => Err(format!("unexpected character at {}", self.at)),
        }
    }

    fn object(&mut self, depth: usize) -> Result<Val, String> {
        self.at += 1;
        let mut out: Vec<(String, Val)> = Vec::new();
        self.ws();
        if self.eat(b'}') {
            return Ok(Val::Obj(out));
        }
        loop {
            self.ws();
            if self.b.get(self.at) != Some(&b'"') {
                return Err(format!("expected a key at {}", self.at));
            }
            let key = self.string()?;
            self.ws();
            if !self.eat(b':') {
                return Err(format!("expected `:` at {}", self.at));
            }
            let v = self.value(depth + 1)?;
            match out.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = v,
                None => out.push((key, v)),
            }
            self.ws();
            if self.eat(b',') {
                continue;
            }
            if self.eat(b'}') {
                return Ok(Val::Obj(out));
            }
            return Err(format!("expected `,` or `}}` at {}", self.at));
        }
    }

    fn array(&mut self, depth: usize) -> Result<Val, String> {
        self.at += 1;
        let mut out = Vec::new();
        self.ws();
        if self.eat(b']') {
            return Ok(Val::Arr(out));
        }
        loop {
            out.push(self.value(depth + 1)?);
            self.ws();
            if self.eat(b',') {
                continue;
            }
            if self.eat(b']') {
                return Ok(Val::Arr(out));
            }
            return Err(format!("expected `,` or `]` at {}", self.at));
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.at += 1;
        let mut out = String::new();
        loop {
            let Some(c) = self.s[self.at..].chars().next() else {
                return Err("unterminated string".to_string());
            };
            self.at += c.len_utf8();
            match c {
                '"' => return Ok(out),
                '\\' => {
                    let Some(e) = self.s[self.at..].chars().next() else {
                        return Err("unterminated string".to_string());
                    };
                    self.at += e.len_utf8();
                    match e {
                        '"' | '\\' | '/' => out.push(e),
                        'b' => out.push('\u{8}'),
                        'f' => out.push('\u{c}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let hex = self.s.get(self.at..self.at + 4).unwrap_or("");
                            let code = u32::from_str_radix(hex, 16)
                                .ok()
                                .filter(|_| hex.len() == 4 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
                                .ok_or("bad \\u escape")?;
                            self.at += 4;
                            out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                        }
                        _ => return Err("bad escape".to_string()),
                    }
                }
                c if (c as u32) < 0x20 => return Err("control character in string".to_string()),
                c => out.push(c),
            }
        }
    }

    fn number(&mut self) -> Result<Val, String> {
        let start = self.at;
        self.eat(b'-');
        match self.b.get(self.at) {
            Some(b'0') => self.at += 1,
            Some(b'1'..=b'9') => self.digits(),
            _ => return Err(format!("bad number at {start}")),
        }
        if self.eat(b'.') {
            if !matches!(self.b.get(self.at), Some(b'0'..=b'9')) {
                return Err(format!("bad number at {start}"));
            }
            self.digits();
        }
        if matches!(self.b.get(self.at), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.b.get(self.at), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if !matches!(self.b.get(self.at), Some(b'0'..=b'9')) {
                return Err(format!("bad number at {start}"));
            }
            self.digits();
        }
        Ok(Val::Num(self.s[start..self.at].to_string()))
    }

    fn digits(&mut self) {
        while matches!(self.b.get(self.at), Some(b'0'..=b'9')) {
            self.at += 1;
        }
    }
}

/// Parse `text`, which must be one JSON object.
pub fn parse_object(text: &str) -> Result<Val, String> {
    let mut p = P {
        b: text.as_bytes(),
        s: text,
        at: 0,
    };
    p.ws();
    if p.b.get(p.at) != Some(&b'{') {
        return Err("the JSON value must be an object".to_string());
    }
    let v = p.value(0)?;
    p.ws();
    if p.at != p.b.len() {
        return Err(format!("unexpected text after the object at {}", p.at));
    }
    Ok(v)
}

fn scalar(v: &Val) -> String {
    match v {
        Val::Null => "null".to_string(),
        Val::Bool(b) => b.to_string(),
        Val::Num(n) | Val::Str(n) => n.clone(),
        Val::Arr(_) | Val::Obj(_) => String::new(),
    }
}

/// The rows of the table: `(key, value)` pairs, flattened like Mermaid's `flattenJsonRows`
/// (`a.b` paths, `list[0]` for arrays of objects, an empty key for later items of a scalar
/// array, `{}` and `[]` for empty containers).
pub fn rows(v: &Val) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack: Vec<(String, &Val)> = vec![(String::new(), v)];
    while let Some((path, cur)) = stack.pop() {
        match cur {
            Val::Arr(items) if items.is_empty() => out.push((path, "[]".to_string())),
            Val::Arr(items) => {
                let scalars = items
                    .iter()
                    .all(|i| !matches!(i, Val::Arr(_) | Val::Obj(_)));
                if scalars {
                    for (i, it) in items.iter().enumerate() {
                        let key = if i == 0 { path.clone() } else { String::new() };
                        out.push((key, scalar(it)));
                    }
                } else {
                    for (i, it) in items.iter().enumerate().rev() {
                        stack.push((format!("{path}[{i}]"), it));
                    }
                }
            }
            Val::Obj(fields) if fields.is_empty() => out.push((path, "{}".to_string())),
            Val::Obj(fields) => {
                for (k, it) in fields.iter().rev() {
                    let child = if path.is_empty() {
                        k.clone()
                    } else {
                        format!("{path}.{k}")
                    };
                    stack.push((child, it));
                }
            }
            other => out.push((path, scalar(other))),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_follow_source_order_and_flatten() {
        let v = parse_object(
            r#"{ "2": "second", "1": "first", "colors": ["Red", "Green"], "address": { "city": "Oslo" },
                 "items": [{ "name": "Book" }], "e": {}, "a": [], "n": null, "ok": true, "c": 3 }"#,
        )
        .unwrap();
        let r = rows(&v);
        let keys: Vec<&str> = r.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            keys,
            ["2", "1", "colors", "", "address.city", "items[0].name", "e", "a", "n", "ok", "c"]
        );
        assert_eq!(r[3].1, "Green");
        assert_eq!(r[6].1, "{}");
        assert_eq!(r[7].1, "[]");
    }

    #[test]
    fn rejects_what_json_parse_rejects() {
        for bad in ["[1]", "{", "{\"a\":}", "{\"a\":1,}", "{'a':1}", "{\"a\":01}", "{\"a\":1} x"] {
            assert!(parse_object(bad).is_err(), "{bad}");
        }
        assert!(parse_object("{}").is_ok());
        let deep = format!("{}{}", "{\"a\":".repeat(200), "1".to_string() + &"}".repeat(200));
        assert!(parse_object(&deep).is_err());
    }
}
