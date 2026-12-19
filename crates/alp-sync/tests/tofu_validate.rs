//! Every drawable catalogue type, generated and checked by `tofu validate` (dev check, not CI).
//!
//! The provider has to be downloaded once, so this runs only on request:
//!
//! ```text
//! ALPANA_TOFU_VALIDATE=aws:/path/to/dir-with-an-initialised-provider \
//!   cargo test -p alp-sync --test tofu_validate -- --ignored --nocapture
//! ```
//!
//! Each type is drawn once with every argument the provider requires filled by a literal of the
//! right kind, so a catalogue entry that leaves a required argument out, or names one the provider
//! does not have, fails here instead of for the user.

use alp_core::{TofuBlock, TofuData, TofuResource, TofuValue};
use alp_sync::{DocumentEngine, EngineSettings};
use alp_tofu::Catalogue;
use serde_json::Value;
use std::fs;
use std::process::Command;

fn sample(kind: &Value) -> TofuValue {
    let text = |s: &str| TofuValue::String { value: s.into() };
    let name = kind
        .as_str()
        .or_else(|| kind.get(0).and_then(Value::as_str));
    match name {
        Some("bool") => TofuValue::Bool { value: true },
        Some("number") => TofuValue::Number { value: "1".into() },
        Some("list" | "set" | "tuple") => TofuValue::List {
            value: vec![kind.get(1).map_or_else(|| text("sample-value-1"), sample)],
        },
        Some("map" | "object") => TofuValue::Object {
            value: Default::default(),
        },
        _ => text("sample-value-1"),
    }
}

/// One instance of a block, with its required and asked arguments and required blocks filled.
fn filled_block(b: &alp_tofu::catalogue::Block) -> TofuBlock {
    let mut block = TofuBlock {
        block_type: b.name.clone(),
        ..TofuBlock::default()
    };
    for f in b
        .fields
        .iter()
        .filter(|f| (f.required || f.asked) && f.secret.is_none())
    {
        block.args.insert(f.name.clone(), sample(&f.value_type));
    }
    block.blocks = filled_blocks(&b.blocks);
    // A documented either/or inside the block: the first name that is a block, else an argument.
    for rule in &b.one_of {
        if let Some(sub) = rule
            .names
            .iter()
            .find_map(|n| b.blocks.iter().find(|x| &x.name == n))
        {
            if !block.blocks.iter().any(|x| x.block_type == sub.name) {
                block.blocks.push(filled_block(sub));
            }
        }
    }
    block
}

/// Every block the provider requires or the catalogue starts with, filled.
fn filled_blocks(blocks: &[alp_tofu::catalogue::Block]) -> Vec<TofuBlock> {
    let mut out = Vec::new();
    for b in blocks.iter().filter(|b| b.initial_count() > 0) {
        for _ in 0..b.initial_count() {
            out.push(filled_block(b));
        }
    }
    out
}

#[test]
#[ignore = "needs a downloaded provider (ALPANA_TOFU_VALIDATE=cloud:dir)"]
fn every_drawable_type_validates() {
    let Ok(spec) = std::env::var("ALPANA_TOFU_VALIDATE") else {
        return;
    };
    let (cloud, dir) = spec.split_once(':').expect("cloud:dir");
    let root = env!("CARGO_MANIFEST_DIR");
    let read = |p: String| fs::read_to_string(format!("{root}/../../resources/tofu/{p}")).unwrap();
    let catalogue = Catalogue::load(
        &read(format!("{cloud}.json")),
        &read(format!("{cloud}.schema.json")),
    )
    .expect("catalogue");
    let only = std::env::var("ALPANA_TOFU_ONLY").ok();
    let mut doc = String::from("architecture-beta\n");
    let mut data = TofuData::default();
    for (i, r) in catalogue.resources.iter().enumerate() {
        if !r.drawable() {
            continue;
        }
        if only
            .as_ref()
            .is_some_and(|o| !o.split(',').any(|t| t == r.resource_type))
        {
            continue;
        }
        let id = format!("n{i}");
        doc += &format!("    service {id}({})[{}]\n", r.icons[0], r.resource_type);
        let mut res = TofuResource {
            resource_type: r.resource_type.clone(),
            name: format!("t{i}"),
            ..TofuResource::default()
        };
        for f in r
            .fields
            .iter()
            .filter(|f| (f.required || f.asked) && f.secret.is_none())
        {
            res.args.insert(f.name.clone(), sample(&f.value_type));
        }
        res.blocks = filled_blocks(&r.blocks);
        // A documented either/or: fill the last name that is a plain argument, else a block.
        for rule in &r.one_of {
            let field = rule
                .names
                .iter()
                .rev()
                .filter_map(|n| r.fields.iter().find(|f| &f.name == n))
                .find(|f| f.secret.is_none());
            if let Some(f) = field {
                res.args.insert(f.name.clone(), sample(&f.value_type));
            } else if let Some(b) = rule
                .names
                .iter()
                .find_map(|n| r.blocks.iter().find(|b| &b.name == n))
            {
                if !res.blocks.iter().any(|x| x.block_type == b.name) {
                    res.blocks.push(filled_block(b));
                }
            }
        }
        data.resources.insert(id, res);
    }
    let mut e = DocumentEngine::from_registry(&doc, EngineSettings::default());
    e.set_preset(Some(cloud));
    e.set_tofu(data);
    let g = e.tofu_generate().expect("generated");
    let work = format!("{dir}/run");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).unwrap();
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let n = entry.file_name();
        if n == ".terraform" || n == ".terraform.lock.hcl" {
            let _ = Command::new("cp")
                .arg("-R")
                .arg(entry.path())
                .arg(&work)
                .status();
        }
    }
    for (name, text) in alp_tofu::SECTIONS.iter().zip(&g.files) {
        fs::write(format!("{work}/{name}.tofu"), text).unwrap();
    }
    let out = Command::new("tofu")
        .args(["validate", "-json"])
        .current_dir(&work)
        .output()
        .expect("tofu");
    let report: Value = serde_json::from_slice(&out.stdout).expect("json");
    println!(
        "{}",
        serde_json::to_string_pretty(&report["diagnostics"]).unwrap()
    );
    assert_eq!(report["valid"], true, "tofu validate");
}
