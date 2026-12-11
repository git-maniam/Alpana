//! Unit tests of the Gantt kind: dates, parser, compile, layout.

use super::axis::{axis_ticks, d3_format, default_ticks, parse_tick_interval, Unit};
use super::compile::{compile, Compiled};
use super::dates::{self, add, parse_duration, DurUnit, MS_DAY};
use super::dayfmt::{format, parse_js_date, parse_strict};
use super::layout::{layout, snap, Granularity};
use super::model::{Gantt, Item, SettingKind};
use super::parser;
use alp_core::model::{DiagramModel, SerializeStyle};
use alp_core::{ParseInput, ParseOutcome};
use alp_mermaid_common::config::{ConfigSources, EffectiveConfig};
use alp_mermaid_common::preamble::parse_preamble;
use alp_mermaid_common::Severity;

/// Midnight UTC of 2030-06-15, the "today" of every test.
pub(super) fn today() -> i64 {
    parse_strict("2030-06-15", "YYYY-MM-DD", 0).unwrap_or(0)
}

pub(super) fn parse_full(src: &str) -> (Gantt, Vec<alp_mermaid_common::Diagnostic>) {
    let pre = parse_preamble(src);
    let empty = serde_json::json!({});
    let fm = pre.frontmatter.as_ref().map_or(serde_json::Value::Null, |f| f.config.clone());
    let cfg = EffectiveConfig::resolve(ConfigSources { frontmatter: &fm, directives: &empty, site: &empty }, &super::KIND.defaults());
    let input = ParseInput { src, body_start: pre.body_start, preamble: &pre, config: &cfg, base: None };
    match parser::parse(&input) {
        ParseOutcome::Parsed(o) => {
            let mut g = o.model.and_then(|m| m.as_any().downcast_ref::<Gantt>().cloned()).expect("a model");
            g.today = Some(today());
            (g, o.diagnostics)
        }
        ParseOutcome::NotYetImplemented => panic!("no parser"),
    }
}

pub(super) fn parse_ok(src: &str) -> Gantt {
    let (g, d) = parse_full(src);
    let errs: Vec<_> = d.iter().filter(|d| d.severity == Severity::Error).collect();
    assert!(errs.is_empty(), "{errs:?}\n{src}");
    g
}

fn day(s: &str) -> i64 {
    parse_strict(s, "YYYY-MM-DD", 0).unwrap_or_else(|| panic!("bad date {s}"))
}

fn ymd(ms: i64) -> String {
    format(ms, "YYYY-MM-DD HH:mm")
}

fn compiled(src: &str) -> (Gantt, Compiled) {
    let (g, _) = parse_full(src);
    let c = compile(&g, today());
    (g, c)
}

fn codes(src: &str) -> Vec<(Severity, &'static str)> {
    parse_full(src).1.iter().map(|d| (d.severity, d.code)).collect()
}

// ---- dates -------------------------------------------------------------------------------

#[test]
fn civil_round_trip_and_weekdays() {
    assert_eq!(ymd(0), "1970-01-01 00:00");
    assert_eq!(dates::weekday_name(0), "Thursday");
    assert_eq!(dates::weekday_name(day("2014-01-01")), "Wednesday");
    assert_eq!(dates::iso_weekday(day("2014-01-05")), 7);
    for y in [1900, 1969, 1970, 2000, 2024, 2100] {
        let t = day(&format!("{y}-02-28")) + MS_DAY;
        let expect = if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { "02-29" } else { "03-01" };
        assert_eq!(&ymd(t)[5..10], expect, "{y}");
    }
}

