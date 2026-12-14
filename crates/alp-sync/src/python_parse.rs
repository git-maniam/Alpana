//! Reads a safe subset of Python (`graphviz` and `diagrams` programs) into an [`ImportGraph`]
//! (spec §9.9, ADR-0026).
//!
//! Nothing is ever executed or evaluated. The text is tokenised, split into statements and each
//! statement is matched against a fixed list of shapes: imports, `with Diagram(...)`,
//! `with Cluster(...)`, `Digraph(...)`, `g.node(...)`, `g.edge(...)`, `g.subgraph(...)`, and
//! `a >> Edge() >> b` chains. Anything else (`def`, `for`, `exec`, `os.system`, f-strings, ...) is
//! skipped and listed in [`Parsed::ignored`]. Values are literals only. Input is capped at
//! 10 MiB, nesting at [`MAX_DEPTH`], and the graph at the same counts a canvas accepts.

use alp_core::{ImportEdge, ImportGraph, ImportGroup, ImportNode};
use std::collections::HashMap;

/// Largest accepted source.
pub const MAX_INPUT: usize = 10 * 1024 * 1024;
/// Deepest block or bracket nesting that is read.
pub const MAX_DEPTH: usize = 64;
/// Most nodes, groups or edges taken.
pub const MAX_NODES: usize = 2_000;
/// Most edges taken.
pub const MAX_EDGES: usize = 5_000;
/// Most ignored statements that are listed.
const MAX_IGNORED: usize = 200;

/// Which library the program is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flavor {
    /// The `graphviz` package.
    Graphviz,
    /// The `diagrams` package.
    Diagrams,
}

/// What a program contained.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    /// The library it is for.
    pub flavor: Flavor,
    /// The graph read from it.
    pub graph: ImportGraph,
    /// Statements that were left out: (1-based line, why).
    pub ignored: Vec<(usize, String)>,
    /// How many statements were left out (the list above is capped).
    pub ignored_total: usize,
}

/// Why nothing could be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ParseError {
    /// Over 10 MiB.
    #[error("the code is larger than 10 MB")]
    TooLarge,
    /// No `graphviz` or `diagrams` graph in it.
    #[error("no graphviz or diagrams graph found")]
    NoGraph,
}

/// Whether `src` looks like a `graphviz` or `diagrams` program (its first statements import one).
#[must_use]
pub fn looks_like_python(src: &str) -> bool {
    src.lines().take(60).any(|l| {
        let l = l.trim_start();
        [
            "from graphviz",
            "import graphviz",
            "from diagrams",
            "import diagrams",
        ]
        .iter()
        .any(|p| l.starts_with(p))
    })
}

// ---- tokens -----------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Name(String),
    Str(String),
    Num,
    Op(&'static str),
    /// Something that is not read (f-string, bytes, stray character, unterminated string).
    Bad,
}

struct Line {
    no: usize,
    indent: usize,
    toks: Vec<Tok>,
}

const OPS3: [&str; 0] = [];
const OPS2: [&str; 11] = [
    ">>", "<<", "**", "->", "==", "!=", "<=", ">=", ":=", "//", "+=",
];
const OPS1: &str = "()[]{},:.=+-*/@%<>&|^~;!";

fn static_op(s: &str) -> Option<&'static str> {
    OPS2.iter()
        .chain(OPS3.iter())
        .copied()
        .find(|o| *o == s)
        .or_else(|| {
            OPS1.char_indices()
                .find(|(i, _)| s.len() == 1 && OPS1[*i..].starts_with(s))
                .map(|(i, _)| &OPS1[i..i + 1])
        })
}

