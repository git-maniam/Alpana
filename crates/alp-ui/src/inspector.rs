//! The schema-driven inspector panel (spec §7.5).
//!
//! The panel has two tabs. **Element** shows the fields of the selected elements, taken from
//! the sections of an [`InspectorSchema`] whose `applies_to` contains the kind of every selected
//! element; with several elements, equal values are shown as they are and differing values as
//! "—", and one edit applies to all of them. **Diagram** shows the diagram itself: general
//! fields, appearance (`theme`, `look`) and the collapsed Mermaid Settings (`handDrawnSeed`, `layout`), the type's config keys and
//! accessibility text.
//!
//! The panel never changes anything. Each commit (Return, focus loss, popup close, end of a
//! drag) yields exactly one [`InspectorEdit`] in the returned list; the application turns it
//! into a command. A field that is being edited when its target disappears (the selection changed
//! or the tab switched) is committed on that frame, to the target it was started on.
//!
//! Colours come from [`Theme`] accessors only.

use std::sync::Arc;

use alp_core::model::{ElementKind, PropValue};
use alp_core::schema::{Field, FieldType, InspectorSchema, InspectorSection};
use alp_core::ElementId;
use alp_i18n::{tr, tr_args, tr_schema};
use alp_mermaid_common::config::{
    deep_get, v12_defaults, ConfigType, LAYOUTS, LOOKS, THEMES, TOP_LEVEL_KEYS,
};
use alp_render::Scene;
use egui::{
    Color32, CornerRadius, DragValue, Id, Key, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    TextEdit, Ui, WidgetInfo,
};
use serde_json::Value;

use crate::theme::chrome::{empty_state, focus_ring, hairline};
use crate::theme::{font, Role, Theme, BODY_SIZE, CORNER_RADIUS, S1, S2};

use crate::toolbar::{paint_icon, ToolIcon};

mod presets;

/// What a field with several different values shows.
pub const MIXED: &str = "—";

/// Words that cannot be a Mermaid id in any diagram type we know (spec §5.2). Per-type words
/// are the engine's business; this list only stops the obvious ones early.
const RESERVED_IDS: &[&str] = &[
    "end",
    "graph",
    "flowchart",
    "subgraph",
    "style",
    "class",
    "classDef",
    "click",
    "linkStyle",
    "direction",
    "default",
];

/// Longest identifier the inspector accepts, in characters.
const MAX_ID_LEN: usize = 128;

/// A change the user committed in the inspector.
#[derive(Debug, Clone, PartialEq)]
pub enum InspectorEdit {
    /// Edit an OpenTofu field or add a JSON object.
    Tofu {
        target: String,
        key: Option<String>,
        value: String,
    },
    /// Set a property on every id in one step (`SetProperty`). `PropValue::None` resets it.
    Element {
        /// Targets: every selected element.
        ids: Vec<ElementId>,
        /// Property key from the schema.
        key: String,
        /// New value.
        value: PropValue,
    },
    /// Set a diagram property that lives in the body (`direction`, `accTitle`, `accDescr`).
    /// `PropValue::None` removes it.
    Diagram {
        /// Property key.
        key: String,
        /// New value.
        value: PropValue,
    },
    /// Set (`Some`) or remove (`None`) a key of the frontmatter `config:` mapping. `path` is
    /// relative to `config:` (`["theme"]`, `["flowchart", "curve"]`). Only non-default values are
    /// ever `Some`: a value equal to the default is reported as `None` so the key is removed.
    Config {
        /// Key path below `config`.
        path: Vec<String>,
        /// The value, or `None` to remove the key.
        value: Option<Value>,
    },
    /// Several `config:` edits as one undo step (the "Alpana" theme presets). Entries are
    /// `(path, value)` as in [`InspectorEdit::Config`].
    ConfigMany(Vec<(Vec<String>, Option<Value>)>),
    /// Set or remove the frontmatter `title`.
    Title(Option<String>),
}

/// The elements the inspector edits.
pub struct InspectorSelection<'a> {
    /// Selected elements.
    pub ids: Vec<ElementId>,
    /// The kind of each id, same length and order as `ids`.
    pub kinds: Vec<ElementKind>,
    /// Current value of a property of an element; `None` when unset.
    pub values: &'a dyn Fn(ElementId, &str) -> Option<PropValue>,
}

/// One config key of the diagram type, as shown in the "Diagram config" section.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigKeyView {
    /// Key inside the type's config block (`curve`, `nodeSpacing`).
    pub key: String,
    /// What kind of value it takes.
    pub ty: ConfigType,
    /// The documented default, used as placeholder; values equal to it are not written.
    pub default: Option<Value>,
}

/// Frontmatter and config of the diagram, as far as the inspector needs to know.
#[derive(Debug, Clone, PartialEq)]
pub struct InspectorConfigView {
    /// Key of the type's config block (`flowchart`, `sequence`, `class`, …).
    pub kind_config_key: &'static str,
    /// The keys of that block to offer, in display order.
    pub kind_keys: Vec<ConfigKeyView>,
    /// The whole frontmatter mapping as JSON: `title` at the top, settings under `config`.
    pub frontmatter: Value,
    /// Layout engines valid for this type (a subset of [`LAYOUTS`]); empty hides the field.
    pub valid_layouts: Vec<String>,
    /// True while the diagram has shapes that are not Mermaid; Mermaid Settings is then disabled.
    pub mermaid_disabled: bool,
}

impl Default for InspectorConfigView {
    fn default() -> Self {
        Self {
            kind_config_key: "flowchart",
            kind_keys: Vec::new(),
            frontmatter: Value::Null,
            valid_layouts: Vec::new(),
            mermaid_disabled: false,
        }
    }
}

/// The shape catalogue of the type, for [`FieldType::ShapePicker`] fields.
pub struct ShapeCatalogue<'a> {
    /// All shapes as `(value, label)`, in display order.
    pub shapes: &'a [(String, String)],
    /// Icon scene of a shape value, drawn small; `None` draws a placeholder.
    pub icon: &'a dyn Fn(&str) -> Option<Scene>,
}

/// Which tab of the inspector is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InspectorTab {
    /// Properties of the selection.
    #[default]
    Element,
    /// The diagram itself.
    Diagram,
}

/// Checks a Mermaid identifier: letters (any script), digits and `_`, not starting with a digit,
/// at most 128 characters, and not a reserved word.
///
/// # Errors
/// A short message for the user when the text is not a valid identifier.
pub fn validate_identifier(s: &str) -> Result<(), String> {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return Err(tr("inspector-id-empty"));
    };
    if s.chars().count() > MAX_ID_LEN {
        return Err(tr_args(
            "inspector-id-too-long",
            &[("max", &MAX_ID_LEN.to_string())],
        ));
    }
    if !(first.is_alphabetic() || first == '_') {
        return Err(tr("inspector-id-start"));
    }
    if !chars.all(|c| c.is_alphanumeric() || c == '_') {
        return Err(tr("inspector-id-chars"));
    }
    if RESERVED_IDS.contains(&s) {
        return Err(tr_args("inspector-id-reserved", &[("id", s)]));
    }
    Ok(())
}

/// Parses a hex colour (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`; the `#` may be omitted) and
/// returns it normalised to lowercase with a leading `#`.
///
/// # Errors
/// A short message when the text is not a hex colour.
pub fn normalize_hex(s: &str) -> Result<String, String> {
    let t = s.trim();
    let digits = t.strip_prefix('#').unwrap_or(t);
    if matches!(digits.len(), 3 | 4 | 6 | 8) && digits.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(format!("#{}", digits.to_ascii_lowercase()))
    } else {
        Err(tr("inspector-hex-invalid"))
    }
}

/// Converts a normalised hex colour to a colour, for the swatch.
fn hex_to_color(hex: &str) -> Option<Color32> {
    let d = normalize_hex(hex).ok()?;
    let d = &d[1..];
    let n = |i: usize, w: usize| u8::from_str_radix(&d[i..i + w], 16).ok();
    let dup = |i: usize| n(i, 1).map(|v| v * 17);
    match d.len() {
        3 => Some(Color32::from_rgb(dup(0)?, dup(1)?, dup(2)?)),
        4 => Some(Color32::from_rgba_unmultiplied(
            dup(0)?,
            dup(1)?,
            dup(2)?,
            dup(3)?,
        )),
        6 => Some(Color32::from_rgb(n(0, 2)?, n(2, 2)?, n(4, 2)?)),
        8 => Some(Color32::from_rgba_unmultiplied(
            n(0, 2)?,
            n(2, 2)?,
            n(4, 2)?,
            n(6, 2)?,
        )),
        _ => None,
    }
}

/// Result of turning typed text into an edit: `Ok(None)` is "nothing to do", `Err` is a message
/// for the user and no edit.
type Finish = Arc<dyn Fn(&str) -> Result<Option<InspectorEdit>, String> + Send + Sync>;

/// A text field that has focus: its buffer and how to commit it.
struct Guard {
    id: Id,
    buf: String,
    finish: Finish,
}

use alp_sync::tofu_form::TofuForm;

/// State of the inspector: the active tab and the text field being edited.
#[derive(Default)]
pub struct InspectorPanel {
    tab: InspectorTab,
    last_ids: Vec<ElementId>,
    guard: Option<Guard>,
    tofu_provider: Option<TofuForm>,
    tofu_element: Option<TofuForm>,
    tofu_provider_json: String,
    tofu_element_json: String,
}

