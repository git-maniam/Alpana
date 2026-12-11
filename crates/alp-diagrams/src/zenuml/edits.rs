//! `DiagramModel::apply` for ZenUML: what every command does to the model. The planner turns the
//! same change into text edits by comparing the item lists before and after, so this is where
//! the semantics live. Every command is applied to a copy, checked by serializing and parsing it
//! again, and only then kept.

use super::model::{Async, Create, Decl, Frag, Item, ItemKind, Sync as SyncMsg, Zenuml};
use super::model_impl::kinds;
use super::stmt::split_signature;
use super::syntax::{is_fragment, is_plain_name, needs_cond, takes_cond, written_name, RESERVED, STARTER};
use alp_core::model::{EdgeEnd, ModelCommand, ModelError, PropValue, SerializeStyle};
use alp_core::ElementId;
use alp_mermaid_common::ident::fresh_id;

pub(super) fn invalid<T>(why: &str) -> Result<T, ModelError> {
    Err(ModelError::Invalid(why.to_owned()))
}

/// Make `s` safe to write on one line: line breaks become blanks.
pub fn clean_line(s: &str) -> String {
    s.replace(['\r', '\n'], " ").trim().to_owned()
}

pub(super) fn props_get<'a>(props: &'a [(String, PropValue)], key: &str) -> Option<&'a PropValue> {
    props.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

pub(super) fn prop_int(props: &[(String, PropValue)], key: &str) -> Option<usize> {
    match props_get(props, key)? {
        PropValue::Int(i) => usize::try_from(*i).ok(),
        _ => None,
    }
}

pub(super) fn prop_str<'a>(props: &'a [(String, PropValue)], key: &str) -> Option<&'a str> {
    props_get(props, key).and_then(PropValue::as_str)
}

/// Apply a command; on error the model is unchanged.
pub fn apply(m: &mut Zenuml, cmd: &ModelCommand) -> Result<(), ModelError> {
    let mut work = m.clone();
    work.run(cmd)?;
    if !work.balanced() {
        return invalid("That would leave a block without its `}`.");
    }
    work.normalize();
    let text = super::serialize::serialize(&work, &SerializeStyle::default());
    if let Some(why) = super::parser::first_error(&text) {
        return Err(ModelError::Invalid(why));
    }
    *m = work;
    Ok(())
}

impl Zenuml {
    fn run(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        match cmd {
            ModelCommand::AddElement { kind, id_hint, props, .. } => {
                self.add(&kind.0, id_hint.as_deref(), props)
            }
            ModelCommand::RemoveElements { ids, keep_children } => self.remove(ids, *keep_children),
            ModelCommand::SetProperty { ids, key, value } => {
                for id in ids {
                    self.set_property(*id, key, value)?;
                    self.normalize();
                }
                Ok(())
            }
            ModelCommand::Connect { from, to, props } => self.connect(*from, *to, props),
            ModelCommand::Reconnect { edge, end, to } => self.reconnect(*edge, *end, *to),
            ModelCommand::Reorder { id, before } => self.reorder(*id, *before),
            ModelCommand::Batch(cmds) => {
                for c in cmds {
                    self.run(c)?;
                    self.normalize();
                }
                Ok(())
            }
            ModelCommand::Reparent { .. } | ModelCommand::SetDiagramProperty { .. } => {
                Err(ModelError::Unsupported)
            }
        }
    }

    /// Insert a statement at `idx` (the end when `None`); never into the participant head.
    pub(super) fn insert_item(&mut self, idx: Option<usize>, item: Item) -> usize {
        let at = idx
            .unwrap_or(self.items.len())
            .min(self.items.len())
            .max(self.head_end());
        self.items.insert(at, item);
        at
    }

    /// The names of the participants (without the starter) in layout order.
    pub(super) fn names(&self) -> Vec<String> {
        self.participants
            .iter()
            .filter(|p| !p.is_starter())
            .map(|p| p.name.clone())
            .collect()
    }

    /// Declare the participants of `prefix`, in that order, at the front of the head: existing
    /// declaration lines are reused and moved, missing ones are made, the other declarations
    /// follow. The layout order then starts with `prefix`.
    pub(super) fn declare_prefix(&mut self, prefix: &[String]) {
        let h = self.head_end();
        let mut pool: Vec<Option<Item>> = Vec::new();
        let mut shape: Vec<Option<usize>> = Vec::new();
        let mut head: Vec<Item> = self.items.drain(..h).collect();
        for it in &mut head {
            if matches!(it.kind, ItemKind::Decl(_)) {
                shape.push(Some(pool.len()));
                pool.push(Some(it.clone()));
            } else {
                shape.push(None);
            }
        }
        let name_of = |it: &Item| match &it.kind {
            ItemKind::Decl(d) => d.name.clone(),
            _ => String::new(),
        };
        let mut seq: Vec<Item> = Vec::new();
        for name in prefix {
            let at = pool.iter().position(|s| s.as_ref().is_some_and(|it| &name_of(it) == name));
            let it = match at.and_then(|k| pool[k].take()) {
                Some(it) => it,
                None => Item::new(ItemKind::Decl(Decl { name: name.clone(), ..Decl::default() })),
            };
            seq.push(it);
        }
        seq.extend(pool.into_iter().flatten());
        let mut seq = seq.into_iter();
        let mut out: Vec<Item> = Vec::with_capacity(head.len() + 4);
        for (it, s) in head.into_iter().zip(shape) {
            match s {
                Some(_) => out.extend(seq.next()),
                None => out.push(it),
            }
        }
        out.extend(seq);
        let rest = std::mem::take(&mut self.items);
        self.items = out;
        self.items.extend(rest);
        self.normalize();
    }

