//! Tables derived from the statement tree: the states, the elements in source order, and the
//! home of every state.
//!
//! **Home.** Mermaid keeps every state once, globally, and draws it inside the last composite
//! that mentions it; a mention at the top level never moves a state out of a composite. The
//! home computed here follows that rule, ignoring mentions from inside the state's own body, and
//! falls back to the composite that declares a state when homes would form a cycle.

use super::model::{ek, Scope, ScopeId, StateDiagram, Stereo, StmtKind, ROOT};
use alp_core::{ElementId, ElementRef};
use alp_mermaid_common::diag::Span;
use indexmap::IndexMap;
use std::collections::{HashMap, HashSet};

/// Which element a record stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Elem {
    /// A state or composite, by id.
    State(String),
    /// One concurrency region, by scope.
    Region(ScopeId),
    /// The `[*]` start of a scope.
    Start(ScopeId),
    /// The `[*]` end of a scope.
    End(ScopeId),
    /// A note statement.
    Note(ScopeId, usize),
    /// A transition statement.
    Trans(ScopeId, usize),
}

/// What is known about one scope after a rebuild.
#[derive(Debug, Clone, Default)]
pub struct ScopeInfo {
    /// Reachable from the top level.
    pub reachable: bool,
    /// The composite that owns the scope.
    pub owner: Option<String>,
    /// Region index within the owner's body.
    pub index: usize,
    /// How many scopes the owner's body has.
    pub n_regions: usize,
    /// The scope that holds the composite statement.
    pub parent: ScopeId,
    /// Stable key used in layout keys.
    pub key: String,
    /// A transition leaves `[*]` here.
    pub uses_start: bool,
    /// A transition enters `[*]` here.
    pub uses_end: bool,
}

/// One state (or composite) as the whole diagram sees it.
#[derive(Debug, Clone)]
pub struct StateInfo {
    /// Element id.
    pub eid: ElementId,
    /// The scope the state is drawn in.
    pub home: ScopeId,
    /// The stereotype, if any.
    pub stereo: Option<Stereo>,
    /// All descriptions, in source order.
    pub descs: Vec<String>,
    /// Classes from `:::` and `class` statements.
    pub classes: Vec<String>,
    /// The statement that gives the state a body.
    pub composite: Option<(ScopeId, usize)>,
    /// The first statement that mentions the state.
    pub first: (ScopeId, usize),
}

/// The derived tables.
#[derive(Debug, Clone, Default)]
pub struct Derived {
    /// Statement locations in source order.
    pub order: Vec<(ScopeId, usize)>,
    /// By scope.
    pub scopes: Vec<ScopeInfo>,
    /// By id, in first-mention order.
    pub states: IndexMap<String, StateInfo>,
    /// Every element in source order.
    pub elems: Vec<(ElementId, Elem)>,
    /// The elements as the engine sees them.
    pub refs: Vec<ElementRef>,
    index: HashMap<ElementId, usize>,
}

impl Derived {
    /// The element behind an id.
    pub fn elem_of(&self, id: ElementId) -> Option<&Elem> {
        self.index.get(&id).map(|i| &self.elems[*i].1)
    }

    /// The home of a state.
    pub fn home(&self, name: &str) -> Option<ScopeId> {
        self.states.get(name).map(|s| s.home)
    }
}

type Loc = (ScopeId, usize);

/// Statement locations in source order, filling in the scope table on the way.
fn walk(m: &StateDiagram) -> (Vec<Loc>, Vec<ScopeInfo>) {
    let mut info = vec![ScopeInfo::default(); m.scopes.len()];
    info[ROOT].reachable = true;
    let mut order = Vec::new();
    let mut keys: HashSet<String> = HashSet::new();
    let mut stack: Vec<(ScopeId, usize)> = vec![(ROOT, 0)];
    while let Some(top) = stack.last_mut() {
        let (scope, idx) = *top;
        let Some(st) = m.scopes.get(scope).and_then(|s| s.stmts.get(idx)) else {
            stack.pop();
            continue;
        };
        top.1 += 1;
        order.push((scope, idx));
        if let StmtKind::State(s) = &st.kind {
            if let Some(body) = &s.body {
                let n = body.scopes.len();
                for (k, &sid) in body.scopes.iter().enumerate().rev() {
                    if sid >= info.len() || info[sid].reachable {
                        continue;
                    }
                    let mut key = if n == 1 { s.id.clone() } else { format!("{}#{k}", s.id) };
                    if !keys.insert(key.clone()) {
                        key = format!("{key}@{sid}");
                    }
                    info[sid] = ScopeInfo {
                        reachable: true,
                        owner: Some(s.id.clone()),
                        index: k,
                        n_regions: n,
                        parent: scope,
                        key,
                        uses_start: false,
                        uses_end: false,
                    };
                    stack.push((sid, 0));
                }
            }
        }
    }
    (order, info)
}