impl std::fmt::Debug for InspectorPanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InspectorPanel")
            .field("tab", &self.tab)
            .field("editing", &self.guard.is_some())
            .finish()
    }
}

/// Everything one `show` call shares between its fields.
struct Env<'a> {
    /// Id of the ui the panel was shown in: every widget id derives from it, so two inspectors
    /// can live in one window.
    base: Id,
    theme: &'a Theme,
    shapes: &'a ShapeCatalogue<'a>,
    edits: Vec<InspectorEdit>,
    /// The field that had focus at the end of the previous frame.
    prev: Option<Guard>,
    /// The field that has focus now (becomes `prev` next frame).
    next: Option<Guard>,
    /// `prev` was committed or cancelled this frame.
    prev_resolved: bool,
}

/// How a property edit is addressed.
#[derive(Clone)]
enum Target {
    Elements(Vec<ElementId>),
    Diagram,
}

impl Target {
    fn edit(&self, key: &str, value: PropValue) -> InspectorEdit {
        match self {
            Target::Elements(ids) => InspectorEdit::Element {
                ids: ids.clone(),
                key: key.to_owned(),
                value,
            },
            Target::Diagram => InspectorEdit::Diagram {
                key: key.to_owned(),
                value,
            },
        }
    }
}

/// A property field: where it writes, its current value and whether the targets disagree.
struct PropCtx {
    target: Target,
    key: String,
    current: PropValue,
    mixed: bool,
    scope: Id,
}

impl InspectorPanel {
    /// A panel on the Element tab with nothing being edited.
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn set_tofu_forms(&mut self, provider: Option<TofuForm>, element: Option<TofuForm>) {
        if self.tofu_provider.as_ref().map(|f| &f.target) != provider.as_ref().map(|f| &f.target) {
            self.tofu_provider_json.clear();
        }
        if self.tofu_element.as_ref().map(|f| &f.target) != element.as_ref().map(|f| &f.target) {
            self.tofu_element_json.clear();
        }
        self.tofu_provider = provider;
        self.tofu_element = element;
    }

    pub(crate) fn clear_tofu_draft(&mut self, provider: bool) {
        if provider {
            self.tofu_provider_json.clear();
        } else {
            self.tofu_element_json.clear();
        }
    }

    pub(crate) fn reset_tofu(&mut self) {
        self.tofu_provider = None;
        self.tofu_element = None;
        self.tofu_provider_json.clear();
        self.tofu_element_json.clear();
        self.guard = None;
    }

    /// The tab the user chose (the Diagram tab is shown regardless while nothing is selected).
    pub fn tab(&self) -> InspectorTab {
        self.tab
    }

    /// Switches tab.
    pub fn set_tab(&mut self, tab: InspectorTab) {
        self.tab = tab;
    }

    /// Draws the inspector and returns the edits committed this frame, in order.
    ///
    /// `diagram` reads a diagram-level property (`direction`, `accTitle`, `accDescr`).
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        schema: &InspectorSchema,
        sel: &InspectorSelection<'_>,
        diagram: &dyn Fn(&str) -> Option<PropValue>,
        config: &InspectorConfigView,
        shapes: &ShapeCatalogue<'_>,
        theme: &Theme,
    ) -> Vec<InspectorEdit> {
        if sel.ids != self.last_ids {
            if !sel.ids.is_empty() {
                self.tab = InspectorTab::Element;
            }
            self.last_ids.clone_from(&sel.ids);
        }
        let has_sel = !sel.ids.is_empty() && sel.ids.len() == sel.kinds.len();
        let tab = if has_sel {
            self.tab
        } else {
            InspectorTab::Diagram
        };

        let mut env = Env {
            base: ui.scope_id(),
            theme,
            shapes,
            edits: Vec::new(),
            prev: self.guard.take(),
            next: None,
            prev_resolved: false,
        };

        if let Some(clicked) = tab_switch(ui, theme, tab, has_sel) {
            self.tab = clicked;
        }

        ScrollArea::vertical()
            .id_salt("alp_inspector_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let (form, draft) = match tab {
                    InspectorTab::Element => (&self.tofu_element, &mut self.tofu_element_json),
                    InspectorTab::Diagram => (&self.tofu_provider, &mut self.tofu_provider_json),
                };
                if let Some(form) = form {
                    tofu_form(ui, &mut env, form, draft);
                }
                match tab {
                    InspectorTab::Element => element_tab(ui, &mut env, schema, sel),
                    InspectorTab::Diagram => diagram_tab(ui, &mut env, schema, diagram, config),
                }
            });

        // A field that was being edited but neither kept focus nor lost it in view (the selection
        // or the tab changed under it) is committed to the target it was started on.
        if let Some(g) = env.prev.take() {
            let still_focused = env.next.as_ref().is_some_and(|n| n.id == g.id);
            if !still_focused && !env.prev_resolved {
                if let Ok(Some(e)) = (g.finish)(&g.buf) {
                    env.edits.push(e);
                }
            }
        }
        self.guard = env.next.take();
        env.edits
    }
}

// Keep zero-based indices in edit paths, but number instances from one in the inspector.
fn block_label(path: &str) -> String {
    path.split('.')
        .map(|part| {
            let (name, index) = part.split_once('[').unwrap_or((part, ""));
            let label = name.replace('_', " ");
            match index.trim_end_matches(']').parse::<usize>() {
                Ok(n) => format!("{label} {}", n + 1),
                Err(_) => label,
            }
        })
        .collect::<Vec<_>>()
        .join(" / ")
}