#[test]
fn durations_follow_dayjs() {
    assert_eq!(parse_duration("3d"), Some((3.0, DurUnit::Day)));
    assert_eq!(parse_duration(" 1.5w "), Some((1.5, DurUnit::Week)));
    assert_eq!(parse_duration("10ms"), Some((10.0, DurUnit::Milli)));
    for bad in ["", "d", "-1d", "1D", "1q", "1 d", "1.d", "3d %% x"] {
        assert_eq!(parse_duration(bad), None, "{bad}");
    }
    let jan31 = day("2024-01-31");
    assert_eq!(ymd(add(jan31, 1.0, DurUnit::Month).unwrap()), "2024-02-29 00:00");
    assert_eq!(ymd(add(day("2024-02-29"), 1.0, DurUnit::Year).unwrap()), "2025-02-28 00:00");
    assert_eq!(ymd(add(jan31, 1.5, DurUnit::Day).unwrap()), "2024-02-02 00:00");
    assert_eq!(ymd(add(jan31, 36.0, DurUnit::Hour).unwrap()), "2024-02-01 12:00");
    assert_eq!(add(0, 1e300, DurUnit::Day), None);
}

#[test]
fn format_and_strict_parse() {
    let t = day("2014-03-09") + 13 * 3_600_000 + 5 * 60_000;
    assert_eq!(format(t, "YYYY-MM-DD HH:mm"), "2014-03-09 13:05");
    assert_eq!(format(t, "dddd, MMM D[th] h:mm A"), "Sunday, Mar 9th 1:05 PM");
    assert_eq!(format(t, "Do MMMM YY"), "9th March 14");
    assert_eq!(parse_strict("2014-03-09 13:05", "YYYY-MM-DD HH:mm", 0), Some(t));
    assert_eq!(parse_strict("2014-3-9", "YYYY-MM-DD", 0), None);
    assert_eq!(parse_strict("2014-02-30", "YYYY-MM-DD", 0), None);
    assert_eq!(parse_strict("2014-01-01x", "YYYY-MM-DD", 0), None);
    assert_eq!(parse_strict("71", "X", 0), Some(71_000));
    assert_eq!(parse_strict("1900", "YYYY", 0), Some(day("1900-01-01")));
    // Missing fields come from "today".
    assert_eq!(parse_strict("17:49", "HH:mm", today()), Some(today() + 17 * 3_600_000 + 49 * 60_000));
    assert_eq!(parse_strict("x", "", 0), None);
}

#[test]
fn javascript_date_fallback() {
    assert_eq!(parse_js_date("2014/01/02"), Some(day("2014-01-02")));
    assert_eq!(parse_js_date("2014-1-2"), Some(day("2014-01-02")));
    assert_eq!(parse_js_date("1/2/2014"), Some(day("2014-01-02")));
    assert_eq!(parse_js_date("Jan 2, 2014"), Some(day("2014-01-02")));
    assert_eq!(parse_js_date("2014-01-02T10:30"), Some(day("2014-01-02") + 10 * 3_600_000 + 30 * 60_000));
    assert_eq!(parse_js_date("2014-01-01 : b"), None);
    assert_eq!(parse_js_date(""), None);
    assert_eq!(parse_js_date("2014-13-01"), None);
}

#[test]
fn d3_formats_and_ticks() {
    let t = day("2014-01-05") + 9 * 3_600_000;
    assert_eq!(d3_format(t, "%Y-%m-%d %H:%M"), "2014-01-05 09:00");
    assert_eq!(d3_format(t, "%a %b %e, %-d/%-m %I %p"), "Sun Jan  5, 5/1 09 AM");
    assert_eq!(d3_format(71_000, "%s"), "71");
    assert_eq!(d3_format(t, "%%|%Q"), format!("%|{t}"));
    // Eight days: daily ticks, like Mermaid's output for the same range.
    let ticks = default_ticks(day("2014-01-01"), day("2014-01-09"));
    assert_eq!(ticks.len(), 9);
    assert_eq!(ticks[0], day("2014-01-01"));
    // Weekly ticks start on the configured weekday.
    let ti = parse_tick_interval("1week", 1).unwrap();
    assert_eq!(ti.unit, Unit::Week(1));
    let w = axis_ticks(day("2014-01-01"), day("2014-02-01"), Some(ti));
    assert!(w.iter().all(|t| dates::iso_weekday(*t) == 1), "{w:?}");
    assert_eq!(w[0], day("2014-01-06"));
    // `2week`: every second week counted from the epoch.
    let ti2 = parse_tick_interval("2week", 1).unwrap();
    let w2 = axis_ticks(day("2014-01-01"), day("2014-03-01"), Some(ti2));
    assert!(w2.windows(2).all(|p| p[1] - p[0] == 14 * MS_DAY), "{w2:?}");
    assert_eq!(parse_tick_interval("1decade", 1), None);
    assert_eq!(parse_tick_interval("0day", 1), None);
}