fn inside(info: &[ScopeInfo], mut scope: ScopeId, name: &str) -> bool {
    let mut guard = 0;
    while scope != ROOT && guard < 100_000 {
        if info[scope].owner.as_deref() == Some(name) {
            return true;
        }
        scope = info[scope].parent;
        guard += 1;
    }
    false
}

fn push_unique(v: &mut Vec<String>, s: &str) {
    if !v.iter().any(|x| x == s) {
        v.push(s.to_string());
    }
}

struct Pass<'a> {
    info: Vec<ScopeInfo>,
    states: IndexMap<String, StateInfo>,
    plan: Vec<Elem>,
    classes: Vec<(String, String)>,
    m: &'a StateDiagram,
}

impl Pass<'_> {
    fn mention(&mut self, name: &str, loc: Loc, marks: &[String]) {
        let scope = loc.0;
        if !self.states.contains_key(name) {
            self.states.insert(
                name.to_string(),
                StateInfo {
                    eid: ElementId(0),
                    home: ROOT,
                    stereo: None,
                    descs: Vec::new(),
                    classes: Vec::new(),
                    composite: None,
                    first: loc,
                },
            );
            self.plan.push(Elem::State(name.to_string()));
        }
        let own = self.states[name].composite.is_some();
        let skip = own && inside(&self.info, scope, name);
        if let Some(st) = self.states.get_mut(name) {
            if !skip && scope != ROOT {
                st.home = scope;
            }
            for c in marks {
                push_unique(&mut st.classes, c);
            }
        }
    }

    fn statement(&mut self, loc: Loc) {
        let m = self.m;
        let Some(st) = m.stmt(loc) else { return };
        match &st.kind {
            StmtKind::State(s) => {
                self.mention(&s.id, loc, &s.marks);
                if let Some(info) = self.states.get_mut(&s.id) {
                    if let Some(d) = &s.desc {
                        info.descs.push(d.clone());
                    }
                    if s.stereo.is_some() {
                        info.stereo = s.stereo;
                    }
                    if s.body.is_some() && info.composite.is_none() {
                        info.composite = Some(loc);
                    }
                }
                if let Some(b) = &s.body {
                    if b.scopes.len() > 1 {
                        for &sid in &b.scopes {
                            self.plan.push(Elem::Region(sid));
                        }
                    }
                }
            }
            StmtKind::Trans(t) => {
                for (end, is_from) in [(&t.from, true), (&t.to, false)] {
                    if end.is_star() {
                        let si = &mut self.info[loc.0];
                        if is_from && !si.uses_start {
                            si.uses_start = true;
                            self.plan.push(Elem::Start(loc.0));
                        } else if !is_from && !si.uses_end {
                            si.uses_end = true;
                            self.plan.push(Elem::End(loc.0));
                        }
                    } else {
                        self.mention(&end.name, loc, &end.marks);
                    }
                }
                self.plan.push(Elem::Trans(loc.0, loc.1));
            }
            StmtKind::Note(n) => {
                self.mention(&n.target, loc, &[]);
                self.plan.push(Elem::Note(loc.0, loc.1));
            }
            StmtKind::Class { targets, class } => {
                for t in targets {
                    self.classes.push((t.clone(), class.clone()));
                }
            }
            _ => {}
        }
    }

    /// Composites whose homes form a cycle go back to the scope that declares them.
    fn fix_cycles(&mut self) {
        let comps: Vec<String> = self
            .states
            .iter()
            .filter(|(_, s)| s.composite.is_some())
            .map(|(n, _)| n.clone())
            .collect();
        let cyclic = comps.iter().any(|c| {
            let mut cur = c.clone();
            for _ in 0..=comps.len() {
                let home = self.states[&cur].home;
                match self.info[home].owner.clone() {
                    None => return false,
                    Some(o) if o == *c => return true,
                    Some(o) => cur = o,
                }
            }
            true
        });
        if cyclic {
            for c in comps {
                if let Some(st) = self.states.get_mut(&c) {
                    st.home = st.composite.map_or(ROOT, |(s, _)| s);
                }
            }
        }
    }
}

