//! alp-sync: canvas ⇄ code synchronisation.

pub mod engine;
pub mod pipeline;

pub use engine::{Debounce, Generation, Worker, WorkerResult, DEFAULT_DEBOUNCE, MAX_DEBOUNCE};
