//! Frame-time measurement for a 50,000-character document (spec §9.1: "no visible lag").
//!
//! Each sample is one complete CPU frame: `Context::run` (layout, highlight, widgets, overlays)
//! plus tessellation. The budget is asserted in release builds only; run with
//! `cargo test --release -p alp-ui --test perf -- --nocapture` to see the numbers.

use std::time::{Duration, Instant};

use alp_mermaid_common::{HighlightSpan, TokenClass};
use alp_ui::code_editor::{CodeEditor, CodeEditorCtx};
use egui::{Color32, Event, Pos2, RawInput, Rect, Vec2};

const BUDGET: Duration = Duration::from_millis(8);

fn document(chars: usize) -> String {
    let mut s = String::from("flowchart TD\n");
    let mut i = 0;
    while s.len() < chars {
        s.push_str(&format!(
            "    N{i}[Node number {i}] --> N{}{{decision {i}}}\n",
            i + 1
        ));
        if i % 7 == 0 {
            s.push_str(&format!(
                "    %% comment {i}\n    subgraph S{i}\n        N{i} -.-> N{}\n    end\n",
                i + 2
            ));
        }
        i += 1;
    }
    s.truncate(chars);
    s
}

/// A word-level lexer of realistic cost: one span per token.
fn lex(src: &str) -> Vec<HighlightSpan> {
    let mut spans = Vec::new();
    let mut pos = 0;
    for line in src.split_inclusive('\n') {
        let t = line.trim_start();
        if t.starts_with("%%") {
            spans.push(HighlightSpan {
                span: pos..pos + line.len(),
                class: TokenClass::Comment,
            });
        } else {
            let mut off = pos;
            for word in line.split_inclusive(' ') {
                let w = word.trim_end();
                let class = match w {
                    "subgraph" | "end" | "flowchart" => TokenClass::Keyword,
                    "-->" | "-.->" => TokenClass::Operator,
                    _ if w.starts_with('N') => TokenClass::Identifier,
                    _ => TokenClass::Plain,
                };
                if class != TokenClass::Plain {
                    spans.push(HighlightSpan {
                        span: off..off + w.len(),
                        class,
                    });
                }
                off += word.len();
            }
        }
        pos += line.len();
    }
    spans
}

fn color(c: TokenClass) -> Color32 {
    Color32::from_gray(60 + (c as u8) * 10)
}

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort();
    v[v.len() / 2]
}

struct Rig {
    ctx: egui::Context,
    editor: CodeEditor,
    text: String,
    time: f64,
}

impl Rig {
    fn new(chars: usize, soft_wrap: bool) -> Self {
        let mut rig = Self {
            ctx: egui::Context::default(),
            editor: CodeEditor::new("perf").soft_wrap(soft_wrap),
            text: document(chars),
            time: 0.0,
        };
        rig.editor.set_cursor(rig.text.len() / 2);
        for _ in 0..3 {
            rig.frame(vec![]);
        }
        rig
    }

    /// One full CPU frame; returns how long it took.
    fn frame(&mut self, events: Vec<Event>) -> Duration {
        self.time += 1.0 / 60.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0))),
            time: Some(self.time),
            events,
            focused: true,
            ..Default::default()
        };
        let start = Instant::now();
        let mut output = self.ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let cx = CodeEditorCtx::new(&lex, &color);
                self.editor.show(ui, &mut self.text, &cx);
            });
        });
        let shapes = std::mem::take(&mut output.shapes);
        let _meshes = self.ctx.tessellate(shapes, output.pixels_per_point);
        output.textures_delta.clear();
        start.elapsed()
    }
}

fn check(name: &str, samples: Vec<Duration>) {
    let med = median(samples.clone());
    let max = samples.iter().max().copied().unwrap_or_default();
    println!("{name}: median {med:?}, max {max:?} (budget {BUDGET:?})");
    if !cfg!(debug_assertions) {
        assert!(med < BUDGET, "{name}: median {med:?} exceeds {BUDGET:?}");
    }
}

#[test]
fn frame_time_with_50k_chars() {
    for soft_wrap in [false, true] {
        let mut rig = Rig::new(50_000, soft_wrap);
        assert!(rig.text.len() >= 49_000);
        let label = if soft_wrap { "wrap" } else { "no-wrap" };

        let idle: Vec<_> = (0..40).map(|_| rig.frame(vec![])).collect();
        check(&format!("{label} idle frame"), idle);

        let before = rig.text.len();
        let typing: Vec<_> = (0..40)
            .map(|i| {
                rig.frame(vec![Event::Text(
                    char::from(b'a' + (i % 26) as u8).to_string(),
                )])
            })
            .collect();
        assert_eq!(
            rig.text.len(),
            before + 40,
            "every typing frame must insert one character"
        );
        check(&format!("{label} typing frame"), typing);
    }
}

#[test]
fn first_frame_cost_is_reported() {
    // Cold start (highlight + full layout of 50k chars). Informational: not budgeted.
    let mut rig = Rig {
        ctx: egui::Context::default(),
        editor: CodeEditor::new("perf"),
        text: document(50_000),
        time: 0.0,
    };
    let d = rig.frame(vec![]);
    println!("cold first frame: {d:?}");
}