/// Split `src` into logical lines (continued inside brackets and after a backslash).
fn tokenize(src: &str) -> Vec<Line> {
    let chars: Vec<char> = src.chars().collect();
    let n = chars.len();
    let mut lines = Vec::new();
    let mut i = 0;
    let mut line_no = 1;
    let mut toks: Vec<Tok> = Vec::new();
    let mut depth = 0usize;
    let mut start_no = 1;
    let mut indent = 0usize;
    let mut at_start = true;
    let finish = |toks: &mut Vec<Tok>, lines: &mut Vec<Line>, indent: usize, start_no: usize| {
        if !toks.is_empty() {
            lines.push(Line {
                no: start_no,
                indent,
                toks: std::mem::take(toks),
            });
        }
    };
    while i < n {
        let c = chars[i];
        if at_start && toks.is_empty() && depth == 0 {
            // Measure the indentation of a new logical line.
            let mut w = 0;
            while i < n && (chars[i] == ' ' || chars[i] == '\t') {
                w += if chars[i] == '\t' { 8 } else { 1 };
                i += 1;
            }
            indent = w;
            start_no = line_no;
            at_start = false;
            continue;
        }
        match c {
            '\r' => i += 1,
            '\n' => {
                line_no += 1;
                i += 1;
                if depth == 0 {
                    finish(&mut toks, &mut lines, indent, start_no);
                    at_start = true;
                }
            }
            ' ' | '\t' | '\x0c' => i += 1,
            '\\' if chars.get(i + 1) == Some(&'\n')
                || (chars.get(i + 1) == Some(&'\r') && chars.get(i + 2) == Some(&'\n')) =>
            {
                i += if chars[i + 1] == '\r' { 3 } else { 2 };
                line_no += 1;
            }
            '#' => {
                while i < n && chars[i] != '\n' {
                    i += 1;
                }
            }
            '"' | '\'' => {
                let (tok, next, newlines) = read_string(&chars, i, None);
                toks.push(tok);
                line_no += newlines;
                i = next;
            }
            c if c.is_alphabetic() || c == '_' => {
                let s = i;
                while i < n && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let word: String = chars[s..i].iter().collect();
                let lower = word.to_ascii_lowercase();
                let is_prefix = word.len() <= 2
                    && word.chars().all(|c| c.is_ascii_alphabetic())
                    && matches!(chars.get(i), Some('"' | '\''));
                if is_prefix {
                    let (tok, next, newlines) = read_string(&chars, i, Some(&lower));
                    toks.push(tok);
                    line_no += newlines;
                    i = next;
                } else {
                    toks.push(Tok::Name(word));
                }
            }
            c if c.is_ascii_digit() => {
                while i < n && (chars[i].is_alphanumeric() || chars[i] == '.' || chars[i] == '_') {
                    i += 1;
                }
                toks.push(Tok::Num);
            }
            c => {
                let two: String = chars[i..(i + 2).min(n)].iter().collect();
                if let Some(op) = static_op(&two).filter(|_| two.chars().count() == 2) {
                    toks.push(Tok::Op(op));
                    i += 2;
                } else if let Some(op) = static_op(&c.to_string()) {
                    match op {
                        "(" | "[" | "{" => depth += 1,
                        ")" | "]" | "}" => depth = depth.saturating_sub(1),
                        _ => {}
                    }
                    toks.push(Tok::Op(op));
                    i += 1;
                } else {
                    toks.push(Tok::Bad);
                    i += 1;
                }
            }
        }
    }
    finish(&mut toks, &mut lines, indent, start_no);
    lines
}

/// Read the string literal that starts at `chars[at]` (the quote). `prefix` is its lower-case
/// prefix letters. Returns the token, the next index and how many newlines it spanned.
fn read_string(chars: &[char], at: usize, prefix: Option<&str>) -> (Tok, usize, usize) {
    let n = chars.len();
    let quote = chars[at];
    let prefix = prefix.unwrap_or("");
    let readable = prefix.chars().all(|c| c == 'r' || c == 'u');
    let raw = prefix.contains('r');
    let triple = chars.get(at + 1) == Some(&quote) && chars.get(at + 2) == Some(&quote);
    let mut i = at + if triple { 3 } else { 1 };
    let mut out = String::new();
    let mut newlines = 0;
    let mut ok = readable;
    loop {
        let Some(&c) = chars.get(i) else {
            return (Tok::Bad, n, newlines);
        };
        if c == quote
            && (!triple || (chars.get(i + 1) == Some(&quote) && chars.get(i + 2) == Some(&quote)))
        {
            i += if triple { 3 } else { 1 };
            break;
        }
        if c == '\n' {
            newlines += 1;
            if !triple {
                return (Tok::Bad, i, newlines - 1);
            }
        }
        if c == '\\' && !raw {
            let Some(&e) = chars.get(i + 1) else {
                return (Tok::Bad, n, newlines);
            };
            i += 2;
            match e {
                '\\' | '\'' | '"' => out.push(e),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '\n' => newlines += 1,
                'x' | 'u' | 'U' => {
                    let want = match e {
                        'x' => 2,
                        'u' => 4,
                        _ => 8,
                    };
                    let hex: String = chars[i..(i + want).min(n)].iter().collect();
                    match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                        Some(ch) if hex.len() == want => {
                            out.push(ch);
                            i += want;
                        }
                        _ => ok = false,
                    }
                }
                _ => ok = false,
            }
            continue;
        }
        out.push(c);
        i += 1;
    }
    if ok {
        (Tok::Str(out), i, newlines)
    } else {
        (Tok::Bad, i, newlines)
    }
}

// ---- expressions ------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Ex {
    Str(String),
    Num,
    Name(String),
    Attr(Box<Ex>, String),
    Call(Box<Ex>, Vec<Ex>, Vec<(String, Ex)>),
    List(Vec<Ex>),
    Dict(Vec<(Ex, Ex)>),
    /// `a >> b`, `a << b`, `a - b`.
    Bin(Box<Ex>, &'static str, Box<Ex>),
}

struct Parser<'a> {
    toks: &'a [Tok],
    pos: usize,
}