// ---- parser ------------------------------------------------------------------------------

#[test]
fn parses_the_documented_forms() {
    let g = parse_ok("gantt\n    title T\n    dateFormat YYYY-MM-DD\n    section S\n        A :done, crit, a1, 2014-01-01, 30d\n        B :after a1, 20d\n        C :24d\n");
    let tasks: Vec<_> = g.tasks().collect();
    assert_eq!(tasks.len(), 3);
    assert_eq!(tasks[0].tags.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["done", "crit"]);
    assert_eq!(tasks[0].explicit_id(), Some("a1"));
    assert_eq!(tasks[1].start.as_ref().map(|s| s.text.as_str()), Some("after a1"));
    assert!(tasks[2].start.is_none() && tasks[2].id.is_none());
    assert_eq!(g.setting(SettingKind::Title).map(|s| s.value.as_str()), Some("T"));
}

#[test]
fn keywords_are_case_insensitive_and_need_a_value() {
    let g = parse_ok("gantt\n    DateFormat YYYY-MM-DD\n    Title Hello\n    Section S\n    A :a, 2014-01-01, 1d\n");
    assert_eq!(g.date_format(), "YYYY-MM-DD");
    assert!(g.items.iter().any(|i| matches!(i, Item::Section(s) if s.name == "S")));
    assert_eq!(codes("gantt\n    title\n    A :a, 2014-01-01, 1d\n")[0].1, "gantt-syntax");
    assert_eq!(codes("gantt\n    section\n")[0].1, "gantt-syntax");
}

#[test]
fn lexer_quirks_of_mermaid() {
    // A `#` or `;` ends the data; what follows is lexed again.
    assert!(codes("gantt\n    dateFormat YYYY-MM-DD\n    A :a, 2014-01-01, 3d # c\n").iter().any(|c| c.1 == "gantt-syntax"));
    let g = parse_ok("gantt\n    dateFormat YYYY-MM-DD\n    A :a, 2014-01-01, 3d; B :b, 2014-01-02, 2d\n");
    assert_eq!(g.tasks().nth(1).map(|t| t.name.as_str()), Some("; B"));
    // `%%` after the data belongs to the last field, which then has no length.
    let (g, c) = compiled("gantt\n    dateFormat YYYY-MM-DD\n    A :a, 2014-01-01, 3d %% note\n");
    assert_eq!(g.tasks().next().map(|t| t.end.text.as_str()), Some("3d %% note"));
    assert_eq!(c.tasks[0].start, c.tasks[0].end);
    assert!(c.diags.iter().any(|d| d.code == "gantt-bad-duration"));
    // Task name with a keyword prefix is still a task; a keyword line is not.
    let g = parse_ok("gantt\n    dateFormat YYYY-MM-DD\n    titles :a, 2014-01-01, 1d\n");
    assert_eq!(g.tasks().count(), 1);
    // Comment lines, both spellings.
    let g = parse_ok("gantt\n    %% a\n    % b\n    A :a, 2014-01-01, 1d\n");
    assert_eq!(g.tasks().count(), 1);
}

#[test]
fn task_field_counts() {
    for bad in ["A :done\n", "A :a, 2014-01-01, 3d, x\n", "A :\n", ": a, 2014-01-01, 1d\n", "A :done, done\n"] {
        let src = format!("gantt\n    dateFormat YYYY-MM-DD\n    {bad}");
        assert!(codes(&src).iter().any(|c| c.0 == Severity::Error), "{bad}");
    }
    assert!(codes("gantt\n    dateFormat YYYY-MM-DD\n    topAxis\n    A :a, 2014-01-01, 1d\n").iter().any(|c| c.1 == "gantt-top-axis"));
}

