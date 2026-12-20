//! `DiagramModel::apply` for Sequence: what every command does to the model. The planner turns
//! the same change into text edits by comparing the item lists before and after, so this is
//! where the semantics live.

use super::model::{
    Act, Branch, Decl, DeclSpans, Frag, Item, ItemKind, Message, Note, Place, Raw, Sequence,
};
use super::model_impl::{act_from, kinds, place_from};
use super::syntax::{arrow_by_token, branch_word, is_reserved, keyword_of, FRAGMENTS, PTYPES};
use alp_core::model::{EdgeEnd, ElementKind, ModelCommand, ModelError, PropValue};
use alp_core::ElementId;
use alp_mermaid_common::ident::fresh_id;

fn invalid<T>(why: &str) -> Result<T, ModelError> {
    Err(ModelError::Invalid(why.to_owned()))
}

/// Make `s` safe to write as the text of a message, note, label or alias: a line break becomes
/// `<br/>`, a `;` or a bare `#` becomes its entity code.
pub fn clean_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let normalized = s.replace("\r\n", "\n").replace('\r', "\n");
    let mut i = 0;
    while i < normalized.len() {
        let rest = &normalized[i..];
        let c = rest.chars().next().unwrap_or(' ');
        match c {
            '\n' => out.push_str("<br/>"),
            ';' => out.push_str("#59;"),
            '#' => out.push_str("#35;"),
            c => out.push(c),
        }
        i += c.len_utf8();
    }
    out.trim().to_owned()
}

/// True for an id the app may write: letters, digits and `_`, not a keyword.
pub fn is_new_id(s: &str) -> bool {
    !s.is_empty()
        && s.chars().all(|c| c.is_alphanumeric() || c == '_')
        && !is_reserved(s)
        && keyword_of(s).is_none()
}

fn props_get<'a>(props: &'a [(String, PropValue)], key: &str) -> Option<&'a PropValue> {
    props.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn prop_int(props: &[(String, PropValue)], key: &str) -> Option<usize> {
    match props_get(props, key)? {
        PropValue::Int(i) => usize::try_from(*i).ok(),
        _ => None,
    }
}

fn prop_str<'a>(props: &'a [(String, PropValue)], key: &str) -> Option<&'a str> {
    props_get(props, key).and_then(PropValue::as_str)
}

/// Apply a command; on error the model is unchanged.
pub fn apply(m: &mut Sequence, cmd: &ModelCommand) -> Result<(), ModelError> {
    let mut work = m.clone();
    work.run(cmd)?;
    if !work.balanced() {
        return invalid("That would leave a block without its `end`.");
    }
    work.normalize();
    let text = super::serialize::serialize(&work, &alp_core::model::SerializeStyle::default());
    if let Some(why) = super::parser::first_error(&text) {
        return Err(ModelError::Invalid(why));
    }
    *m = work;
    Ok(())
}

