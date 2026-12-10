//! Document model, commands and undo for the canvas (spec §5.5).
//!
//! The model here is a deliberately tiny shape document (`demo` builds scenes from it). Shared
//! code never special-cases a diagram type; real diagram kinds arrive from M3 on.

mod command;
pub mod demo;
mod doc;
mod undo;

pub use command::{CmdError, Command};
pub use doc::{Doc, ElementId, Shape, ShapeKind};
pub use undo::UndoStack;
