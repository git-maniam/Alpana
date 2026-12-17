//! OpenTofu support for the vendor diagrams (CR-010, `docs/OPENTOFU.md`, ADR-0029).
//!
//! So far: the resource catalogue and the mapping of a diagram onto it. This crate names no diagram kind.

mod access;
pub mod catalogue;
pub mod form;
pub mod generate;
pub mod hcl;
pub mod import;
pub mod input;
pub mod relations;
pub mod resolve;
mod write;

pub use catalogue::{aws, Block, Catalogue, Check, Field, Resource, Secret};
pub use generate::{generate, Generated, Summary, SECTIONS};
pub use resolve::{catalogue_for, hcl_name, resolve, Code, Mapped, Problem, Resolution};
pub use write::{is_identifier, quoted};
