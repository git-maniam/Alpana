//! The replay of a GitGraph statement list: Mermaid's own state machine (branch pointer, head,
//! commit table keyed by id) run over the statements, giving every commit its lane and parents
//! and every Mermaid error as a diagnostic.
//!
//! The rules follow `gitGraphAst` of the pinned Mermaid 12.3 line by line, including its quirks:
//! commit ids are not unique (a later commit with the same id replaces the earlier in the table),
//! a branch has the head its creator had, `merge` refuses when the current head was made on the
//! branch being merged, and a failed statement leaves the state as it was (Mermaid stops at the
//! first error; the replay goes on so later problems show too). It never panics and does no
//! recursion.

use super::model::{Body, Cmd, Kw, Stmt};
use alp_mermaid_common::Severity;
use std::collections::HashMap;

/// What a commit dot is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitKind {
    /// `commit` of type NORMAL.
    Normal,
    /// `commit` of type REVERSE.
    Reverse,
    /// `commit` of type HIGHLIGHT.
    Highlight,
    /// `merge`.
    Merge,
    /// `cherry-pick`.
    CherryPick,
}

/// A branch: the first one is the main branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaneRec {
    /// The name.
    pub name: String,
    /// The `branch` statement; `None` for the main branch.
    pub stmt: Option<usize>,
    /// `order:` as written.
    pub order: Option<i64>,
    /// The commit (index into [`Replay::commits`]) the branch was created at.
    pub fork: Option<usize>,
}

/// A commit, merge or cherry-pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitRec {
    /// The statement that made it.
    pub stmt: usize,
    /// The branch it was made on (index into [`Replay::lanes`]).
    pub lane: usize,
    /// The key in Mermaid's commit table: the id, or a private key for an anonymous commit.
    pub key: String,
    /// True when the source gives an id.
    pub explicit: bool,
    /// What it is.
    pub kind: CommitKind,
    /// Parents, as indices into [`Replay::commits`]: the previous head, then the merged or
    /// picked commit.
    pub parents: Vec<usize>,
}

/// A problem found by the replay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayDiag {
    /// The statement.
    pub stmt: usize,
    /// A stable code.
    pub code: &'static str,
    /// The message.
    pub message: String,
    /// Error when Mermaid refuses the diagram, warning otherwise.
    pub severity: Severity,
}

/// The result of replaying a statement list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Replay {
    /// Branches in creation order; index 0 is the main branch.
    pub lanes: Vec<LaneRec>,
    /// Commits in time order (Mermaid's `seq`).
    pub commits: Vec<CommitRec>,
    /// The checked-out branch before each statement.
    pub ctx_before: Vec<usize>,
    /// The checked-out branch after the last statement.
    pub ctx_end: usize,
    /// The branch a `branch` statement created.
    pub lane_of_stmt: Vec<Option<usize>>,
    /// The commit a statement made.
    pub commit_of_stmt: Vec<Option<usize>>,
    /// Problems, in statement order.
    pub diags: Vec<ReplayDiag>,
    /// Lane indices in display order (Mermaid's branch ordering).
    pub order: Vec<usize>,
}

impl Replay {
    /// The lane named `name`.
    pub fn lane_index(&self, name: &str) -> Option<usize> {
        self.lanes.iter().position(|l| l.name == name)
    }

    /// The first error, if any.
    pub fn first_error(&self) -> Option<&ReplayDiag> {
        self.diags.iter().find(|d| d.severity == Severity::Error)
    }

    /// The display position of a lane (0 is drawn first).
    pub fn lane_pos(&self, lane: usize) -> usize {
        self.order.iter().position(|l| *l == lane).unwrap_or(lane)
    }

    /// The commits of `lane`, in time order.
    pub fn commits_of(&self, lane: usize) -> impl Iterator<Item = usize> + '_ {
        self.commits
            .iter()
            .enumerate()
            .filter(move |(_, c)| c.lane == lane)
            .map(|(i, _)| i)
    }
}

struct State<'a> {
    rp: Replay,
    by_id: HashMap<String, usize>,
    heads: Vec<Option<String>>,
    cur: usize,
    head: Option<usize>,
    names: HashMap<&'a str, usize>,
}