fn tofu_form(ui: &mut Ui, env: &mut Env<'_>, form: &TofuForm, json: &mut String) {
    let theme = *env.theme;
    section(
        ui,
        &theme,
        ("alp_tofu", &form.target),
        "OpenTofu",
        true,
        |ui| {
            if let Some(strict) = form.strict {
                let mut on = strict;
                if ui.checkbox(&mut on, tr("inspector-tofu-strict")).changed() {
                    env.edits.push(InspectorEdit::Tofu {
                        target: form.target.clone(),
                        key: Some("@strict".into()),
                        value: on.to_string(),
                    });
                }
            }
            if let Some(link) = &form.relation {
                let submit = |key: &str, value: &str| InspectorEdit::Tofu {
                    target: form.target.clone(),
                    key: Some(key.into()),
                    value: value.into(),
                };
                ui.label(tr("inspector-tofu-relation"));
                if ui
                    .radio(link.current.is_none(), tr("inspector-tofu-relation-none"))
                    .clicked()
                {
                    env.edits.push(submit("@relation", ""));
                }
                for option in &link.options {
                    let chosen = link.current.as_ref() == Some(option);
                    let label = tr(&format!("inspector-tofu-relation-{option}"));
                    if ui.radio(chosen, label).clicked() {
                        env.edits.push(submit("@relation", option));
                    }
                }
                if link.current.is_some() {
                    ui.monospace(format!("{} → {}", link.source, link.target));
                    if link.project_wide {
                        ui.colored_label(theme.warning_text(), tr("inspector-tofu-project-wide"));
                    }
                    if ui.button(tr("inspector-tofu-relation-reverse")).clicked() {
                        env.edits.push(submit("@reverse", ""));
                    }
                }
            }
            if !form.choices.is_empty() {
                ui.label("Choose a resource type");
                for ty in &form.choices {
                    if ui.button(ty).clicked() {
                        env.edits.push(InspectorEdit::Tofu {
                            target: form.target.clone(),
                            key: Some("@type".into()),
                            value: ty.clone(),
                        });
                    }
                }
                return;
            }
            if let Some((_, path)) = form.target.split_once('/') {
                if let Some((ty, _)) = path.split_once('/') {
                    // A connection has no resource type to name.
                    if ty != "link" {
                        ui.weak(ty);
                    }
                }
            }
            let mut section_path = "";
            for field in &form.fields {
                let (path, name) = field.name.rsplit_once('.').unwrap_or(("", &field.name));
                if path != section_path {
                    ui.separator();
                    ui.strong(block_label(path));
                    section_path = path;
                }
                let label = if field.name == "region" && form.target.starts_with("aws/") {
                    tr("inspector-field-tofu-region")
                } else {
                    name.trim_start_matches('@').replace('_', " ")
                };
                let label = if field.required {
                    format!("{label} *")
                } else {
                    label
                };
                let target = form.target.clone();
                let key = field.name.clone();
                let original = field.value.clone();
                let finish: Finish = Arc::new(move |value| {
                    Ok((value != original).then(|| InspectorEdit::Tofu {
                        target: target.clone(),
                        key: Some(key.clone()),
                        value: value.to_owned(),
                    }))
                });
                if let Some(reference) = &field.inherited {
                    ui.label(&label).on_hover_text(&field.name);
                    ui.monospace(reference);
                    if !field.editable {
                        continue;
                    }
                }
                if let Some(set) = field.secret {
                    ui.label(&label).on_hover_text(&field.name);
                    let (button, value) = if set {
                        ("inspector-tofu-secret-remove", "")
                    } else {
                        ("inspector-tofu-secret-use", "set")
                    };
                    if set {
                        ui.weak(tr("inspector-tofu-secret-set"));
                    }
                    if ui.button(tr(button)).clicked() {
                        env.edits.push(InspectorEdit::Tofu {
                            target: form.target.clone(),
                            key: Some(format!("@secret:{}", field.name)),
                            value: value.into(),
                        });
                    }
                    continue;
                }
                let value_pick = field.name == "@secretvalue" || field.name == "@clientcidr";
                let companion = field.name.contains('/') || value_pick;
                if !field.picks.is_empty() || companion {
                    let shown = field.name.replace(['_', '/'], " ").replace('@', "");
                    let shown = if field.name == "@clientcidr" {
                        "client address range".to_owned()
                    } else if value_pick {
                        "secret value".to_owned()
                    } else {
                        shown
                    };
                    // An inherited reference already named the field just above.
                    if field.inherited.is_none() {
                        ui.label(if companion { &shown } else { &label })
                            .on_hover_text(&field.name);
                    }
                    if field.picks.is_empty() {
                        ui.weak("No other resource of this kind in the diagram");
                    }
                    for (address, on) in &field.picks {
                        let mut now = *on;
                        if ui.checkbox(&mut now, address).changed() {
                            env.edits.push(InspectorEdit::Tofu {
                                target: form.target.clone(),
                                key: Some(format!("@pick:{}", field.name)),
                                value: address.clone(),
                            });
                        }
                    }
                    ui.weak(&field.hint);
                    if companion {
                        continue;
                    }
                }
                ui.add_enabled_ui(field.editable, |ui| {
                    let caption = if field.inherited.is_some() || !field.picks.is_empty() {
                        "Additional IDs"
                    } else {
                        &label
                    };
                    let label_response = ui.label(caption).on_hover_text(&field.name);
                    text_core(
                        ui,
                        env,
                        env.base.with(("tofu", &form.target, &field.name)),
                        &TextCore {
                            display: field.value.clone(),
                            hint: field.hint.clone(),
                            multiline: false,
                            mixed: false,
                            finish,
                        },
                    )
                    .labelled_by(label_response.id);
                });
            }
            for control in &form.controls {
                let label = block_label(&control.path);
                let submit = |key| InspectorEdit::Tofu {
                    target: form.target.clone(),
                    key: Some(key),
                    value: control.count.to_string(),
                };
                ui.horizontal_wrapped(|ui| {
                    if control.can_add && ui.button(format!("Add {label}")).clicked() {
                        env.edits.push(submit(format!("{}.@add", control.path)));
                    }
                    if control.count > control.minimum {
                        ui.menu_button(format!("Remove {label}"), |ui| {
                            for i in usize::from(control.primary_inherited)..control.count {
                                if ui.button(format!("{label} {}", i + 1)).clicked() {
                                    env.edits
                                        .push(submit(format!("{}[{i}].@remove", control.path)));
                                    ui.close();
                                }
                            }
                        });
                    }
                });
            }
            if form.relation.is_some() {
                return;
            }
            ui.separator();
            let json_label = ui.label("Add properties as JSON");
            ui.add(
                egui::TextEdit::multiline(json)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text(r#"{"name": "value"}"#),
            )
            .labelled_by(json_label.id);
            if ui.button("Add properties").clicked() && !json.trim().is_empty() {
                env.edits.push(InspectorEdit::Tofu {
                    target: form.target.clone(),
                    key: None,
                    value: json.clone(),
                });
            }
        },
    );
}

// ---------------------------------------------------------------------------------------------
// Element tab

fn element_tab(
    ui: &mut Ui,
    env: &mut Env<'_>,
    schema: &InspectorSchema,
    sel: &InspectorSelection<'_>,
) {
    let theme = *env.theme;
    let mut kinds: Vec<&ElementKind> = Vec::new();
    for k in &sel.kinds {
        if !kinds.contains(&k) {
            kinds.push(k);
        }
    }
    let title = match (sel.ids.len(), kinds.as_slice()) {
        (1, [k]) => capitalise(&k.0),
        (n, [k]) => format!("{n} × {}", k.0),
        (n, ks) => format!("{n} elements ({} kinds)", ks.len()),
    };
    // Single selection: the kind is the title and the element's id sits on the right; with
    // several elements the title counts them and nothing sits on the right.
    let id_hint = match sel.ids.as_slice() {
        [one] => match (sel.values)(*one, "id") {
            Some(PropValue::Str(s)) if !s.is_empty() => Some(s),
            _ => None,
        },
        _ => None,
    };
    title_row(ui, &theme, &title, id_hint.as_deref());
    hairline(ui, &theme);

    let sections: Vec<&InspectorSection> = schema
        .sections
        .iter()
        .filter(|s| !s.applies_to.is_empty() && kinds.iter().all(|k| s.applies_to.contains(k)))
        .collect();
    if sections.is_empty() {
        empty_state(
            ui,
            &theme,
            ToolIcon::Select,
            &tr("inspector-no-properties"),
            "",
        );
        return;
    }
    for section_def in sections {
        section(
            ui,
            &theme,
            ("alp_insp_el_section", &section_def.title),
            &section_def.title,
            true,
            |ui| {
                for field in &section_def.fields {
                    let mut vals = sel
                        .ids
                        .iter()
                        .map(|id| (sel.values)(*id, &field.key).unwrap_or(PropValue::None));
                    let first = vals.next().unwrap_or(PropValue::None);
                    let mixed = vals.any(|v| v != first);
                    let pc = PropCtx {
                        target: Target::Elements(sel.ids.clone()),
                        key: field.key.clone(),
                        current: first,
                        mixed,
                        scope: env.base.with((
                            "alp_insp_el",
                            &sel.ids,
                            &section_def.title,
                            &field.key,
                        )),
                    };
                    prop_field(ui, env, field, pc);
                }
            },
        );
    }
}

/// Height of the title row of the Element tab.
const TITLE_ROW_H: f32 = 36.0;

/// The Element tab's title row: `title` (rounded 15 pt) on the left, `kind` right-aligned in
/// label style.
fn title_row(ui: &mut Ui, theme: &Theme, title: &str, kind: Option<&str>) {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), TITLE_ROW_H),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(tr_schema(title))
                        .font(font(ui.ctx(), Role::Title))
                        .color(theme.text_primary()),
                )
                .truncate(),
            );
            if let Some(k) = kind {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(k)
                                .font(font(ui.ctx(), Role::Label))
                                .color(theme.text_secondary()),
                        )
                        .truncate(),
                    );
                });
            }
        },
    );
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------------------------
// Diagram tab