type R<T> = Result<T, ()>;
/// Positional and keyword arguments of a call.
type Args = (Vec<Ex>, Vec<(String, Ex)>);

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn eat_op(&mut self, op: &str) -> bool {
        if self.peek() == Some(&Tok::Op(static_op(op).unwrap_or(""))) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn done(&self) -> bool {
        self.pos >= self.toks.len()
    }

    fn expr(&mut self, depth: usize) -> R<Ex> {
        if depth > MAX_DEPTH {
            return Err(());
        }
        let mut left = self.postfix(depth)?;
        loop {
            let op = match self.peek() {
                Some(Tok::Op(">>")) => ">>",
                Some(Tok::Op("<<")) => "<<",
                Some(Tok::Op("-")) => "-",
                _ => break,
            };
            self.pos += 1;
            let right = self.postfix(depth)?;
            left = Ex::Bin(Box::new(left), op, Box::new(right));
        }
        Ok(left)
    }

    fn postfix(&mut self, depth: usize) -> R<Ex> {
        let mut e = self.primary(depth)?;
        loop {
            if self.eat_op(".") {
                match self.peek() {
                    Some(Tok::Name(n)) => {
                        let n = n.clone();
                        self.pos += 1;
                        e = Ex::Attr(Box::new(e), n);
                    }
                    _ => return Err(()),
                }
            } else if self.eat_op("(") {
                let (args, kwargs) = self.args(depth + 1)?;
                e = Ex::Call(Box::new(e), args, kwargs);
            } else {
                return Ok(e);
            }
        }
    }

    /// Arguments up to and including the closing `)`.
    fn args(&mut self, depth: usize) -> R<Args> {
        let mut args = Vec::new();
        let mut kwargs = Vec::new();
        loop {
            if self.eat_op(")") {
                return Ok((args, kwargs));
            }
            if let (Some(Tok::Name(k)), Some(Tok::Op("="))) =
                (self.toks.get(self.pos), self.toks.get(self.pos + 1))
            {
                let k = k.clone();
                self.pos += 2;
                kwargs.push((k, self.expr(depth)?));
            } else {
                if matches!(self.peek(), Some(Tok::Op("*" | "**"))) {
                    return Err(());
                }
                args.push(self.expr(depth)?);
            }
            if !self.eat_op(",") && self.peek() != Some(&Tok::Op(")")) {
                return Err(());
            }
        }
    }

    fn primary(&mut self, depth: usize) -> R<Ex> {
        if depth > MAX_DEPTH {
            return Err(());
        }
        match self.peek().cloned() {
            Some(Tok::Str(mut s)) => {
                self.pos += 1;
                while let Some(Tok::Str(more)) = self.peek() {
                    s.push_str(more);
                    self.pos += 1;
                }
                Ok(Ex::Str(s))
            }
            Some(Tok::Num) => {
                self.pos += 1;
                Ok(Ex::Num)
            }
            Some(Tok::Name(n)) => {
                self.pos += 1;
                Ok(Ex::Name(n))
            }
            Some(Tok::Op("-")) => {
                self.pos += 1;
                match self.peek() {
                    Some(Tok::Num) => {
                        self.pos += 1;
                        Ok(Ex::Num)
                    }
                    _ => Err(()),
                }
            }
            Some(Tok::Op("(")) => {
                self.pos += 1;
                // A parenthesised expression or a tuple (read like a list).
                let mut items = Vec::new();
                let mut tuple = false;
                loop {
                    if self.eat_op(")") {
                        break;
                    }
                    items.push(self.expr(depth + 1)?);
                    if self.eat_op(",") {
                        tuple = true;
                    } else if self.peek() != Some(&Tok::Op(")")) {
                        return Err(());
                    }
                }
                if tuple || items.is_empty() {
                    Ok(Ex::List(items))
                } else {
                    Ok(items.remove(0))
                }
            }
            Some(Tok::Op("[")) => {
                self.pos += 1;
                let mut items = Vec::new();
                loop {
                    if self.eat_op("]") {
                        return Ok(Ex::List(items));
                    }
                    items.push(self.expr(depth + 1)?);
                    if !self.eat_op(",") && self.peek() != Some(&Tok::Op("]")) {
                        return Err(());
                    }
                }
            }
            Some(Tok::Op("{")) => {
                self.pos += 1;
                let mut items = Vec::new();
                loop {
                    if self.eat_op("}") {
                        return Ok(Ex::Dict(items));
                    }
                    let k = self.expr(depth + 1)?;
                    if !self.eat_op(":") {
                        return Err(());
                    }
                    items.push((k, self.expr(depth + 1)?));
                    if !self.eat_op(",") && self.peek() != Some(&Tok::Op("}")) {
                        return Err(());
                    }
                }
            }
            _ => Err(()),
        }
    }
}

fn parse_expr(toks: &[Tok]) -> R<Ex> {
    let mut p = Parser { toks, pos: 0 };
    let e = p.expr(0)?;
    if p.done() {
        Ok(e)
    } else {
        Err(())
    }
}

// ---- statements -------------------------------------------------------------------------------

/// What an imported or assigned name stands for.
#[derive(Debug, Clone, PartialEq)]
enum Sym {
    /// `graphviz` the module.
    GraphvizModule,
    /// `Digraph` (directed) or `Graph`.
    GraphCtor {
        directed: bool,
    },
    Diagram,
    Cluster,
    Edge,
    /// A node class of `diagrams`: (module, class).
    Class(String, String),
    /// A graph variable: the group it adds to (`None` is the top level).
    Graph(Option<usize>),
    /// A node variable.
    Node(usize),
}

struct Reader {
    out: ImportGraph,
    syms: HashMap<String, Sym>,
    keys: HashMap<String, usize>,
    ignored: Vec<(usize, String)>,
    ignored_total: usize,
    flavor: Option<Flavor>,
    anon: usize,
}

/// An edge's attributes while a chain is read.
#[derive(Default, Clone)]
struct EdgeAttrs {
    label: String,
}

