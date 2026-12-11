//! Scanning of entity and relationship statements (no model or CST side effects).
//!
//! ```text
//! NAME [ [alias] ] [ :::a,b ] [ { attributes } ]
//! NAME [:::a,b] <card> <line> <card> NAME [:::a,b] : label
//! ```
//!
//! Mermaid's lexer skips blanks between all tokens, so a statement may follow another on the
//! same line; the parser loops. The scanner here only reads one statement.

use super::attr::{eat_attribute, Attribute};
use super::syntax::{eat_card, eat_line, eat_name, is_name_char, NameError, NameTok, Op, MAX_TEXT};
use alp_mermaid_common::diag::Span;
use alp_mermaid_common::scan::Scanner;
use alp_mermaid_common::{Diagnostic, Severity};

/// `{ … }` of an entity statement.
pub struct Block {
    /// The `{`.
    pub open: Span,
    /// The `}`.
    pub close: Span,
    /// The attributes that scanned.
    pub attrs: Vec<Attribute>,
}

/// `NAME[alias]:::classes { … }`.
pub struct EntityStmt {
    /// The name.
    pub name: NameTok,
    /// The alias token and the bracket span around it.
    pub alias: Option<(NameTok, Span)>,
    /// Classes from the `:::` mark.
    pub classes: Vec<String>,
    /// The attribute block.
    pub block: Option<Block>,
    /// End of the statement.
    pub end: usize,
    /// Problems found inside the block that do not stop the statement.
    pub diags: Vec<Diagnostic>,
}

/// `A:::c ||--o{ B : label`.
pub struct RelStmt {
    /// First entity.
    pub a: NameTok,
    /// Classes marked on the first entity.
    pub a_classes: Vec<String>,
    /// Second entity.
    pub b: NameTok,
    /// Classes marked on the second entity.
    pub b_classes: Vec<String>,
    /// The operator.
    pub op: Op,
    /// From the left cardinality to the right one.
    pub op_span: Span,
    /// The label text.
    pub label: String,
    /// The label token, quotes included.
    pub label_span: Span,
    /// End of the statement.
    pub end: usize,
}

/// One scanned statement.
pub enum Stmt {
    /// An entity statement.
    Entity(EntityStmt),
    /// A relationship statement.
    Rel(RelStmt),
}

fn err(span: Span, code: &'static str, msg: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Severity::Error, span, code, msg)
}

fn here(sc: &Scanner<'_>) -> Span {
    sc.pos()..sc.pos() + sc.rest().chars().next().map_or(0, char::len_utf8)
}

fn name(sc: &mut Scanner<'_>, code: &'static str) -> Result<NameTok, Diagnostic> {
    eat_name(sc).map_err(|e| match e {
        NameError::Missing => err(here(sc), code, "Expected an entity name here."),
        NameError::BadQuoted(s) => err(
            s,
            code,
            "A quoted name cannot be empty or contain `%`, `\\` or control characters.",
        ),
        NameError::Keyword(s) => {
            let msg = format!("`{}` is a keyword; put the name in quotes.", sc.text(&s));
            err(s, code, msg)
        }
    })
}

/// `:::a,b` after a name. The scanner is left alone (and `Ok(None)`) when there is no mark.
fn marks(sc: &mut Scanner<'_>) -> Result<Option<Vec<String>>, Diagnostic> {
    let save = sc.clone();
    sc.skip_spaces();
    if sc.eat(":::").is_none() {
        *sc = save;
        return Ok(None);
    }
    let mut out = Vec::new();
    loop {
        let Some(s) = sc.ident(is_name_char) else {
            return Err(err(here(sc), "bad-class", "Expected a class name after `:::`."));
        };
        out.push(sc.text(&s).to_owned());
        if sc.eat(",").is_none() {
            return Ok(Some(out));
        }
    }
}

fn skip_blank(sc: &mut Scanner<'_>) {
    loop {
        sc.skip_spaces();
        if sc.newline().is_some() || sc.line_comment().is_some() {
            continue;
        }
        break;
    }
}

fn block(sc: &mut Scanner<'_>, diags: &mut Vec<Diagnostic>) -> Result<Block, Diagnostic> {
    let open = sc
        .eat("{")
        .ok_or_else(|| err(here(sc), "bad-entity", "Expected `{`."))?;
    let mut attrs = Vec::new();
    loop {
        skip_blank(sc);
        if sc.eof() {
            return Err(err(
                open,
                "unterminated-block",
                "This attribute block has no closing `}`.",
            ));
        }
        if let Some(close) = sc.eat("}") {
            return Ok(Block { open, close, attrs });
        }
        match eat_attribute(sc) {
            Ok((a, _)) => attrs.push(a),
            Err((m, span)) => {
                diags.push(err(span, "bad-attribute", m));
                sc.rest_of_line();
            }
        }
    }
}

