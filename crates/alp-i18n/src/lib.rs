//! Fluent localisation for Alpana's UI strings (ADR-0023).
//!
//! `tr(key)` and `tr_args(key, args)` look a message up in the embedded en-US bundle. A missing
//! key returns the key itself (and logs once in debug builds), so a gap shows up in the UI as a
//! visible identifier rather than a blank. Mermaid keywords and the name "Alpana" are never
//! translated: they are not stored in the `.ftl` files at all, or are inserted verbatim.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

/// The locale that is always available and used as the fallback.
pub const DEFAULT_LOCALE: &str = "en-US";

/// The embedded en-US sources: (file name, text). Add a file here when adding one to
/// `resources/locales/en-US/`; the `every_file_is_embedded` test checks the two agree.
pub const EN_US_SOURCES: &[(&str, &str)] = &[
    (
        "app.ftl",
        include_str!("../../../resources/locales/en-US/app.ftl"),
    ),
    (
        "canvas.ftl",
        include_str!("../../../resources/locales/en-US/canvas.ftl"),
    ),
    (
        "common.ftl",
        include_str!("../../../resources/locales/en-US/common.ftl"),
    ),
    (
        "gallery.ftl",
        include_str!("../../../resources/locales/en-US/gallery.ftl"),
    ),
    (
        "inspector.ftl",
        include_str!("../../../resources/locales/en-US/inspector.ftl"),
    ),
    (
        "menu.ftl",
        include_str!("../../../resources/locales/en-US/menu.ftl"),
    ),
    (
        "palette.ftl",
        include_str!("../../../resources/locales/en-US/palette.ftl"),
    ),
    (
        "problems.ftl",
        include_str!("../../../resources/locales/en-US/problems.ftl"),
    ),
    (
        "schema.ftl",
        include_str!("../../../resources/locales/en-US/schema.ftl"),
    ),
    (
        "editor.ftl",
        include_str!("../../../resources/locales/en-US/editor.ftl"),
    ),
];

/// One locale's messages.
pub struct Localizer {
    bundle: FluentBundle<FluentResource>,
}

impl Localizer {
    /// Builds a localizer for `locale` from `(file name, ftl text)` sources.
    ///
    /// # Panics
    /// Panics if `locale` is not a valid language identifier or a source does not parse; both
    /// are programming errors in embedded data.
    pub fn new(locale: &str, sources: &[(&str, &str)]) -> Self {
        let langid: LanguageIdentifier = locale.parse().expect("valid language identifier");
        let mut bundle = FluentBundle::new_concurrent(vec![langid]);
        // Bidi isolation marks would leak into egui labels and test queries.
        bundle.set_use_isolating(false);
        for (name, text) in sources {
            let res = FluentResource::try_new((*text).to_string())
                .unwrap_or_else(|(_, errs)| panic!("{name} does not parse: {errs:?}"));
            if let Err(errs) = bundle.add_resource(res) {
                panic!("{name} redefines messages: {errs:?}");
            }
        }
        Self { bundle }
    }

    /// The en-US localizer.
    pub fn en_us() -> Self {
        Self::new(DEFAULT_LOCALE, EN_US_SOURCES)
    }

    /// Whether `key` names a message.
    pub fn has(&self, key: &str) -> bool {
        self.bundle.has_message(key)
    }

    /// Formats `key` with `args`, or `None` if the key is missing or has no value.
    pub fn get(&self, key: &str, args: &[(&str, FluentValue<'_>)]) -> Option<String> {
        let pattern = self.bundle.get_message(key)?.value()?;
        let mut fargs = FluentArgs::new();
        for (name, value) in args {
            fargs.set(*name, value.clone());
        }
        let mut errors = Vec::new();
        let text = self
            .bundle
            .format_pattern(pattern, Some(&fargs), &mut errors);
        if !errors.is_empty() {
            report(&format!("{key}: {errors:?}"));
        }
        Some(text.into_owned())
    }
}

fn en_us() -> &'static Localizer {
    static EN: OnceLock<Localizer> = OnceLock::new();
    EN.get_or_init(Localizer::en_us)
}

/// Logs once per distinct message, in debug builds only.
fn report(message: &str) {
    if cfg!(debug_assertions) {
        static SEEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
        let seen = SEEN.get_or_init(|| Mutex::new(HashSet::new()));
        if let Ok(mut seen) = seen.lock() {
            if seen.insert(message.to_string()) {
                eprintln!("alp-i18n: {message}");
            }
        }
    }
}

/// The text of message `key`; the key itself if it is missing.
pub fn tr(key: &str) -> String {
    tr_with(key, &[])
}

/// The text of message `key` with string arguments (`$name` placeholders). Plural selectors on a
/// number need [`tr_count`].
pub fn tr_args(key: &str, args: &[(&str, &str)]) -> String {
    let values: Vec<(&str, FluentValue<'_>)> = args
        .iter()
        .map(|(name, value)| (*name, FluentValue::from(*value)))
        .collect();
    tr_with(key, &values)
}

/// The text of message `key` with a numeric `$count`, so a `{ $count -> [one] … *[other] … }`
/// selector picks the right plural form.
pub fn tr_count(key: &str, count: usize) -> String {
    tr_with(key, &[("count", FluentValue::from(count))])
}

fn tr_with(key: &str, args: &[(&str, FluentValue<'_>)]) -> String {
    en_us().get(key, args).unwrap_or_else(|| {
        report(&format!("missing message `{key}`"));
        key.to_string()
    })
}

/// The message key of a schema string (ADR-0023): `schema-` and 12 hex digits of the FNV-1a hash
/// of the English text. Schema strings (inspector sections, field labels, help, option labels)
/// are written in English by the diagram-type crates, which do not depend on this crate; the
/// UI looks them up by this key and shows the English text when no translation exists.
pub fn schema_key(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("schema-{:012x}", h & 0xffff_ffff_ffff)
}

/// The localised form of a schema string, or `text` itself when there is none. Never logs.
pub fn tr_schema(text: &str) -> String {
    en_us()
        .get(&schema_key(text), &[])
        .unwrap_or_else(|| text.to_owned())
}

/// Whether the en-US bundle has a message `key`.
pub fn has_message(key: &str) -> bool {
    en_us().has(key)
}

#[cfg(test)]
mod tests;
