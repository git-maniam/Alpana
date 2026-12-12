//! Shared helpers of the QA sweeps (`tests/qa_*.rs`): a finding collector and panic catching.
#![allow(dead_code)]

use std::panic::{catch_unwind, AssertUnwindSafe};

#[derive(Default)]
pub struct Report {
    pub area: String,
    pub findings: Vec<String>,
    pub passed: usize,
}

impl Report {
    pub fn new(area: &str) -> Self {
        Self {
            area: area.into(),
            ..Default::default()
        }
    }
    pub fn bug(&mut self, msg: impl Into<String>) {
        let m = msg.into();
        if !self.findings.contains(&m) {
            self.findings.push(m);
        }
    }
    pub fn check(&mut self, cond: bool, msg: impl FnOnce() -> String) {
        if cond {
            self.passed += 1;
        } else {
            self.bug(msg());
        }
    }
    /// Run `f`; a panic becomes a finding.
    pub fn guard<T>(&mut self, what: &str, f: impl FnOnce() -> T) -> Option<T> {
        match catch_unwind(AssertUnwindSafe(f)) {
            Ok(v) => Some(v),
            Err(e) => {
                let m = e
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                    .unwrap_or_default();
                self.bug(format!(
                    "PANIC in {what}: {}",
                    m.lines().next().unwrap_or("")
                ));
                None
            }
        }
    }
    pub fn write(&self) {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/qa");
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = format!(
            "# {}\n\npassed checks: {}\nfindings: {}\n\n",
            self.area,
            self.passed,
            self.findings.len()
        );
        for f in &self.findings {
            s.push_str(&format!("- {f}\n"));
        }
        std::fs::write(dir.join(format!("{}.md", self.area)), s).unwrap();
        println!(
            "{} passed, {} findings (target/qa/{}.md)",
            self.passed,
            self.findings.len(),
            self.area
        );
    }
}

pub fn kinds() -> Vec<&'static dyn alp_core::DiagramKind> {
    alp_diagrams::registry().all().to_vec()
}