fn diagram_tab(
    ui: &mut Ui,
    env: &mut Env<'_>,
    schema: &InspectorSchema,
    diagram: &dyn Fn(&str) -> Option<PropValue>,
    config: &InspectorConfigView,
) {
    let theme = *env.theme;
    let fm_config = config.frontmatter.get("config");
    let explicit =
        |path: &[&str]| -> Option<Value> { fm_config.and_then(|c| deep_get(c, path)).cloned() };
    let diagram_sections: Vec<&InspectorSection> = schema
        .sections
        .iter()
        .filter(|s| s.applies_to.is_empty())
        .collect();

    // General: the title, then the schema's own diagram fields.
    section(
        ui,
        &theme,
        "alp_insp_dg_general",
        &tr("inspector-section-general"),
        true,
        |ui| {
            let has_diagram_title = diagram_sections
                .iter()
                .any(|s| s.fields.iter().any(|f| f.key == "title"));
            let diagram_title = diagram("title")
                .and_then(|v| v.as_str().map(str::to_owned))
                .or_else(|| has_diagram_title.then(String::new));
            let title = config
                .frontmatter
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let cur = title.clone();
            let finish: Finish = Arc::new(move |buf| {
                let t = buf.trim();
                Ok((t != cur).then(|| InspectorEdit::Title((!t.is_empty()).then(|| t.to_owned()))))
            });
            let title_label = tr(if diagram_title.is_some() {
                "inspector-document-title"
            } else {
                "inspector-title"
            });
            labelled_text(
                ui,
                env,
                env.base.with("alp_insp_dg_title"),
                &title_label,
                None,
                TextCore {
                    display: title,
                    hint: tr("inspector-untitled"),
                    multiline: false,
                    mixed: false,
                    finish,
                },
            );
            if let Some(title) = diagram_title {
                let cur = title.clone();
                let finish: Finish = Arc::new(move |buf| {
                    let t = buf.trim();
                    Ok((t != cur).then(|| InspectorEdit::Diagram {
                        key: "title".into(),
                        value: if t.is_empty() {
                            PropValue::None
                        } else {
                            PropValue::Str(t.to_owned())
                        },
                    }))
                });
                labelled_text(
                    ui,
                    env,
                    env.base.with("alp_insp_native_title"),
                    &tr("inspector-diagram-title"),
                    None,
                    TextCore {
                        display: title,
                        hint: tr("inspector-untitled"),
                        multiline: false,
                        mixed: false,
                        finish,
                    },
                );
            }
            for s in diagram_sections
                .iter()
                .filter(|s| s.title.eq_ignore_ascii_case("General"))
            {
                diagram_fields(ui, env, s, diagram);
            }
        },
    );

    // Appearance.
    section(
        ui,
        &theme,
        "alp_insp_dg_appearance",
        &tr("inspector-section-appearance"),
        true,
        |ui| {
            let defaults = v12_defaults(config.kind_config_key);
            let enum_opts = |list: &[&str]| -> Vec<(String, String)> {
                list.iter()
                    .map(|s| ((*s).to_owned(), display_option(s)))
                    .collect()
            };
            theme_field(
                ui,
                env,
                &enum_opts(THEMES),
                explicit(&["theme"]),
                explicit(&["themeVariables"]),
                defaults.theme,
            );
            config_enum(
                ui,
                env,
                "look",
                &enum_opts(LOOKS),
                explicit(&["look"]),
                Some(Value::from(defaults.look)),
                vec!["look".into()],
            );
        },
    );

    // The type's own config block.
    if !config.kind_keys.is_empty() {
        section(
            ui,
            &theme,
            "alp_insp_dg_config",
            &tr("inspector-section-config"),
            true,
            |ui| {
                for k in &config.kind_keys {
                    let path = vec![config.kind_config_key.to_owned(), k.key.clone()];
                    let p: Vec<&str> = path.iter().map(String::as_str).collect();
                    let cur = explicit(&p);
                    match k.ty {
                        ConfigType::Enum(list) => {
                            let opts: Vec<(String, String)> = list
                                .iter()
                                .map(|s| ((*s).to_owned(), (*s).to_owned()))
                                .collect();
                            config_enum(ui, env, &k.key, &opts, cur, k.default.clone(), path);
                        }
                        ConfigType::Map => {
                            ui.label(
                                RichText::new(tr_args(
                                    "inspector-config-object",
                                    &[("key", k.key.as_str())],
                                ))
                                .small()
                                .color(theme.text_secondary()),
                            );
                        }
                        ty => config_text(ui, env, &k.key, ty, cur, k.default.clone(), path),
                    }
                }
            },
        );
    }

    // Other schema sections about the diagram (not General, not accessibility).
    for s in diagram_sections
        .iter()
        .filter(|s| !s.title.eq_ignore_ascii_case("General"))
    {
        section(
            ui,
            &theme,
            ("alp_insp_dg_section", &s.title),
            &s.title,
            true,
            |ui| diagram_fields(ui, env, s, diagram),
        );
    }

    // Mermaid Settings: keys that only change Mermaid's own rendering, collapsed by default.
    section(
        ui,
        &theme,
        "alp_insp_dg_mermaid",
        &tr("inspector-section-mermaid"),
        false,
        |ui| {
            let disabled = config.mermaid_disabled;
            if disabled {
                ui.label(
                    RichText::new(tr("inspector-mermaid-unavailable"))
                        .small()
                        .color(theme.text_secondary()),
                );
                ui.add_space(S1);
            }
            ui.add_enabled_ui(!disabled, |ui| {
                let defaults = v12_defaults(config.kind_config_key);
                let look = explicit(&["look"])
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .unwrap_or_else(|| defaults.look.to_owned());
                ui.label(
                    RichText::new(tr("inspector-mermaid-tip"))
                        .small()
                        .color(theme.text_secondary()),
                );
                ui.add_space(S1);
                ui.scope(|ui| {
                    // The default disabled opacity makes text unreadable on the dark inspector.
                    ui.visuals_mut().disabled_alpha = 0.85;
                    ui.visuals_mut().weak_text_color = Some(theme.text_secondary());
                    ui.add_enabled_ui(look == "handDrawn", |ui| {
                        config_text(
                            ui,
                            env,
                            "handDrawnSeed",
                            ConfigType::Number,
                            explicit(&["handDrawnSeed"]),
                            Some(Value::from(0)),
                            vec!["handDrawnSeed".into()],
                        );
                    });
                });
                if !config.valid_layouts.is_empty() {
                    let valid: Vec<(String, String)> = config
                        .valid_layouts
                        .iter()
                        .filter(|l| LAYOUTS.contains(&l.as_str()))
                        .map(|l| (l.clone(), display_option(l)))
                        .collect();
                    config_enum(
                        ui,
                        env,
                        "layout",
                        &valid,
                        explicit(&["layout"]),
                        Some(Value::from(defaults.layout)),
                        vec!["layout".into()],
                    );
                }
            });
        },
    );

    // Accessibility.
    section(
        ui,
        &theme,
        "alp_insp_dg_acc",
        &tr("inspector-section-accessibility"),
        false,
        |ui| {
            for (key, label, multiline) in [
                ("accTitle", tr("inspector-acc-title"), false),
                ("accDescr", tr("inspector-acc-description"), true),
            ] {
                let current = diagram(key).unwrap_or(PropValue::None);
                let pc = PropCtx {
                    target: Target::Diagram,
                    key: key.to_owned(),
                    current,
                    mixed: false,
                    scope: env.base.with(("alp_insp_dg_acc", key)),
                };
                let field = Field {
                    key: key.to_owned(),
                    label: label.to_owned(),
                    ty: if multiline {
                        FieldType::MultilineText
                    } else {
                        FieldType::Text
                    },
                    help: None,
                };
                prop_field(ui, env, &field, pc);
            }
        },
    );
}

/// Fields of a schema section that is about the diagram. The title is built in; a schema
/// field named `title` is skipped so there is only one.
fn diagram_fields(
    ui: &mut Ui,
    env: &mut Env<'_>,
    section: &InspectorSection,
    diagram: &dyn Fn(&str) -> Option<PropValue>,
) {
    for field in section.fields.iter().filter(|f| f.key != "title") {
        let pc = PropCtx {
            target: Target::Diagram,
            key: field.key.clone(),
            current: diagram(&field.key).unwrap_or(PropValue::None),
            mixed: false,
            scope: env.base.with(("alp_insp_dg", &section.title, &field.key)),
        };
        prop_field(ui, env, field, pc);
    }
}

// ---------------------------------------------------------------------------------------------
// Property fields

/// Width of the label column of a [`field_row`].
const LABEL_COL_W: f32 = 96.0;
/// Height of a single-line control.
const CONTROL_H: f32 = 24.0;
/// Height of the header of a section.
const SECTION_H: f32 = 24.0;

/// Display label of an inspector field: the Fluent `inspector-field-<key>` message when there is
/// one (Proper Case for the Appearance fields), else the schema translation.
pub(crate) fn display_field(key: &str) -> String {
    let id = format!("inspector-field-{}", key.to_lowercase());
    if alp_i18n::has_message(&id) {
        tr(&id)
    } else {
        tr_schema(key)
    }
}

/// Display name of a Mermaid drop-down value (`handDrawn` shows "Hand Drawn"). The Mermaid value
/// itself is what the option stores; only this text changes.
pub(crate) fn display_option(value: &str) -> String {
    let id = format!(
        "inspector-opt-{}",
        value.to_lowercase().replace(['.', '_'], "-")
    );
    if alp_i18n::has_message(&id) {
        tr(&id)
    } else {
        value.to_owned()
    }
}

/// A labelled control. Side by side (84 pt right-aligned label column, 8 pt gap, 24 pt row)
/// unless `stacked`, which puts the label above the control. `add` receives the label's id for
/// `labelled_by`.
fn field_row<R>(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    help: Option<&str>,
    stacked: bool,
    add: impl FnOnce(&mut Ui, Id) -> R,
) -> R {
    let label = display_field(label);
    let help = help.map(tr_schema);
    let make_label = |ui: &mut Ui| {
        let l = ui.add(
            egui::Label::new(
                RichText::new(label.as_str())
                    .font(font(ui.ctx(), Role::Label))
                    .color(theme.text_secondary()),
            )
            .truncate(),
        );
        match &help {
            Some(h) => l.on_hover_text(h),
            None => l,
        }
    };
    if stacked {
        let l = make_label(ui);
        return add(ui, l.id);
    }
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), CONTROL_H),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let l = ui
                .allocate_ui_with_layout(
                    egui::vec2(LABEL_COL_W, CONTROL_H),
                    egui::Layout::right_to_left(egui::Align::Center),
                    make_label,
                )
                .inner;
            ui.spacing_mut().interact_size.y = CONTROL_H;
            add(ui, l.id)
        },
    )
    .inner
}

/// Field look inside the current scope: `control_bg` fill, `border` outline, radius 5. The
/// focus indicator is drawn by [`focus_ring`], not by egui.
fn style_text_field(ui: &mut Ui, theme: &Theme) {
    let radius = CornerRadius::same(CORNER_RADIUS);
    let v = ui.visuals_mut();
    v.extreme_bg_color = theme.control_bg();
    v.selection.stroke = Stroke::NONE;
    for (w, stroke) in [
        (&mut v.widgets.inactive, theme.border()),
        (&mut v.widgets.hovered, theme.border_strong()),
        (&mut v.widgets.active, theme.border_strong()),
    ] {
        w.corner_radius = radius;
        w.bg_fill = theme.control_bg();
        w.weak_bg_fill = theme.control_bg();
        w.bg_stroke = Stroke::new(1.0, stroke);
    }
}

/// Combo box look inside the current scope: `control_fill` with no border, radius 5; the
/// hover and pressed fills come from the theme.
fn style_combo(ui: &mut Ui, theme: &Theme) {
    let radius = CornerRadius::same(CORNER_RADIUS);
    ui.spacing_mut().button_padding = egui::vec2(8.0, 3.0);
    let v = ui.visuals_mut();
    for (w, fill) in [
        (&mut v.widgets.inactive, theme.control_fill()),
        (&mut v.widgets.hovered, theme.control_hover()),
        (&mut v.widgets.active, theme.control_active()),
        (&mut v.widgets.open, theme.control_active()),
    ] {
        w.corner_radius = radius;
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::NONE;
    }
}

