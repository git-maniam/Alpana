//! alp-sync: canvas ⇄ code synchronisation.
//!
//! * [`convert`]: changing the diagram type of a document (the type-switch command).
//! * [`engine`]: debounce and the generation-numbered background worker.
//! * [`pipeline`]: text to analysis (preamble, kind detection, parse, diagnostics, highlight).
//! * [`python`]: read-only generated Python of a model (spec §9.8).
//! * [`document`]: the [`DocumentEngine`], owner of text, model, geometry and undo of a document.
//! * [`reconcile`]: matching elements of a new parse to the previous model.
//! * [`sidecar`]: conversion between the layout sidecar and the layout block.

pub mod convert;
pub mod document;
pub mod engine;
pub mod pipeline;
pub mod python;
pub mod python_parse;
pub mod reconcile;
pub mod sidecar;
pub mod tofu_import;
pub use alp_tofu::import::ImportError as TofuImportError;
pub use alp_tofu::{
    catalogue_for, form as tofu_form, Catalogue, Code, Generated, Problem, Resolution, Summary,
    SECTIONS,
};

pub use document::{
    ApplyOptions, ChangeReport, DocumentEngine, EngineError, EngineSettings, FixedKind,
    KindResolver, RegistryResolver, SourceChange, VerifyPolicy, UNDO_CAP,
};
pub use engine::{Debounce, Generation, Worker, WorkerResult, DEFAULT_DEBOUNCE, MAX_DEBOUNCE};
