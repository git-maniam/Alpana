//! The graph-like engine (ADR-0010): the grammar, model, serializer, edit planner, layout adapter,
//! scene builder, shape catalogue and palette builders shared by every kind whose diagrams are
//! nodes, edges and nested containers.
//!
//! A kind is a [`Dialect`] plus its own layout, scene hooks and palette. The kind file calls
//! this crate's public surface:
//!
//! - [`parse`]: text to a [`GraphModel`] and a lossless CST;
//! - [`plan`]: a command to minimal text edits, verified with `checked_plan`;
//! - [`prepare`], [`to_geometry`], [`auto_layout`], [`reroute`]: the adapter to `alp-layout`;
//! - [`build_scene`] with [`SceneHooks`]: the scene;
//! - [`palette`] builders and [`icon_scene`];
//! - [`shapes`] and [`shape_paths`]: the shape catalogue and its outlines.
//!
//! Nothing here names a concrete kind; every difference between kinds is a field of the
//! [`Dialect`].

pub mod dialect;
pub mod model;
pub mod palette;
pub mod shape_paths;
pub mod shapes;

mod edits;
mod icons;
mod labels;
mod layout;
mod lexer;
mod parser;
mod plan;
mod scene;
mod serialize;
mod shape_paths_extra;
mod snap;

#[cfg(test)]
mod dialect_tests;

pub use dialect::{ContainerKw, Dialect, IdRule, KeywordNode, MetaClass, MetaPolicy, GRID_KEYS};
pub use edits::{fresh_id, valid_id};
pub use icons::icon_scene;
pub use layout::{auto_layout, prepare, reroute, to_geometry, Prepared};
pub use model::GraphModel;
pub use parser::parse;
pub use plan::plan;
pub use scene::{build_scene, ContainerStyle, SceneHooks};