impl State<'_> {
    fn err(&mut self, stmt: usize, code: &'static str, message: String) {
        self.rp.diags.push(ReplayDiag {
            stmt,
            code,
            message,
            severity: Severity::Error,
        });
    }

    fn lane_head(&self, lane: usize) -> Option<usize> {
        let key = self.heads.get(lane)?.as_ref()?;
        self.by_id.get(key).copied()
    }

    fn push_commit(&mut self, c: CommitRec) -> usize {
        let idx = self.rp.commits.len();
        if let Some(h) = self.heads.get_mut(c.lane) {
            *h = Some(c.key.clone());
        }
        self.by_id.insert(c.key.clone(), idx);
        self.rp.commits.push(c);
        self.head = Some(idx);
        idx
    }
}

fn anon_key(seq: usize) -> String {
    // Starts with a control character, so no source text can collide with it.
    format!("\u{1}{seq}")
}

/// Replay `stmts`. `main_name` and `main_order` come from the config (`mainBranchName`,
/// `mainBranchOrder`).
pub fn run(stmts: &[Stmt], main_name: &str, main_order: i64) -> Replay {
    let mut st = State {
        rp: Replay::default(),
        by_id: HashMap::new(),
        heads: vec![None],
        cur: 0,
        head: None,
        names: HashMap::new(),
    };
    st.rp.lanes.push(LaneRec {
        name: main_name.to_owned(),
        stmt: None,
        order: Some(main_order),
        fork: None,
    });
    let mut lane_names: HashMap<String, usize> = HashMap::new();
    lane_names.insert(main_name.to_owned(), 0);
    st.names.clear();
    for (i, s) in stmts.iter().enumerate() {
        st.rp.ctx_before.push(st.cur);
        st.rp.lane_of_stmt.push(None);
        st.rp.commit_of_stmt.push(None);
        let Body::Cmd(cmd) = &s.body else { continue };
        match cmd.kw {
            Kw::Commit => commit(&mut st, i, cmd),
            Kw::Branch => branch(&mut st, &mut lane_names, i, cmd),
            Kw::Checkout | Kw::Switch => checkout(&mut st, &lane_names, i, cmd),
            Kw::Merge => merge(&mut st, &lane_names, i, cmd),
            Kw::CherryPick => cherry_pick(&mut st, i, cmd),
        }
    }
    st.rp.ctx_end = st.cur;
    st.rp.order = display_order(&st.rp.lanes);
    st.rp
}

fn commit(st: &mut State<'_>, i: usize, cmd: &Cmd) {
    let seq = st.rp.commits.len();
    let id = cmd.get("id").unwrap_or("");
    let explicit = !id.is_empty();
    let key = if explicit {
        id.to_owned()
    } else {
        anon_key(seq)
    };
    if explicit && st.by_id.contains_key(&key) {
        st.rp.diags.push(ReplayDiag {
            stmt: i,
            code: "duplicate-commit-id",
            message: format!("Another commit already has the id `{id}`; Mermaid keeps the later one."),
            severity: Severity::Warning,
        });
    }
    let kind = match cmd.get("type") {
        Some("REVERSE") => CommitKind::Reverse,
        Some("HIGHLIGHT") => CommitKind::Highlight,
        _ => CommitKind::Normal,
    };
    let idx = st.push_commit(CommitRec {
        stmt: i,
        lane: st.cur,
        key,
        explicit,
        kind,
        parents: st.head.into_iter().collect(),
    });
    st.rp.commit_of_stmt[i] = Some(idx);
}

fn branch(st: &mut State<'_>, names: &mut HashMap<String, usize>, i: usize, cmd: &Cmd) {
    let Some(name) = cmd.name.as_ref().map(|n| n.text.as_str()) else {
        return;
    };
    if names.contains_key(name) {
        st.err(
            i,
            "branch-exists",
            format!("Branch `{name}` already exists. Use `checkout {name}` to switch to it."),
        );
        return;
    }
    let lane = st.rp.lanes.len();
    names.insert(name.to_owned(), lane);
    st.rp.lanes.push(LaneRec {
        name: name.to_owned(),
        stmt: Some(i),
        order: cmd.get("order").and_then(|o| o.parse::<i64>().ok()),
        fork: st.head,
    });
    let head_key = st.head.map(|h| st.rp.commits[h].key.clone());
    st.heads.push(head_key);
    st.cur = lane;
    st.head = st.lane_head(lane);
    st.rp.lane_of_stmt[i] = Some(lane);
}

fn checkout(st: &mut State<'_>, names: &HashMap<String, usize>, i: usize, cmd: &Cmd) {
    let Some(name) = cmd.name.as_ref().map(|n| n.text.as_str()) else {
        return;
    };
    let Some(&lane) = names.get(name) else {
        st.err(
            i,
            "unknown-branch",
            format!("Branch `{name}` does not exist yet. Create it with `branch {name}` first."),
        );
        return;
    };
    st.cur = lane;
    st.head = st.lane_head(lane);
}