fn alias(sc: &mut Scanner<'_>) -> Result<Option<(NameTok, Span)>, Diagnostic> {
    let save = sc.clone();
    sc.skip_spaces();
    let Some(open) = sc.eat("[") else {
        *sc = save;
        return Ok(None);
    };
    sc.skip_spaces();
    let tok = name(sc, "bad-entity")?;
    sc.skip_spaces();
    let Some(close) = sc.eat("]") else {
        return Err(err(here(sc), "bad-entity", "Expected `]` after the alias."));
    };
    Ok(Some((tok, open.start..close.end)))
}

/// Scan one entity or relationship statement starting at the scanner.
pub fn scan(sc: &mut Scanner<'_>) -> Result<Stmt, Diagnostic> {
    let a = name(sc, "bad-entity")?;
    let mut diags = Vec::new();
    let alias = alias(sc)?;
    let mut classes = marks(sc)?.unwrap_or_default();
    // A block follows the name, alias or marks.
    let save = sc.clone();
    sc.skip_spaces();
    let mut blk = None;
    if sc.rest().starts_with('{') {
        blk = Some(block(sc, &mut diags)?);
    } else {
        *sc = save;
    }
    if alias.is_none() && blk.is_none() {
        let save = sc.clone();
        sc.skip_spaces();
        let left_start = sc.pos();
        if let Some((lc, lspan, lword)) = eat_card(sc) {
            return relationship(sc, a, std::mem::take(&mut classes), (lc, lspan, lword), left_start);
        }
        *sc = save;
    }
    let end = blk.as_ref().map_or_else(
        || {
            // The statement ends at the last token: the name, alias or marks.
            sc.pos()
        },
        |b| b.close.end,
    );
    Ok(Stmt::Entity(EntityStmt {
        name: a,
        alias,
        classes,
        block: blk,
        end,
        diags,
    }))
}

type CardTok = (super::syntax::Card, Span, bool);

fn relationship(
    sc: &mut Scanner<'_>,
    a: NameTok,
    a_classes: Vec<String>,
    left: CardTok,
    left_start: usize,
) -> Result<Stmt, Diagnostic> {
    sc.skip_spaces();
    let Some((identifying, mid, mword)) = eat_line(sc) else {
        return Err(err(
            here(sc),
            "bad-relationship",
            "Expected `--` or `..` after the first cardinality.",
        ));
    };
    sc.skip_spaces();
    let Some(right) = eat_card(sc) else {
        return Err(err(
            here(sc),
            "bad-relationship",
            "Expected a cardinality such as `o{` or `one or more`.",
        ));
    };
    let op_span = left_start..right.1.end;
    let words = (left.2 || mword || right.2).then(|| {
        [
            sc.text(&left.1).to_owned(),
            sc.text(&mid).to_owned(),
            sc.text(&right.1).to_owned(),
        ]
    });
    let op = Op {
        left: left.0,
        right: right.0,
        identifying,
        words,
    };
    sc.skip_spaces();
    let b = name(sc, "bad-relationship")?;
    let b_classes = marks(sc)?.unwrap_or_default();
    sc.skip_spaces();
    if sc.eat(":").is_none() {
        return Err(err(
            here(sc),
            "bad-relationship",
            "A relationship needs a label after `:`, for example `: places` (use `\"\"` for none).",
        ));
    }
    sc.skip_spaces();
    let (label, label_span) = if sc.rest().starts_with('"') {
        let Some((whole, inner)) = sc.quoted() else {
            return Err(err(here(sc), "bad-relationship", "This label is not closed."));
        };
        (sc.text(&inner).to_owned(), whole)
    } else {
        let t = name(sc, "bad-relationship")?;
        (t.text, t.span)
    };
    if label.len() > MAX_TEXT {
        return Err(err(label_span, "bad-relationship", "This label is too long."));
    }
    let end = label_span.end;
    Ok(Stmt::Rel(RelStmt {
        a,
        a_classes,
        b,
        b_classes,
        op,
        op_span,
        label,
        label_span,
        end,
    }))
}
