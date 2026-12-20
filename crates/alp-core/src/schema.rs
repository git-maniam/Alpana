//! Data the UI needs to build a palette and an inspector for any diagram type without knowing
//! the type (spec §7.4, §7.5).

use crate::model::{ElementKind, PropKey, PropValue};

/// Separates the parent and the child of a nested palette section title ("AWS › Analytics").
/// The palette panel nests on it, and a kind may limit the parents shown
/// ([`DiagramKind::palette_scope`](crate::DiagramKind::palette_scope)).
pub const PARENT_SEP: &str = " › ";

/// The left-hand palette of a diagram type.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Palette {
    /// Sections in display order (`Basic`, `Extended`, `Edges`, …).
    pub sections: Vec<PaletteSection>,
}

/// A titled group of palette items.
#[derive(Debug, Clone, PartialEq)]
pub struct PaletteSection {
    /// Section title.
    pub title: String,
    /// Items in display order.
    pub items: Vec<PaletteItem>,
}

/// What choosing a palette item does.
#[derive(Debug, Clone, PartialEq)]
pub enum PaletteAction {
    /// Create an element with these initial properties.
    AddElement {
        /// Element kind to create.
        kind: ElementKind,
        /// Initial properties.
        props: Vec<(PropKey, PropValue)>,
    },
    /// Set the default style for new connections.
    EdgeStyle {
        /// Edge properties used by the next `Connect`.
        props: Vec<(PropKey, PropValue)>,
    },
}

/// One palette entry.
#[derive(Debug, Clone, PartialEq)]
pub struct PaletteItem {
    /// Stable identifier, unique within the palette (`"decision"`).
    pub id: String,
    /// Display name (`"Decision"`).
    pub name: String,
    /// Extra search terms (`["rhombus", "diamond"]`).
    pub aliases: Vec<String>,
    /// The Mermaid this produces, shown in the tooltip (`"id{Text}"`).
    pub syntax_hint: String,
    /// The shape drawn as the item's icon (a shape key of the type, rendered by its scene
    /// builder at small size); empty for none.
    pub icon_shape: String,
    /// What it does.
    pub action: PaletteAction,
}

/// Editor kind of one inspector field.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldType {
    /// Single-line text.
    Text,
    /// Multi-line text.
    MultilineText,
    /// Mermaid identifier, validated live.
    Identifier,
    /// Integer with inclusive range.
    Int {
        /// Lower bound.
        min: i64,
        /// Upper bound.
        max: i64,
    },
    /// Switch.
    Bool,
    /// Choice: `(value, label)` pairs.
    Enum(Vec<(String, String)>),
    /// Colour with hex field.
    Color,
    /// Shape picker (the type's shape catalogue).
    ShapePicker,
    /// A list of one-line rows, edited as a table (a class's members). The value is the rows
    /// joined with `\n`; `add` is the text of a row made by the Add button.
    Lines {
        /// Text of a new row.
        add: String,
    },
    /// A calendar date. The property value is always ISO `YYYY-MM-DD` (empty: no date); the
    /// diagram type converts it to and from the text it writes. The inspector adds a calendar
    /// popup to the text box.
    Date,
}

/// One field of the inspector.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// Property key passed to `SetProperty` (or `SetDiagramProperty`).
    pub key: PropKey,
    /// Label shown next to the editor.
    pub label: String,
    /// Editor kind.
    pub ty: FieldType,
    /// Optional help text.
    pub help: Option<String>,
}

/// A titled group of fields.
#[derive(Debug, Clone, PartialEq)]
pub struct InspectorSection {
    /// Section title.
    pub title: String,
    /// Element kinds this section applies to. Empty: the section is about the diagram itself.
    pub applies_to: Vec<ElementKind>,
    /// The fields.
    pub fields: Vec<Field>,
}

/// The inspector of a diagram type.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InspectorSchema {
    /// Sections in display order.
    pub sections: Vec<InspectorSection>,
}
