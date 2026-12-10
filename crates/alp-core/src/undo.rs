use crate::command::{CmdError, Command};
use crate::doc::Doc;
use std::collections::VecDeque;

#[derive(Debug, Clone)]
struct Entry {
    /// Applying this restores the state before the edit.
    inverse: Command,
    key: Option<u64>,
}

/// Per-document undo history, capped (spec §5.5: 500 steps by default).
#[derive(Debug, Clone)]
pub struct UndoStack {
    undo: VecDeque<Entry>,
    redo: Vec<Entry>,
    cap: usize,
}

impl Default for UndoStack {
    fn default() -> Self {
        Self::new(500)
    }
}

impl UndoStack {
    pub fn new(cap: usize) -> Self {
        Self {
            undo: VecDeque::new(),
            redo: Vec::new(),
            cap: cap.max(1),
        }
    }

    /// Apply `cmd`. Consecutive edits with the same `Some(key)` collapse into one undo step.
    pub fn exec(&mut self, doc: &mut Doc, cmd: Command, key: Option<u64>) -> Result<(), CmdError> {
        let inv = cmd.apply(doc)?;
        self.redo.clear();
        match self.undo.back_mut() {
            Some(top) if key.is_some() && top.key == key => {
                let older = std::mem::replace(&mut top.inverse, Command::Batch(vec![]));
                top.inverse = Command::Batch(vec![inv, older]);
            }
            _ => {
                self.undo.push_back(Entry { inverse: inv, key });
                while self.undo.len() > self.cap {
                    self.undo.pop_front();
                }
            }
        }
        Ok(())
    }

    pub fn undo(&mut self, doc: &mut Doc) -> bool {
        let Some(e) = self.undo.pop_back() else {
            return false;
        };
        match e.inverse.clone().apply(doc) {
            Ok(redo_inv) => {
                self.redo.push(Entry {
                    inverse: redo_inv,
                    key: None,
                });
                true
            }
            Err(_) => {
                // History no longer matches the document; drop it rather than corrupt state.
                self.undo.clear();
                self.redo.clear();
                false
            }
        }
    }

    pub fn redo(&mut self, doc: &mut Doc) -> bool {
        let Some(e) = self.redo.pop() else {
            return false;
        };
        match e.inverse.clone().apply(doc) {
            Ok(undo_inv) => {
                self.undo.push_back(Entry {
                    inverse: undo_inv,
                    key: None,
                });
                true
            }
            Err(_) => {
                self.undo.clear();
                self.redo.clear();
                false
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn len(&self) -> usize {
        self.undo.len()
    }

    pub fn is_empty(&self) -> bool {
        self.undo.is_empty()
    }
}