fn merge(st: &mut State<'_>, names: &HashMap<String, usize>, i: usize, cmd: &Cmd) {
    let Some(other_name) = cmd.name.as_ref().map(|n| n.text.as_str()) else {
        return;
    };
    let other = names.get(other_name).copied();
    let cur_commit = st.lane_head(st.cur);
    let other_commit = other.and_then(|o| st.lane_head(o));
    if let (Some(c), Some(_), Some(o)) = (cur_commit, other_commit, other) {
        if st.rp.commits[c].lane == o {
            return st.err(
                i,
                "merge-self",
                format!("Cannot merge branch `{other_name}` into itself: the current head was made on it."),
            );
        }
    }
    if names.get(other_name) == Some(&st.cur) {
        return st.err(
            i,
            "merge-self",
            "Cannot merge a branch into itself.".to_owned(),
        );
    }
    let cur_name = st.rp.lanes[st.cur].name.clone();
    let Some(cc) = cur_commit else {
        return st.err(
            i,
            "merge-no-commits",
            format!("Branch `{cur_name}` has no commits to merge into."),
        );
    };
    let Some(o) = other else {
        return st.err(
            i,
            "merge-unknown-branch",
            format!("Branch `{other_name}` does not exist."),
        );
    };
    let Some(oc) = other_commit else {
        return st.err(
            i,
            "merge-no-commits",
            format!("Branch `{other_name}` has no commits to merge."),
        );
    };
    if cc == oc {
        return st.err(
            i,
            "merge-same-head",
            format!("Branches `{cur_name}` and `{other_name}` have the same head; there is nothing to merge."),
        );
    }
    let custom = cmd.get("id").unwrap_or("");
    if !custom.is_empty() && st.by_id.contains_key(custom) {
        return st.err(
            i,
            "merge-duplicate-id",
            format!("A commit with the id `{custom}` already exists; use a different id for the merge."),
        );
    }
    let _ = o;
    let seq = st.rp.commits.len();
    let explicit = !custom.is_empty();
    let idx = st.push_commit(CommitRec {
        stmt: i,
        lane: st.cur,
        key: if explicit {
            custom.to_owned()
        } else {
            anon_key(seq)
        },
        explicit,
        kind: CommitKind::Merge,
        parents: st.head.into_iter().chain([oc]).collect(),
    });
    st.rp.commit_of_stmt[i] = Some(idx);
}

fn cherry_pick(st: &mut State<'_>, i: usize, cmd: &Cmd) {
    let source_id = cmd.get("id").unwrap_or("");
    let Some(&src) = st.by_id.get(source_id).filter(|_| !source_id.is_empty()) else {
        return st.err(
            i,
            "cherry-pick-unknown-commit",
            "A cherry-pick needs the `id` of an existing commit.".to_owned(),
        );
    };
    let parent = cmd.get("parent").unwrap_or("");
    let source = st.rp.commits[src].clone();
    if !parent.is_empty() {
        let is_parent = source
            .parents
            .iter()
            .any(|p| st.rp.commits[*p].key == parent);
        if !is_parent {
            return st.err(
                i,
                "cherry-pick-bad-parent",
                format!("`{parent}` is not an immediate parent of commit `{source_id}`."),
            );
        }
    }
    if source.kind == CommitKind::Merge && parent.is_empty() {
        return st.err(
            i,
            "cherry-pick-needs-parent",
            format!("`{source_id}` is a merge commit; say which parent to cherry-pick with `parent:`."),
        );
    }
    if source.lane == st.cur {
        return st.err(
            i,
            "cherry-pick-same-branch",
            format!("Commit `{source_id}` is already on the current branch."),
        );
    }
    if st.heads[st.cur].is_none() {
        return st.err(
            i,
            "cherry-pick-no-commits",
            format!(
                "Branch `{}` has no commits to cherry-pick onto.",
                st.rp.lanes[st.cur].name
            ),
        );
    }
    let seq = st.rp.commits.len();
    let idx = st.push_commit(CommitRec {
        stmt: i,
        lane: st.cur,
        key: anon_key(seq),
        explicit: false,
        kind: CommitKind::CherryPick,
        parents: st.head.into_iter().chain([src]).collect(),
    });
    st.rp.commit_of_stmt[i] = Some(idx);
}