/// Checkbox look inside the current scope: 14 pt box, radius 3, `border_strong` outline,
/// `text_primary` check mark (never the accent).
fn style_checkbox(ui: &mut Ui, theme: &Theme) {
    ui.spacing_mut().icon_width = 14.0;
    ui.spacing_mut().icon_width_inner = 8.0;
    let v = ui.visuals_mut();
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
    ] {
        w.corner_radius = CornerRadius::same(3);
        w.bg_fill = theme.control_bg();
        w.bg_stroke = Stroke::new(1.0, theme.border_strong());
        w.fg_stroke = Stroke::new(1.5, theme.text_primary());
    }
}

/// A collapsible section: a 24 pt header (semibold 12 pt, `text_primary`, chevron), 6 pt above
/// it, a hairline after the section, no indent.
fn section(
    ui: &mut Ui,
    theme: &Theme,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    title: &str,
    default_open: bool,
    body: impl FnOnce(&mut Ui),
) {
    ui.add_space(S2);
    ui.scope(|ui| {
        ui.spacing_mut().indent = 0.0;
        ui.spacing_mut().icon_spacing = 8.0;
        ui.spacing_mut().interact_size.y = SECTION_H;
        let chevron = theme.text_secondary();
        egui::CollapsingHeader::new(
            RichText::new(title)
                .font(font(ui.ctx(), Role::Heading))
                .color(theme.text_primary()),
        )
        .id_salt(id_salt)
        .default_open(default_open)
        .icon(move |ui, openness, response| {
            let icon = if openness > 0.5 {
                ToolIcon::ChevronDown
            } else {
                ToolIcon::ChevronRight
            };
            let r = Rect::from_center_size(response.rect.center(), egui::vec2(10.0, 10.0));
            paint_icon(ui.painter(), icon, r, Stroke::new(1.4, chevron));
        })
        .show(ui, |ui| {
            ui.add_space(S1);
            body(ui);
            ui.add_space(S1);
        });
    });
    hairline(ui, theme);
}

/// Underline the active tab. Element is disabled when nothing is selected.
fn tab_switch(
    ui: &mut Ui,
    theme: &Theme,
    current: InspectorTab,
    element_enabled: bool,
) -> Option<InspectorTab> {
    let tabs = [
        (
            InspectorTab::Element,
            tr("inspector-tab-element"),
            element_enabled,
        ),
        (InspectorTab::Diagram, tr("inspector-tab-diagram"), true),
    ];
    crate::theme::chrome::dock_tabs(ui, theme, current, tabs)
}

fn prop_field(ui: &mut Ui, env: &mut Env<'_>, field: &Field, pc: PropCtx) {
    match &field.ty {
        FieldType::Text | FieldType::MultilineText => {
            let multiline = matches!(field.ty, FieldType::MultilineText);
            let current = normalise_text(&pc.current);
            let finish = prop_text_finish(&pc, current.clone(), false);
            labelled_text(
                ui,
                env,
                pc.scope.with("text"),
                &field.label,
                field.help.as_deref(),
                TextCore {
                    display: current,
                    hint: String::new(),
                    multiline,
                    mixed: pc.mixed,
                    finish,
                },
            );
        }
        FieldType::Identifier => {
            let current = normalise_text(&pc.current);
            let finish = prop_text_finish(&pc, current.clone(), true);
            labelled_text(
                ui,
                env,
                pc.scope.with("id"),
                &field.label,
                field.help.as_deref(),
                TextCore {
                    display: current,
                    hint: String::new(),
                    multiline: false,
                    mixed: pc.mixed,
                    finish,
                },
            );
        }
        FieldType::Int { min, max } => int_field(ui, env, field, &pc, *min, *max),
        FieldType::Bool => bool_field(ui, env, field, &pc),
        FieldType::Enum(options) => {
            // Match the renderer without adding defaults to an untouched document.
            let cur = pc.current.as_str().or(match field.key.as_str() {
                "style.weight" => Some("regular"),
                "style.fontSize" => Some("16"),
                "style.align" => Some("center"),
                "style.dash" => Some("default"),
                _ => None,
            });
            let shown = if pc.mixed {
                MIXED.to_owned()
            } else {
                cur.map(|v| {
                    tr_schema(
                        options
                            .iter()
                            .find(|(val, _)| val == v)
                            .map_or(v, |(_, label)| label.as_str()),
                    )
                })
                .unwrap_or_default()
            };
            let theme = *env.theme;
            let picked = field_row(
                ui,
                &theme,
                &field.label,
                field.help.as_deref(),
                false,
                |ui, label_id| {
                    combo(
                        ui,
                        &theme,
                        pc.scope.with("enum"),
                        &field.label,
                        label_id,
                        &shown,
                        options,
                        if pc.mixed { None } else { cur },
                    )
                },
            );
            if let Some(chosen) = picked {
                let value = if pc.key == "style.dash" && chosen == "default" {
                    PropValue::None
                } else {
                    PropValue::Str(chosen)
                };
                env.edits.push(pc.target.edit(&pc.key, value));
            }
        }
        FieldType::Color => color_field(ui, env, field, &pc),
        FieldType::ShapePicker => shape_field(ui, env, field, &pc),
        FieldType::Date => date_field(ui, env, field, &pc),
        FieldType::Lines { add } => lines_field(ui, env, field, &pc, add),
    }
}

/// A table of one-line rows: edit a row in place, move it up or down, remove it, or add one.
fn lines_field(ui: &mut Ui, env: &mut Env<'_>, field: &Field, pc: &PropCtx, add: &str) {
    let theme = *env.theme;
    let current = normalise_text(&pc.current);
    let before: Vec<String> = current.lines().map(str::to_owned).collect();
    // While a row has focus its text lives in a draft, because `current` is the old text.
    let draft_id = pc.scope.with("lines-draft");
    let draft: Option<Vec<String>> = ui.data(|d| d.get_temp(draft_id));
    let had_draft = draft.is_some();
    let mut rows = draft.unwrap_or_else(|| before.clone());
    let mut structural = false;
    field_row(
        ui,
        &theme,
        &field.label,
        field.help.as_deref(),
        true,
        |ui, _| {
            let mut action: Option<(usize, i32)> = None; // (row, -1 up / 1 down / 0 remove)
            for i in 0..rows.len() {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_down = i + 1 < rows.len();
                        for (glyph, key, enabled, step) in [
                            ("×", "inspector-lines-remove", true, 0),
                            ("▼", "inspector-lines-down", can_down, 1),
                            ("▲", "inspector-lines-up", i > 0, -1),
                        ] {
                            let name = tr(key);
                            let r = ui
                                .add_enabled(enabled, egui::Button::new(glyph).small())
                                .on_hover_text(&name);
                            r.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::Role::Button, enabled, name.clone())
                            });
                            if r.clicked() {
                                action = Some((i, step));
                            }
                        }
                        style_text_field(ui, &theme);
                        let name = format!("{} {}", display_field(&field.label), i + 1);
                        let r = ui.add(
                            TextEdit::singleline(&mut rows[i])
                                .id(pc.scope.with(("row", i)))
                                .desired_width(f32::INFINITY)
                                .margin(egui::Margin::symmetric(6, 4)),
                        );
                        r.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::TextInput, true, name.clone())
                        });
                    });
                });
            }
            if ui.button(tr("inspector-lines-add")).clicked() {
                rows.push(add.to_owned());
                structural = true;
            }
            match action {
                Some((i, 0)) => {
                    rows.remove(i);
                    structural = true;
                }
                Some((i, d)) => {
                    let j = (i as i32 + d) as usize;
                    rows.swap(i, j);
                    structural = true;
                }
                None => {}
            }
        },
    );
    let editing = (0..rows.len()).any(|i| ui.memory(|m| m.has_focus(pc.scope.with(("row", i)))));
    if editing && !structural {
        ui.data_mut(|d| d.insert_temp(draft_id, rows.clone()));
        return;
    }
    if had_draft {
        ui.data_mut(|d| d.remove_temp::<Vec<String>>(draft_id));
    }
    // A structural change commits at once; typing commits when the row loses focus. Blank rows
    // are dropped, so an emptied row is a removal.
    if (structural || (had_draft && rows != before)) && !pc.mixed {
        let joined = rows
            .iter()
            .filter(|r| !r.trim().is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join("\n");
        let value = if joined.is_empty() {
            PropValue::None
        } else {
            PropValue::Str(joined)
        };
        env.edits.push(pc.target.edit(&pc.key, value));
    }
}

/// A date: a text box for `YYYY-MM-DD` and a calendar popup.
fn date_field(ui: &mut Ui, env: &mut Env<'_>, field: &Field, pc: &PropCtx) {
    let theme = *env.theme;
    let current = normalise_text(&pc.current);
    let finish: Finish = {
        let (target, key, mixed, current) =
            (pc.target.clone(), pc.key.clone(), pc.mixed, current.clone());
        Arc::new(move |buf| {
            if buf == current || (mixed && (buf.is_empty() || buf == MIXED)) {
                return Ok(None);
            }
            if !buf.is_empty() && crate::civil::parse_iso(buf).is_none() {
                return Err(tr("inspector-date-invalid"));
            }
            let value = if buf.is_empty() {
                PropValue::None
            } else {
                PropValue::Str(buf.to_owned())
            };
            Ok(Some(target.edit(&key, value)))
        })
    };
    let core = TextCore {
        display: current.clone(),
        hint: "YYYY-MM-DD".to_owned(),
        multiline: false,
        mixed: pc.mixed,
        finish,
    };
    let id = pc.scope.with("date");
    let mut picked: Option<String> = None;
    field_row(
        ui,
        &theme,
        &field.label,
        field.help.as_deref(),
        false,
        |ui, label_id| {
            // Right to left: the button takes its width first, the text box gets the rest.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let button = ui
                    .button(tr("inspector-date-pick"))
                    .on_hover_text(tr("inspector-date-pick-help"));
                let r = text_core(ui, env, id, &core);
                r.labelled_by(label_id);
                egui::Popup::from_toggle_button_response(&button)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| picked = calendar(ui, id.with("cal"), &current));
            });
        },
    );
    if let Some(day) = picked {
        env.edits.push(pc.target.edit(&pc.key, PropValue::Str(day)));
    }
}