impl Reader {
    fn ignore(&mut self, line: usize, why: &str) {
        self.ignored_total += 1;
        if self.ignored.len() < MAX_IGNORED {
            self.ignored.push((line, why.to_owned()));
        }
    }

    fn node(&mut self, key: &str, label: &str, scope: Option<usize>) -> Option<usize> {
        if let Some(&i) = self.keys.get(key) {
            if !label.is_empty() {
                label.clone_into(&mut self.out.nodes[i].label);
            }
            return Some(i);
        }
        if self.out.nodes.len() >= MAX_NODES {
            return None;
        }
        self.out.nodes.push(ImportNode {
            key: key.to_owned(),
            label: if label.is_empty() {
                key.to_owned()
            } else {
                label.to_owned()
            },
            icon: None,
            ellipse: false,
            parent: scope,
        });
        let i = self.out.nodes.len() - 1;
        self.keys.insert(key.to_owned(), i);
        Some(i)
    }

    fn group(&mut self, label: &str, scope: Option<usize>) -> Option<usize> {
        if self.out.groups.len() >= MAX_NODES {
            return None;
        }
        self.out.groups.push(ImportGroup {
            label: label.to_owned(),
            parent: scope,
        });
        Some(self.out.groups.len() - 1)
    }

    fn edge(&mut self, from: usize, to: usize, label: &str, directed: bool) {
        if self.out.edges.len() < MAX_EDGES {
            self.out.edges.push(ImportEdge {
                from,
                to,
                label: label.to_owned(),
                directed,
            });
        }
    }

    fn set_rankdir(&mut self, v: &str) {
        self.out.rankdir = match v {
            "LR" => "LR",
            "RL" => "RL",
            "BT" => "BT",
            _ => "TB",
        }
        .to_owned();
    }

    fn run(&mut self, lines: &[Line], scope: Option<usize>, depth: usize) {
        let mut i = 0;
        while i < lines.len() {
            let line = &lines[i];
            let mut end = i + 1;
            while end < lines.len() && lines[end].indent > line.indent {
                end += 1;
            }
            let body = &lines[i + 1..end];
            let header = line.toks.last() == Some(&Tok::Op(":"));
            let first = match line.toks.first() {
                Some(Tok::Name(n)) => n.as_str(),
                _ => "",
            };
            if header {
                if first == "with" && depth < MAX_DEPTH {
                    self.with(line, body, scope, depth);
                } else {
                    self.ignore(line.no, &format!("`{first}` block"));
                }
            } else {
                self.simple(line, scope);
            }
            i = end;
        }
    }

