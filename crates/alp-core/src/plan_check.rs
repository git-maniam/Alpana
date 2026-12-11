//! Self-check for edit planners (ADR-0009, ADR-0010).
//!
//! A planner that produces minimal text edits can verify them before returning, so a wrong plan
//! becomes `None` (the engine regenerates the body canonically) instead of a debug panic.

use alp_mermaid_common::{apply_edits, TextEdit};

/// Apply `edits` to `text`, re-parse the result with `reparse` (which returns the canonical body
/// of the edited text, or `None` when it has errors or no model) and keep the plan only if that
/// equals `expected`. A wrong plan then becomes `None` (regeneration) instead of a debug panic in
/// the engine. Overlapping or out-of-range edits also give `None`.
pub fn checked_plan(
    text: &str,
    edits: Vec<TextEdit>,
    expected: &str,
    reparse: impl Fn(&str) -> Option<String>,
) -> Option<Vec<TextEdit>> {
    let edited = apply_edits(text, &edits)?;
    (reparse(&edited)?.as_str() == expected).then_some(edits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(range: std::ops::Range<usize>, new_text: &str) -> TextEdit {
        TextEdit {
            range,
            new_text: new_text.to_owned(),
        }
    }

    #[test]
    fn keeps_a_plan_whose_reparse_matches() {
        let edits = vec![edit(0..1, "b")];
        let got = checked_plan("a", edits.clone(), "B", |t| Some(t.to_uppercase()));
        assert_eq!(got, Some(edits));
    }

    #[test]
    fn drops_a_plan_whose_reparse_differs() {
        let got = checked_plan("a", vec![edit(0..1, "b")], "X", |t| Some(t.to_uppercase()));
        assert_eq!(got, None);
    }

    #[test]
    fn drops_a_plan_that_does_not_reparse() {
        assert_eq!(
            checked_plan("a", vec![edit(0..1, "b")], "B", |_| None),
            None
        );
    }

    #[test]
    fn drops_out_of_range_and_overlapping_edits() {
        let ok = |t: &str| Some(t.to_owned());
        assert_eq!(checked_plan("a", vec![edit(0..5, "b")], "b", ok), None);
        let overlap = vec![edit(0..2, "x"), edit(1..2, "y")];
        assert_eq!(checked_plan("abc", overlap, "x", ok), None);
    }
}