/// A month grid. Returns the ISO date of a clicked day.
fn calendar(ui: &mut Ui, id: Id, current: &str) -> Option<String> {
    use crate::civil::{iso, month_len, parse_iso, today, weekday_mon0};
    let (cy, cm, cd) = parse_iso(current).unwrap_or_else(today);
    let (mut y, mut m): (i64, u32) = ui.data(|d| d.get_temp(id)).unwrap_or((cy, cm));
    let mut picked = None;
    ui.horizontal(|ui| {
        if ui
            .button("◀")
            .on_hover_text(tr("inspector-date-prev"))
            .clicked()
        {
            (y, m) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
        }
        ui.label(format!("{y:04}-{m:02}"));
        if ui
            .button("▶")
            .on_hover_text(tr("inspector-date-next"))
            .clicked()
        {
            (y, m) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
        }
    });
    ui.data_mut(|d| d.insert_temp(id, (y, m)));
    egui::Grid::new(id.with("grid"))
        .spacing([2.0, 2.0])
        .show(ui, |ui| {
            for w in ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"] {
                ui.label(w);
            }
            ui.end_row();
            let lead = weekday_mon0(y, m, 1);
            for _ in 0..lead {
                ui.label("");
            }
            for day in 1..=month_len(y, m) {
                let selected = parse_iso(current).is_some_and(|c| c == (y, m, day))
                    && (y, m, day) == (cy, cm, cd);
                let text = RichText::new(format!("{day:2}"));
                if ui.add(egui::Button::new(text).selected(selected)).clicked() {
                    picked = Some(iso(y, m, day));
                    ui.close();
                }
                if (lead + day).is_multiple_of(7) {
                    ui.end_row();
                }
            }
        });
    picked
}

fn normalise_text(v: &PropValue) -> String {
    match v {
        PropValue::Str(s) => s.clone(),
        PropValue::Int(i) => i.to_string(),
        PropValue::Num(n) => n.to_string(),
        PropValue::Bool(b) => b.to_string(),
        PropValue::None => String::new(),
    }
}

/// How typed text becomes an edit of a property: empty text resets the property.
fn prop_text_finish(pc: &PropCtx, current: String, identifier: bool) -> Finish {
    let (target, key, mixed) = (pc.target.clone(), pc.key.clone(), pc.mixed);
    Arc::new(move |buf| {
        if mixed && (buf.is_empty() || buf == MIXED) {
            return Ok(None);
        }
        if !mixed && buf == current {
            return Ok(None);
        }
        let value = if identifier {
            validate_identifier(buf)?;
            PropValue::Str(buf.to_owned())
        } else if buf.is_empty() {
            PropValue::None
        } else {
            PropValue::Str(buf.to_owned())
        };
        Ok(Some(target.edit(&key, value)))
    })
}

fn bool_field(ui: &mut Ui, env: &mut Env<'_>, field: &Field, pc: &PropCtx) {
    if pc.mixed {
        let r = ui
            .add(egui::Button::new(format!(
                "{MIXED} {}",
                tr_schema(&field.label)
            )))
            .on_hover_text(tr("inspector-values-differ"));
        if r.clicked() {
            env.edits
                .push(pc.target.edit(&pc.key, PropValue::Bool(true)));
        }
        return;
    }
    let mut on = matches!(pc.current, PropValue::Bool(true));
    let theme = *env.theme;
    let r = ui
        .scope(|ui| {
            style_checkbox(ui, &theme);
            ui.checkbox(&mut on, tr_schema(&field.label))
        })
        .inner;
    let r = match &field.help {
        Some(h) => r.on_hover_text(tr_schema(h)),
        None => r,
    };
    if r.changed() {
        env.edits.push(pc.target.edit(&pc.key, PropValue::Bool(on)));
    }
}

fn int_field(ui: &mut Ui, env: &mut Env<'_>, field: &Field, pc: &PropCtx, min: i64, max: i64) {
    let theme = *env.theme;
    field_row(
        ui,
        &theme,
        &field.label,
        field.help.as_deref(),
        false,
        |ui, label_id| int_control(ui, env, pc, min, max, label_id),
    );
}