    fn with(&mut self, line: &Line, body: &[Line], scope: Option<usize>, depth: usize) {
        let toks = &line.toks[1..line.toks.len() - 1];
        let split = toks.iter().position(|t| *t == Tok::Name("as".into()));
        let (expr_toks, var) = match split {
            Some(p) => match toks.get(p + 1..) {
                Some([Tok::Name(v)]) => (&toks[..p], Some(v.clone())),
                _ => {
                    self.ignore(line.no, "unsupported `with`");
                    return;
                }
            },
            None => (toks, None),
        };
        let Ok(Ex::Call(callee, args, kwargs)) = parse_expr(expr_toks) else {
            self.ignore(line.no, "unsupported `with`");
            return;
        };
        let text = |args: &[Ex], kwargs: &[(String, Ex)], key: &str| -> Option<String> {
            kwargs
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v)
                .or_else(|| args.first())
                .and_then(as_str)
        };
        match self.callee_sym(&callee) {
            Some(Sym::Diagram) => {
                self.flavor.get_or_insert(Flavor::Diagrams);
                if let Some(d) = kwargs
                    .iter()
                    .find(|(k, _)| k == "direction")
                    .and_then(|(_, v)| as_str(v))
                {
                    self.set_rankdir(&d);
                }
                self.run(body, scope, depth + 1);
            }
            Some(Sym::Cluster) => {
                let label = text(&args, &kwargs, "label").unwrap_or_default();
                let g = self.group(&label, scope);
                if let (Some(v), Some(_)) = (var, g) {
                    self.syms.insert(v, Sym::Graph(g));
                }
                self.run(body, g.or(scope), depth + 1);
            }
            Some(Sym::Graph(parent)) if is_method(&callee, "subgraph") => {
                let name = kwargs
                    .iter()
                    .find(|(k, _)| k == "name")
                    .map(|(_, v)| v)
                    .or_else(|| args.first())
                    .and_then(as_str)
                    .unwrap_or_default();
                let inner = if name.starts_with("cluster") {
                    self.group("", parent)
                } else {
                    parent
                };
                if let Some(v) = var {
                    self.syms.insert(v, Sym::Graph(inner));
                }
                self.run(body, inner, depth + 1);
            }
            _ => self.ignore(line.no, "unsupported `with`"),
        }
    }

    /// The symbol a call's callee names (`Diagram`, `g.subgraph`, `graphviz.Digraph`, ...).
    fn callee_sym(&self, callee: &Ex) -> Option<Sym> {
        match callee {
            Ex::Name(n) => self.syms.get(n).cloned(),
            Ex::Attr(base, name) => match &**base {
                Ex::Name(b) => match self.syms.get(b)? {
                    Sym::GraphvizModule => match name.as_str() {
                        "Digraph" => Some(Sym::GraphCtor { directed: true }),
                        "Graph" => Some(Sym::GraphCtor { directed: false }),
                        _ => None,
                    },
                    Sym::Graph(g) => Some(Sym::Graph(*g)),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        }
    }

    fn simple(&mut self, line: &Line, scope: Option<usize>) {
        let toks = &line.toks;
        if let Some(Tok::Name(first)) = toks.first() {
            match first.as_str() {
                "import" | "from" => return self.import(line),
                "pass" if toks.len() == 1 => return,
                "def" | "class" | "return" | "global" | "del" | "assert" | "raise" | "yield" => {
                    self.ignore(line.no, &format!("`{first}`"));
                    return;
                }
                _ => {}
            }
        }
        // `name = expression`
        if let (Some(Tok::Name(var)), Some(Tok::Op("="))) = (toks.first(), toks.get(1)) {
            let Ok(e) = parse_expr(&toks[2..]) else {
                self.ignore(line.no, "unsupported assignment");
                return;
            };
            match self.value(&e, scope) {
                Some(sym) => {
                    self.syms.insert(var.clone(), sym);
                }
                None => self.ignore(line.no, "unsupported assignment"),
            }
            return;
        }
        match parse_expr(toks) {
            Ok(e) => {
                if !self.statement(&e, scope) {
                    self.ignore(line.no, "unrecognised statement");
                }
            }
            // A lone string is a docstring.
            Err(()) => {
                if !matches!(toks.as_slice(), [Tok::Str(_)]) {
                    self.ignore(line.no, "unsupported syntax");
                }
            }
        }
    }

    fn import(&mut self, line: &Line) {
        let toks = &line.toks;
        let name = |i: usize| match toks.get(i) {
            Some(Tok::Name(n)) => Some(n.clone()),
            _ => None,
        };
        let dotted = |mut i: usize| -> Option<(String, usize)> {
            let mut s = name(i)?;
            i += 1;
            while toks.get(i) == Some(&Tok::Op(".")) {
                s.push('.');
                s.push_str(&name(i + 1)?);
                i += 2;
            }
            Some((s, i))
        };
        let alias = |i: usize, default: &str| -> Option<String> {
            if name(i).as_deref() == Some("as") {
                name(i + 1)
            } else if i >= toks.len() {
                Some(default.to_owned())
            } else {
                None
            }
        };
        match name(0).as_deref() {
            Some("import") => {
                if let Some((module, i)) = dotted(1) {
                    if module == "graphviz" {
                        if let Some(a) = alias(i, "graphviz") {
                            self.flavor.get_or_insert(Flavor::Graphviz);
                            self.syms.insert(a, Sym::GraphvizModule);
                            return;
                        }
                    }
                }
                self.ignore(line.no, "unsupported import");
            }
            Some("from") => {
                let Some((module, i)) = dotted(1) else {
                    return self.ignore(line.no, "unsupported import");
                };
                if name(i).as_deref() != Some("import") {
                    return self.ignore(line.no, "unsupported import");
                }
                let mut i = i + 1;
                let mut any = false;
                while let Some(class) = name(i) {
                    let (bound, next) = if name(i + 1).as_deref() == Some("as") {
                        (name(i + 2).unwrap_or_else(|| class.clone()), i + 3)
                    } else {
                        (class.clone(), i + 1)
                    };
                    let sym = match (module.as_str(), class.as_str()) {
                        ("graphviz", "Digraph") => Some(Sym::GraphCtor { directed: true }),
                        ("graphviz", "Graph") => Some(Sym::GraphCtor { directed: false }),
                        ("diagrams", "Diagram") => Some(Sym::Diagram),
                        ("diagrams", "Cluster") => Some(Sym::Cluster),
                        ("diagrams", "Edge") => Some(Sym::Edge),
                        (m, c) if m.starts_with("diagrams.") => {
                            Some(Sym::Class(m.to_owned(), c.to_owned()))
                        }
                        _ => None,
                    };
                    if let Some(sym) = sym {
                        if matches!(sym, Sym::GraphCtor { .. }) {
                            self.flavor.get_or_insert(Flavor::Graphviz);
                        }
                        self.syms.insert(bound, sym);
                        any = true;
                    }
                    if toks.get(next) == Some(&Tok::Op(",")) {
                        i = next + 1;
                    } else {
                        break;
                    }
                }
                if !any && !matches!(module.as_str(), "graphviz" | "diagrams") {
                    self.ignore(line.no, "unsupported import");
                }
            }
            _ => {}
        }
    }

    /// The meaning of the right side of an assignment.
    fn value(&mut self, e: &Ex, scope: Option<usize>) -> Option<Sym> {
        let Ex::Call(callee, args, kwargs) = e else {
            return None;
        };
        match self.callee_sym(callee)? {
            Sym::GraphCtor { .. } => {
                self.flavor.get_or_insert(Flavor::Graphviz);
                if let Some((_, Ex::Dict(items))) = kwargs.iter().find(|(k, _)| k == "graph_attr") {
                    for (k, v) in items {
                        if as_str(k).as_deref() == Some("rankdir") {
                            if let Some(v) = as_str(v) {
                                self.set_rankdir(&v);
                            }
                        }
                    }
                }
                Some(Sym::Graph(None))
            }
            Sym::Class(m, c) => self.class_node(&m, &c, args, kwargs, scope).map(Sym::Node),
            _ => None,
        }
    }

    fn class_node(
        &mut self,
        module: &str,
        class: &str,
        args: &[Ex],
        kwargs: &[(String, Ex)],
        scope: Option<usize>,
    ) -> Option<usize> {
        self.flavor.get_or_insert(Flavor::Diagrams);
        let label = args
            .first()
            .or_else(|| kwargs.iter().find(|(k, _)| k == "label").map(|(_, v)| v))
            .and_then(as_str)
            .unwrap_or_default();
        self.anon += 1;
        let key = format!("n{}", self.anon);
        let i = self.node(&key, &label, scope)?;
        match (module, class) {
            ("diagrams.generic.blank", "Blank") => self.out.nodes[i].ellipse = true,
            ("diagrams.generic.compute", "Rack") => {}
            (m, c) => self.out.nodes[i].icon = alp_dac::python::icon_code(m, c).map(str::to_owned),
        }
        Some(i)
    }

    /// An expression used as a statement. `false` if it is not one of the known shapes.
    fn statement(&mut self, e: &Ex, scope: Option<usize>) -> bool {
        match e {
            Ex::Call(callee, args, kwargs) => {
                if let Ex::Attr(base, method) = &**callee {
                    if let Ex::Name(v) = &**base {
                        if let Some(Sym::Graph(g)) = self.syms.get(v).cloned() {
                            return self.graph_method(g, method, args, kwargs);
                        }
                    }
                }
                match self.callee_sym(callee) {
                    Some(Sym::Class(m, c)) => {
                        self.class_node(&m, &c, args, kwargs, scope);
                        true
                    }
                    _ => false,
                }
            }
            Ex::Bin(..) => self.chain(e, scope),
            _ => false,
        }
    }

    fn graph_method(
        &mut self,
        g: Option<usize>,
        method: &str,
        args: &[Ex],
        kwargs: &[(String, Ex)],
    ) -> bool {
        let directed = self.out.edges.iter().all(|e| e.directed);
        match method {
            "node" => {
                let Some(key) = args.first().and_then(as_str) else {
                    return false;
                };
                let label = args
                    .get(1)
                    .or_else(|| kwargs.iter().find(|(k, _)| k == "label").map(|(_, v)| v))
                    .and_then(as_str)
                    .unwrap_or_default();
                let record = kwargs
                    .iter()
                    .any(|(k, v)| k == "shape" && as_str(v).as_deref() == Some("record"));
                let label = if record { record_text(&label) } else { label };
                self.node(&key, &label, g);
                true
            }
            "edge" => {
                let (Some(a), Some(b)) =
                    (args.first().and_then(as_str), args.get(1).and_then(as_str))
                else {
                    return false;
                };
                let label = args
                    .get(2)
                    .or_else(|| kwargs.iter().find(|(k, _)| k == "label").map(|(_, v)| v))
                    .and_then(as_str)
                    .unwrap_or_default();
                self.graphviz_edge(&a, &b, &label, g, directed);
                true
            }
            "edges" => {
                let Some(Ex::List(items)) = args.first() else {
                    return false;
                };
                for it in items {
                    match it {
                        Ex::List(p) if p.len() >= 2 => {
                            if let (Some(a), Some(b)) = (as_str(&p[0]), as_str(&p[1])) {
                                self.graphviz_edge(&a, &b, "", g, directed);
                            }
                        }
                        Ex::Str(s) if s.chars().count() == 2 => {
                            let mut c = s.chars();
                            let (a, b) = (c.next().unwrap_or(' '), c.next().unwrap_or(' '));
                            self.graphviz_edge(&a.to_string(), &b.to_string(), "", g, directed);
                        }
                        _ => {}
                    }
                }
                true
            }
            "attr" => {
                for (k, v) in kwargs {
                    match (k.as_str(), as_str(v)) {
                        ("rankdir", Some(v)) => self.set_rankdir(&v),
                        ("label", Some(v)) => {
                            if let Some(gi) = g {
                                self.out.groups[gi].label = v;
                            }
                        }
                        _ => {}
                    }
                }
                true
            }
            "render" | "view" | "save" | "pipe" | "clear" => true,
            _ => false,
        }
    }

    fn graphviz_edge(
        &mut self,
        a: &str,
        b: &str,
        label: &str,
        scope: Option<usize>,
        directed: bool,
    ) {
        let end = |r: &mut Reader, s: &str| -> Option<usize> {
            let known = r.keys.contains_key(s);
            let key = if known {
                s
            } else {
                s.split(':').next().unwrap_or(s)
            };
            r.node(key, "", scope)
        };
        if let (Some(f), Some(t)) = (end(self, a), end(self, b)) {
            self.edge(f, t, label, directed);
        }
    }

    /// `a >> Edge(label="x") >> [b, c]` and the like.
    fn chain(&mut self, e: &Ex, scope: Option<usize>) -> bool {
        // Flatten the left-leaning tree into operands and the operators between them.
        let mut operands = Vec::new();
        let mut ops = Vec::new();
        let mut cur = e;
        while let Ex::Bin(l, op, r) = cur {
            operands.push(&**r);
            ops.push(*op);
            cur = l;
        }
        operands.push(cur);
        operands.reverse();
        ops.reverse();

        let mut prev: Vec<usize> = Vec::new();
        let mut link: Option<&'static str> = None;
        let mut attrs: Option<EdgeAttrs> = None;
        let mut ok = false;
        for (k, operand) in operands.iter().enumerate() {
            let op_before = if k == 0 { None } else { Some(ops[k - 1]) };
            if let Ex::Call(callee, _, kwargs) = operand {
                if matches!(self.callee_sym(callee), Some(Sym::Edge)) {
                    link = link.or(op_before);
                    attrs = Some(EdgeAttrs {
                        label: kwargs
                            .iter()
                            .find(|(key, _)| key == "label")
                            .and_then(|(_, v)| as_str(v))
                            .unwrap_or_default(),
                    });
                    continue;
                }
            }
            let nodes = self.operand_nodes(operand, scope);
            if nodes.is_empty() {
                return false;
            }
            if !prev.is_empty() {
                let op = link.or(op_before).unwrap_or(">>");
                let label = attrs.take().unwrap_or_default().label;
                for &p in &prev {
                    for &n in &nodes {
                        match op {
                            ">>" => self.edge(p, n, &label, true),
                            "<<" => self.edge(n, p, &label, true),
                            _ => self.edge(p, n, &label, false),
                        }
                    }
                }
                ok = true;
            }
            prev = nodes;
            link = None;
            attrs = None;
        }
        ok
    }

    fn operand_nodes(&mut self, e: &Ex, scope: Option<usize>) -> Vec<usize> {
        match e {
            Ex::Name(n) => match self.syms.get(n) {
                Some(Sym::Node(i)) => vec![*i],
                _ => Vec::new(),
            },
            Ex::List(items) => items
                .iter()
                .flat_map(|i| self.operand_nodes(i, scope))
                .collect(),
            Ex::Call(callee, args, kwargs) => match self.callee_sym(callee) {
                Some(Sym::Class(m, c)) => self
                    .class_node(&m, &c, args, kwargs, scope)
                    .into_iter()
                    .collect(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }
}

fn is_method(callee: &Ex, name: &str) -> bool {
    matches!(callee, Ex::Attr(_, m) if m == name)
}

fn as_str(e: &Ex) -> Option<String> {
    match e {
        Ex::Str(s) => Some(s.clone()),
        _ => None,
    }
}

/// Undo [`alp_dac::python::label`]: a label that starts with `<` and ends with `>` gets a leading
/// space there, and backslashes are doubled.
fn unlabel(text: &str) -> String {
    let t = text
        .strip_prefix(' ')
        .filter(|r| r.starts_with('<') && r.ends_with('>'))
        .unwrap_or(text);
    t.replace("\\\\", "\\")
}

/// Read `src` into a graph. Nothing in `src` is executed.
///
/// # Errors
/// [`ParseError::TooLarge`] over 10 MiB, [`ParseError::NoGraph`] when no graph was found.
pub fn parse(src: &str) -> Result<Parsed, ParseError> {
    if src.len() > MAX_INPUT {
        return Err(ParseError::TooLarge);
    }
    let lines = tokenize(src);
    let mut r = Reader {
        out: ImportGraph::default(),
        syms: HashMap::new(),
        keys: HashMap::new(),
        ignored: Vec::new(),
        ignored_total: 0,
        flavor: None,
        anon: 0,
    };
    r.run(&lines, None, 0);
    let Some(flavor) = r.flavor else {
        return Err(ParseError::NoGraph);
    };
    if r.out.nodes.is_empty() {
        return Err(ParseError::NoGraph);
    }
    for n in &mut r.out.nodes {
        n.label = unlabel(&n.label);
    }
    for g in &mut r.out.groups {
        g.label = unlabel(&g.label);
    }
    for e in &mut r.out.edges {
        e.label = unlabel(&e.label);
    }
    Ok(Parsed {
        flavor,
        graph: r.out,
        ignored: r.ignored,
        ignored_total: r.ignored_total,
    })
}

/// The lines of a Graphviz `record` label (`{Title|a\l|b\l}`): fields split on `|`, escapes
/// removed, the `\l` and `\n` line ends dropped, the braces of the outer layout ignored.
fn record_text(label: &str) -> String {
    let mut fields: Vec<String> = vec![String::new()];
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('l' | 'n' | 'r') => fields.last_mut().expect("one").push('\n'),
                Some(x) => fields.last_mut().expect("one").push(x),
                None => {}
            },
            '|' => fields.push(String::new()),
            '{' | '}' => {}
            c => fields.last_mut().expect("one").push(c),
        }
    }
    fields
        .iter()
        .map(|f| f.trim_matches('\n').trim())
        .filter(|f| !f.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(src: &str) -> Parsed {
        parse(src).unwrap_or_else(|e| panic!("{e}: {src}"))
    }

    #[test]
    fn reads_a_graphviz_program() {
        let p = ok(r#"
from graphviz import Digraph

g = Digraph("diagram", format="png", graph_attr={"rankdir": "LR"})
g.node("n0", label="Start")
g.node("n1", label="Ok?")
with g.subgraph(name="cluster_0") as c_0:
    c_0.attr(label="Group")
    c_0.node("n2", label="Inner")
g.edge("n0", "n1", label="yes")
g.edge("n1", "n2")
g.render("diagram", cleanup=True)
"#);
        assert_eq!(p.flavor, Flavor::Graphviz);
        assert_eq!(p.graph.rankdir, "LR");
        assert_eq!(p.graph.nodes.len(), 3);
        assert_eq!(p.graph.groups.len(), 1);
        assert_eq!(p.graph.groups[0].label, "Group");
        assert_eq!(p.graph.nodes[2].parent, Some(0));
        assert_eq!(p.graph.edges.len(), 2);
        assert_eq!(p.graph.edges[0].label, "yes");
        assert_eq!(p.ignored_total, 0, "{:?}", p.ignored);
    }

    #[test]
    fn reads_a_diagrams_program() {
        let p = ok(r#"
from diagrams import Cluster, Diagram, Edge
from diagrams.aws.compute import EC2 as aws_EC2
from diagrams.generic.compute import Rack

with Diagram("Diagram", filename="diagram", outformat="png", show=False, direction="LR"):
    with Cluster("VPC"):
        a = aws_EC2("web")
    b = Rack("db")
    a >> Edge(label="sql") >> b
    a >> [Rack("x"), Rack("y")]
"#);
        assert_eq!(p.flavor, Flavor::Diagrams);
        assert_eq!(p.graph.rankdir, "LR");
        assert_eq!(p.graph.nodes.len(), 4);
        assert_eq!(p.graph.groups.len(), 1);
        assert_eq!(p.graph.nodes[0].parent, Some(0));
        assert_eq!(p.graph.edges.len(), 3);
        assert_eq!(p.graph.edges[0].label, "sql");
        assert_eq!(p.ignored_total, 0, "{:?}", p.ignored);
    }

    #[test]
    fn undirected_and_reversed_edges() {
        let p = ok(r#"
from diagrams import Diagram
from diagrams.generic.compute import Rack
with Diagram("d"):
    a = Rack("a")
    b = Rack("b")
    a - b
    a << b
"#);
        assert!(!p.graph.edges[0].directed);
        assert_eq!((p.graph.edges[1].from, p.graph.edges[1].to), (1, 0));
    }

    #[test]
    fn nothing_dangerous_is_read_or_run() {
        let p = ok(r#"
from graphviz import Digraph
import os
g = Digraph("d")
g.node("a", label="A")
__import__("os").system("rm -rf /")
os.system("echo hi")
exec("g.node('evil')")
eval("1+1")
getattr(g, "node")("b")
def f():
    g.node("hidden")
for i in range(3):
    g.node("loop")
x = f"{__import__('os')}"
g.node("c", label=f"{1}")
class K: pass
lambda: g.node("lam")
[g.node("comp") for _ in range(3)]
"#);
        let keys: Vec<_> = p.graph.nodes.iter().map(|n| n.key.as_str()).collect();
        assert_eq!(keys, ["a"], "{keys:?}");
        assert!(p.ignored_total >= 8, "{:?}", p.ignored);
    }

    #[test]
    fn strings_escapes_and_unlabel() {
        let p = ok("from graphviz import Digraph\ng = Digraph('d')\ng.node('a', label=\"x\\\\\\\\y \\u00e9\\n\")\ng.node('b', label=\" <b>\")\n");
        assert_eq!(p.graph.nodes[0].label, "x\\y é\n");
        assert_eq!(p.graph.nodes[1].label, "<b>");
    }

    #[test]
    fn continuation_lines_and_comments() {
        let p = ok("from graphviz import Digraph\ng = Digraph('d')  # note\ng.edge('a',\n       'b',\n       label='x')\ng.node('c') \\\n  \n");
        assert_eq!(p.graph.edges.len(), 1);
        assert_eq!(p.graph.edges[0].label, "x");
    }

    #[test]
    fn bad_input_gives_errors_not_panics() {
        assert_eq!(parse("print('hi')\n"), Err(ParseError::NoGraph));
        assert_eq!(parse(""), Err(ParseError::NoGraph));
        let big = "x".repeat(MAX_INPUT + 1);
        assert_eq!(parse(&big), Err(ParseError::TooLarge));
        // Unterminated strings, unbalanced brackets, deep nesting.
        for s in [
            "from graphviz import Digraph\ng = Digraph('d\n",
            "from graphviz import Digraph\ng = Digraph(('d'\n",
            &format!(
                "from graphviz import Digraph\ng = Digraph({}{})\n",
                "(".repeat(5000),
                ")".repeat(5000)
            ),
            &format!(
                "from graphviz import Digraph\ng = Digraph('d')\ng.node({}'a'{})\n",
                "[".repeat(3000),
                "]".repeat(3000)
            ),
        ] {
            let _ = parse(s);
        }
    }

    #[test]
    fn counts_are_capped() {
        let mut s = String::from("from graphviz import Digraph\ng = Digraph('d')\n");
        for i in 0..(MAX_NODES + 50) {
            s.push_str(&format!("g.node('n{i}')\n"));
        }
        assert_eq!(ok(&s).graph.nodes.len(), MAX_NODES);
    }

    #[test]
    fn detects_python_by_its_imports() {
        assert!(looks_like_python("# c\nfrom graphviz import Digraph\n"));
        assert!(looks_like_python("import diagrams\n"));
        assert!(!looks_like_python("flowchart TD\n  a --> b\n"));
    }
}
