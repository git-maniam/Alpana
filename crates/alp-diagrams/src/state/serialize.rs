//! The canonical text of a state diagram.
//!
//! Statements keep their source order (it is semantic in Mermaid: a state belongs to the last
//! composite that mentions it), one per line, indented by composite depth. Within a statement the
//! spelling is fixed: `a --> b : label`, `Id : description`, `state "text" as Id`,
//! `state Id <<fork>>`, `note right of X : text`. Output is deterministic and idempotent.

use super::model::{Form, StateDiagram, Stmt, StmtKind};
use alp_core::SerializeStyle;

fn marks(m: &[String]) -> String {
    m.iter().map(|c| format!(":::{c}")).collect()
}

/// True when a note's text fits the single-line form (`: text`).
pub fn note_is_single_line(text: &str) -> bool {
    !text.is_empty() && !text.contains(['\n', ':', ';'])
}

/// The header of a state statement without a body brace: `state "d" as X`, `X : d`, ...
pub fn state_head(s: &super::model::StateStmt) -> String {
    let m = marks(&s.marks);
    match s.form {
        Form::Bare => format!("{}{m}", s.id),
        Form::Colon => format!("{}{m} : {}", s.id, s.desc.as_deref().unwrap_or("")),
        Form::Alias => format!("state \"{}\" as {}", s.desc.as_deref().unwrap_or(""), s.id),
        Form::Keyword => format!("state {}", s.id),
        Form::Stereo => format!(
            "state {} <<{}>>",
            s.id,
            s.stereo.map_or("choice", super::model::Stereo::as_str)
        ),
    }
}

/// The lines of one statement, relative to its own indentation (the first line has none). A
/// composite gives only its header line with ` {`; the body is written by [`stmt_lines`].
fn atom(st: &Stmt, unit: &str) -> Vec<String> {
    match &st.kind {
        StmtKind::Direction(d) => vec![format!("direction {}", d.as_str())],
        StmtKind::State(s) => {
            let mut h = state_head(s);
            if s.body.is_some() {
                h.push_str(" {");
            }
            vec![h]
        }
        StmtKind::Trans(t) => {
            let mut s = format!(
                "{}{} --> {}{}",
                t.from.name,
                marks(&t.from.marks),
                t.to.name,
                marks(&t.to.marks)
            );
            if let Some(l) = t.label.as_deref().filter(|l| !l.is_empty()) {
                s.push_str(" : ");
                s.push_str(l);
            }
            vec![s]
        }
        StmtKind::Note(n) => {
            let head = format!("note {} of {}", n.side.as_str(), n.target);
            if note_is_single_line(&n.text) {
                vec![format!("{head} : {}", n.text)]
            } else {
                let mut v = vec![head];
                v.extend(n.text.lines().map(|l| if l.is_empty() { String::new() } else { format!("{unit}{l}") }));
                v.push("end note".to_string());
                v
            }
        }
        StmtKind::ClassDef { names, css } => vec![format!("classDef {} {css}", names.join(","))],
        StmtKind::Class { targets, class } => vec![format!("class {} {class}", targets.join(","))],
        StmtKind::Style { target, css } => vec![format!("style {target} {css}")],
        StmtKind::AccTitle(t) => vec![format!("accTitle: {t}")],
        StmtKind::AccDescr(t) if t.contains('\n') => {
            let mut v = vec!["accDescr {".to_string()];
            v.extend(t.lines().map(|l| format!("{unit}{l}")));
            v.push("}".to_string());
            v
        }
        StmtKind::AccDescr(t) => vec![format!("accDescr: {t}")],
        StmtKind::Passthrough(t) => t.lines().map(str::to_string).collect(),
    }
}

/// Append the lines of `st` (and, for a composite, its whole body) to `out`, each prefixed by
/// `indent`.
pub fn stmt_lines(m: &StateDiagram, st: &Stmt, indent: &str, unit: &str, out: &mut Vec<String>) {
    let lines = atom(st, unit);
    let raw_tail = matches!(st.kind, StmtKind::Passthrough(_));
    for (i, l) in lines.iter().enumerate() {
        if l.is_empty() || (raw_tail && i > 0) {
            out.push(l.clone());
        } else {
            out.push(format!("{indent}{l}"));
        }
    }
    if let StmtKind::State(s) = &st.kind {
        if let Some(b) = &s.body {
            let inner = format!("{indent}{unit}");
            for (k, &sid) in b.scopes.iter().enumerate() {
                if k > 0 {
                    out.push(format!("{inner}--"));
                }
                if let Some(sc) = m.scopes.get(sid) {
                    for c in &sc.stmts {
                        stmt_lines(m, c, &inner, unit, out);
                    }
                }
            }
            out.push(format!("{indent}}}"));
        }
    }
}

/// The canonical text of the whole diagram.
pub fn serialize(m: &StateDiagram, style: &SerializeStyle) -> String {
    let unit = " ".repeat(style.indent.max(1));
    let mut lines = vec![m.header.as_str().to_string()];
    for st in &m.scopes[0].stmts {
        stmt_lines(m, st, &unit, &unit, &mut lines);
    }
    let mut s = lines.join("\n");
    s.push('\n');
    s
}
