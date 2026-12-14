# 0023: Fluent localisation scaffold

**Status:** accepted

## Context

CLAUDE.md requires UI strings to live in Fluent files, with Mermaid keywords and the name "Alpana" never translated. Until now the strings were English literals (`gallery::strings`, `palette::strings`, inline text in the inspector and problems panel).

## Decisions

1. **New crate `alp-i18n`** wraps `fluent-bundle` 0.16 and `unic-langid` 0.9 (both pure Rust, no platform APIs, so macOS 12 arm64 is unaffected). The `concurrent` bundle is used so one `static` serves every thread; bidi isolation marks are off because egui would render them.
2. **API:** `tr(key)`, `tr_args(key, &[(name, value)])` for string placeholders and `tr_count(key, n)` for plural selectors on `$count`. A missing key returns the key and logs once per key in debug builds, so a gap is visible rather than blank.
3. **Files:** `resources/locales/<locale>/<module>.ftl`, one file per UI module, embedded with `include_str!` in `alp-i18n`. Only en-US exists; other locales add a directory and a `Localizer::new` entry. Keys are `<module>-<name>` in kebab case.
4. **What is not translated:** Mermaid keywords and property names (`accTitle`, `classDef`, diagram type ids) stay in code and never appear as translatable text; "Alpana" is written exactly so. A test fails if an `.ftl` file spells a known Mermaid word or "Alpana" in a different case.
5. **Migration:** `gallery::strings` and `palette::strings` keep their module but the constants became lower-case functions (`strings::title()`) returning `String`, because a constant cannot depend on the locale. The inspector and problems panel call `tr` directly. The toolbar has no text of its own (its tooltips come from callers). `editor/*` moved to `editor.ftl` (the type-switch strings became functions, and the message avoids English articles so it translates). The `alp-app` menus use `menu.ftl`.
6. **Tests:** every literal key passed to `tr`/`tr_args`/`tr_count` anywhere under `crates/` must resolve in en-US; every `.ftl` file on disk must be embedded; plural forms are checked for en-US and for Polish as an example of a locale with more than two forms.

## Consequences

New UI text is added as a key in the module's `.ftl` file plus a `tr` call. Keys built at run time (not literals) are not covered by the scan and need their own test. The remaining English literals in the inspector (field labels from schemas, enum values) are tracked as follow-up work.

## Addendum: schema strings

The diagram-type crates sit below `alp-i18n` and write inspector text (section titles, field labels, help, option labels) as English. `alp_i18n::schema_key(text)` hashes the English text (FNV-1a, 12 hex digits) into the key `schema-<hash>`, and `tr_schema(text)` returns the translation or the English text itself when the key is missing, without logging. The inspector calls it where it draws these strings. `resources/locales/en-US/schema.ftl` is generated from the registry by `ALPANA_BLESS=1 cargo test -p alp-ui --test schema_ftl`; the test fails when a schema string is new or changed, so no string is missed. A translator translates the value of each key. The Mermaid-word check treats only backtick spans in `schema.ftl` as syntax, because display labels such as "Timeline" are not keywords there. Mermaid config keys and their enum values (`theme`, `look`, `layout`, curve names) stay untranslated, since they are Mermaid keywords.
