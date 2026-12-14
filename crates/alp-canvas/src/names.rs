//! Accessible names for egui widgets that have none of their own.
//!
//! egui reports a text field's placeholder as a hint, which VoiceOver reads only while the
//! field is empty. [`name_widget`] gives the field a real name instead.

use egui::{Context, Id};

/// Sets the AccessKit name of widget `id` to `name`. Call it after the widget was added this
/// frame. Does nothing when AccessKit is off.
pub fn name_widget(ctx: &Context, id: Id, name: &str) {
    ctx.accesskit_node_builder(id, |node| node.set_label(name));
}