fn container(info: &[ScopeInfo], states: &IndexMap<String, StateInfo>, scopes: &[Scope], scope: ScopeId) -> Option<ElementId> {
    if scope == ROOT {
        return None;
    }
    let si = info.get(scope)?;
    if si.n_regions > 1 {
        Some(scopes[scope].eid)
    } else {
        states.get(si.owner.as_deref()?).map(|s| s.eid)
    }
}

impl StateDiagram {
    /// Rebuild every derived table and assign element ids to new elements. Call after any change
    /// to the statements.
    pub fn rebuild(&mut self) {
        let (order, info) = walk(self);
        let mut pass = Pass {
            info,
            states: IndexMap::new(),
            plan: Vec::new(),
            classes: Vec::new(),
            m: self,
        };
        for loc in &order {
            pass.statement(*loc);
        }
        let classes = std::mem::take(&mut pass.classes);
        for (t, c) in classes {
            if let Some(s) = pass.states.get_mut(&t) {
                push_unique(&mut s.classes, &c);
            }
        }
        pass.fix_cycles();
        let Pass { info, mut states, plan, .. } = pass;

        // Element ids, in element order.
        let mut kept: HashMap<String, ElementId> = HashMap::new();
        let mut elems: Vec<(ElementId, Elem)> = Vec::with_capacity(plan.len());
        for e in plan {
            let id = match &e {
                Elem::State(n) => {
                    let id = match self.state_eids.get(n).copied().filter(|i| i.0 != 0) {
                        Some(i) => i,
                        None => self.fresh_eid(),
                    };
                    kept.insert(n.clone(), id);
                    if let Some(s) = states.get_mut(n) {
                        s.eid = id;
                    }
                    id
                }
                Elem::Region(s) => self.ensure(*s, 0),
                Elem::Start(s) => self.ensure(*s, 1),
                Elem::End(s) => self.ensure(*s, 2),
                Elem::Note(s, i) | Elem::Trans(s, i) => self.ensure_stmt(*s, *i),
            };
            elems.push((id, e));
        }
        self.state_eids = kept;
        for (i, sc) in self.scopes.iter_mut().enumerate() {
            let si = info.get(i);
            if !si.is_some_and(|s| s.reachable && s.n_regions > 1) {
                sc.eid = ElementId(0);
            }
            if !si.is_some_and(|s| s.uses_start) {
                sc.start_eid = ElementId(0);
            }
            if !si.is_some_and(|s| s.uses_end) {
                sc.end_eid = ElementId(0);
            }
        }
        self.d = build_refs(self, order, info, states, elems);
        self.span_map = spans_of(self);
    }

    fn ensure(&mut self, scope: ScopeId, which: u8) -> ElementId {
        let cur = match which {
            0 => self.scopes[scope].eid,
            1 => self.scopes[scope].start_eid,
            _ => self.scopes[scope].end_eid,
        };
        if cur.0 != 0 {
            return cur;
        }
        let id = self.fresh_eid();
        match which {
            0 => self.scopes[scope].eid = id,
            1 => self.scopes[scope].start_eid = id,
            _ => self.scopes[scope].end_eid = id,
        }
        id
    }

    fn ensure_stmt(&mut self, scope: ScopeId, idx: usize) -> ElementId {
        let cur = match &self.scopes[scope].stmts[idx].kind {
            StmtKind::Trans(t) => t.eid,
            StmtKind::Note(n) => n.eid,
            _ => ElementId(0),
        };
        if cur.0 != 0 {
            return cur;
        }
        let id = self.fresh_eid();
        match &mut self.scopes[scope].stmts[idx].kind {
            StmtKind::Trans(t) => t.eid = id,
            StmtKind::Note(n) => n.eid = id,
            _ => {}
        }
        id
    }
}