    /// Give `name` a declaration line (and its predecessors one, so the order is kept).
    pub(super) fn ensure_decl(&mut self, name: &str) {
        let has = self
            .items
            .iter()
            .any(|it| matches!(&it.kind, ItemKind::Decl(d) if d.name == name));
        if has {
            return;
        }
        let mut prefix = self.names();
        if let Some(p) = prefix.iter().position(|n| n == name) {
            prefix.truncate(p + 1);
        }
        self.declare_prefix(&prefix);
    }

    fn add(&mut self, kind: &str, id_hint: Option<&str>, props: &[(String, PropValue)]) -> Result<(), ModelError> {
        match kind {
            kinds::PARTICIPANT => self.add_participant_cmd(id_hint, props),
            kinds::FRAGMENT => self.add_fragment(props),
            kinds::BRANCH => self.add_branch(props),
            kinds::MESSAGE => match prop_str(props, "type") {
                Some("return") | None => {
                    let expr = prop_str(props, "label").map_or_else(String::new, clean_line);
                    let item = Item::new(ItemKind::Return(super::model::Ret { expr }));
                    self.insert_item(prop_int(props, "index"), item);
                    Ok(())
                }
                _ => invalid("Draw a message between two lifelines to add it."),
            },
            _ => Err(ModelError::Unsupported),
        }
    }

    fn add_participant_cmd(&mut self, id_hint: Option<&str>, props: &[(String, PropValue)]) -> Result<(), ModelError> {
        let annot = prop_str(props, "type")
            .map(str::trim)
            .filter(|t| !t.is_empty() && *t != "participant" && t.chars().all(|c| c.is_alphanumeric() || c == '_'))
            .map(str::to_owned);
        let taken = |s: &str| self.find(s).is_some();
        let name = match id_hint.filter(|h| is_plain_name(h) && !taken(h)) {
            Some(h) => h.to_owned(),
            None => fresh_id(annot.as_deref().unwrap_or("Participant"), &taken, &RESERVED),
        };
        let alias = prop_str(props, "label")
            .map(clean_line)
            .filter(|l| !l.is_empty() && *l != name)
            .map(|l| written_name(&l));
        let decl = Decl { annot, name: name.clone(), alias, ..Decl::default() };
        let others = self.names();
        match prop_int(props, "index") {
            Some(slot) if slot < others.len() || others.iter().any(|n| !self.has_decl(n)) => {
                let mut prefix: Vec<String> = others.iter().take(slot).cloned().collect();
                prefix.push(name.clone());
                self.declare_prefix(&prefix);
                self.set_decl(&name, decl);
            }
            _ => {
                let at = self.head_end();
                self.items.insert(at, Item::new(ItemKind::Decl(decl)));
            }
        }
        Ok(())
    }

    /// True when `name` has a declaration line.
    pub(super) fn has_decl(&self, name: &str) -> bool {
        self.items
            .iter()
            .any(|it| matches!(&it.kind, ItemKind::Decl(d) if d.name == name))
    }

    /// Replace the first declaration of `name`.
    fn set_decl(&mut self, name: &str, decl: Decl) {
        for it in &mut self.items {
            if matches!(&it.kind, ItemKind::Decl(d) if d.name == name) {
                it.kind = ItemKind::Decl(decl);
                return;
            }
        }
    }

    fn add_fragment(&mut self, props: &[(String, PropValue)]) -> Result<(), ModelError> {
        let kw = prop_str(props, "type").unwrap_or("if");
        if !is_fragment(kw) {
            return invalid("Unknown fragment type.");
        }
        let cond = match prop_str(props, "label").map(clean_line).filter(|c| !c.is_empty()) {
            Some(c) if takes_cond(kw) => Some(c),
            _ if needs_cond(kw) => Some("condition".to_owned()),
            _ => None,
        };
        let frag = Frag { kw: kw.to_owned(), cond };
        let at = self.insert_item(prop_int(props, "index"), Item::new(ItemKind::Open(frag)));
        self.items.insert(at + 1, Item::new(ItemKind::Close));
        Ok(())
    }

