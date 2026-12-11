//! The `mmdc` oracle for every diagram kind that has a parser (M4 plan, U-C1): acceptance 4 of
//! spec §16.3, "every serializer output passes `mmdc`".
//!
//! Run with `cargo xtask oracle` (setup in the repository `CLAUDE.md`). Without the oracle the
//! test SKIPs; `ALPANA_REQUIRE_ORACLE=1` makes that a failure. `ALPANA_KIND=<id>` restricts the
//! run to one kind.

mod support;

use alp_core::SerializeStyle;
use alp_sync::pipeline::{analyze, split_tail};
use alp_testkit::{corpus, oracle_available, render_batch};
use support::kinds::{kinds_under_test, regenerate};

/// Per kind, batch-render every original and the preamble head plus canonical body (the text the
/// engine regenerates). It fails when an original renders and ours does not. The originals that
/// fail to render must be exactly the files listed in the kind's `INVALID` file.
#[test]
#[ignore = "oracle"]
fn oracle_canonical_output_renders() {
    if !oracle_available() {
        eprintln!("SKIP: oracle not installed");
        return;
    }
    let style = SerializeStyle::default();
    let mut failures = Vec::new();
    for (kind, files) in kinds_under_test() {
        let id = kind.id().as_str();
        let listed: Vec<String> = corpus::invalid(id).into_iter().map(|(f, _)| f).collect();
        let originals: Vec<String> = files
            .iter()
            .map(|f| split_tail(&f.text).0.to_owned())
            .collect();
        // `None` where Alpana itself rejects the file: there is no canonical text to render.
        let ours: Vec<Option<String>> = originals
            .iter()
            .map(|body| {
                let a = analyze(body);
                if a.has_errors() {
                    return None;
                }
                a.model.map(|m| regenerate(body, &m.serialize(&style)))
            })
            .collect();
        let orig_res = render_batch(&originals);
        let our_inputs: Vec<String> = ours.iter().map(|o| o.clone().unwrap_or_default()).collect();
        let our_res = render_batch(&our_inputs);
        let mut rendered_ok = 0;
        for (i, f) in files.iter().enumerate() {
            let original_ok = orig_res[i].is_ok();
            if original_ok {
                rendered_ok += 1;
                if ours[i].is_none() {
                    failures.push(format!(
                        "{id}/{}: renders in mmdc but Alpana reports errors",
                        f.name
                    ));
                } else if let Err(e) = &our_res[i] {
                    failures.push(format!(
                        "{id}/{}: canonical output does not render: {}",
                        f.name,
                        e.lines().next().unwrap_or("")
                    ));
                }
            }
            let is_listed = listed.contains(&f.name);
            if !original_ok && !is_listed {
                failures.push(format!(
                    "{id}/{}: fails in mmdc but is not listed in INVALID",
                    f.name
                ));
            }
            if original_ok && is_listed {
                failures.push(format!(
                    "{id}/{}: listed in INVALID but renders in mmdc",
                    f.name
                ));
            }
        }
        println!(
            "{id:<14}{rendered_ok:>4} of {} originals render",
            files.len()
        );
    }
    for m in &failures {
        println!("FAIL {m}");
    }
    assert!(failures.is_empty(), "{} oracle failures", failures.len());
}