/// Mermaid's branch order: an explicit `order` as is, otherwise `0.<index>` read as a decimal
/// (so the tenth unordered branch ties with the first); the sort is stable.
fn display_order(lanes: &[LaneRec]) -> Vec<usize> {
    let mut keyed: Vec<(f64, usize)> = lanes
        .iter()
        .enumerate()
        .map(|(i, l)| {
            let v = l
                .order
                .map_or_else(|| format!("0.{i}").parse::<f64>().unwrap_or(0.0), |o| o as f64);
            (v, i)
        })
        .collect();
    keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
    keyed.into_iter().map(|(_, i)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::super::model::{Attr, Name};
    use super::*;
    use alp_core::ElementId;

    fn s(kw: Kw, name: Option<&str>, attrs: &[(&'static str, &str)]) -> Stmt {
        let mut c = Cmd::new(kw);
        c.name = name.map(|n| Name {
            text: n.to_owned(),
            span: 0..0,
        });
        c.attrs = attrs.iter().map(|(k, v)| Attr::new(k, v)).collect();
        Stmt::new(ElementId(1), Body::Cmd(c))
    }

    fn codes(stmts: &[Stmt]) -> Vec<&'static str> {
        run(stmts, "main", 0).diags.iter().map(|d| d.code).collect()
    }

    #[test]
    fn merge_rules_follow_mermaid() {
        let fast_forward = [
            s(Kw::Commit, None, &[("id", "A")]),
            s(Kw::Branch, Some("b"), &[]),
            s(Kw::Checkout, Some("main"), &[]),
            s(Kw::Commit, None, &[("id", "B")]),
            s(Kw::Checkout, Some("b"), &[]),
            s(Kw::Merge, Some("main"), &[]),
        ];
        assert_eq!(codes(&fast_forward), ["merge-self"]);
        let same_head = [
            s(Kw::Commit, None, &[]),
            s(Kw::Branch, Some("b"), &[]),
            s(Kw::Checkout, Some("main"), &[]),
            s(Kw::Merge, Some("b"), &[]),
        ];
        assert_eq!(codes(&same_head), ["merge-same-head"]);
        let ok = [
            s(Kw::Commit, None, &[]),
            s(Kw::Branch, Some("b"), &[]),
            s(Kw::Commit, None, &[]),
            s(Kw::Checkout, Some("main"), &[]),
            s(Kw::Commit, None, &[]),
            s(Kw::Merge, Some("b"), &[("id", "M")]),
        ];
        let rp = run(&ok, "main", 0);
        assert!(rp.diags.is_empty());
        assert_eq!(rp.commits[3].parents, vec![2, 1]);
        assert_eq!(rp.commits[3].kind, CommitKind::Merge);
    }

    #[test]
    fn checkout_branch_and_cherry_pick_errors() {
        assert_eq!(
            codes(&[s(Kw::Checkout, Some("nope"), &[])]),
            ["unknown-branch"]
        );
        let twice = [
            s(Kw::Branch, Some("b"), &[]),
            s(Kw::Branch, Some("b"), &[]),
        ];
        assert_eq!(codes(&twice), ["branch-exists"]);
        let pick = [
            s(Kw::Commit, None, &[("id", "A")]),
            s(Kw::CherryPick, None, &[("id", "A")]),
        ];
        assert_eq!(codes(&pick), ["cherry-pick-same-branch"]);
        assert_eq!(
            codes(&[s(Kw::CherryPick, None, &[("id", "zzz")])]),
            ["cherry-pick-unknown-commit"]
        );
    }

    #[test]
    fn lane_order_follows_mermaid() {
        let stmts = [
            s(Kw::Commit, None, &[]),
            s(Kw::Branch, Some("test1"), &[("order", "3")]),
            s(Kw::Branch, Some("test2"), &[("order", "2")]),
            s(Kw::Branch, Some("test3"), &[("order", "1")]),
        ];
        let rp = run(&stmts, "main", 0);
        let names: Vec<&str> = rp.order.iter().map(|i| rp.lanes[*i].name.as_str()).collect();
        assert_eq!(names, ["main", "test3", "test2", "test1"]);
    }

    #[test]
    fn duplicate_ids_warn_and_the_later_commit_wins() {
        let stmts = [
            s(Kw::Commit, None, &[("id", "A")]),
            s(Kw::Commit, None, &[("id", "A")]),
        ];
        let rp = run(&stmts, "main", 0);
        assert_eq!(rp.diags.len(), 1);
        assert_eq!(rp.diags[0].severity, Severity::Warning);
        assert!(rp.first_error().is_none());
    }
}
