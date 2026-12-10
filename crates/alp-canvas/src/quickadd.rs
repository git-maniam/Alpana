//! Choosing palette items for the quick-add popover (spec §8.5): the six most common items of
//! the type's `Basic` section, or a search over every element item.

use alp_core::{Palette, PaletteAction, PaletteItem};

/// Number of items offered before the user types a search.
pub const COMMON_COUNT: usize = 6;

fn is_element(item: &PaletteItem) -> bool {
    matches!(item.action, PaletteAction::AddElement { .. })
}

/// The first `n` element items of the `Basic` section (the first section when none is called
/// that), in palette order.
pub fn common_items(palette: &Palette, n: usize) -> Vec<&PaletteItem> {
    let section = palette
        .sections
        .iter()
        .find(|s| s.title.eq_ignore_ascii_case("basic"))
        .or_else(|| palette.sections.first());
    section
        .into_iter()
        .flat_map(|s| s.items.iter())
        .filter(|i| is_element(i))
        .take(n)
        .collect()
}

/// Element items whose name, id or an alias contains `query` (case-insensitive), best matches
/// first (prefix matches before substring matches), at most `limit`.
pub fn search_items<'a>(palette: &'a Palette, query: &str, limit: usize) -> Vec<&'a PaletteItem> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return common_items(palette, limit);
    }
    let mut scored: Vec<(u8, &PaletteItem)> = palette
        .sections
        .iter()
        .flat_map(|s| s.items.iter())
        .filter(|i| is_element(i))
        .filter_map(|i| {
            let names = std::iter::once(i.name.to_lowercase())
                .chain(std::iter::once(i.id.to_lowercase()))
                .chain(i.aliases.iter().map(|a| a.to_lowercase()));
            names
                .filter_map(|n| {
                    if n.starts_with(&q) {
                        Some(0)
                    } else if n.contains(&q) {
                        Some(1)
                    } else {
                        None
                    }
                })
                .min()
                .map(|s| (s, i))
        })
        .collect();
    scored.sort_by_key(|(s, _)| *s);
    scored.into_iter().map(|(_, i)| i).take(limit).collect()
}

/// The item a double-click on empty canvas creates when nothing is armed: the first element item
/// of the `Basic` section.
pub fn default_item(palette: &Palette) -> Option<&PaletteItem> {
    common_items(palette, 1).into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;
    use alp_core::{ElementKind, PaletteSection};

    fn item(id: &str, name: &str, aliases: &[&str], edge: bool) -> PaletteItem {
        PaletteItem {
            id: id.into(),
            name: name.into(),
            aliases: aliases.iter().map(|a| (*a).into()).collect(),
            syntax_hint: String::new(),
            icon_shape: String::new(),
            action: if edge {
                PaletteAction::EdgeStyle { props: vec![] }
            } else {
                PaletteAction::AddElement {
                    kind: ElementKind::new("node"),
                    props: vec![],
                }
            },
        }
    }

    fn palette() -> Palette {
        Palette {
            sections: vec![
                PaletteSection {
                    title: "Edges".into(),
                    items: vec![item("arrow", "Arrow", &[], true)],
                },
                PaletteSection {
                    title: "Basic".into(),
                    items: (0..8)
                        .map(|i| item(&format!("b{i}"), &format!("Basic {i}"), &[], false))
                        .collect(),
                },
                PaletteSection {
                    title: "Extended".into(),
                    items: vec![item("db", "Database", &["cylinder", "cyl"], false)],
                },
            ],
        }
    }

    #[test]
    fn common_items_come_from_basic_and_are_capped() {
        let p = palette();
        let c = common_items(&p, COMMON_COUNT);
        assert_eq!(c.len(), 6);
        assert_eq!(c[0].id, "b0");
        assert_eq!(default_item(&p).unwrap().id, "b0");
        assert!(common_items(&Palette::default(), 6).is_empty());
    }

    #[test]
    fn search_covers_all_sections_aliases_and_skips_edge_styles() {
        let p = palette();
        assert_eq!(search_items(&p, "cyl", 8)[0].id, "db");
        assert_eq!(search_items(&p, "DATA", 8)[0].id, "db");
        assert!(search_items(&p, "arrow", 8).is_empty());
        assert!(search_items(&p, "zzz", 8).is_empty());
        assert_eq!(search_items(&p, "  ", 3).len(), 3, "blank = common items");
        // Prefix matches rank before substring matches.
        let ranked = search_items(&p, "b", 20);
        assert_eq!(ranked[0].id, "b0");
    }
}