fn int_control(ui: &mut Ui, env: &mut Env<'_>, pc: &PropCtx, min: i64, max: i64, label_id: Id) {
    let current = match &pc.current {
        PropValue::Int(i) => *i,
        PropValue::Num(n) => *n as i64,
        _ => min.max(0).min(max),
    };
    let id = pc.scope.with("int");
    let pending: Option<i64> = ui.data(|d| d.get_temp(id));
    let mut v = pending.unwrap_or(current).clamp(min, max);
    let show_dash = pc.mixed && pending.is_none();
    let theme = *env.theme;
    let r = ui
        .push_id(id, |ui| {
            style_text_field(ui, &theme);
            ui.add(
                DragValue::new(&mut v)
                    .range(min..=max)
                    .update_while_editing(false)
                    .custom_formatter(move |n, _| {
                        if show_dash {
                            MIXED.to_owned()
                        } else {
                            format!("{}", n as i64)
                        }
                    })
                    .custom_parser(|s| s.trim().parse::<i64>().ok().map(|x| x as f64)),
            )
        })
        .inner
        .labelled_by(label_id);
    let touched = if r.changed() { Some(v) } else { pending };
    if r.dragged() || r.has_focus() || r.changed() {
        if let Some(t) = touched {
            ui.data_mut(|d| d.insert_temp(id, t));
        }
    }
    if r.drag_stopped() || r.lost_focus() {
        ui.data_mut(|d| d.remove_temp::<i64>(id));
        if let Some(t) = touched {
            if pc.mixed || t != current {
                env.edits.push(pc.target.edit(&pc.key, PropValue::Int(t)));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn combo(
    ui: &mut Ui,
    theme: &Theme,
    id: Id,
    name: &str,
    label_id: Id,
    shown: &str,
    options: &[(String, String)],
    selected: Option<&str>,
) -> Option<String> {
    let mut chosen = None;
    let width = ui.available_width();
    let r = ui
        .scope(|ui| {
            style_combo(ui, theme);
            let chevron = theme.text_secondary();
            egui::ComboBox::from_id_salt(id)
                .selected_text(shown)
                .width(width)
                .icon(move |ui, rect, _, _| {
                    let r = Rect::from_center_size(rect.center(), egui::vec2(10.0, 10.0));
                    paint_icon(
                        ui.painter(),
                        ToolIcon::ChevronDown,
                        r,
                        Stroke::new(1.3, chevron),
                    );
                })
                .show_ui(ui, |ui| {
                    for (value, label) in options {
                        let is_sel = selected == Some(value.as_str());
                        if ui.selectable_label(is_sel, tr_schema(label)).clicked() && !is_sel {
                            chosen = Some(value.clone());
                        }
                    }
                })
        })
        .inner;
    r.response.widget_info(|| {
        WidgetInfo::labeled(
            egui::Role::ComboBox,
            true,
            format!("{}: {shown}", display_field(name)),
        )
    });
    let _ = label_id;
    chosen
}

// ---------------------------------------------------------------------------------------------
// Colour

fn color_field(ui: &mut Ui, env: &mut Env<'_>, field: &Field, pc: &PropCtx) {
    let theme = *env.theme;
    let current = normalise_text(&pc.current);
    let finish: Finish = {
        let (target, key, mixed, cur) =
            (pc.target.clone(), pc.key.clone(), pc.mixed, current.clone());
        Arc::new(move |buf| {
            if mixed && (buf.is_empty() || buf == MIXED) {
                return Ok(None);
            }
            let t = buf.trim();
            let value = if t.is_empty() {
                PropValue::None
            } else {
                PropValue::Str(normalize_hex(t)?)
            };
            let same = match &value {
                PropValue::Str(s) => !mixed && *s == cur,
                _ => !mixed && cur.is_empty(),
            };
            Ok((!same).then(|| target.edit(&key, value)))
        })
    };

    let picker_id = pc.scope.with("picker");
    let mut swatch_resp = None;
    field_row(
        ui,
        &theme,
        &field.label,
        field.help.as_deref(),
        false,
        |ui, label_id| {
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(CONTROL_H, CONTROL_H), Sense::click());
            resp.widget_info(|| {
                WidgetInfo::labeled(egui::Role::Button, true, format!("{} swatch", field.label))
            });
            paint_swatch(
                ui,
                rect,
                if pc.mixed {
                    None
                } else {
                    hex_to_color(&current)
                },
                &theme,
            );
            swatch_resp = Some(resp);
            let w = ui.available_width();
            ui.scope(|ui| {
                ui.set_max_width(w);
                let core = TextCore {
                    display: current.clone(),
                    hint: "#rrggbb".into(),
                    multiline: false,
                    mixed: pc.mixed,
                    finish: finish.clone(),
                };
                text_core(ui, env, pc.scope.with("hex"), &core).labelled_by(label_id);
            });
        },
    );

    // Offer quick fills on fill fields while retaining the custom hex and picker controls.
    if pc.key == "fill" || pc.key.ends_with(".fill") {
        let choices = [
            ("Neutral", theme.fill_neutral()),
            ("Indigo", theme.fill_indigo()),
            ("Teal", theme.fill_teal()),
            ("Amber", theme.fill_amber()),
            ("Rose", theme.fill_rose()),
            ("Lavender", theme.fill_lavender()),
        ];
        ui.horizontal_wrapped(|ui| {
            for (name, color) in choices {
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(CONTROL_H, CONTROL_H), Sense::click());
                let selected = !pc.mixed && hex_to_color(&current) == Some(color);
                response.widget_info(|| {
                    WidgetInfo::selected(
                        egui::Role::Button,
                        true,
                        selected,
                        format!("{}: {name}", field.label),
                    )
                });
                let center = rect.center();
                ui.painter().circle_filled(center, 9.0, color);
                ui.painter().circle_stroke(
                    center,
                    if selected { 11.0 } else { 9.0 },
                    Stroke::new(
                        if selected { 2.0 } else { 1.0 },
                        if selected {
                            theme.accent()
                        } else {
                            theme.border_strong()
                        },
                    ),
                );
                if selected {
                    paint_icon(
                        ui.painter(),
                        ToolIcon::Check,
                        Rect::from_center_size(center, egui::vec2(11.0, 11.0)),
                        Stroke::new(1.5, theme.text_primary()),
                    );
                }
                if response.has_focus() {
                    focus_ring(ui.painter(), rect, &theme);
                }
                if response.clicked() {
                    let hex = format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b());
                    if let Ok(Some(edit)) = finish(&hex) {
                        env.edits.push(edit);
                    }
                }
                response.on_hover_text(name);
            }
        });
    }

    // The picker popup commits when it closes.
    if let Some(swatch) = swatch_resp {
        let popup = egui::Popup::from_toggle_button_response(&swatch)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        let popup_id = egui::Popup::default_response_id(&swatch);
        let was_open: bool = ui
            .data(|d| d.get_temp(picker_id.with("open")))
            .unwrap_or(false);
        popup.show(|ui| {
            let mut c = ui
                .data(|d| d.get_temp::<Color32>(picker_id))
                .or_else(|| hex_to_color(&current))
                .unwrap_or(Color32::WHITE);
            if egui::color_picker::color_picker_color32(
                ui,
                &mut c,
                egui::color_picker::Alpha::Opaque,
            ) {
                ui.data_mut(|d| d.insert_temp(picker_id, c));
            }
        });
        let is_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
        ui.data_mut(|d| d.insert_temp(picker_id.with("open"), is_open));
        if was_open && !is_open {
            if let Some(c) = ui.data_mut(|d| d.remove_temp::<Color32>(picker_id)) {
                let hex = format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
                if let Ok(Some(e)) = finish(&hex) {
                    env.edits.push(e);
                }
            }
        }
    }
}

fn paint_swatch(ui: &Ui, rect: Rect, color: Option<Color32>, theme: &Theme) {
    let p = ui.painter();
    p.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0, theme.border_strong()),
        egui::StrokeKind::Inside,
    );
    let inner = rect.shrink(2.0);
    match color {
        Some(c) => {
            p.rect_filled(inner, 3.0, c);
        }
        None => {
            // "No colour" (or mixed): a diagonal slash.
            p.line_segment(
                [inner.left_bottom(), inner.right_top()],
                Stroke::new(1.5, theme.text_secondary()),
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Shape picker

fn shape_field(ui: &mut Ui, env: &mut Env<'_>, field: &Field, pc: &PropCtx) {
    let theme = *env.theme;
    let value = pc.current.as_str().map(str::to_owned);
    let name = if pc.mixed {
        MIXED.to_owned()
    } else {
        value
            .as_deref()
            .map(|v| {
                env.shapes
                    .shapes
                    .iter()
                    .find(|(val, _)| val == v)
                    .map_or(v, |(_, l)| l.as_str())
                    .to_owned()
            })
            .unwrap_or_default()
    };
    let resp = field_row(
        ui,
        &theme,
        &field.label,
        field.help.as_deref(),
        false,
        |ui, _| {
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), CONTROL_H), Sense::click());
            resp.widget_info(|| {
                WidgetInfo::labeled(egui::Role::Button, true, format!("{}: {name}", field.label))
            });
            let p = ui.painter();
            let fill = if resp.is_pointer_button_down_on() {
                theme.control_active()
            } else if resp.hovered() {
                theme.control_hover()
            } else {
                theme.control_fill()
            };
            p.rect_filled(rect, CornerRadius::same(CORNER_RADIUS), fill);
            let icon_rect =
                Rect::from_min_size(rect.min + egui::vec2(6.0, 3.0), egui::vec2(26.0, 18.0));
            if !pc.mixed {
                if let Some(v) = value.as_deref() {
                    paint_shape_icon(p, icon_rect, (env.shapes.icon)(v).as_ref(), &theme);
                }
            }
            p.text(
                Pos2::new(rect.left() + 38.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                &name,
                egui::FontId::proportional(BODY_SIZE),
                theme.text_primary(),
            );
            let chevron = Rect::from_center_size(
                Pos2::new(rect.right() - 12.0, rect.center().y),
                egui::vec2(10.0, 10.0),
            );
            paint_icon(
                p,
                ToolIcon::ChevronDown,
                chevron,
                Stroke::new(1.3, theme.text_secondary()),
            );
            if resp.has_focus() {
                focus_ring(p, rect, &theme);
            }
            resp
        },
    );

    let mut chosen: Option<String> = None;
    egui::Popup::from_toggle_button_response(&resp)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .show(|ui| {
            ui.set_min_width(240.0);
            let cols = 4usize;
            egui::Grid::new(pc.scope.with("shape_grid"))
                .spacing(egui::vec2(4.0, 4.0))
                .show(ui, |ui| {
                    for (i, (val, label)) in env.shapes.shapes.iter().enumerate() {
                        let selected = !pc.mixed && value.as_deref() == Some(val.as_str());
                        let (r, cell) =
                            ui.allocate_exact_size(egui::vec2(56.0, 50.0), Sense::click());
                        cell.widget_info(|| {
                            WidgetInfo::selected(egui::Role::Button, true, selected, label)
                        });
                        if selected {
                            ui.painter().rect_filled(r, 4.0, theme.selection_fill());
                            ui.painter().rect_stroke(
                                r,
                                4.0,
                                Stroke::new(1.5, theme.accent()),
                                egui::StrokeKind::Inside,
                            );
                        } else if cell.hovered() {
                            ui.painter().rect_filled(r, 4.0, theme.control_hover());
                        }
                        paint_shape_icon(
                            ui.painter(),
                            Rect::from_min_size(
                                r.min + egui::vec2(8.0, 4.0),
                                egui::vec2(40.0, 26.0),
                            ),
                            (env.shapes.icon)(val).as_ref(),
                            &theme,
                        );
                        ui.painter().text(
                            Pos2::new(r.center().x, r.bottom() - 4.0),
                            egui::Align2::CENTER_BOTTOM,
                            label,
                            egui::FontId::proportional(crate::theme::SMALL_SIZE - 1.0),
                            theme.text_secondary(),
                        );
                        if cell.clicked() && !selected {
                            chosen = Some(val.clone());
                        }
                        if (i + 1) % cols == 0 {
                            ui.end_row();
                        }
                    }
                });
        });
    if let Some(c) = chosen {
        env.edits.push(pc.target.edit(&pc.key, PropValue::Str(c)));
    }
}

fn paint_shape_icon(painter: &egui::Painter, rect: Rect, scene: Option<&Scene>, theme: &Theme) {
    match scene {
        Some(s) if !s.is_empty() => {
            crate::palette::paint_scene_icon(painter, rect, s, theme.line_work())
        }
        _ => {
            painter.rect_stroke(
                rect.shrink2(egui::vec2(4.0, 3.0)),
                3.0,
                Stroke::new(1.5, theme.line_work()),
                egui::StrokeKind::Inside,
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Text editing core

/// What a text field shows and how its text becomes an edit.
struct TextCore {
    /// Text shown when the field has no focus.
    display: String,
    /// Placeholder of an empty field.
    hint: String,
    multiline: bool,
    /// The targets disagree: shown as "—", and an untouched field commits nothing.
    mixed: bool,
    finish: Finish,
}

/// A label and a text field: side by side for one line, stacked for multiline text.
fn labelled_text(
    ui: &mut Ui,
    env: &mut Env<'_>,
    id: Id,
    label: &str,
    help: Option<&str>,
    core: TextCore,
) {
    let theme = *env.theme;
    field_row(ui, &theme, label, help, core.multiline, |ui, label_id| {
        let r = text_core(ui, env, id, &core);
        r.labelled_by(label_id);
    });
}

/// A text edit that commits once: on Return (single line) or focus loss, never on Esc. While
/// focused its buffer lives in `env.next` so that a commit can still happen if the field
/// disappears.
fn text_core(ui: &mut Ui, env: &mut Env<'_>, id: Id, core: &TextCore) -> egui::Response {
    let theme = *env.theme;
    let mut buf = match env.prev.as_ref().filter(|g| g.id == id) {
        Some(g) => g.buf.clone(),
        None if core.mixed => MIXED.to_owned(),
        None => core.display.clone(),
    };
    let edit = if core.multiline {
        TextEdit::multiline(&mut buf).desired_rows(3)
    } else {
        TextEdit::singleline(&mut buf).min_size(egui::vec2(0.0, CONTROL_H))
    }
    .margin(egui::Margin::symmetric(6, 4));
    let r = ui
        .scope(|ui| {
            style_text_field(ui, &theme);
            ui.add(
                edit.id(id)
                    .desired_width(f32::INFINITY)
                    .hint_text(core.hint.as_str()),
            )
        })
        .inner;
    if r.gained_focus() && core.mixed {
        buf.clear();
    }
    let verdict = (core.finish)(&buf);
    if r.has_focus() {
        env.next = Some(Guard {
            id,
            buf: buf.clone(),
            finish: core.finish.clone(),
        });
        if let Err(msg) = &verdict {
            // The error outline wins over the focus ring.
            ui.painter().rect_stroke(
                r.rect,
                CornerRadius::same(CORNER_RADIUS),
                Stroke::new(1.5, theme.error()),
                egui::StrokeKind::Outside,
            );
            ui.label(
                RichText::new(msg)
                    .font(font(ui.ctx(), Role::Label))
                    .color(theme.error()),
            );
        } else {
            focus_ring(ui.painter(), r.rect, &theme);
        }
    }
    if r.lost_focus() {
        let cancelled = ui.input(|i| i.key_pressed(Key::Escape));
        if env.prev.as_ref().is_some_and(|g| g.id == id) {
            env.prev_resolved = true;
        }
        if !cancelled {
            if let Ok(Some(e)) = verdict {
                env.edits.push(e);
            }
        }
    }
    r
}

// ---------------------------------------------------------------------------------------------
// Config fields

/// `a == b` where numbers compare by value (`5` equals `5.0`).
fn json_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        _ => a == b,
    }
}

fn json_number(n: f64) -> Option<Value> {
    if n.fract() == 0.0 && n.abs() < 9.0e15 {
        Some(Value::from(n as i64))
    } else {
        serde_json::Number::from_f64(n).map(Value::Number)
    }
}

fn json_display(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Edit for setting a config key to `new`: a value equal to `default` removes the key, and no
/// edit is made when nothing changes.
fn config_edit(
    path: &[String],
    new: Option<Value>,
    explicit: Option<&Value>,
    default: Option<&Value>,
) -> Option<InspectorEdit> {
    let new = match (new, default) {
        (Some(v), Some(d)) if json_eq(&v, d) => None,
        (v, _) => v,
    };
    let unchanged = match (&new, explicit) {
        (None, None) => true,
        (Some(a), Some(b)) => json_eq(a, b),
        _ => false,
    };
    (!unchanged).then(|| InspectorEdit::Config {
        path: path.to_vec(),
        value: new,
    })
}

/// The theme menu: Mermaid's themes plus the "Alpana" presets (spec §13.4). A preset writes
/// `theme: base` and its `themeVariables` as one undo step; leaving it removes the variables.
fn theme_field(
    ui: &mut Ui,
    env: &mut Env<'_>,
    themes: &[(String, String)],
    theme: Option<Value>,
    variables: Option<Value>,
    default: &str,
) {
    let eff = theme
        .as_ref()
        .and_then(Value::as_str)
        .unwrap_or(default)
        .to_owned();
    let current = presets::current(&eff, variables.as_ref());
    let mut options = themes.to_vec();
    options.extend(
        presets::all()
            .iter()
            .map(|(v, l)| ((*v).to_owned(), l.clone())),
    );
    if current == presets::CUSTOM_BASE {
        options.push((current.clone(), tr("inspector-theme-custom-base")));
    }
    let shown = options
        .iter()
        .find(|(v, _)| *v == current)
        .map_or_else(|| current.clone(), |(_, l)| l.clone());
    let id = env.base.with(("alp_insp_cfg_enum", "theme"));
    let ui_theme = *env.theme;
    let picked = field_row(ui, &ui_theme, "theme", None, false, |ui, label_id| {
        combo(
            ui,
            &ui_theme,
            id,
            "theme",
            label_id,
            &shown,
            &options,
            Some(&current),
        )
    });
    let Some(chosen) = picked else { return };
    if chosen == presets::CUSTOM_BASE {
        return;
    }
    let theme_path = vec!["theme".to_owned()];
    let vars_path = vec!["themeVariables".to_owned()];
    if let Some(vars) = presets::variables(&chosen) {
        env.edits.push(InspectorEdit::ConfigMany(vec![
            (theme_path, Some(Value::from("base"))),
            (vars_path, Some(Value::Object(vars))),
        ]));
        return;
    }
    let leaving_preset = current != eff;
    let default_value = Value::from(default);
    if leaving_preset {
        let new_theme = (chosen != default).then(|| Value::from(chosen.as_str()));
        env.edits.push(InspectorEdit::ConfigMany(vec![
            (theme_path, new_theme),
            (vars_path, None),
        ]));
    } else if let Some(e) = config_edit(
        &theme_path,
        Some(Value::from(chosen)),
        theme.as_ref(),
        Some(&default_value),
    ) {
        env.edits.push(e);
    }
}

#[allow(clippy::too_many_arguments)]
fn config_enum(
    ui: &mut Ui,
    env: &mut Env<'_>,
    label: &str,
    options: &[(String, String)],
    explicit: Option<Value>,
    default: Option<Value>,
    path: Vec<String>,
) {
    let eff = explicit
        .as_ref()
        .or(default.as_ref())
        .and_then(Value::as_str)
        .map(str::to_owned);
    let shown = eff.clone().map_or_else(String::new, |e| {
        options
            .iter()
            .find(|(v, _)| *v == e)
            .map_or(e, |(_, l)| tr_schema(l))
    });
    let id = env.base.with(("alp_insp_cfg_enum", &path));
    let theme = *env.theme;
    let picked = field_row(ui, &theme, label, None, false, |ui, label_id| {
        combo(
            ui,
            &theme,
            id,
            label,
            label_id,
            &shown,
            options,
            eff.as_deref(),
        )
    });
    if let Some(chosen) = picked {
        if let Some(e) = config_edit(
            &path,
            Some(Value::String(chosen)),
            explicit.as_ref(),
            default.as_ref(),
        ) {
            env.edits.push(e);
        }
    }
}

fn config_text(
    ui: &mut Ui,
    env: &mut Env<'_>,
    label: &str,
    ty: ConfigType,
    explicit: Option<Value>,
    default: Option<Value>,
    path: Vec<String>,
) {
    if matches!(ty, ConfigType::Bool) {
        let eff = explicit
            .as_ref()
            .or(default.as_ref())
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut on = eff;
        let theme = *env.theme;
        let changed = ui
            .scope(|ui| {
                style_checkbox(ui, &theme);
                ui.checkbox(&mut on, label).changed()
            })
            .inner;
        if changed {
            if let Some(e) = config_edit(
                &path,
                Some(Value::Bool(on)),
                explicit.as_ref(),
                default.as_ref(),
            ) {
                env.edits.push(e);
            }
        }
        return;
    }
    let display = explicit.as_ref().map(json_display).unwrap_or_default();
    let hint = default.as_ref().map(json_display).unwrap_or_default();
    let (p, ex, de) = (path.clone(), explicit, default);
    let finish: Finish = Arc::new(move |buf| {
        let t = buf.trim();
        let new = if t.is_empty() {
            None
        } else {
            match ty {
                ConfigType::Number => match t.parse::<f64>().ok().and_then(json_number) {
                    Some(n) => Some(n),
                    None => return Err(tr("inspector-number-required")),
                },
                ConfigType::NumberOrString => Some(
                    t.parse::<f64>()
                        .ok()
                        .and_then(json_number)
                        .unwrap_or_else(|| Value::String(t.to_owned())),
                ),
                _ => Some(Value::String(buf.to_owned())),
            }
        };
        Ok(config_edit(&p, new, ex.as_ref(), de.as_ref()))
    });
    labelled_text(
        ui,
        env,
        env.base.with(("alp_insp_cfg_text", &path)),
        label,
        TOP_LEVEL_KEYS
            .iter()
            .find(|k| k.key == label)
            .map(|k| k.notes),
        TextCore {
            display,
            hint,
            multiline: matches!(ty, ConfigType::MultilineString),
            mixed: false,
            finish,
        },
    );
}

#[cfg(test)]
mod display_tests {
    use super::*;

    #[test]
    fn appearance_labels_are_proper_case() {
        assert_eq!(display_field("theme"), "Theme");
        assert_eq!(display_field("look"), "Look");
        assert_eq!(display_field("handDrawnSeed"), "Hand Draw Seed");
        assert_eq!(display_field("layout"), "Layout");
    }

    #[test]
    fn every_option_has_a_proper_case_name_and_keeps_its_mermaid_value() {
        for v in THEMES.iter().chain(LOOKS).chain(LAYOUTS) {
            let shown = display_option(v);
            assert!(
                shown.chars().next().is_some_and(char::is_uppercase),
                "{v} shows as {shown}"
            );
        }
        assert_eq!(display_option("handDrawn"), "Hand Drawn");
        assert_eq!(display_option("elk.stress"), "ELK Stress");
        // The stored value is the pair's first half, never the display text.
        let opts: Vec<(String, String)> = LOOKS
            .iter()
            .map(|s| ((*s).to_owned(), display_option(s)))
            .collect();
        assert!(opts.contains(&("handDrawn".to_owned(), "Hand Drawn".to_owned())));
    }
}