    fn add_branch(&mut self, props: &[(String, PropValue)]) -> Result<(), ModelError> {
        let word = prop_str(props, "type")
            .and_then(super::model::BranchWord::from_text)
            .unwrap_or(super::model::BranchWord::Else);
        let at = prop_int(props, "index").unwrap_or(self.items.len()).min(self.items.len());
        let scopes = self.scopes();
        let open = if at >= self.items.len() { None } else { scopes[at] };
        let open = open.or_else(|| self.opener_before(at));
        let Some(open) = open.filter(|o| matches!(self.items[*o].kind, ItemKind::Open(_))) else {
            return invalid("A branch goes inside an `if` or a `try` block.");
        };
        let cond = match prop_str(props, "label").map(clean_line).filter(|c| !c.is_empty()) {
            Some(c) if word.needs_cond() || word == super::model::BranchWord::Catch => Some(c),
            _ if word.needs_cond() => Some("condition".to_owned()),
            _ => None,
        };
        let at = at.max(open + 1);
        self.items.insert(at, Item::new(ItemKind::Branch(super::model::Branch { word, cond })));
        Ok(())
    }

    /// The innermost block that is open at the gap before item `idx`.
    pub(super) fn opener_before(&self, idx: usize) -> Option<usize> {
        let mut stack: Vec<usize> = Vec::new();
        for (i, it) in self.items.iter().enumerate().take(idx) {
            if matches!(it.kind, ItemKind::Close) {
                stack.pop();
            } else if it.opens() {
                stack.push(i);
            }
        }
        stack.last().copied()
    }

    // ---- connect -----------------------------------------------------------------------------

    /// The explicit sender to write for `name` at a gap whose block receiver is `recv`.
    fn sender_for(recv: &str, name: &str) -> Result<Option<String>, ModelError> {
        if name == STARTER {
            if recv == STARTER {
                return Ok(None);
            }
            return invalid("The implicit caller can only send from the top level.");
        }
        Ok((name != recv).then(|| name.to_owned()))
    }

    fn connect(&mut self, from: ElementId, to: ElementId, props: &[(String, PropValue)]) -> Result<(), ModelError> {
        let (f, t) = (
            self.participant_by_eid(from).ok_or(ModelError::UnknownElement)?,
            self.participant_by_eid(to).ok_or(ModelError::UnknownElement)?,
        );
        let (fname, tname) = (self.participants[f].name.clone(), self.participants[t].name.clone());
        if tname == STARTER {
            return invalid("Nothing can be sent to the implicit caller.");
        }
        let gap = prop_int(props, "index").unwrap_or(self.items.len()).min(self.items.len()).max(self.head_end());
        let (recv, _) = self.context_at(gap);
        let label = prop_str(props, "label").map(clean_line);
        let kind = match prop_str(props, "type").unwrap_or("sync") {
            "async" => ItemKind::Async(Async {
                reply: None,
                from: Self::sender_for(&recv, &fname)?,
                to: tname,
                text: label.filter(|l| !l.is_empty()).unwrap_or_else(|| "message".to_owned()),
            }),
            "create" => {
                if fname != recv {
                    return invalid("`new` creates a participant from the receiver of the block it is in.");
                }
                ItemKind::Create(Create {
                    assign: None,
                    name: tname,
                    args: label.filter(|l| !l.is_empty()),
                    block: false,
                })
            }
            "sync" => {
                let (method, args) = match label.filter(|l| !l.is_empty()) {
                    Some(l) => split_signature(&l),
                    None => ("method".to_owned(), Some(String::new())),
                };
                ItemKind::Sync(SyncMsg {
                    assign: None,
                    from: Self::sender_for(&recv, &fname)?,
                    to: Some(tname),
                    method,
                    args: args.or_else(|| Some(String::new())),
                    block: false,
                })
            }
            _ => return invalid("Unknown message type."),
        };
        self.insert_item(Some(gap), Item::new(kind));
        Ok(())
    }

    fn reconnect(&mut self, edge: ElementId, end: EdgeEnd, to: ElementId) -> Result<(), ModelError> {
        let t = self.participant_by_eid(to).ok_or(ModelError::UnknownElement)?;
        let name = self.participants[t].name.clone();
        let i = self.item_by_eid(edge).ok_or(ModelError::UnknownElement)?;
        let (recv, _) = self.context_at(i);
        match end {
            EdgeEnd::From => {
                let sender = Self::sender_for(&recv, &name)?;
                match &mut self.items[i].kind {
                    ItemKind::Sync(s) => s.from = sender,
                    ItemKind::Async(a) => a.from = sender,
                    _ => return invalid("The sender of this message follows from where it is written."),
                }
            }
            EdgeEnd::To => {
                if name == STARTER {
                    return invalid("Nothing can be sent to the implicit caller.");
                }
                match &mut self.items[i].kind {
                    ItemKind::Sync(s) => s.to = Some(name),
                    ItemKind::Async(a) => a.to = name,
                    ItemKind::Create(c) => c.name = name,
                    _ => return invalid("The receiver of this message follows from where it is written."),
                }
            }
        }
        Ok(())
    }
}