#[test]
fn serialize_is_canonical_and_idempotent() {
    let src = "gantt\n  A :done,a,2014-01-01 ,3d\n  excludes weekends\n  title T\n  section S\n   B  :after a ,2d\n";
    let g = parse_ok(src);
    let out = g.serialize(&SerializeStyle::default());
    assert_eq!(out, "gantt\n    title T\n    excludes weekends\n    A :done, a, 2014-01-01, 3d\n    section S\n        B :after a, 2d\n");
    assert_eq!(parse_ok(&out).serialize(&SerializeStyle::default()), out);
}

// ---- compile -------------------------------------------------------------------------------

#[test]
fn dates_match_mermaid_with_excludes() {
    // Rendered by mmdc 12.3.0 with TZ=UTC; see the probe in the unit's notes.
    let (_, c) = compiled("gantt\n    dateFormat YYYY-MM-DD\n    excludes weekends\n    A : a, 2014-01-02, 3d\n    B : b, after a, 2d\n    C : c, 2014-01-03, 2014-01-08\n    D : d, 2014-01-01, until b\n");
    let d = |i: usize| (ymd(c.tasks[i].start.unwrap())[..10].to_owned(), ymd(c.tasks[i].bar_end().unwrap())[..10].to_owned());
    assert_eq!(d(0), ("2014-01-02".into(), "2014-01-07".into()));
    assert_eq!(d(1), ("2014-01-07".into(), "2014-01-09".into()));
    assert_eq!(d(2), ("2014-01-03".into(), "2014-01-08".into()));
    assert_eq!(d(3), ("2014-01-01".into(), "2014-01-09".into()));
}

#[test]
fn weekend_friday_and_includes() {
    let (_, c) = compiled("gantt\n    dateFormat YYYY-MM-DD\n    excludes weekends\n    weekend friday\n    A : a, 2024-01-01, 30d\n    B : after a, 20d\n");
    assert!(c.diags.iter().all(|d| d.severity != Severity::Error));
    // Fridays and Saturdays are skipped: 30 days become 30 + 8 excluded.
    assert_eq!(&ymd(c.tasks[0].end.unwrap())[..10], "2024-02-12");
    let (_, c) = compiled("gantt\n    dateFormat YYYY-MM-DD\n    excludes weekends\n    includes 2014-01-04\n    A : a, 2014-01-02, 3d\n");
    assert_eq!(&ymd(c.tasks[0].end.unwrap())[..10], "2014-01-06");
}

#[test]
fn implicit_ids_chain_and_forward_references() {
    let (_, c) = compiled("gantt\n    dateFormat YYYY-MM-DD\n    A : 2014-01-01, 2d\n    B : 3d\n    C : after task2, 1d\n    D : d, after e, 1d\n    E : e, 2014-01-10, 1d\n");
    assert_eq!(c.tasks[1].id, "task2");
    assert_eq!(&ymd(c.tasks[1].start.unwrap())[..10], "2014-01-03");
    assert_eq!(&ymd(c.tasks[2].start.unwrap())[..10], "2014-01-06");
    assert_eq!(&ymd(c.tasks[3].start.unwrap())[..10], "2014-01-11");
}

#[test]
fn cycles_and_unknown_ids() {
    let (_, c) = compiled("gantt\n    dateFormat YYYY-MM-DD\n    A : a, after b, 3d\n    B : b, after a, 2d\n");
    assert!(c.diags.iter().filter(|d| d.code == "gantt-cycle").count() == 2);
    let (_, c) = compiled("gantt\n    dateFormat YYYY-MM-DD\n    A : a, after zz, 3d\n    B : b, 2014-01-01, until yy\n");
    assert_eq!(c.tasks[0].start, Some(today()));
    assert_eq!(c.diags.iter().filter(|d| d.code == "gantt-unknown-id").count(), 2);
    assert!(c.diags.iter().all(|d| d.severity == Severity::Warning));
    let (_, c) = compiled("gantt\n    dateFormat YYYY-MM-DD\n    A : a, 2014-01-01, 3d\n    B : a, 2014-02-01, 3d\n    C : after a, 1d\n");
    assert!(c.diags.iter().any(|d| d.code == "gantt-duplicate-id"));
    assert_eq!(&ymd(c.tasks[2].start.unwrap())[..10], "2014-02-04");
}