impl Sequence {
    fn run(&mut self, cmd: &ModelCommand) -> Result<(), ModelError> {
        match cmd {
            ModelCommand::AddElement { kind, id_hint, props, .. } => {
                self.add(kind, id_hint.as_deref(), props)
            }
            ModelCommand::RemoveElements { ids, keep_children } => self.remove(ids, *keep_children),
            ModelCommand::SetProperty { ids, key, value } => {
                for id in ids {
                    self.set_property(*id, key, value)?;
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

    fn participant_of(&self, eid: ElementId) -> Result<usize, ModelError> {
        self.participant_by_eid(eid).ok_or(ModelError::UnknownElement)
    }

    // ---- add -------------------------------------------------------------------------------

    fn add(
        &mut self,
        kind: &ElementKind,
        id_hint: Option<&str>,
        props: &[(String, PropValue)],
    ) -> Result<(), ModelError> {
        match kind.0.as_str() {
            kinds::PARTICIPANT => self.add_participant_cmd(id_hint, props),
            kinds::NOTE => self.add_note(props),
            kinds::FRAGMENT => self.add_fragment(props),
            kinds::BRANCH => self.add_branch(props),
            kinds::STATEMENT => self.add_statement(props),
            _ => Err(ModelError::Unsupported),
        }
    }

    fn add_participant_cmd(
        &mut self,
        id_hint: Option<&str>,
        props: &[(String, PropValue)],
    ) -> Result<(), ModelError> {
        let ty = prop_str(props, "type").unwrap_or("participant");
        let actor = ty == "actor";
        let ptype = PTYPES.contains(&ty).then(|| ty.to_owned());
        let taken = |s: &str| self.find(s).is_some();
        let id = match id_hint.filter(|h| is_new_id(h) && !taken(h)) {
            Some(h) => h.to_owned(),
            None => fresh_id(if actor { "Actor" } else { "P" }, &taken, super::syntax::RESERVED),
        };
        let alias = prop_str(props, "label")
            .map(clean_text)
            .filter(|l| !l.is_empty() && *l != id);
        let n = self.order.len();
        let slot = prop_int(props, "index").unwrap_or(n).min(n);
        let p = self.add_participant(&id, 0..0);
        {
            let part = &mut self.participants[p];
            part.actor = actor;
            part.ptype = ptype;
            part.alias = alias;
        }
        let decl = Item::new(ItemKind::Decl(Decl { p, sp: DeclSpans::default() }));
        if slot >= n {
            let in_head = self.order.iter().all(|&q| {
                let part = &self.participants[q];
                !part.created && part.box_idx.is_none() && self.has_decl(q)
            });
            if in_head && n > 0 {
                let last = self
                    .items
                    .iter()
                    .rposition(|it| matches!(it.kind, ItemKind::Decl(_) | ItemKind::BoxClose))
                    .map_or(0, |i| i + 1);
                self.items.insert(last, decl);
            } else {
                self.items.push(decl);
            }
            self.normalize();
        } else {
            self.items.push(decl);
            self.normalize();
            let mut desired: Vec<usize> = self
                .order
                .iter()
                .copied()
                .filter(|q| *q != p && !self.participants[*q].created)
                .collect();
            let at = self.order[..slot]
                .iter()
                .filter(|q| **q != p && !self.participants[**q].created)
                .count();
            desired.insert(at.min(desired.len()), p);
            for &q in &desired {
                self.ensure_decl(q);
            }
            self.set_head(&desired)?;
        }
        Ok(())
    }

    fn add_note(&mut self, props: &[(String, PropValue)]) -> Result<(), ModelError> {
        let place = prop_str(props, "placement")
            .and_then(place_from)
            .unwrap_or(Place::Right);
        let named = |key: &str| prop_str(props, key).filter(|s| !s.is_empty());
        let p1 = match named("participant") {
            Some(id) => self.find(id).ok_or(ModelError::UnknownElement)?,
            None => *self.order.first().ok_or_else(|| {
                ModelError::Invalid("Add a participant before adding a note.".to_owned())
            })?,
        };
        let p2 = match (place, named("participant2")) {
            (Place::Over, Some(id)) => Some(self.find(id).ok_or(ModelError::UnknownElement)?),
            _ => None,
        };
        let text = prop_str(props, "label").map_or_else(|| "Note".to_owned(), clean_text);
        let item = Item::new(ItemKind::Note(Note {
            place,
            p1,
            p2,
            text,
            sp: Default::default(),
        }));
        self.insert_item(prop_int(props, "index"), item)?;
        Ok(())
    }

    fn add_fragment(&mut self, props: &[(String, PropValue)]) -> Result<(), ModelError> {
        let ty = prop_str(props, "type").unwrap_or("loop");
        let Some(kind) = FRAGMENTS.iter().copied().find(|k| *k == ty) else {
            return invalid("Unknown fragment type.");
        };
        let label = prop_str(props, "label").map_or_else(String::new, clean_text);
        let frag = Frag {
            kind,
            label,
            kw: 0..0,
            label_span: 0..0,
        };
        if props.iter().any(|(k, _)| k == "around") {
            let rows: Vec<usize> = props
                .iter()
                .filter(|(k, _)| k == "around")
                .filter_map(|(_, v)| match v {
                    PropValue::Int(n) => self.item_by_eid(ElementId(*n as u64)),
                    _ => None,
                })
                .collect();
            return self.surround(frag, &rows);
        }
        let at = self.insert_item(prop_int(props, "index"), Item::new(ItemKind::Open(frag)))?;
        self.items.insert(at + 1, Item::new(ItemKind::Close));
        Ok(())
    }

    /// `autonumber`, `title`, `link`, `create` and `destroy`, chosen by the `type` property.
    fn add_statement(&mut self, props: &[(String, PropValue)]) -> Result<(), ModelError> {
        let named = |key: &str| prop_str(props, key).filter(|s| !s.is_empty());
        let participant = |m: &Self| match named("participant") {
            Some(id) => m.find(id).ok_or(ModelError::UnknownElement),
            None => m.order.first().copied().ok_or_else(|| {
                ModelError::Invalid("Add a participant first.".to_owned())
            }),
        };
        // Right after the participant declarations and boxes at the top.
        let head_end = self
            .items
            .iter()
            .position(|it| {
                !matches!(
                    it.kind,
                    ItemKind::Decl(_) | ItemKind::BoxOpen(_) | ItemKind::BoxClose | ItemKind::Raw(_)
                )
            })
            .unwrap_or(self.items.len());
        match named("type").unwrap_or("") {
            "autonumber" => {
                if self.items.iter().any(|it| matches!(it.kind, ItemKind::Autonumber(_))) {
                    return invalid("This diagram already numbers its messages.");
                }
                let at = prop_int(props, "index").unwrap_or(head_end);
                self.insert_item(Some(at), Item::new(ItemKind::Autonumber(Vec::new())))?;
            }
            "title" => {
                let taken = |it: &Item| matches!(&it.kind, ItemKind::Raw(r) if r.kw == "title");
                if self.items.iter().any(taken) {
                    return invalid("This diagram already has a title.");
                }
                let text = named("label").map_or_else(|| "Title".to_owned(), clean_text);
                let raw = Raw { kw: "title", lines: vec![format!("title {text}")], mention: None };
                self.insert_item(Some(0), Item::new(ItemKind::Raw(raw)))?;
            }
            "link" => {
                let p = participant(self)?;
                let id = self.participants[p].id.clone();
                let raw = Raw {
                    kw: "link",
                    lines: vec![format!("link {id}: Documentation @ https://example.com")],
                    mention: Some(p),
                };
                let at = prop_int(props, "index").unwrap_or(head_end);
                self.insert_item(Some(at), Item::new(ItemKind::Raw(raw)))?;
            }
            "create" => {
                let from = participant(self)?;
                let actor = named("kind") == Some("actor");
                let taken = |s: &str| self.find(s).is_some();
                let id = fresh_id(if actor { "Actor" } else { "P" }, &taken, super::syntax::RESERVED);
                let p = self.add_participant(&id, 0..0);
                self.participants[p].actor = actor;
                let at = self.insert_item(
                    prop_int(props, "index"),
                    Item::new(ItemKind::Create(Decl { p, sp: DeclSpans::default() })),
                )?;
                self.items.insert(at + 1, Item::new(ItemKind::Message(self.pair_message(from, p, "->>", "Hello"))));
            }
            "destroy" => {
                let p = match named("participant") {
                    Some(id) => self.find(id).ok_or(ModelError::UnknownElement)?,
                    None => self.order.last().copied().ok_or_else(|| {
                        ModelError::Invalid("Add a participant first.".to_owned())
                    })?,
                };
                let Some(from) = self.order.iter().copied().find(|q| *q != p) else {
                    return invalid("Destroying a participant needs a second participant to send the last message.");
                };
                let at = self.insert_item(
                    prop_int(props, "index"),
                    Item::new(ItemKind::Destroy { p, id: 0..0 }),
                )?;
                self.items.insert(at + 1, Item::new(ItemKind::Message(self.pair_message(from, p, "-x", "Goodbye"))));
            }
            _ => return Err(ModelError::Unsupported),
        }
        self.normalize();
        Ok(())
    }

    /// The message that must follow a `create` or `destroy`.
    fn pair_message(&self, from: usize, to: usize, token: &str, text: &str) -> Message {
        Message {
            from,
            to,
            arrow: arrow_by_token(token).unwrap_or_else(|| &super::syntax::ARROWS[0]),
            act: Act::None,
            from_c: false,
            to_c: false,
            text: text.to_owned(),
            sp: Default::default(),
        }
    }

    /// Wrap the rows from the first to the last of `rows` (statement indexes) in `frag`. A fragment
    /// that opens in the range is taken whole, so the result is always balanced.
    fn surround(&mut self, frag: Frag, rows: &[usize]) -> Result<(), ModelError> {
        let (Some(&lo), Some(&last)) = (rows.iter().min(), rows.iter().max()) else {
            return invalid("Select a message, note or fragment to surround.");
        };
        // Extend over the block of a fragment that is selected (to its matching `end`).
        let mut hi = last + 1;
        let mut depth = 0i32;
        for (i, it) in self.items.iter().enumerate().skip(last) {
            match it.kind {
                ItemKind::Open(_) => depth += 1,
                ItemKind::Close => depth -= 1,
                _ => {}
            }
            if depth <= 0 {
                hi = i + 1;
                break;
            }
        }
        // The range must open and close the same fragments.
        let mut depth = 0i32;
        for it in &self.items[lo..hi.min(self.items.len())] {
            match it.kind {
                ItemKind::Open(_) => depth += 1,
                ItemKind::Close => {
                    depth -= 1;
                    if depth < 0 {
                        return invalid("The selection ends a fragment it did not start.");
                    }
                }
                ItemKind::Branch(_) if depth == 0 => {
                    return invalid("A branch cannot be surrounded without its fragment.");
                }
                _ => {}
            }
        }
        if depth != 0 {
            return invalid("The selection starts a fragment it does not end.");
        }
        self.insert_item(Some(hi), Item::new(ItemKind::Close))?;
        self.insert_item(Some(lo), Item::new(ItemKind::Open(frag)))?;
        Ok(())
    }

    fn add_branch(&mut self, props: &[(String, PropValue)]) -> Result<(), ModelError> {
        let at = prop_int(props, "index")
            .unwrap_or(self.items.len())
            .min(self.items.len());
        let Some(open) = self.fragment_at(at) else {
            return invalid("A branch goes inside a fragment.");
        };
        let ItemKind::Open(f) = &self.items[open].kind else {
            return invalid("A branch goes inside a fragment.");
        };
        let Some(word) = branch_word(f.kind) else {
            return invalid("Only `alt`, `par` and `critical` have branches.");
        };
        let label = prop_str(props, "label").map_or_else(String::new, clean_text);
        let b = Branch {
            word,
            label,
            kw: 0..0,
            label_span: 0..0,
        };
        self.items.insert(at, Item::new(ItemKind::Branch(b)));
        Ok(())
    }

    // ---- connect ---------------------------------------------------------------------------

    fn connect(
        &mut self,
        from: ElementId,
        to: ElementId,
        props: &[(String, PropValue)],
    ) -> Result<(), ModelError> {
        let (f, t) = (self.participant_of(from)?, self.participant_of(to)?);
        let arrow = match prop_str(props, "arrow") {
            Some(tok) => arrow_by_token(tok).ok_or_else(|| ModelError::Invalid("Unknown arrow.".to_owned()))?,
            None => arrow_by_token("->>").ok_or(ModelError::Unsupported)?,
        };
        let act = prop_str(props, "activate").and_then(act_from).unwrap_or(Act::None);
        let text = prop_str(props, "label").map_or_else(String::new, clean_text);
        let msg = Message {
            from: f,
            to: t,
            arrow,
            act,
            from_c: false,
            to_c: false,
            text,
            sp: Default::default(),
        };
        self.insert_item(prop_int(props, "index"), Item::new(ItemKind::Message(msg)))?;
        Ok(())
    }

    fn reconnect(&mut self, edge: ElementId, end: EdgeEnd, to: ElementId) -> Result<(), ModelError> {
        let t = self.participant_of(to)?;
        let i = self.item_by_eid(edge).ok_or(ModelError::UnknownElement)?;
        if self.resolves_pair(i) {
            return invalid("This message creates or destroys a participant; change the code to move its end.");
        }
        match &mut self.items[i].kind {
            ItemKind::Message(m) => {
                match end {
                    EdgeEnd::From => m.from = t,
                    EdgeEnd::To => m.to = t,
                }
                Ok(())
            }
            _ => Err(ModelError::UnknownElement),
        }
    }
}