/// What `build_refs` records per element: kind, Mermaid id, label, parent, ends, layout key, container.
type Row = (&'static str, Option<String>, String, Option<ElementId>, Option<(ElementId, ElementId)>, String, bool);

fn build_refs(
    m: &StateDiagram,
    order: Vec<(ScopeId, usize)>,
    info: Vec<ScopeInfo>,
    states: IndexMap<String, StateInfo>,
    elems: Vec<(ElementId, Elem)>,
) -> Derived {
    let key_of = |scope: ScopeId| info.get(scope).map_or(String::new(), |s| if scope == ROOT { "root".to_string() } else { s.key.clone() });
    let mut ordinals: HashMap<&'static str, u32> = HashMap::new();
    let mut pair_count: HashMap<String, usize> = HashMap::new();
    let mut note_count: HashMap<String, usize> = HashMap::new();
    let mut refs = Vec::with_capacity(elems.len());
    let parent_of = |scope: ScopeId| container(&info, &states, &m.scopes, scope);
    for (id, e) in &elems {
        let (kind, mermaid_id, label, parent, ends, layout_key, is_container): Row = match e {
            Elem::State(n) => {
                let s = &states[n];
                let comp = s.composite.is_some();
                let label = if s.descs.is_empty() { n.clone() } else { s.descs.join("\n") };
                (if comp { "composite" } else { "state" }, Some(n.clone()), label, parent_of(s.home), None, n.clone(), comp)
            }
            Elem::Region(sc) => {
                let si = &info[*sc];
                let owner = si.owner.clone().unwrap_or_default();
                (
                    "region",
                    None,
                    String::new(),
                    states.get(&owner).map(|s| s.eid),
                    None,
                    format!("region:{owner}#{}", si.index),
                    true,
                )
            }
            Elem::Start(sc) => ("start", None, String::new(), parent_of(*sc), None, format!("[*]start:{}", key_of(*sc)), false),
            Elem::End(sc) => ("end", None, String::new(), parent_of(*sc), None, format!("[*]end:{}", key_of(*sc)), false),
            Elem::Note(sc, i) => {
                let StmtKind::Note(n) = &m.scopes[*sc].stmts[*i].kind else { continue };
                let k = note_count.entry(n.target.clone()).or_insert(0);
                let key = format!("note:{}#{k}", n.target);
                *k += 1;
                // A note lives in the container of the state it annotates.
                let home = states.get(&n.target).map_or(*sc, |s| s.home);
                ("note", None, n.text.clone(), parent_of(home), None, key, false)
            }
            Elem::Trans(sc, i) => {
                let StmtKind::Trans(t) = &m.scopes[*sc].stmts[*i].kind else { continue };
                let end_id = |name: &str, from: bool| {
                    if name == super::model::STAR {
                        let s = &m.scopes[*sc];
                        if from { s.start_eid } else { s.end_eid }
                    } else {
                        states.get(name).map_or(ElementId(0), |s| s.eid)
                    }
                };
                let end_key = |name: &str, from: bool| {
                    if name == super::model::STAR {
                        format!("[*]{}:{}", if from { "start" } else { "end" }, key_of(*sc))
                    } else {
                        name.to_string()
                    }
                };
                let base = format!("{}\u{2192}{}", end_key(&t.from.name, true), end_key(&t.to.name, false));
                let k = pair_count.entry(base.clone()).or_insert(0);
                let key = format!("{base}#{k}");
                *k += 1;
                (
                    "transition",
                    None,
                    t.label.clone().unwrap_or_default(),
                    parent_of(*sc),
                    Some((end_id(&t.from.name, true), end_id(&t.to.name, false))),
                    key,
                    false,
                )
            }
        };
        let ord = ordinals.entry(kind).or_insert(0);
        refs.push(ElementRef {
            id: *id,
            kind: ek(kind),
            mermaid_id,
            label,
            parent,
            ends,
            layout_key,
            ordinal: *ord,
            is_container,
        });
        *ord += 1;
    }
    let index = elems.iter().enumerate().map(|(i, (id, _))| (*id, i)).collect();
    Derived {
        order,
        scopes: info,
        states,
        elems,
        refs,
        index,
    }
}

fn spans_of(m: &StateDiagram) -> alp_core::SpanMap {
    let mut spans: HashMap<ElementId, Span> = HashMap::new();
    let mut seen_start: HashSet<(ScopeId, bool)> = HashSet::new();
    for (id, e) in &m.d.elems {
        let span = match e {
            Elem::State(n) => {
                let s = &m.d.states[n];
                m.stmt(s.composite.unwrap_or(s.first)).map(|x| x.src.span.clone())
            }
            Elem::Region(sc) => {
                let sc = &m.scopes[*sc];
                Some(sc.divider.span.clone())
            }
            Elem::Start(sc) | Elem::End(sc) => {
                let is_start = matches!(e, Elem::Start(_));
                if seen_start.insert((*sc, is_start)) {
                    m.scopes[*sc].stmts.iter().find_map(|s| match &s.kind {
                        StmtKind::Trans(t) if (is_start && t.from.is_star()) || (!is_start && t.to.is_star()) => Some(s.src.span.clone()),
                        _ => None,
                    })
                } else {
                    None
                }
            }
            Elem::Note(sc, i) | Elem::Trans(sc, i) => m.stmt((*sc, *i)).map(|x| x.src.span.clone()),
        };
        if let Some(sp) = span {
            spans.insert(*id, sp);
        }
    }
    alp_core::SpanMap { spans }
}