#[test]
fn first_task_needs_a_start_and_bad_dates_are_errors() {
    assert!(codes("gantt\n    dateFormat YYYY-MM-DD\n    A : 3d\n").iter().any(|c| c.1 == "gantt-no-start"));
    assert!(codes("gantt\n    dateFormat YYYY-MM-DD\n    A : a, 2014-01-01 : b, 3d\n").iter().any(|c| c.1 == "gantt-invalid-date"));
    // JavaScript's own parser accepts these; Mermaid falls back to it.
    assert!(codes("gantt\n    dateFormat YYYY-MM-DD\n    A : a, 2014/01/01, 3d\n").iter().all(|c| c.0 != Severity::Error));
}

#[test]
fn timestamp_formats() {
    let (_, c) = compiled("gantt\n    dateFormat X\n    axisFormat %s\n    A : 0, 71\n    B : 0, 36\n");
    assert_eq!((c.tasks[0].start, c.tasks[0].end), (Some(0), Some(71_000)));
    assert_eq!(c.tasks[1].end, Some(36_000));
}

#[test]
fn inclusive_end_dates_add_a_day() {
    let (_, c) = compiled("gantt\n    dateFormat YYYY-MM-DD\n    inclusiveEndDates\n    A : a, 2014-01-01, 2014-01-03\n");
    assert_eq!(&ymd(c.tasks[0].end.unwrap())[..10], "2014-01-04");
}

// ---- layout --------------------------------------------------------------------------------

#[test]
fn layout_rows_follow_source_order_and_the_time_scale() {
    let g = parse_ok("gantt\n    dateFormat YYYY-MM-DD\n    section S\n        A :a, 2014-01-01, 4d\n        B :b, 2014-01-03, 2d\n    section T\n        V :vert, v, 2014-01-04, 1d\n    section U\n        C :c, 2014-01-05, 1d\n");
    let lay = layout(&g);
    let rect = |name: &str| {
        let t = g.tasks().find(|t| t.name == name).unwrap();
        lay.geom.rects[&t.eid]
    };
    assert_eq!(lay.rows.len(), 4, "A, B, the empty section T, C");
    assert!(rect("A").y1 < rect("B").y0);
    assert!(rect("B").y1 < rect("C").y0);
    assert!((rect("A").width() - rect("B").width() * 2.0).abs() < 2.0);
    // The vertical marker has no row and spans the chart.
    assert!(rect("V").height() > rect("C").y1 - rect("A").y0);
    // Rows are 24 px apart (barHeight 20 + barGap 4).
    assert!((rect("B").y0 - rect("A").y0 - 24.0).abs() < 1e-9);
}

#[test]
fn compact_mode_packs_non_overlapping_tasks() {
    let g = parse_ok("---\ndisplayMode: compact\n---\ngantt\n    dateFormat YYYY-MM-DD\n    section S\n        A :a, 2014-01-01, 3d\n        B :b, 2014-01-02, 3d\n        C :c, 2014-01-04, 1d\n");
    let lay = layout(&g);
    assert_eq!(lay.rows.len(), 2);
    let rows: Vec<usize> = g.items.iter().enumerate().filter(|(_, it)| matches!(it, Item::Task(_))).map(|(i, _)| lay.task_row[&i]).collect();
    assert_eq!(rows, [0, 1, 0]);
}

#[test]
fn snapping_follows_the_date_format() {
    assert_eq!(snap(day("2014-01-01") + 13 * 3_600_000, Granularity::Day), day("2014-01-02"));
    assert_eq!(snap(day("2014-01-20"), Granularity::Month), day("2014-02-01"));
    assert_eq!(super::layout::granularity("HH:mm"), Granularity::Minute);
    assert_eq!(super::layout::granularity("YYYY"), Granularity::Year);
    assert_eq!(super::layout::granularity(""), Granularity::Day);
}

