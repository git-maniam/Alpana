//! Generated identifiers: fresh ids for new elements and ids derived from a label. Both avoid ids
//! already in use and the reserved words of the diagram type (spec §10.2).

/// Give up searching for a free id after this many tries and return the last candidate.
const MAX_TRIES: usize = 1_000_000;

/// True for a plain Mermaid word id: one or more letters, digits or `_`.
pub fn is_word_id(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_')
}

fn is_reserved(id: &str, reserved: &[&str]) -> bool {
    reserved.iter().any(|r| r.eq_ignore_ascii_case(id))
}

/// `prefix1`, `prefix2`, … the first one that is neither `taken` nor a `reserved` word
/// (compared ignoring ASCII case).
pub fn fresh_id(prefix: &str, taken: &dyn Fn(&str) -> bool, reserved: &[&str]) -> String {
    let mut candidate = String::new();
    for n in 1..=MAX_TRIES {
        candidate = format!("{prefix}{n}");
        if !taken(&candidate) && !is_reserved(&candidate, reserved) {
            break;
        }
    }
    candidate
}

/// An id made from `label`: its words joined by `_` (letters and digits kept, everything else
/// is a separator). The base is used as is when free, otherwise `base2`, `base3`, …. A label
/// without letters or digits gives `id`, `id2`, ….
pub fn slug_id(label: &str, taken: &dyn Fn(&str) -> bool, reserved: &[&str]) -> String {
    let words: Vec<String> = label
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect();
    let base = if words.is_empty() {
        "id".to_string()
    } else {
        words.join("_")
    };
    let free = |s: &str| !taken(s) && !is_reserved(s, reserved);
    if free(&base) {
        return base;
    }
    let mut candidate = base.clone();
    for n in 2..=MAX_TRIES {
        candidate = format!("{base}{n}");
        if free(&candidate) {
            break;
        }
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_ids() {
        for ok in ["a", "A_1", "été", "_"] {
            assert!(is_word_id(ok), "{ok}");
        }
        for bad in ["", "a b", "a-b", "a.b", "a:b", "a\"b"] {
            assert!(!is_word_id(bad), "{bad}");
        }
    }

    #[test]
    fn fresh_ids_skip_taken_and_reserved() {
        let none = |_: &str| false;
        assert_eq!(fresh_id("node", &none, &[]), "node1");
        let taken = |s: &str| s == "node1" || s == "node2";
        assert_eq!(fresh_id("node", &taken, &[]), "node3");
        assert_eq!(fresh_id("end", &none, &["END1"]), "end2");
        let always = |_: &str| true;
        assert_eq!(fresh_id("x", &always, &[]), "x1000000");
    }

    #[test]
    fn slugs() {
        let none = |_: &str| false;
        let cases = [
            ("Order Item", "Order_Item"),
            ("  hello,  world!! ", "hello_world"),
            ("été 2", "été_2"),
            ("", "id"),
            ("!!!", "id"),
            ("a-b.c", "a_b_c"),
        ];
        for (label, want) in cases {
            assert_eq!(slug_id(label, &none, &[]), want, "{label:?}");
        }
        let taken = |s: &str| s == "Order" || s == "Order2";
        assert_eq!(slug_id("Order", &taken, &[]), "Order3");
        assert_eq!(slug_id("end", &none, &["end"]), "end2");
        assert_eq!(slug_id("State", &none, &["state"]), "State2");
        assert!(is_word_id(&slug_id("any label at all", &none, &[])));
    }
}
