//! Document model, commands and undo for the canvas (spec §5.5).
//!
//! The model here is a deliberately tiny shape document (`demo` builds scenes from it). Shared
//! code never special-cases a diagram type; real diagram kinds arrive from M3 on.

mod command;
pub mod demo;
mod doc;
pub mod import;
pub mod infra;
pub mod kind;
pub mod layout;
pub mod model;
pub mod plan_check;
pub mod schema;
pub mod tofu;
mod undo;

pub use command::{CmdError, Command};
pub use doc::{Doc, ElementId, Shape, ShapeKind};
pub use import::{one_line, ImportEdge, ImportGraph, ImportGroup, ImportNode};
pub use infra::{InfraEdge, InfraGraph, InfraNode};
pub use kind::{
    Completion, CompletionItem, DiagramKind, DiagramTypeId, EditingParadigm, GalleryCategory,
    GalleryVariant, HoverInfo, MermaidVersion, ParseInput, ParseOutcome, ParseOutput, PythonTarget,
    Since, SyntaxStatus, Template,
};
pub use layout::{
    no_styles, ForeignLink, ForeignShape, Geometry, LayoutOptions, LayoutSidecar, SceneContext,
    StyleMap, TextMeasurerRef,
};
pub use model::{
    foreign_id, is_draft_edge_id, is_foreign_id, DiagramModel, DraftEdge, EdgeEnd, ElementKind,
    ElementRef, ModelCommand, ModelError, PropKey, PropValue, SerializeStyle, SpanMap,
    DRAFT_EDGE_TAG, FOREIGN_TAG,
};
pub use schema::{
    Field, FieldType, InspectorSchema, InspectorSection, Palette, PaletteAction, PaletteItem,
    PaletteSection, PARENT_SEP,
};
pub use tofu::{
    TofuBlock, TofuData, TofuKept, TofuLink, TofuResource, TofuSidecar, TofuValue, TofuVariable,
};
pub use undo::UndoStack;