#[test]
fn hostile_input_never_panics() {
    let long = format!("gantt\n{}", "    A :a, 2014-01-01, 3d\n".repeat(2000));
    let (g, _) = parse_full(&long);
    let _ = layout(&g);
    for src in ["gantt", "gantt\n:", "gantt\n    section", "gantt\n    A : , , ,", "gantt\n    excludes \n", "gantt\n\u{feff}", "gantt\n    accDescr {", "gantt\n    A :a, 99999-01-01, 99999999999y"] {
        let (g, _) = parse_full(src);
        let _ = compile(&g, today());
        let _ = layout(&g);
    }
}

// ---- corpus --------------------------------------------------------------------------------

fn corpus_files() -> Vec<alp_testkit::corpus::CorpusFile> {
    let invalid: Vec<String> = alp_testkit::corpus::invalid("gantt").into_iter().map(|(f, _)| f).collect();
    alp_testkit::corpus::list("gantt").into_iter().filter(|f| !invalid.contains(&f.name)).collect()
}

#[test]
fn corpus_serialization_is_idempotent_and_error_free() {
    let files = corpus_files();
    assert!(files.len() >= 11, "the corpus is there: {}", files.len());
    for f in files {
        let (g, d) = parse_full(&f.text);
        assert!(d.iter().all(|d| d.severity != Severity::Error), "{}: {d:?}", f.name);
        let once = g.serialize(&SerializeStyle::default());
        let (g2, d2) = parse_full(&once);
        assert!(d2.iter().all(|d| d.severity != Severity::Error), "{}: {d2:?}\n{once}", f.name);
        assert_eq!(g2.serialize(&SerializeStyle::default()), once, "{}", f.name);
    }
}

#[test]
fn invalid_corpus_files_report_their_code() {
    for (name, code) in alp_testkit::corpus::invalid("gantt") {
        let f = alp_testkit::corpus::list("gantt").into_iter().find(|f| f.name == name).expect(&name);
        let (_, d) = parse_full(&f.text);
        assert!(d.iter().any(|d| d.severity == Severity::Error && d.code == code), "{name}: {d:?}");
    }
}

/// A committed text snapshot of what the parser and the date engine make of every valid corpus
/// file (UTC, "today" is 2030-06-15). Review the diff against the docs page when it changes;
/// `ALPANA_UPDATE_SNAPSHOTS=1` rewrites it.
#[test]
fn corpus_model_snapshot() {
    use std::fmt::Write;
    let mut out = String::new();
    for f in corpus_files() {
        let (g, _) = parse_full(&f.text);
        let c = compile(&g, today());
        let _ = writeln!(out, "== {}", f.name);
        for s in super::serialize::canonical_settings(&g) {
            let _ = writeln!(out, "  {}", super::serialize::setting_line(s));
        }
        let mut k = 0;
        for item in &g.items {
            match item {
                Item::Section(s) => {
                    let _ = writeln!(out, "  section {:?}", s.name);
                }
                Item::Task(t) => {
                    let ct = &c.tasks[k];
                    k += 1;
                    let at = |v: Option<i64>| v.map_or("-".to_owned(), |t| format(t, "YYYY-MM-DD HH:mm:ss"));
                    let tags: Vec<&str> = t.tags.iter().map(|t| t.text.as_str()).collect();
                    let _ = writeln!(out, "    {:?} id={} [{}] {} .. {} (draws to {})", t.name, ct.id, tags.join(","), at(ct.start), at(ct.end), at(ct.bar_end()));
                }
                _ => {}
            }
        }
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/gantt/snapshots/corpus_model.txt");
    if std::env::var_os("ALPANA_UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &out).unwrap();
    }
    let want = std::fs::read_to_string(&path).expect("snapshot file (run with ALPANA_UPDATE_SNAPSHOTS=1)");
    assert_eq!(out, want, "snapshot changed; review and rerun with ALPANA_UPDATE_SNAPSHOTS=1");
}
