//! OpenTofu support for the vendor diagrams (CR-010, `docs/OPENTOFU.md`, ADR-0029).
//!
//! So far: the resource catalogue. This crate names no diagram kind.

pub mod catalogue;

pub use catalogue::{aws, Block, Catalogue, Check, Field, Resource, Secret};
